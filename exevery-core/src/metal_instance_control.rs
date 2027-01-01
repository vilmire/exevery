//! Requests to the runner that owns an instance's session. A running process is
//! never adopted by its pid.
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
/// Diagnostics expose fixed codes and errno, never paths, tokens or
/// environment.
#[derive(Debug)]
struct StopFailure {
    stage: &'static str,
    reason: &'static str,
    os_error: Option<i32>,
}
impl std::fmt::Display for StopFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "UNRESOLVED stage={} reason={}", self.stage, self.reason)
    }
}
impl std::error::Error for StopFailure {}
fn stop_stage<T>(stage: &'static str, result: Result<T>) -> Result<T> {
    result.map_err(|error| {
        let text = error.to_string();
        let known = [
            ("missing owner control", "missing_owner_control"),
            ("existing live/stale owner", "owner_ack_missing"),
            ("missing binding", "missing_binding"),
            ("mismatched instance binding", "binding_mismatch"),
            ("missing token", "missing_token"),
            ("replaced instance directory", "instance_replaced"),
            ("replaced control directory", "control_replaced"),
            ("unsafe owner control", "unsafe_control"),
            ("changed prefix", "prefix_changed"),
            ("unsafe control file", "unsafe_control_file"),
            ("oversized control file", "oversized_control_file"),
            ("concurrent/unsafe launch", "concurrent_or_unsafe_launch"),
            ("owner not ready", "owner_not_ready"),
            ("changed launch generation", "generation_changed"),
            ("runner cleanup", "owner_cleanup_unresolved"),
            ("stale/missing runner", "owner_ack_missing"),
            ("prefix socket residual", "prefix_socket_residual"),
            ("prefix lock residual", "prefix_lock_residual"),
            ("prefix lock identity", "prefix_lock_identity"),
            ("prefix identity", "prefix_identity"),
            ("boot session", "boot_session"),
        ];
        let os_error = error.chain().find_map(|cause| {
            cause
                .downcast_ref::<std::io::Error>()
                .and_then(|e| e.raw_os_error())
        });
        let reason = known
            .iter()
            .find(|(message, _)| text.contains(message))
            .map(|(_, code)| *code)
            .unwrap_or(if os_error.is_some() {
                "io_error"
            } else {
                "invalid_control"
            });
        StopFailure {
            stage,
            reason,
            os_error,
        }
        .into()
    })
}
pub fn stop_diagnostic(error: &anyhow::Error) -> Value {
    match error.downcast_ref::<StopFailure>() {
        Some(failure) => {
            json!({"stage":failure.stage,"reason":failure.reason,"os_error":failure.os_error})
        }
        None => json!({"stage":"owner_control","reason":"unclassified_failure"}),
    }
}
struct Mailbox {
    dir: File,
    path: PathBuf,
    dev: u64,
    ino: u64,
    binding: Value,
}
impl Mailbox {
    fn valid_directory(&self) -> Result<()> {
        let m = fs::symlink_metadata(&self.path)?;
        if !m.is_dir()
            || m.uid() != unsafe { libc::getuid() }
            || m.mode() & 0o777 != 0o700
            || m.dev() != self.dev
            || m.ino() != self.ino
        {
            bail!("UNRESOLVED replaced control directory")
        }
        Ok(())
    }
    fn valid(&self) -> Result<()> {
        self.valid_directory()?;
        let p = Path::new(self.binding["prefix"].as_str().context("prefix")?);
        let pm = fs::symlink_metadata(p)?;
        if !pm.is_dir()
            || Some(pm.dev()) != self.binding["prefix_dev"].as_u64()
            || Some(pm.ino()) != self.binding["prefix_ino"].as_u64()
        {
            bail!("UNRESOLVED changed prefix")
        }
        Ok(())
    }
    fn read(&self, name: &str, limit: usize) -> Result<Option<Vec<u8>>> {
        self.valid()?;
        self.read_raw(name, limit)
    }
    fn read_raw(&self, name: &str, limit: usize) -> Result<Option<Vec<u8>>> {
        let name = std::ffi::CString::new(name)?;
        let fd = unsafe {
            libc::openat(
                self.dir.as_raw_fd(),
                name.as_ptr(),
                libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            let e = std::io::Error::last_os_error();
            if e.raw_os_error() == Some(libc::ENOENT) {
                return Ok(None);
            }
            return Err(e.into());
        }
        let mut f = unsafe { File::from_raw_fd(fd) };
        let m = f.metadata()?;
        if !m.is_file()
            || m.uid() != unsafe { libc::getuid() }
            || m.mode() & 0o777 != 0o600
            || m.nlink() != 1
            || m.len() > limit as u64
        {
            bail!("UNRESOLVED unsafe control file")
        }
        let mut b = Vec::new();
        Read::by_ref(&mut f)
            .take((limit + 1) as u64)
            .read_to_end(&mut b)?;
        if b.len() > limit {
            bail!("UNRESOLVED oversized control file")
        }
        Ok(Some(b))
    }
    fn write(&self, name: &str, b: &[u8]) -> Result<()> {
        self.valid()?;
        let name = std::ffi::CString::new(name)?;
        let fd = unsafe {
            libc::openat(
                self.dir.as_raw_fd(),
                name.as_ptr(),
                libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                0o600,
            )
        };
        if fd < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let mut f = unsafe { File::from_raw_fd(fd) };
        f.write_all(b)?;
        f.sync_all()?;
        Ok(())
    }
    fn token(&self) -> Result<&str> {
        self.binding["token"]
            .as_str()
            .context("UNRESOLVED missing token")
    }
    fn open(instance: &Path, prefix: &Path) -> Result<Self> {
        let c = Self::open_record(instance, prefix)?;
        c.valid()?;
        Ok(c)
    }
    /// Opens and checks the record itself (ownership, binding, token) without
    /// requiring the bound prefix identity to still hold.
    fn open_record(instance: &Path, prefix: &Path) -> Result<Self> {
        let c = Self::open_instance_record(instance)?;
        let prefix = prefix.canonicalize()?;
        anyhow::ensure!(
            c.binding["prefix"].as_str() == prefix.to_str(),
            "UNRESOLVED mismatched instance binding"
        );
        Ok(c)
    }
    fn open_instance_record(instance: &Path) -> Result<Self> {
        if !fs::symlink_metadata(instance)?.is_dir() {
            bail!("UNRESOLVED replaced instance directory")
        }
        let instance = instance.canonicalize()?;
        let path = instance.join(".metal-owned-control");
        let dir = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(&path)
            .context("UNRESOLVED missing owner control")?;
        let m = dir.metadata()?;
        let mut c = Self {
            dir,
            path,
            dev: m.dev(),
            ino: m.ino(),
            binding: json!({}),
        };
        // Check control directory before reading its binding, independently of prefix fields.
        if m.uid() != unsafe { libc::getuid() } || m.mode() & 0o777 != 0o700 {
            bail!("UNRESOLVED unsafe owner control")
        }
        c.binding = serde_json::from_slice(
            &c.read_raw("binding", 8192)?
                .context("UNRESOLVED missing binding")?,
        )?;
        if c.binding["version"] != 1
            || c.binding["uid"].as_u64() != Some(unsafe { libc::getuid() } as u64)
            || c.binding["instance"].as_str() != instance.to_str()
            || c.token()?.len() != 64
            || !c.token()?.bytes().all(|v| v.is_ascii_hexdigit())
        {
            bail!("UNRESOLVED mismatched instance binding")
        }
        Ok(c)
    }
    /// Whether this record was made during an earlier boot of this Mac. Every
    /// process it could name ended with that boot, so it cannot have a live
    /// owner. Its bound `prefix_dev` cannot be trusted either: macOS numbers
    /// a volume's `st_dev` when it is mounted, so the same prefix can come
    /// back with a different device number after a restart.
    fn from_earlier_boot(&self) -> Result<bool> {
        match self.binding.get("boot_session") {
            Some(session) => Ok(session
                .as_str()
                .context("UNRESOLVED mismatched instance binding")?
                != boot_session()?),
            // A record without `boot_session` (written by an older version):
            // `prepare` created the control directory, so a birth time before
            // this boot means its launch predates it.
            None => Ok(match (self.dir.metadata()?.created(), boot_time()) {
                (Ok(born), Some(booted)) => born < booted,
                _ => false,
            }),
        }
    }
}
/// Identifies the current boot; it changes on every restart.
#[cfg(target_os = "macos")]
fn boot_session() -> Result<String> {
    let mut buf = [0u8; 64];
    let mut len = buf.len();
    let rc = unsafe {
        libc::sysctlbyname(
            c"kern.bootsessionuuid".as_ptr(),
            buf.as_mut_ptr().cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    if rc != 0 {
        return Err(std::io::Error::last_os_error()).context("UNRESOLVED boot session");
    }
    let session = std::str::from_utf8(&buf[..len])?.trim_end_matches('\0');
    anyhow::ensure!(!session.is_empty(), "UNRESOLVED boot session");
    Ok(session.to_owned())
}
#[cfg(not(target_os = "macos"))]
fn boot_session() -> Result<String> {
    let session =
        fs::read_to_string("/proc/sys/kernel/random/boot_id").context("UNRESOLVED boot session")?;
    let session = session.trim();
    anyhow::ensure!(!session.is_empty(), "UNRESOLVED boot session");
    Ok(session.to_owned())
}
#[cfg(target_os = "macos")]
pub(crate) fn boot_time() -> Option<std::time::SystemTime> {
    let mut tv: libc::timeval = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::timeval>();
    let rc = unsafe {
        libc::sysctlbyname(
            c"kern.boottime".as_ptr(),
            (&mut tv as *mut libc::timeval).cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    (rc == 0 && len == std::mem::size_of::<libc::timeval>() && tv.tv_sec > 0).then(|| {
        std::time::UNIX_EPOCH
            + Duration::from_secs(tv.tv_sec as u64)
            + Duration::from_micros(tv.tv_usec as u64)
    })
}
#[cfg(not(target_os = "macos"))]
pub(crate) fn boot_time() -> Option<std::time::SystemTime> {
    None
}
/// The prefix an existing owner record is bound to, when that is `prefix`
/// itself or its sibling of the same app (`prefix` and `prefix-arm64-fex`, or
/// `<override>` and `<override>-arm64-fex`).
///
/// An app from an older version can have both, with one owner record. A
/// finished session's record must be judged against the prefix it was bound to,
/// or every later launch fails with a binding mismatch. Any other bound path is
/// not trusted: `prefix` is returned, and opening the record fails closed.
fn recorded_prefix(instance: &Path, prefix: &Path) -> PathBuf {
    let Ok(raw) = fs::read(instance.join(".metal-owned-control").join("binding")) else {
        return prefix.to_path_buf();
    };
    if raw.len() > 8192 {
        return prefix.to_path_buf();
    }
    let Some(bound) = serde_json::from_slice::<Value>(&raw)
        .ok()
        .and_then(|v| v["prefix"].as_str().map(PathBuf::from))
    else {
        return prefix.to_path_buf();
    };
    // The binding holds canonical paths; callers may not.
    let canonical = prefix
        .canonicalize()
        .unwrap_or_else(|_| prefix.to_path_buf());
    if bound != canonical && engine_siblings(&bound, &canonical) {
        bound
    } else {
        prefix.to_path_buf()
    }
}

fn engine_siblings(a: &Path, b: &Path) -> bool {
    let suffix = format!("-{}", super::HOST_ENGINE_ARM64_FEX);
    let (Some(an), Some(bn)) = (
        a.file_name().and_then(|n| n.to_str()),
        b.file_name().and_then(|n| n.to_str()),
    ) else {
        return false;
    };
    a.parent() == b.parent()
        && (an.strip_suffix(suffix.as_str()) == Some(bn)
            || bn.strip_suffix(suffix.as_str()) == Some(an))
}

fn retire_detached_owner(instance: &Path, prefix: &Path) -> Result<bool> {
    let path = instance.join(".metal-owned-control");
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
        Ok(_) => (),
    }
    if let Ok(current) = prefix.canonicalize()
        && ((super::prefix_move::is_current_registered_library_prefix(instance, &current)
            && archive_finished_remount(instance, &current)?)
            || archive_finished_renumbered(instance, &current)?)
    {
        return Ok(true);
    }
    let prefix = &recorded_prefix(instance, prefix);
    let old = Mailbox::open_record(instance, prefix)?;
    if !old.from_earlier_boot()? {
        return archive_abandoned(old, prefix);
    }
    // No process survived the restart, but the prefix must still be quiet
    // before anything new is started in it.
    prefix_quiet(prefix)?;
    fs::rename(
        &old.path,
        old.path
            .with_file_name(format!(".metal-owned-earlier-boot-{}", old.token()?)),
    )?;
    Ok(true)
}

/// Retires a finished session's record after its library was mounted again:
/// macOS can change the device number or mount path without changing the APFS
/// inode. Only a record whose runner acknowledged a clean shutdown qualifies,
/// and only when the reconnected prefix is quiet.
fn archive_finished_remount(instance: &Path, prefix: &Path) -> Result<bool> {
    let old = Mailbox::open_instance_record(instance)?;
    let bound = Path::new(
        old.binding["prefix"]
            .as_str()
            .context("UNRESOLVED missing prefix binding")?,
    );
    let current = fs::metadata(prefix)?;
    if !bound.is_absolute()
        || bound.file_name() != prefix.file_name()
        || old.binding["prefix_ino"].as_u64() != Some(current.ino())
        || (bound == prefix && old.binding["prefix_dev"].as_u64() == Some(current.dev()))
    {
        return Ok(false);
    }
    let token = old.token()?;
    if old.read_raw("ready", 128)?.as_deref() != Some(format!("{token}\n").as_bytes())
        || old.read_raw("result", 128)?.as_deref() != Some(format!("clean {token}\n").as_bytes())
    {
        return Ok(false);
    }
    prefix_quiet(prefix)?;
    prefix_handles_quiet(prefix)?;
    old.valid_directory()?;
    fs::rename(
        &old.path,
        instance.join(format!(".metal-owned-completed-{token}")),
    )?;
    Ok(true)
}

/// macOS numbers a volume's `st_dev` when it is mounted, so a drive or disk
/// image connected again in the same boot brings the same prefix back, at the
/// same path and inode, under another device number. The last session's record
/// is bound to the old number and would refuse every launch and stop as
/// `changed prefix`. [`archive_finished_remount`] covers a prefix on a
/// registered library; this covers any prefix, for a record made in this boot.
///
/// Only a session that is over is retired: its runner wrote `clean`, or wrote
/// `unresolved` and, as in [`prepare`], nothing holds the prefix now. A record
/// with no final result is left for the caller to refuse.
fn archive_finished_renumbered(instance: &Path, prefix: &Path) -> Result<bool> {
    let old = Mailbox::open_instance_record(instance)?;
    let current = fs::metadata(prefix)?;
    // A record from an earlier boot is retired by the caller, under its own name.
    if old.from_earlier_boot()?
        || old.binding["prefix"].as_str() != prefix.to_str()
        || old.binding["prefix_ino"].as_u64() != Some(current.ino())
        || old.binding["prefix_dev"].as_u64() == Some(current.dev())
    {
        return Ok(false);
    }
    let token = old.token()?;
    let result = old.read_raw("result", 128)?;
    let archive = if result.as_deref() == Some(format!("clean {token}\n").as_bytes())
        && old.read_raw("ready", 128)?.as_deref() == Some(format!("{token}\n").as_bytes())
    {
        format!(".metal-owned-completed-{token}")
    } else if result.as_deref() == Some(format!("unresolved {token}\n").as_bytes()) {
        format!(".metal-owned-unresolved-{token}")
    } else {
        return Ok(false);
    };
    prefix_quiet(prefix)?;
    prefix_handles_quiet(prefix)?;
    old.valid_directory()?;
    fs::rename(&old.path, instance.join(archive))?;
    Ok(true)
}

/// Retires the record of a session whose runner is gone without leaving a
/// result: the drive it ran from was disconnected, or it was killed. Nothing
/// can answer a stop for such a record.
///
/// A runner keeps its control directory open from before it writes `ready`
/// until it exits, and ends itself soon after losing the directory or the
/// prefix. So the record has no owner when no other process has that directory
/// open, no wineserver runs and no handle is open in the prefix. A runner that
/// was spawned and has not opened the directory yet finds it gone and exits
/// without starting anything; the launch that spawned it held the launch lock,
/// which the caller holds now, until `ready`.
///
/// The record must be the one for this prefix by path and inode. The device
/// number is not compared: a reconnected volume comes back renumbered.
fn archive_abandoned(old: Mailbox, prefix: &Path) -> Result<bool> {
    // Callers pass the prefix as they were given it; the record holds it
    // canonical.
    let Ok(prefix) = prefix.canonicalize() else {
        return Ok(false);
    };
    let prefix = prefix.as_path();
    let Ok(current) = fs::symlink_metadata(prefix) else {
        return Ok(false);
    };
    if !current.is_dir()
        || old.binding["prefix"].as_str() != prefix.to_str()
        || old.binding["prefix_ino"].as_u64() != Some(current.ino())
        || old.read_raw("result", 128)?.is_some()
        // A record no runner was given is retired by `prepare`, as unspawned.
        || (old.read_raw("spawned", 128)?.is_none() && old.read_raw("ready", 128)?.is_none())
        || control_directory_held(&old.path)?
        || prefix_quiet(prefix).is_err()
        || prefix_handles_quiet(prefix).is_err()
    {
        return Ok(false);
    }
    old.valid_directory()?;
    fs::rename(
        &old.path,
        old.path
            .with_file_name(format!(".metal-owned-abandoned-{}", old.token()?)),
    )?;
    Ok(true)
}

/// Whether any process other than this one has the control directory open.
/// An lsof that cannot say counts as held.
fn control_directory_held(path: &Path) -> Result<bool> {
    // Exit 1 with nothing printed means no process has it open.
    let output = std::process::Command::new("/usr/sbin/lsof")
        .args(["-nP", "-a", "-p", &format!("^{}", std::process::id())])
        .arg(path)
        .output()?;
    Ok(!(output.status.code() == Some(1) && output.stdout.is_empty() && output.stderr.is_empty()))
}

/// Held from `prepare` until the runner that will own the record is spawned.
///
/// A launch can fail after `prepare` published a record and before any runner
/// was handed its token: an external drive that is not mounted, a spawn error.
/// No owner will ever answer for that record, so later launches would be
/// refused and stops would time out. Dropping the guard while it is still armed
/// retires the record.
pub struct UnspawnedLaunch {
    instance: PathBuf,
    prefix: PathBuf,
    token: String,
    armed: bool,
}
impl UnspawnedLaunch {
    pub fn new(instance: &Path, prefix: &Path, token: &str) -> Self {
        Self {
            instance: instance.to_path_buf(),
            prefix: prefix.to_path_buf(),
            token: token.to_string(),
            armed: true,
        }
    }
    /// The runner now holds the token; the record is its to resolve. `spawned`
    /// marks that in the record: a later launch may retire only one that no
    /// runner was ever given (see `prepare`).
    pub fn spawned(mut self) {
        self.armed = false;
        let marked = Mailbox::open(&self.instance, &self.prefix)
            .and_then(|c| c.write("spawned", format!("{}\n", self.token).as_bytes()));
        if let Err(e) = marked {
            eprintln!("EXEVERY_OWNED_CONTROL_SPAWNED_UNMARKED {e:#}");
        }
    }
}
impl Drop for UnspawnedLaunch {
    fn drop(&mut self) {
        if self.armed {
            if let Err(e) = retire_unspawned(&self.instance, &self.prefix, &self.token) {
                eprintln!("EXEVERY_OWNED_CONTROL_UNSPAWNED_KEPT {e:#}");
            }
        }
    }
}
/// Retires only this launch's record, and only while it shows no sign of an
/// owner: a runner that had been handed the token would have written `ready`
/// before anything else, and `result` only after that.
fn retire_unspawned(instance: &Path, prefix: &Path, token: &str) -> Result<()> {
    let c = Mailbox::open_record(instance, prefix)?;
    if c.token()? != token {
        bail!("UNRESOLVED changed launch generation")
    }
    if c.read_raw("ready", 128)?.is_some() || c.read_raw("result", 128)?.is_some() {
        bail!("UNRESOLVED record has an owner")
    }
    fs::rename(
        &c.path,
        c.path
            .with_file_name(format!(".metal-owned-unspawned-{token}")),
    )?;
    Ok(())
}
/// The instance's launch lock, held until dropped. It is unlocked explicitly: a
/// child another thread is just starting holds a copy of the descriptor until
/// its exec, so closing ours alone would keep the lock a moment longer.
#[derive(Debug)]
pub(crate) struct SessionLock(File);

impl Drop for SessionLock {
    fn drop(&mut self) {
        unsafe { libc::flock(self.0.as_raw_fd(), libc::LOCK_UN) };
    }
}

fn launch_lock(instance: &Path) -> Result<SessionLock> {
    session_lock(instance, libc::LOCK_EX)
}

/// Keep a read-only Wine client on the current side of a launch or stop.
/// Pollers skip busy instances instead of queuing more clients during shutdown.
pub(crate) fn try_session_read_lock(instance: &Path) -> Result<Option<SessionLock>> {
    match session_lock(instance, libc::LOCK_SH) {
        Ok(lock) => Ok(Some(lock)),
        Err(error) if session_lock_busy(&error) => Ok(None),
        Err(error) => Err(error),
    }
}

fn session_lock_busy(error: &anyhow::Error) -> bool {
    error
        .chain()
        .filter_map(|e| e.downcast_ref::<std::io::Error>())
        .any(|e| e.raw_os_error() == Some(libc::EWOULDBLOCK))
}

fn session_lock(instance: &Path, operation: libc::c_int) -> Result<SessionLock> {
    if !fs::symlink_metadata(instance)?.is_dir() {
        bail!("UNRESOLVED replaced instance directory")
    }
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(instance.join(".metal-launch-lock"))?;
    let lm = lock.metadata()?;
    if !lm.is_file()
        || lm.uid() != unsafe { libc::getuid() }
        || lm.mode() & 0o777 != 0o600
        || lm.nlink() != 1
    {
        bail!("UNRESOLVED concurrent/unsafe launch")
    }
    if unsafe { libc::flock(lock.as_raw_fd(), operation | libc::LOCK_NB) } != 0 {
        return Err(std::io::Error::last_os_error()).context("UNRESOLVED concurrent/unsafe launch");
    }
    Ok(SessionLock(lock))
}
pub(crate) fn prepare(instance: &Path, prefix: &Path) -> Result<(PathBuf, String, SessionLock)> {
    if !fs::symlink_metadata(instance)?.is_dir() {
        bail!("UNRESOLVED replaced instance directory")
    }
    let instance = instance.canonicalize()?;
    let prefix = prefix.canonicalize()?;
    let _launch_lock = launch_lock(&instance)?;
    retire_detached_owner(&instance, &prefix)?;
    let path = instance.join(".metal-owned-control");
    if fs::symlink_metadata(&path).is_ok() {
        // The record may belong to the prefix an older version used.
        let old_prefix = recorded_prefix(&instance, &prefix);
        let old = Mailbox::open(&instance, &old_prefix)?;
        let token = old.token()?.to_string();
        let result = old.read("result", 128)?;
        let archive = if result.as_deref() == Some(format!("clean {token}\n").as_bytes()) {
            format!(".metal-owned-completed-{token}")
        } else if result.as_deref() == Some(format!("unresolved {token}\n").as_bytes())
            && prefix_quiet(&old_prefix).is_ok()
            && prefix_handles_quiet(&old_prefix).is_ok()
        {
            // The runner gave its final verdict and exited; what it could not
            // prove then holds now: no wineserver and no process with anything
            // open in the prefix. The receipt is kept, under its own name.
            format!(".metal-owned-unresolved-{token}")
        } else if result.is_none()
            && old.read_raw("ready", 128)?.is_none()
            && old.read_raw("spawned", 128)?.is_none()
            && prefix_quiet(&old_prefix).is_ok()
            && prefix_handles_quiet(&old_prefix).is_ok()
        {
            // No runner was ever given this record. The launch marks it
            // `spawned` as it hands it over, and a runner writes `ready` before
            // anything else. The launch that published it held the launch lock,
            // held here now, until it saw `ready`, so it ended before spawning
            // anything. Had it been killed between spawning and marking, its
            // runner would find this directory gone and exit without starting
            // anything. A record a runner was given is never taken over without
            // that runner's receipt.
            format!(".metal-owned-unspawned-{token}")
        } else {
            bail!("UNRESOLVED existing live/stale owner; stop it first")
        };
        // Preserve receipts; never reuse an old capability or adopt its PID.
        fs::rename(&path, instance.join(archive))?;
    }
    let mut random = [0u8; 32];
    File::open("/dev/urandom")?.read_exact(&mut random)?;
    let token = random
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    fs::DirBuilder::new().mode(0o700).create(&path)?;
    let pm = fs::metadata(&prefix)?;
    let binding = json!({"version":1,"token":token,"uid":unsafe{libc::getuid()},"instance":instance,"prefix":prefix,"prefix_dev":pm.dev(),"prefix_ino":pm.ino(),"boot_session":boot_session()?});
    let dir = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(&path)?;
    let dm = dir.metadata()?;
    let c = Mailbox {
        dir,
        path: path.clone(),
        dev: dm.dev(),
        ino: dm.ino(),
        binding,
    };
    c.write("binding", &serde_json::to_vec(&c.binding)?)?;
    Ok((path, token, _launch_lock))
}
/// How long a launch waits for its runner to answer. A busy Mac or a slow
/// external drive is not a failed launch; a runner that has exited is, and
/// that ends the wait at once.
const RUNNER_READY_WAIT: Duration = Duration::from_secs(60);

pub fn ready(instance: &Path, prefix: &Path, child: &mut std::process::Child) -> Result<()> {
    let c = Mailbox::open(instance, prefix)?;
    let answered = |c: &Mailbox| -> Result<bool> {
        Ok(c.read("ready", 128)?.as_deref() == Some(format!("{}\n", c.token()?).as_bytes()))
    };
    let end = Instant::now() + RUNNER_READY_WAIT;
    while Instant::now() < end {
        if answered(&c)? {
            return Ok(());
        }
        if child.try_wait()?.is_some() {
            // It may have answered between the read above and its exit.
            if answered(&c)? {
                return Ok(());
            }
            bail!("UNRESOLVED runner exited before it established control")
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    bail!("UNRESOLVED runner did not establish control")
}

/// An explicit Finish may arrive after the original dispatcher is gone.
/// Match both receipts to the current generation, never to a log line.
pub(crate) fn finished_install_guard(instance: &Path, prefix: &Path) -> Result<SessionLock> {
    let guard = repair_guard(instance, prefix)?;
    let mailbox = Mailbox::open(instance, prefix)?;
    check_finished_install(&mailbox)?;
    Ok(guard)
}

fn check_finished_install(mailbox: &Mailbox) -> Result<()> {
    let token = mailbox.token()?;
    anyhow::ensure!(
        !mailbox.from_earlier_boot()?
            && mailbox.read("cancelled", 128)?.is_none()
            && mailbox.read("request", 128)?.is_none()
            && mailbox.read("installer-finish-ready", 128)?.as_deref()
                == Some(format!("{token}\n").as_bytes())
            && mailbox.read("result", 128)?.as_deref()
                == Some(format!("clean {token}\n").as_bytes()),
        "installer_finish_not_ready"
    );
    Ok(())
}

/// Finish the wait for windows left by a successfully exited installer.
/// This request never passes through the cancellation/stop protocol.
pub fn request_install_finish(instance: &Path) -> Result<()> {
    request_finish_for(instance, None)
}

fn request_finish_for(instance: &Path, generation: Option<&str>) -> Result<()> {
    let _lock = wait_launch_lock(instance)?;
    let mailbox = Mailbox::open_instance_record(instance)?;
    let owner = mailbox.token()?;
    anyhow::ensure!(
        generation.is_none_or(|expected| owner == expected),
        "installer changed"
    );
    let token = format!("{owner}\n");
    anyhow::ensure!(
        !mailbox.from_earlier_boot()?
            && mailbox.read("result", 128)?.is_none()
            && mailbox.read("request", 128)?.is_none()
            && mailbox.read("installer-finish-ready", 128)?.as_deref() == Some(token.as_bytes()),
        "installer_finish_not_ready"
    );
    if mailbox.read("installer-finish-request", 128)?.as_deref() == Some(token.as_bytes()) {
        return Ok(());
    }
    mailbox.write("installer-finish-request", token.as_bytes())
}

/// Fails while a wineserver serves the prefix.
pub(crate) fn prefix_quiet(prefix: &Path) -> Result<()> {
    let dir = super::wine_server_dir_for_prefix(prefix).context("UNRESOLVED prefix identity")?;
    // A server holds the lock for as long as it lives and takes it before it
    // makes its socket. A socket beside a lock nobody holds is what a killed
    // server left; the next one replaces it. Without a lock file there is no
    // such proof.
    let socket = match fs::symlink_metadata(dir.join("socket")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(e.into()),
        Ok(_) => true,
    };
    match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(dir.join("lock"))
    {
        Ok(f) => {
            let m = f.metadata()?;
            if !m.is_file() || m.uid() != unsafe { libc::getuid() } {
                bail!("UNRESOLVED prefix lock identity")
            }
            let mut fl: libc::flock = unsafe { std::mem::zeroed() };
            fl.l_type = libc::F_WRLCK as i16;
            fl.l_whence = libc::SEEK_SET as i16;
            fl.l_len = 1;
            if unsafe { libc::fcntl(f.as_raw_fd(), libc::F_GETLK, &mut fl) } != 0
                || fl.l_type != libc::F_UNLCK as i16
            {
                bail!("UNRESOLVED prefix lock residual")
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !socket => (),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            bail!("UNRESOLVED prefix socket residual")
        }
        Err(e) => return Err(e.into()),
    }
    Ok(())
}

/// Leading token of every refusal from [`snapshot_guard`].
pub(crate) const INSTANCE_RUNNING: &str = "instance_running";

/// Holds the launch lock while a snapshot copies the prefix or a restore
/// replaces it. Stops nothing: it refuses unless the instance is at rest, with
/// no launch being prepared (the lock), no runner that has not written its
/// final result, and no wineserver socket or lock for the prefix.
///
/// With `retire_finished`, a finished record is archived as [`prepare`] does. A
/// restore needs that: the record is bound to the inode the restore replaces,
/// and would refuse every later launch as `changed prefix`.
pub(crate) fn snapshot_guard(
    instance: &Path,
    prefix: &Path,
    retire_finished: bool,
) -> Result<SessionLock> {
    let running = |why: String| anyhow::anyhow!("{INSTANCE_RUNNING}: {why}");
    let lock = launch_lock(instance)
        .map_err(|e| running(format!("a launch or install is in progress ({e:#})")))?;
    retire_detached_owner(instance, prefix).map_err(|e| running(format!("{e:#}")))?;
    let path = instance.join(".metal-owned-control");
    if fs::symlink_metadata(&path).is_ok() {
        let c = Mailbox::open(instance, prefix).map_err(|e| running(format!("{e:#}")))?;
        let token = c.token()?.to_string();
        let result = c.read("result", 128)?;
        let archive = if result.as_deref() == Some(format!("clean {token}\n").as_bytes()) {
            format!(".metal-owned-completed-{token}")
        } else if result.as_deref() == Some(format!("unresolved {token}\n").as_bytes())
            && prefix_handles_quiet(prefix).is_ok()
        {
            format!(".metal-owned-unresolved-{token}")
        } else {
            return Err(running(
                "the app's last session has not finished; quit it first".into(),
            ));
        };
        prefix_quiet(prefix).map_err(|e| running(format!("{e:#}")))?;
        if retire_finished {
            fs::rename(&path, instance.join(archive))?;
        }
    }
    prefix_quiet(prefix).map_err(|e| running(format!("{e:#}")))?;
    Ok(lock)
}

/// Whether the last session is known to be over when its prefix cannot be
/// reached, as after an external drive was lost: there is no record, its
/// runner gave a final result, or it is from an earlier boot.
pub(crate) fn last_session_ended(instance: &Path) -> Result<bool> {
    match fs::symlink_metadata(instance.join(".metal-owned-control")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(true),
        Err(e) => return Err(e.into()),
        Ok(_) => (),
    }
    let c = Mailbox::open_instance_record(instance)?;
    let token = c.token()?;
    let result = c.read_raw("result", 128)?;
    Ok(["clean", "unresolved"]
        .iter()
        .any(|end| result.as_deref() == Some(format!("{end} {token}\n").as_bytes()))
        || c.from_earlier_boot()?)
}

/// Read-only check for offline repair. Never requests a stop, archives or
/// creates a record, or adopts an absent owner.
pub(crate) fn repair_guard(instance: &Path, prefix: &Path) -> Result<SessionLock> {
    let lock = launch_lock(instance)?;
    repair_quiet(instance, prefix)?;
    Ok(lock)
}

pub(crate) fn repair_quiet(instance: &Path, prefix: &Path) -> Result<()> {
    let c = Mailbox::open(instance, prefix)?;
    let token = c.token()?;
    anyhow::ensure!(
        c.read("ready", 128)?.as_deref() == Some(format!("{token}\n").as_bytes())
            && c.read("result", 128)?.as_deref() == Some(format!("clean {token}\n").as_bytes()),
        "repair requires genuine ready and clean owner receipt"
    );
    prefix_quiet(prefix)?;
    // A program this one starts holds its open files until it runs, which is
    // over in a moment. Whoever uses the prefix still has them afterwards.
    let mut tries = 0;
    loop {
        match prefix_handles_quiet(prefix) {
            Err(_) if tries < 3 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(100));
            }
            result => return result,
        }
    }
}

/// No process but this one has anything open under the prefix.
fn prefix_handles_quiet(prefix: &Path) -> Result<()> {
    // lsof exit 1 with empty stdout/stderr means no matching open handles.
    // Any other result (including a census read failure) is unresolved.
    let output = std::process::Command::new("/usr/sbin/lsof")
        .args(["-nP", "-a", "-p", &format!("^{}", std::process::id()), "+D"])
        .arg(prefix)
        .output()?;
    anyhow::ensure!(
        output.status.code() == Some(1) && output.stdout.is_empty() && output.stderr.is_empty(),
        "repair requires quiet prefix handle census ({}, {} open, {} bytes of errors)",
        output.status,
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .skip(1)
            .count(),
        output.stderr.len()
    );
    Ok(())
}
fn wait_launch_lock(instance: &Path) -> Result<SessionLock> {
    let end = Instant::now() + Duration::from_secs(6);
    loop {
        match launch_lock(instance) {
            Ok(lock) => return Ok(lock),
            Err(error) => {
                if !session_lock_busy(&error) || Instant::now() >= end {
                    return stop_stage("launch_lock", Err(error));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}
fn owner_failure(c: &Mailbox) -> Result<()> {
    if let Some(data) = stop_stage("owner_ack", c.read("diagnostic", 8192))? {
        let value = stop_stage(
            "owner_ack",
            serde_json::from_slice::<Value>(&data).map_err(Into::into),
        )?;
        if value["token"].as_str() != Some(c.token()?) {
            return stop_stage(
                "generation",
                Err(anyhow::anyhow!("UNRESOLVED changed launch generation")),
            );
        }
        let codes = [
            ("cancel_request", "owned_group_signal_failed"),
            ("server_lease", "server_start_failed"),
            ("server_lease", "server_cleanup_unresolved"),
            ("script_group", "helper_residual"),
            ("script_group", "group_identity_unresolved"),
            ("prefix_residual", "prefix_not_quiet"),
            ("prefix_residual", "census_read_failed"),
        ];
        if let Some(&(stage, reason)) = codes.iter().find(|(stage, reason)| {
            value["stage"].as_str() == Some(stage) && value["reason"].as_str() == Some(reason)
        }) {
            let os_error = value["os_error"]
                .as_i64()
                .filter(|e| (1..=255).contains(e))
                .map(|e| e as i32);
            return Err(StopFailure {
                stage,
                reason,
                os_error,
            }
            .into());
        }
    }
    stop_stage(
        "owner_ack",
        Err(anyhow::anyhow!("UNRESOLVED runner cleanup")),
    )
}
/// How long a stop waits for the runner's result. Longer than the runner's own
/// grace for the server (`OwnedWineServer.stop`), for late-exiting Wine
/// processes (`lateExitGrace`) and for the program or script group together,
/// so a slow but clean stop is not reported as missing.
const OWNER_ACK_WAIT: Duration = Duration::from_secs(24);
pub fn stop(instance: &Path, prefix: &Path) -> Result<()> {
    stop_reviewed(instance, prefix, || Ok(()))
}

pub(super) fn stop_reviewed(
    instance: &Path,
    prefix: &Path,
    check: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let _launch_lock = wait_launch_lock(instance)?;
    check()?;
    if stop_stage("owner_control", retire_detached_owner(instance, prefix))? {
        return Ok(()); // retiring already required a quiet prefix
    }
    stop_exact(instance, prefix, None)
}

/// False when there is no owner record; the caller must then check for prefix
/// processes itself before treating the prefix as quiet. An invalid or foreign
/// record is a failure even if no process is visible.
pub fn stop_for_shutdown(instance: &Path, prefix: &Path) -> Result<bool> {
    let _launch_lock = wait_launch_lock(instance)?;
    stop_stage("owner_control", retire_detached_owner(instance, prefix))?;
    match fs::symlink_metadata(instance.join(".metal-owned-control")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            match fs::symlink_metadata(prefix) {
                Ok(m) if m.is_dir() => stop_stage("prefix_residual", prefix_quiet(prefix))?,
                Ok(_) => {
                    return stop_stage(
                        "prefix_residual",
                        Err(anyhow::anyhow!("UNRESOLVED prefix identity")),
                    );
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                Err(e) => return stop_stage("prefix_residual", Err(e.into())),
            }
            Ok(false)
        }
        Err(e) => stop_stage("owner_control", Err(e.into())),
        Ok(_) => stop_exact(instance, prefix, None).map(|()| true),
    }
}
// A failed launch still holds the launch lock and its direct child: this does
// not take the lock again, and stops only the generation of `expected_token`.
fn stop_exact(instance: &Path, prefix: &Path, expected_token: Option<&str>) -> Result<()> {
    // The session may run on the prefix an older version used.
    let prefix = &recorded_prefix(instance, prefix);
    let c = stop_stage("owner_control", Mailbox::open(instance, prefix))?;
    let clean = format!("clean {}\n", c.token()?);
    if expected_token.is_some_and(|token| c.token().ok() != Some(token)) {
        return stop_stage(
            "generation",
            Err(anyhow::anyhow!("UNRESOLVED changed launch generation")),
        );
    }

    // A durable clean result from this exact launch is already complete.
    if stop_stage("owner_ack", c.read("result", 128))?.as_deref() == Some(clean.as_bytes()) {
        return stop_stage("prefix_residual", prefix_quiet(prefix));
    }
    // The runner gave its final verdict, unresolved, and exited: nothing is
    // left to ask. If now no wineserver and no process has anything open in the
    // prefix, the stop is complete, and the record is retired as `prepare`
    // does.
    if expected_token.is_none()
        && stop_stage("owner_ack", c.read("result", 128))?.as_deref()
            == Some(format!("unresolved {}\n", c.token()?).as_bytes())
        && prefix_quiet(prefix).is_ok()
        && prefix_handles_quiet(prefix).is_ok()
    {
        let archive = c
            .path
            .with_file_name(format!(".metal-owned-unresolved-{}", c.token()?));
        return stop_stage(
            "owner_control",
            fs::rename(&c.path, archive).map_err(Into::into),
        );
    }
    // A stop may come before the runner is ready. The request is queued in the
    // published record, but success is claimed only once the runner answered
    // and the prefix is quiet.
    let request = format!("stop {}\n", c.token()?);
    if let Err(e) = c.write("request", request.as_bytes()) {
        if stop_stage("cancel_request", c.read("request", 128))?.as_deref()
            != Some(request.as_bytes())
        {
            return stop_stage("cancel_request", Err(e));
        }
    }
    let end = Instant::now() + OWNER_ACK_WAIT;
    while Instant::now() < end {
        if let Some(result) = stop_stage("owner_ack", c.read("result", 128))? {
            if result == clean.as_bytes() {
                return stop_stage("prefix_residual", prefix_quiet(prefix));
            }
            if result == format!("unresolved {}\n", c.token()?).as_bytes() {
                return owner_failure(&c);
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    stop_stage(
        "owner_ack",
        Err(anyhow::anyhow!(
            "UNRESOLVED stale/missing runner; no PID fallback"
        )),
    )
}

/// Runs an installer under the runner. This process owns the runner child; the
/// runner owns the script's process group and the server.
pub fn run_install(
    command: &mut std::process::Command,
    instance: &Path,
    prefix: &Path,
    log: &File,
) -> Result<(std::process::ExitStatus, bool)> {
    run_install_plan(command, instance, prefix, log, false)
}

pub(crate) fn run_install_plan(
    command: &mut std::process::Command,
    instance: &Path,
    prefix: &Path,
    log: &File,
    workflow: bool,
) -> Result<(std::process::ExitStatus, bool)> {
    let (path, token, lock) = stop_stage("owner_control", prepare(instance, prefix))?;
    let unspawned = UnspawnedLaunch::new(instance, prefix, &token);
    command
        .env("EXEVERY_OWNED_CONTROL_DIR", path)
        .env("EXEVERY_OWNED_CONTROL_TOKEN", &token)
        .env("EXEVERY_OWNED_INSTANCE_PATH", instance.canonicalize()?)
        .stdin(std::process::Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log.try_clone()?);
    let child = command.spawn();
    match &child {
        Ok(_) => unspawned.spawned(),
        Err(_) => drop(unspawned), // retired while the launch lock is still held
    }
    // A stop can now take the lock and queue its request even before the child
    // has opened the record. `prepare` rejects another launch meanwhile.
    drop(lock);
    let mut child = child.context("install producer spawn failed; cleanup unresolved")?;
    // For a workflow the owner publishes readiness only after the sandbox
    // returned success from install.complete(). Never infer this from a log,
    // file appearance, installer PID or elapsed time.
    let status = loop {
        if !workflow {
            break child
                .wait()
                .context("install producer wait failed; cleanup unresolved")?;
        }
        if let Some(status) = child
            .try_wait()
            .context("install producer wait failed; cleanup unresolved")?
        {
            break status;
        }
        if Mailbox::open_instance_record(instance)
            .and_then(|mailbox| mailbox.read("installer-finish-ready", 128))
            .is_ok_and(|ready| ready.is_some())
            && request_finish_for(instance, Some(&token)).is_ok()
        {
            break child
                .wait()
                .context("install producer wait failed; cleanup unresolved")?;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let _lock = wait_launch_lock(instance)?;
    let c = stop_stage("owner_control", Mailbox::open(instance, prefix))?;
    if c.token()? != token {
        return stop_stage(
            "generation",
            Err(anyhow::anyhow!("UNRESOLVED changed launch generation")),
        );
    }
    let receipt = c.read("result", 128)?;
    if receipt.as_deref() != Some(format!("clean {token}\n").as_bytes()) {
        if receipt.as_deref() == Some(format!("unresolved {token}\n").as_bytes()) {
            owner_failure(&c)?;
        }
        return stop_stage(
            "owner_ack",
            Err(anyhow::anyhow!(
                "UNRESOLVED stale/missing runner; no PID fallback"
            )),
        );
    }
    stop_stage("prefix_residual", prefix_quiet(prefix))?;
    let cancelled = c.read("cancelled", 128)?.as_deref() == Some(format!("{token}\n").as_bytes());
    Ok((status, cancelled))
}

/// Cancels a launch whose handshake failed, through the child just spawned. Its
/// pid is never saved, and only `try_wait` reaps it.
pub fn cancel_failed_launch(
    child: &mut std::process::Child,
    instance: &Path,
    prefix: &Path,
    token: &str,
) -> String {
    let mut owner_ack = false;
    match child.try_wait() {
        Ok(Some(_)) => {
            return "UNRESOLVED failed-launch cleanup: runner_reaped=true; owner_ack=false".into();
        }
        Err(_) => {
            return "UNRESOLVED failed-launch cleanup: runner_reaped=false; wait_error".into();
        }
        Ok(None) => (),
    }
    // The runner may have taken ownership just after the handshake failed, so
    // the ordinary stop, bound to this generation, is tried first.
    if stop_exact(instance, prefix, Some(token)).is_ok() {
        owner_ack = true;
    }
    let graceful_end = Instant::now() + Duration::from_millis(250);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                return format!(
                    "{}failed-launch cleanup: runner_reaped=true; owner_ack={owner_ack}",
                    if owner_ack { "" } else { "UNRESOLVED " }
                );
            }
            Err(_) => {
                return "UNRESOLVED failed-launch cleanup: runner_reaped=false; wait_error".into();
            }
            Ok(None) => (),
        }
        if !owner_ack || Instant::now() >= graceful_end {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // Killing the child does not prove that it cleaned up: without its answer
    // the record stays unresolved.
    let kill_failed = child.kill().is_err();
    let reap_end = Instant::now() + Duration::from_secs(1);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                return format!(
                    "UNRESOLVED failed-launch cleanup: runner_reaped=true; owner_ack={owner_ack}; direct_cancel=true"
                );
            }
            Err(_) => break,
            Ok(None) if Instant::now() < reap_end => std::thread::sleep(Duration::from_millis(10)),
            Ok(None) => break,
        }
    }
    format!(
        "UNRESOLVED failed-launch cleanup: runner_reaped=false; owner_ack={owner_ack}; kill_failed={kill_failed}"
    )
}
