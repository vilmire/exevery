//! Offline repair of a prefix by an explicit plan. The record given is the
//! administrator's trusted input; nothing in it proves itself.
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    ffi::{CStr, CString},
    fs::{File, Metadata},
    io::{Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::fs::MetadataExt,
    },
    path::{Component, Path, PathBuf},
};

const SEAL: &str = ".exevery-private-known-folders.json";
const LIMIT: u64 = 16 * 1024 * 1024;
const LEAVES: &[&str] = &[
    "drive_c/users/user/AppData/Roaming/Microsoft/Windows/Templates",
    "drive_c/users/user/Music",
    "drive_c/users/user/Pictures",
    "drive_c/users/user/Videos",
    "drive_c/users/user/Templates",
    "drive_c/users/Public/Music",
    "drive_c/users/Public/Pictures",
    "drive_c/users/Public/Videos",
    "drive_c/users/Public/Templates",
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Identity {
    dev: u64,
    ino: u64,
    uid: u32,
    gid: u32,
    mode: u32,
    links: u64,
    size: u64,
    mtime: i64,
    mtime_nsec: i64,
}
impl Identity {
    fn of(m: &Metadata) -> Self {
        Self {
            dev: m.dev(),
            ino: m.ino(),
            uid: m.uid(),
            gid: m.gid(),
            mode: m.mode(),
            links: m.nlink(),
            size: m.len(),
            mtime: m.mtime(),
            mtime_nsec: m.mtime_nsec(),
        }
    }
    fn directory(&self) -> bool {
        self.mode & libc::S_IFMT as u32 == libc::S_IFDIR as u32
    }
    fn symlink(&self) -> bool {
        self.mode & libc::S_IFMT as u32 == libc::S_IFLNK as u32
    }
    fn regular(&self) -> bool {
        self.mode & libc::S_IFMT as u32 == libc::S_IFREG as u32
    }
    // A directory's nlink changes when the transaction creates children.
    fn same(&self, other: &Self) -> bool {
        self.dev == other.dev
            && self.ino == other.ino
            && self.uid == other.uid
            && self.gid == other.gid
            && self.mode == other.mode
            && (self.directory() || self.links == other.links)
            && (self.directory()
                || (self.size == other.size
                    && self.mtime == other.mtime
                    && self.mtime_nsec == other.mtime_nsec))
    }
}
fn c(s: &str) -> Result<CString> {
    Ok(CString::new(s)?)
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn err(rc: i32) -> Result<()> {
    if rc < 0 {
        Err(std::io::Error::last_os_error().into())
    } else {
        Ok(())
    }
}

struct Dir {
    file: File,
    chain: Vec<(File, String, Identity)>,
}
impl Dir {
    fn absolute(path: &Path) -> Result<Self> {
        ensure!(path.is_absolute(), "absolute repair paths required");
        let root = File::open("/")?;
        let mut d = Self {
            file: root,
            chain: vec![],
        };
        for p in path.components() {
            match p {
                Component::RootDir => (),
                Component::Normal(n) => {
                    d = d.child(n.to_str().context("non UTF-8 repair path")?)?
                }
                _ => bail!("repair path traversal forbidden"),
            }
        }
        Ok(d)
    }
    fn child(&self, name: &str) -> Result<Self> {
        ensure!(
            !name.contains('/') && name != "." && name != "..",
            "invalid directory leaf"
        );
        let before = self.stat(name)?.context("missing repair directory")?;
        ensure!(
            before.directory(),
            "repair ancestor must be a real directory"
        );
        let fd = unsafe {
            libc::openat(
                self.file.as_raw_fd(),
                c(name)?.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        ensure!(
            fd >= 0,
            "open repair directory: {}",
            std::io::Error::last_os_error()
        );
        let f = unsafe { File::from_raw_fd(fd) };
        ensure!(
            before.same(&Identity::of(&f.metadata()?)),
            "directory identity swap"
        );
        let mut chain = self
            .chain
            .iter()
            .map(|(f, n, i)| Ok((f.try_clone()?, n.clone(), i.clone())))
            .collect::<Result<Vec<_>>>()?;
        chain.push((self.file.try_clone()?, name.to_owned(), before));
        let d = Self { file: f, chain };
        d.fence()?;
        Ok(d)
    }
    fn relative(&self, path: &str) -> Result<Self> {
        let mut d = Self {
            file: self.file.try_clone()?,
            chain: self
                .chain
                .iter()
                .map(|(f, n, i)| Ok((f.try_clone()?, n.clone(), i.clone())))
                .collect::<Result<_>>()?,
        };
        for name in path.split('/').filter(|s| !s.is_empty()) {
            d = d.child(name)?;
        }
        Ok(d)
    }
    fn parent(&self, path: &str) -> Result<(Self, String)> {
        let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
        ensure!(
            !name.is_empty() && name != "." && name != "..",
            "invalid repair leaf"
        );
        Ok((self.relative(parent)?, name.to_owned()))
    }
    fn fence(&self) -> Result<()> {
        for (parent, name, id) in &self.chain {
            ensure!(
                stat_at(parent, name)?.is_some_and(|v| id.same(&v)),
                "repair ancestor identity swap"
            );
        }
        Ok(())
    }
    fn stat(&self, name: &str) -> Result<Option<Identity>> {
        self.fence()?;
        stat_at(&self.file, name)
    }
    fn writable(&self) -> Result<()> {
        let m = self.file.metadata()?;
        ensure!(
            m.uid() == unsafe { libc::geteuid() }
                && m.mode() & 0o700 == 0o700
                && m.mode() & 0o022 == 0,
            "repair directory ownership/permissions"
        );
        Ok(())
    }
    fn read(&self, name: &str) -> Result<Vec<u8>> {
        let id = self.stat(name)?.context("missing repair file")?;
        ensure!(
            id.regular() && id.links == 1 && id.uid == unsafe { libc::geteuid() },
            "unsafe repair file"
        );
        let fd = unsafe {
            libc::openat(
                self.file.as_raw_fd(),
                c(name)?.as_ptr(),
                libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC,
            )
        };
        ensure!(
            fd >= 0,
            "read repair file: {}",
            std::io::Error::last_os_error()
        );
        let mut f = unsafe { File::from_raw_fd(fd) };
        ensure!(
            id.same(&Identity::of(&f.metadata()?)) && f.metadata()?.len() <= LIMIT,
            "repair file identity/size"
        );
        let mut bytes = Vec::new();
        Read::by_ref(&mut f)
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() as u64 <= LIMIT && self.stat(name)?.is_some_and(|v| id.same(&v)),
            "repair read identity swap"
        );
        Ok(bytes)
    }
    fn link(&self, name: &str) -> Result<Vec<u8>> {
        let mut bytes = vec![0; 16384];
        let n = unsafe {
            libc::readlinkat(
                self.file.as_raw_fd(),
                c(name)?.as_ptr(),
                bytes.as_mut_ptr().cast(),
                bytes.len(),
            )
        };
        ensure!(
            n >= 0 && (n as usize) < bytes.len(),
            "unreadable/oversize repair link"
        );
        bytes.truncate(n as usize);
        Ok(bytes)
    }
    fn names(&self) -> Result<Vec<String>> {
        self.fence()?;
        let fd = unsafe {
            libc::openat(
                self.file.as_raw_fd(),
                c(".")?.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC,
            )
        };
        ensure!(fd >= 0, "cannot enumerate repair directory");
        let stream = unsafe { libc::fdopendir(fd) };
        if stream.is_null() {
            unsafe { libc::close(fd) };
            bail!("cannot enumerate repair directory");
        }
        let result = (|| {
            let mut names = vec![];
            loop {
                #[cfg(target_os = "macos")]
                unsafe {
                    *libc::__error() = 0;
                }
                #[cfg(target_os = "linux")]
                unsafe {
                    *libc::__errno_location() = 0;
                }
                let entry = unsafe { libc::readdir(stream) };
                if entry.is_null() {
                    ensure!(
                        std::io::Error::last_os_error().raw_os_error() == Some(0),
                        "repair directory read failure"
                    );
                    break;
                }
                let s = unsafe { CStr::from_ptr((*entry).d_name.as_ptr()) }
                    .to_str()?
                    .to_owned();
                if s != "." && s != ".." {
                    names.push(s);
                }
            }
            names.sort();
            Ok(names)
        })();
        unsafe { libc::closedir(stream) };
        result
    }
    fn mkdir(&self, name: &str) -> Result<Identity> {
        self.fence()?;
        self.writable()?;
        err(unsafe { libc::mkdirat(self.file.as_raw_fd(), c(name)?.as_ptr(), 0o700) })?;
        self.file.sync_all()?;
        self.stat(name)?.context("created directory disappeared")
    }
    fn create(&self, name: &str, bytes: &[u8], mode: u32) -> Result<Identity> {
        self.fence()?;
        self.writable()?;
        let fd = unsafe {
            libc::openat(
                self.file.as_raw_fd(),
                c(name)?.as_ptr(),
                libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                mode,
            )
        };
        ensure!(
            fd >= 0,
            "cannot create transaction file: {}",
            std::io::Error::last_os_error()
        );
        let mut f = unsafe { File::from_raw_fd(fd) };
        err(unsafe { libc::fchmod(f.as_raw_fd(), mode as libc::mode_t) })?;
        f.write_all(bytes)?;
        f.sync_all()?;
        self.file.sync_all()?;
        Ok(Identity::of(&f.metadata()?))
    }
}
fn stat_at(parent: &File, name: &str) -> Result<Option<Identity>> {
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    let rc = unsafe {
        libc::fstatat(
            parent.as_raw_fd(),
            c(name)?.as_ptr(),
            &mut st,
            libc::AT_SYMLINK_NOFOLLOW,
        )
    };
    if rc < 0 {
        let e = std::io::Error::last_os_error();
        if e.kind() == std::io::ErrorKind::NotFound {
            return Ok(None);
        }
        return Err(e.into());
    }
    Ok(Some(Identity {
        dev: st.st_dev as u64,
        ino: st.st_ino as u64,
        uid: st.st_uid,
        gid: st.st_gid,
        mode: st.st_mode as u32,
        links: st.st_nlink as u64,
        size: st.st_size as u64,
        mtime: st.st_mtime,
        mtime_nsec: st.st_mtime_nsec,
    }))
}
fn rename_exclusive(src: &Dir, name: &str, dst: &Dir, to: &str) -> Result<()> {
    #[cfg(target_os = "macos")]
    err(unsafe {
        libc::renameatx_np(
            src.file.as_raw_fd(),
            c(name)?.as_ptr(),
            dst.file.as_raw_fd(),
            c(to)?.as_ptr(),
            libc::RENAME_EXCL,
        )
    })?;
    #[cfg(not(target_os = "macos"))]
    bail!("private repair requires macOS exclusive rename");
    Ok(())
}
fn move_exact(src: &Dir, name: &str, dst: &Dir, to: &str, id: &Identity) -> Result<()> {
    src.fence()?;
    dst.fence()?;
    src.writable()?;
    dst.writable()?;
    ensure!(
        src.stat(name)?.is_some_and(|v| id.same(&v)) && dst.stat(to)?.is_none(),
        "repair move identity/destination changed"
    );
    rename_exclusive(src, name, dst, to)?;
    let after = dst.stat(to)?;
    if !after.as_ref().is_some_and(|v| id.same(v)) || src.stat(name)?.is_some() {
        // POSIX has no compare-inode-and-rename. If the source changed just
        // before the rename, only the inode observed here is moved back, and
        // only to a source path that is free. Otherwise the quarantine stays,
        // unresolved: nothing is overwritten and no success is recorded.
        if let Some(actual) = after {
            if src.stat(name)?.is_none() && dst.stat(to)?.is_some_and(|v| actual.same(&v)) {
                rename_exclusive(dst, to, src, name)?;
                ensure!(
                    src.stat(name)?.is_some_and(|v| actual.same(&v)),
                    "raced inode recovery unresolved"
                );
                src.file.sync_all()?;
                dst.file.sync_all()?;
            }
        }
        bail!("repair move raced; no committed receipt; retain journal for recovery");
    }
    src.file.sync_all()?;
    dst.file.sync_all()?;
    Ok(())
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Entry {
    identity: Identity,
    link: Option<Vec<u8>>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    prefix: Identity,
    tree: BTreeMap<String, Entry>,
    files: BTreeMap<String, (Identity, String)>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Plan {
    version: u32,
    data: PathBuf,
    instance: String,
    expected_dev: u64,
    expected_ino: u64,
    expected_uid: u32,
    record: PathBuf,
    record_sha256: String,
    nonce: String,
    snapshot: Snapshot,
}
fn scan(d: &Dir, rel: &str, out: &mut BTreeMap<String, Entry>) -> Result<()> {
    let dir = d.relative(rel)?;
    let m = dir.file.metadata()?;
    ensure!(
        m.uid() == unsafe { libc::geteuid() } && m.mode() & 0o500 == 0o500 && m.mode() & 0o022 == 0,
        "unsafe/unreadable private tree directory"
    );
    for name in dir.names()? {
        let path = format!("{rel}/{name}");
        let id = dir.stat(&name)?.context("private entry disappeared")?;
        ensure!(
            id.uid == unsafe { libc::geteuid() },
            "foreign private entry"
        );
        let link = if id.symlink() {
            ensure!(
                LEAVES.contains(&path.as_str()) && id.links == 1,
                "unknown/hardlinked private symlink"
            );
            Some(dir.link(&name)?)
        } else {
            ensure!(
                id.directory() || (id.regular() && id.links == 1),
                "unsupported/hardlinked private entry"
            );
            None
        };
        out.insert(
            path.clone(),
            Entry {
                identity: id.clone(),
                link,
            },
        );
        if id.directory() {
            scan(d, &path, out)?;
        }
    }
    Ok(())
}
fn snapshot(p: &Plan) -> Result<Snapshot> {
    ensure!(
        p.version == 1
            && !p.instance.is_empty()
            && p.instance != "."
            && p.instance != ".."
            && !p.instance.contains('/'),
        "invalid repair identity"
    );
    ensure!(
        p.expected_uid == unsafe { libc::geteuid() },
        "repair UID mismatch"
    );
    let data = Dir::absolute(&p.data)?;
    data.writable()?;
    let inst = data.relative(&format!("instances/{}", p.instance))?;
    inst.writable()?;
    let prefix = inst.child("prefix")?;
    prefix.writable()?;
    let identity = Identity::of(&prefix.file.metadata()?);
    ensure!(
        identity.dev == p.expected_dev
            && identity.ino == p.expected_ino
            && identity.uid == p.expected_uid,
        "expected prefix identity mismatch"
    );
    let bound: PathBuf = serde_json::from_slice(&prefix.read(SEAL)?)?;
    ensure!(
        bound == p.data.join("instances").join(&p.instance).join("prefix"),
        "private seal binding mismatch"
    );
    for (rel, directory) in [
        (".exevery-runtime-links", true),
        (".exevery-runtime-links/host-metal-compat.reg", false),
    ] {
        crate::known_folders::check_path(&bound.join(rel), directory)?;
    }
    let record = Dir::absolute(p.record.parent().context("record parent")?)?;
    let bytes = record.read(
        p.record
            .file_name()
            .and_then(|s| s.to_str())
            .context("record leaf")?,
    )?;
    ensure!(
        digest(&bytes) == p.record_sha256,
        "trusted record hash mismatch"
    );
    let evidence: serde_json::Value = serde_json::from_slice(&bytes)?;
    for key in ["same_generation_ready", "same_generation_clean_ACK"] {
        ensure!(
            evidence[key] == true,
            "trusted record lacks clean generation evidence"
        );
    }
    ensure!(
        evidence["socket_exists"] == false
            && evidence["prefix_handle_PIDs"]
                .as_array()
                .is_some_and(|a| a.is_empty()),
        "trusted record lacks quiet evidence"
    );
    let config: crate::instance::InstanceRecord =
        serde_json::from_slice(&inst.read("instance.json")?)?;
    ensure!(
        config.container_config.private_known_folders,
        "ordinary prefix cannot be repaired"
    );
    ensure!(
        config.instance_id == p.instance
            && config.prefix_path_override.is_none()
            && config.share_dir_override.is_none(),
        "foreign instance or private path override"
    );
    let registrations: crate::registration::RegistrationStore =
        serde_json::from_slice(&inst.read("registrations.json")?)?;
    registrations.validate()?;
    let mut tree = BTreeMap::new();
    for root in ["drive_c", "drive_c/users", "drive_c/ProgramData"] {
        tree.insert(
            root.into(),
            Entry {
                identity: Identity::of(&prefix.relative(root)?.file.metadata()?),
                link: None,
            },
        );
    }
    for path in ["drive_c/users", "drive_c/ProgramData"] {
        scan(&prefix, path, &mut tree)?;
    }
    for leaf in LEAVES {
        let (parent, _) = prefix.parent(leaf)?;
        parent.writable()?;
    }
    for hive in ["user.reg", "system.reg"] {
        ensure!(
            prefix.stat(hive)?.is_some_and(|v| v.mode & 0o200 != 0),
            "missing/readonly registry"
        );
    }
    let mut files = BTreeMap::new();
    for name in [SEAL, "user.reg", "userdef.reg", "system.reg"] {
        // Optional untouched seed hives are checked when present.
        if name != "userdef.reg" || prefix.stat(name)?.is_some() {
            let b = prefix.read(name)?;
            files.insert(
                format!("prefix/{name}"),
                (prefix.stat(name)?.unwrap(), digest(&b)),
            );
        }
    }
    for name in ["instance.json", "registrations.json", "onboarding.json"] {
        if name != "onboarding.json" || inst.stat(name)?.is_some() {
            let b = inst.read(name)?;
            files.insert(name.into(), (inst.stat(name)?.unwrap(), digest(&b)));
        }
    }
    let owner = inst.child(".metal-owned-control")?;
    files.insert(
        "owner-directory".into(),
        (Identity::of(&owner.file.metadata()?), String::new()),
    );
    for name in ["binding", "ready", "result"] {
        files.insert(
            format!("owner/{name}"),
            (
                owner.stat(name)?.context("missing owner receipt")?,
                String::new(),
            ),
        );
    }
    // The generation token stays private: neither its bytes nor a digest are
    // shown.
    crate::container::metal_instance_control::repair_quiet(
        &p.data.join("instances").join(&p.instance),
        &bound,
    )?;
    Ok(Snapshot {
        prefix: identity,
        tree,
        files,
    })
}

struct Locks {
    action: Dir,
    instance: Dir,
    action_id: Identity,
    _launch: Option<crate::container::metal_instance_control::SessionLock>,
}
impl Locks {
    fn acquire(p: &Plan) -> Result<Self> {
        let instance = Dir::absolute(&p.data.join("instances").join(&p.instance))?;
        instance.writable()?;
        let action_id = instance.mkdir("action.lock")?;
        let action = instance.child("action.lock")?;
        let mut guard = Self {
            action,
            instance,
            action_id,
            _launch: None,
        };
        guard._launch = Some(crate::container::metal_instance_control::repair_guard(
            &p.data.join("instances").join(&p.instance),
            &p.data.join("instances").join(&p.instance).join("prefix"),
        )?);
        Ok(guard)
    }
}
impl Drop for Locks {
    fn drop(&mut self) {
        if self.action.fence().is_ok()
            && self
                .instance
                .stat("action.lock")
                .ok()
                .flatten()
                .is_some_and(|v| self.action_id.same(&v))
        {
            if let Ok(name) = c("action.lock") {
                unsafe {
                    libc::unlinkat(
                        self.instance.file.as_raw_fd(),
                        name.as_ptr(),
                        libc::AT_REMOVEDIR,
                    )
                };
            }
        }
    }
}
fn nonce() -> Result<String> {
    let mut b = [0; 32];
    File::open("/dev/urandom")?.read_exact(&mut b)?;
    Ok(b.iter().map(|b| format!("{b:02x}")).collect())
}

pub(crate) fn plan(
    data: PathBuf,
    instance: String,
    dev: u64,
    ino: u64,
    uid: u32,
    record: PathBuf,
    record_sha256: String,
) -> Result<Plan> {
    let mut p = Plan {
        version: 1,
        data,
        instance,
        expected_dev: dev,
        expected_ino: ino,
        expected_uid: uid,
        record,
        record_sha256,
        nonce: nonce()?,
        snapshot: Snapshot {
            prefix: Identity {
                dev: 0,
                ino: 0,
                uid: 0,
                gid: 0,
                mode: 0,
                links: 0,
                size: 0,
                mtime: 0,
                mtime_nsec: 0,
            },
            tree: BTreeMap::new(),
            files: BTreeMap::new(),
        },
    };
    let _locks = Locks::acquire(&p)?;
    p.snapshot = snapshot(&p)?;
    ensure!(
        p.snapshot.tree.values().any(|e| e.link.is_some()),
        "already clean: no supported media symlinks to repair"
    );
    Ok(p)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Move {
    from: String,
    to: String,
    identity: Identity,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    version: u32,
    plan: Plan,
    moves: Vec<Move>,
}
fn validate_journal(j: &Journal) -> Result<()> {
    let p = &j.plan;
    let mut index = 0;
    for (path, e) in &p.snapshot.tree {
        if e.link.is_some() {
            ensure!(
                LEAVES.contains(&path.as_str()),
                "journal contains unknown link"
            );
            let m = j.moves.get(index).context("truncated journal")?;
            ensure!(
                m.from == format!("p/{path}")
                    && m.to == format!("q/link-{index}")
                    && m.identity == e.identity,
                "journal original link mismatch"
            );
            index += 1;
        }
    }
    for (n, leaf) in LEAVES.iter().enumerate() {
        let e = p.snapshot.tree.get(*leaf);
        if e.is_none() || e.is_some_and(|v| v.link.is_some()) {
            let m = j.moves.get(index).context("truncated directory journal")?;
            ensure!(
                m.from == format!("q/directory-{n}")
                    && m.to == format!("p/{leaf}")
                    && m.identity.directory()
                    && m.identity.mode & 0o777 == 0o700
                    && m.identity.uid == p.expected_uid
                    && m.identity.dev == p.expected_dev,
                "journal staged directory mismatch"
            );
            index += 1;
        }
    }
    for (hive, stem) in [("user.reg", "registry"), ("system.reg", "system-registry")] {
        let m = j
            .moves
            .get(index)
            .context("missing original registry journal")?;
        ensure!(
            m.from == format!("p/{hive}")
                && m.to == format!("q/{stem}-original")
                && m.identity == p.snapshot.files[&format!("prefix/{hive}")].0,
            "journal original registry mismatch"
        );
        let m = j
            .moves
            .get(index + 1)
            .context("missing replacement registry journal")?;
        ensure!(
            m.from == format!("q/{stem}-new")
                && m.to == format!("p/{hive}")
                && m.identity.regular()
                && m.identity.links == 1
                && m.identity.uid == p.expected_uid
                && m.identity.dev == p.expected_dev,
            "journal replacement registry mismatch"
        );
        index += 2;
    }
    ensure!(j.moves.len() == index, "unexpected journal operation");
    let mut ids = std::collections::BTreeSet::new();
    for m in &j.moves {
        ensure!(
            ids.insert((m.identity.dev, m.identity.ino)),
            "duplicate journal inode"
        );
    }
    Ok(())
}
// Locations are explicit: p/ is the held prefix; q/ is this transaction only.
fn held_parents(prefix: &Dir, p: &Plan) -> Result<BTreeMap<String, Dir>> {
    let mut held = BTreeMap::new();
    held.insert(String::new(), prefix.relative("")?);
    for root in ["drive_c", "drive_c/users", "drive_c/ProgramData"] {
        let dir = prefix.relative(root)?;
        ensure!(
            p.snapshot.tree[root]
                .identity
                .same(&Identity::of(&dir.file.metadata()?)),
            "planned ancestor identity mismatch"
        );
        held.insert(root.into(), dir);
    }
    for leaf in LEAVES {
        let parent = leaf.rsplit_once('/').unwrap().0;
        if held.contains_key(parent) {
            continue;
        }
        let dir = prefix.relative(parent)?;
        ensure!(
            p.snapshot.tree[parent]
                .identity
                .same(&Identity::of(&dir.file.metadata()?)),
            "planned parent identity mismatch"
        );
        held.insert(parent.into(), dir);
    }
    Ok(held)
}
fn location(held: &BTreeMap<String, Dir>, q: &Dir, rel: &str) -> Result<(Dir, String)> {
    if let Some(s) = rel.strip_prefix("p/") {
        let (parent, name) = s.rsplit_once('/').unwrap_or(("", s));
        let dir = held
            .get(parent)
            .context("journal outside held repair parents")?;
        dir.fence()?;
        Ok((dir.relative("")?, name.to_owned()))
    } else if let Some(s) = rel.strip_prefix("q/") {
        q.parent(s)
    } else {
        bail!("invalid journal location")
    }
}
fn perform(held: &BTreeMap<String, Dir>, q: &Dir, m: &Move, reverse: bool) -> Result<()> {
    let (from, to) = if reverse {
        (&m.to, &m.from)
    } else {
        (&m.from, &m.to)
    };
    let (src, name) = location(held, q, from)?;
    let (dst, leaf) = location(held, q, to)?;
    move_exact(&src, &name, &dst, &leaf, &m.identity)
}
fn rollback_moves(held: &BTreeMap<String, Dir>, q: &Dir, j: &Journal) -> Result<()> {
    for m in j.moves.iter().rev() {
        // Parent of an operation not reached yet can itself still be staged.
        let a = location(held, q, &m.from).and_then(|(d, n)| d.stat(&n));
        let b = location(held, q, &m.to).and_then(|(d, n)| d.stat(&n));
        if a.as_ref()
            .ok()
            .and_then(|v| v.as_ref())
            .is_some_and(|v| m.identity.same(v))
        {
            continue;
        }
        ensure!(
            b?.is_some_and(|v| m.identity.same(&v)),
            "rollback identity conflict; retain quarantine and journal"
        );
        perform(held, q, m, true)?;
    }
    q.create("rolled-back", b"original inodes restored\n", 0o600)?;
    Ok(())
}

fn read_plan(path: &Path, sha: &str) -> Result<Plan> {
    let d = Dir::absolute(path.parent().context("plan parent")?)?;
    let bytes = d.read(
        path.file_name()
            .and_then(|s| s.to_str())
            .context("plan name")?,
    )?;
    ensure!(digest(&bytes) == sha, "reviewed plan hash mismatch");
    let p: Plan = serde_json::from_slice(&bytes)?;
    ensure!(
        p.version == 1
            && p.expected_uid == unsafe { libc::geteuid() }
            && p.expected_uid == p.snapshot.prefix.uid
            && p.expected_dev == p.snapshot.prefix.dev
            && p.expected_ino == p.snapshot.prefix.ino,
        "plan identity mismatch"
    );
    let record = Dir::absolute(p.record.parent().context("record parent")?)?;
    ensure!(
        digest(
            &record.read(
                p.record
                    .file_name()
                    .and_then(|s| s.to_str())
                    .context("record name")?
            )?
        ) == p.record_sha256,
        "trusted record changed"
    );
    ensure!(
        p.nonce.len() == 64 && p.nonce.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid transaction nonce"
    );
    Ok(p)
}
fn verify_preserved(instance: &Dir, prefix: &Dir, p: &Plan) -> Result<()> {
    for (name, (id, sha)) in &p.snapshot.files {
        if name == "prefix/user.reg" || name == "prefix/system.reg" {
            continue;
        }
        if name == "owner-directory" {
            ensure!(
                id.same(&Identity::of(
                    &instance.child(".metal-owned-control")?.file.metadata()?
                )),
                "owner generation replaced"
            );
            continue;
        }
        if let Some(leaf) = name.strip_prefix("owner/") {
            ensure!(
                instance
                    .child(".metal-owned-control")?
                    .stat(leaf)?
                    .is_some_and(|v| id.same(&v)),
                "owner receipt identity changed"
            );
            continue;
        }
        let (dir, leaf) = if let Some(leaf) = name.strip_prefix("prefix/") {
            (prefix, leaf)
        } else {
            (instance, name.as_str())
        };
        ensure!(
            dir.stat(leaf)?.is_some_and(|v| id.same(&v)) && digest(&dir.read(leaf)?) == *sha,
            "preserved registration/seal metadata changed"
        );
    }
    Ok(())
}
fn verify_registry(prefix: &Dir, q: &Dir) -> Result<()> {
    for (hive, stem) in [("user.reg", "registry"), ("system.reg", "system-registry")] {
        let original = q.read(&format!("{stem}-original.bytes"))?;
        let expected = if hive == "user.reg" {
            crate::container::private_known_folder_registry_text(std::str::from_utf8(&original)?)
        } else {
            crate::container::private_public_folder_registry_text(std::str::from_utf8(&original)?)
        };
        ensure!(
            prefix.read(hive)? == expected.as_bytes(),
            "repaired registry bytes changed"
        );
    }
    Ok(())
}

pub(crate) fn apply(path: &Path, sha: &str, rollback: bool) -> Result<serde_json::Value> {
    apply_with_hook(path, sha, rollback, |_| Ok(()))
}
fn apply_with_hook(
    path: &Path,
    sha: &str,
    rollback: bool,
    mut hook: impl FnMut(usize) -> Result<()>,
) -> Result<serde_json::Value> {
    let p = read_plan(path, sha)?;
    let locks = Locks::acquire(&p)?;
    let prefix = locks.instance.child("prefix")?;
    ensure!(
        p.snapshot
            .prefix
            .same(&Identity::of(&prefix.file.metadata()?)),
        "replaced prefix"
    );
    let held = held_parents(&prefix, &p)?;
    let qname = format!(".private-prefix-repair-{}", p.nonce);
    if locks.instance.stat(&qname)?.is_some() {
        let q = locks.instance.child(&qname)?;
        q.writable()?;
        ensure!(
            q.file.metadata()?.mode() & 0o777 == 0o700,
            "unsafe quarantine mode"
        );
        let journal: Journal = serde_json::from_slice(&q.read("journal.json")?)?;
        ensure!(
            journal.version == 1 && serde_json::to_vec(&journal.plan)? == serde_json::to_vec(&p)?,
            "journal plan mismatch"
        );
        validate_journal(&journal)?;
        for (hive, stem) in [("user.reg", "registry"), ("system.reg", "system-registry")] {
            ensure!(
                digest(&q.read(&format!("{stem}-original.bytes"))?)
                    == p.snapshot.files[&format!("prefix/{hive}")].1,
                "registry backup bytes mismatch"
            );
        }
        if rollback {
            ensure!(
                q.stat("committed")?.is_none(),
                "committed repair cannot be automatically rolled back after the app has run"
            );
            if q.stat("rolled-back")?.is_none() {
                rollback_moves(&held, &q, &journal)?;
            }
            return Ok(serde_json::json!({"ok":true,"status":"rolled-back","transaction":qname}));
        }
        ensure!(
            q.stat("committed")?.is_some(),
            "incomplete transaction: use --rollback with original reviewed plan"
        );
        crate::known_folders::validate(
            &p.data.join("instances").join(&p.instance).join("prefix"),
            true,
        )?;
        verify_preserved(&locks.instance, &prefix, &p)?;
        verify_registry(&prefix, &q)?;
        for m in &journal.moves {
            let (d, n) = location(&held, &q, &m.to)?;
            ensure!(
                d.stat(&n)?.is_some_and(|v| m.identity.same(&v)),
                "receipt inode mismatch"
            );
        }
        return Ok(serde_json::json!({"ok":true,"status":"already-repaired","transaction":qname}));
    }
    ensure!(!rollback, "no transaction to roll back");
    ensure!(
        snapshot(&p)? == p.snapshot,
        "reviewed repair metadata changed"
    );
    // Pin all originals before any mutation. Targets are readlinkat bytes only.
    let registries = [prefix.read("user.reg")?, prefix.read("system.reg")?];
    let replacements = [
        crate::container::private_known_folder_registry_text(std::str::from_utf8(&registries[0])?),
        crate::container::private_public_folder_registry_text(std::str::from_utf8(&registries[1])?),
    ];
    locks.instance.mkdir(&qname)?;
    let q = locks.instance.child(&qname)?;
    let mut j = Journal {
        version: 1,
        plan: p.clone(),
        moves: vec![],
    };
    for (path, e) in &p.snapshot.tree {
        if e.link.is_some() {
            j.moves.push(Move {
                from: format!("p/{path}"),
                to: format!("q/link-{}", j.moves.len()),
                identity: e.identity.clone(),
            });
        }
    }
    // Every staged inode is in the journal before any prefix entry moves.
    // Recovery infers what was done from those inodes.
    for (n, leaf) in LEAVES.iter().enumerate() {
        let entry = p.snapshot.tree.get(*leaf);
        if entry.is_none() || entry.is_some_and(|e| e.link.is_some()) {
            let staged = format!("directory-{n}");
            let id = q.mkdir(&staged)?;
            j.moves.push(Move {
                from: format!("q/{staged}"),
                to: format!("p/{leaf}"),
                identity: id,
            });
        }
    }
    for (n, (hive, stem)) in [("user.reg", "registry"), ("system.reg", "system-registry")]
        .into_iter()
        .enumerate()
    {
        let old = p.snapshot.files[&format!("prefix/{hive}")].0.clone();
        let new = q.create(
            &format!("{stem}-new"),
            replacements[n].as_bytes(),
            old.mode & 0o777,
        )?;
        j.moves.push(Move {
            from: format!("p/{hive}"),
            to: format!("q/{stem}-original"),
            identity: old,
        });
        j.moves.push(Move {
            from: format!("q/{stem}-new"),
            to: format!("p/{hive}"),
            identity: new,
        });
        q.create(&format!("{stem}-original.bytes"), &registries[n], 0o600)?;
    }
    validate_journal(&j)?;
    q.create("journal.json", &serde_json::to_vec_pretty(&j)?, 0o600)?;
    let work = (|| {
        ensure!(snapshot(&p)? == p.snapshot, "pre-mutation identity changed");
        for (n, m) in j.moves.iter().enumerate() {
            hook(n)?;
            perform(&held, &q, m, false)?;
        }
        prefix.fence()?;
        crate::known_folders::validate(
            &p.data.join("instances").join(&p.instance).join("prefix"),
            true,
        )?;
        crate::container::metal_instance_control::repair_quiet(
            &p.data.join("instances").join(&p.instance),
            &p.data.join("instances").join(&p.instance).join("prefix"),
        )?;
        verify_preserved(&locks.instance, &prefix, &p)?;
        verify_registry(&prefix, &q)?;
        q.create("committed", b"strict validation complete\n", 0o600)?;
        Ok(())
    })();
    if let Err(error) = work {
        match rollback_moves(&held, &q, &j) {
            Ok(()) => return Err(error.context("repair failed; original inodes rolled back")),
            Err(recovery) => bail!(
                "repair failed: {error:#}; rollback unresolved: {recovery:#}; retain transaction {qname}"
            ),
        }
    }
    Ok(serde_json::json!({"ok":true,"status":"repaired","transaction":qname}))
}
