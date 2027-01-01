//! macOS's `._name` files beside games on exFAT and FAT drives.
//!
//! Those formats have no extended attributes, so macOS keeps them in a second
//! file beside each file. It marks whatever an app writes with
//! `com.apple.provenance`, so every file of a game gets such a companion, and
//! each takes a whole allocation block: 256 KB on a large exFAT drive. That
//! mark says nothing a game or Windows needs. A companion that holds only the
//! mark is removed here; one that holds anything else, such as the attributes
//! Wine keeps for a file, stays.

use std::{
    collections::{BTreeMap, HashSet},
    ffi::{CStr, CString, OsStr},
    fs,
    io::Read,
    os::{
        fd::AsRawFd,
        unix::{
            ffi::OsStrExt,
            fs::{MetadataExt, OpenOptionsExt},
        },
    },
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use anyhow::Result;
use serde::Serialize;

use crate::{container, instance};

/// The only attribute a companion may hold to be removed.
const PROVENANCE: &[u8] = b"com.apple.provenance";

/// macOS writes 4 KB; attributes that need more are not the mark alone.
const MAX_COMPANION_BYTES: u64 = 64 * 1024;

/// A companion written this recently may still be getting its attributes.
const SETTLED: Duration = Duration::from_secs(5);

/// How long an answer to "is anything running" holds. A launch has its record
/// longer than this before its first Windows program can open a file.
const IDLE_ANSWER_HOLDS: Duration = Duration::from_millis(100);

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Cleaned {
    pub removed_files: u64,
    /// What the files took on the drive, in whole allocation blocks.
    pub freed_bytes: u64,
    pub folders: usize,
    /// Something was running or was started; the rest waits for the next call.
    pub interrupted: bool,
}

/// What the cleaning asks of the Mac.
pub struct Host<'a> {
    /// The format of the drive a folder is on, and where it is mounted.
    pub volume: &'a dyn Fn(&Path) -> Option<(String, PathBuf)>,
    /// Whether any app, install or launch is under way.
    pub busy: &'a dyn Fn() -> bool,
}

/// Removes the companions that hold only the mark from the folders of games
/// and launcher libraries on exFAT and FAT drives. A folder is gone through
/// once after each session or install of an environment that uses it, so this
/// can be called often. It does nothing while an app runs and stops as soon as
/// one starts.
pub fn clean(data_dir: &Path) -> Result<Cleaned> {
    clean_with(
        data_dir,
        &Host {
            volume: &volume,
            busy: &|| {
                crate::download::parent_gone()
                    || anything_running(data_dir)
                    || container::any_wine_server_running()
            },
        },
    )
}

fn clean_with(data_dir: &Path, host: &Host) -> Result<Cleaned> {
    let mut cleaned = Cleaned::default();
    let cache = data_dir.join("cache");
    if !data_dir.join("instances").is_dir() {
        return Ok(cleaned);
    }
    fs::create_dir_all(&cache)?;
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .custom_flags(libc::O_NOFOLLOW)
        .open(cache.join("companion-files.lock"))?;
    // SAFETY: flock on a descriptor `lock` owns.
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        cleaned.interrupted = true;
        return Ok(cleaned);
    }
    let mut idle = Idle {
        busy: host.busy,
        asked: None,
    };
    if !idle.still() {
        cleaned.interrupted = true;
        return Ok(cleaned);
    }

    let done_path = cache.join("companion-files-v1.json");
    let mut done: Done = fs::read(&done_path)
        .ok()
        .and_then(|raw| serde_json::from_slice(&raw).ok())
        .unwrap_or_default();
    for (folder, sessions) in folders(data_dir, host.volume) {
        let key = folder.to_string_lossy().into_owned();
        if done.get(&key).is_some_and(|seen| !has_new(seen, &sessions)) {
            continue;
        }
        let Ok(device) = fs::symlink_metadata(&folder).map(|meta| meta.dev()) else {
            continue;
        };
        if !clean_folder(&folder, device, &mut idle, &mut cleaned) {
            cleaned.interrupted = true;
            break;
        }
        cleaned.folders += 1;
        let seen = done.entry(key).or_default();
        for (id, session) in sessions {
            // A session's record can be filed away; it was gone through all the same.
            if session.is_some() || !seen.contains_key(&id) {
                seen.insert(id, session);
            }
        }
        crate::json_file::PendingFile::prepare(&done_path, &serde_json::to_vec_pretty(&done)?)?
            .publish()?;
    }
    Ok(cleaned)
}

/// For each environment, its latest session or install when it has a record.
type Sessions = BTreeMap<String, Option<String>>;
/// The sessions each folder was gone through after.
type Done = BTreeMap<String, Sessions>;

fn has_new(seen: &Sessions, now: &Sessions) -> bool {
    now.iter()
        .any(|(id, session)| session.is_some() && seen.get(id) != Some(session))
}

struct Idle<'a> {
    busy: &'a dyn Fn() -> bool,
    asked: Option<Instant>,
}

impl Idle<'_> {
    fn still(&mut self) -> bool {
        if self
            .asked
            .is_some_and(|asked| asked.elapsed() < IDLE_ANSWER_HOLDS)
        {
            return true;
        }
        self.asked = Some(Instant::now());
        !(self.busy)()
    }
}

/// Whether an app, install or launch of this data folder is under way. It only
/// reads: taking a launch lock here could make a launch fail.
fn anything_running(data_dir: &Path) -> bool {
    let session = |dir: &Path| {
        dir.join(".exevery-running-session")
            .try_exists()
            .unwrap_or(true)
            || !container::metal_instance_control::last_session_ended(dir).unwrap_or(false)
    };
    let base = crate::dotnet::base_dir(data_dir);
    if instance::any_action_in_progress(data_dir) || (base.is_dir() && session(&base)) {
        return true;
    }
    match fs::read_dir(data_dir.join("instances")) {
        Ok(mut entries) => entries.any(|entry| {
            entry.map_or(true, |entry| {
                entry.file_type().map_or(true, |kind| kind.is_dir()) && session(&entry.path())
            })
        }),
        Err(_) => true,
    }
}

/// The folders to go through: games the environments have registered, and the
/// `steamapps` of the Steam libraries they list, on drives without extended
/// attributes. Folders the user only shares or maps are theirs, not ours.
fn folders(
    data_dir: &Path,
    volume: &dyn Fn(&Path) -> Option<(String, PathBuf)>,
) -> Vec<(PathBuf, Sessions)> {
    let mut found: BTreeMap<PathBuf, Sessions> = BTreeMap::new();
    let Ok(entries) = fs::read_dir(data_dir.join("instances")) else {
        return Vec::new();
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        let Ok(record) = instance::read_instance(&dir) else {
            continue;
        };
        let Ok(session) = container::session_revision(&dir) else {
            continue;
        };
        let prefix = container::engine_prefix_dir(&dir, &record);
        let mut paths = container::registered_game_storage_dirs(&dir, &prefix, &record);
        paths.extend(container::library_content_dirs(&prefix));
        for path in paths {
            let Ok(path) = fs::canonicalize(path) else {
                continue;
            };
            let Some((format, mount)) = volume(&path) else {
                continue;
            };
            if !path.is_dir() || path == mount || !matches!(format.as_str(), "exfat" | "msdos") {
                continue;
            }
            found
                .entry(path)
                .or_default()
                .insert(record.instance_id.clone(), session.clone());
        }
    }
    // A parent sorts before what is in it, and goes through that too.
    let mut out: Vec<(PathBuf, Sessions)> = Vec::new();
    for (path, sessions) in found {
        match out.iter_mut().find(|(parent, _)| path.starts_with(parent)) {
            Some((_, all)) => all.extend(sessions),
            None => out.push((path, sessions)),
        }
    }
    out
}

/// Goes through one folder. False when it stopped because an app started.
fn clean_folder(root: &Path, device: u64, idle: &mut Idle, cleaned: &mut Cleaned) -> bool {
    let mut waiting = vec![root.to_path_buf()];
    while let Some(dir) = waiting.pop() {
        if !idle.still() {
            return false;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut names = HashSet::new();
        let mut companions = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                // Another drive mounted inside is not this folder's.
                if fs::symlink_metadata(entry.path()).is_ok_and(|meta| meta.dev() == device) {
                    waiting.push(entry.path());
                }
            } else if kind.is_file() && name.as_bytes().starts_with(b"._") {
                companions.push(name.clone());
            }
            names.insert(name);
        }
        for name in companions {
            let owner = OsStr::from_bytes(&name.as_bytes()[2..]);
            if owner.as_bytes().starts_with(b"._") || !names.contains(owner) {
                continue;
            }
            if !idle.still() {
                return false;
            }
            if let Some(bytes) = remove_companion(&dir.join(&name), device) {
                cleaned.removed_files += 1;
                cleaned.freed_bytes += bytes;
            }
        }
    }
    true
}

/// Removes the file when it holds only the mark, and returns the bytes it took.
fn remove_companion(path: &Path, device: u64) -> Option<u64> {
    let mut file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    let meta = file.metadata().ok()?;
    let settled = SystemTime::now()
        .duration_since(meta.modified().ok()?)
        .is_ok_and(|age| age >= SETTLED);
    if !meta.is_file()
        || meta.dev() != device
        || meta.nlink() != 1
        || meta.len() > MAX_COMPANION_BYTES
        || !settled
    {
        return None;
    }
    let mut data = Vec::new();
    Read::by_ref(&mut file)
        .take(MAX_COMPANION_BYTES + 1)
        .read_to_end(&mut data)
        .ok()?;
    if !holds_only_provenance(&data) {
        return None;
    }
    // Something else may have given the file an attribute since it was read.
    let now = fs::symlink_metadata(path).ok()?;
    let state = |m: &fs::Metadata| (m.dev(), m.ino(), m.len(), m.mtime(), m.mtime_nsec());
    if !now.is_file() || state(&now) != state(&meta) {
        return None;
    }
    fs::remove_file(path).ok()?;
    Some(meta.blocks() * 512)
}

const APPLE_DOUBLE_MAGIC: u32 = 0x0005_1607;
const APPLE_DOUBLE_VERSION: u32 = 0x0002_0000;
const FINDER_INFO: u32 = 9;
const RESOURCE_FORK: u32 = 2;

/// Whether an AppleDouble file holds the provenance mark and nothing else.
/// Anything this does not know in full is something else.
fn holds_only_provenance(data: &[u8]) -> bool {
    only_provenance(data).unwrap_or(false)
}

/// The layout is that of `vfs_xattr.c` in xnu; numbers are big-endian.
fn only_provenance(data: &[u8]) -> Option<bool> {
    if u32_at(data, 0)? != APPLE_DOUBLE_MAGIC || u32_at(data, 4)? != APPLE_DOUBLE_VERSION {
        return None;
    }
    let mut finder_info = None;
    let mut resource_fork = None;
    let count = usize::from(u16_at(data, 24)?);
    let entries_end = 26 + count * 12;
    for index in 0..count {
        let at = 26 + index * 12;
        let start = u32_at(data, at + 4)? as usize;
        let end = start.checked_add(u32_at(data, at + 8)? as usize)?;
        if start < entries_end || end > data.len() {
            return None;
        }
        let slot = match u32_at(data, at)? {
            FINDER_INFO => &mut finder_info,
            RESOURCE_FORK => &mut resource_fork,
            _ => return None,
        };
        if slot.replace((start, end)).is_some() {
            return None;
        }
    }
    let (start, end) = finder_info?;
    if let Some((fork_start, fork_end)) = resource_fork {
        if fork_start < end && start < fork_end {
            return None;
        }
        if !is_empty_resource_fork(&data[fork_start..fork_end]) {
            return None;
        }
    }
    // The attributes follow the 32 bytes of Finder info and 2 of padding.
    if data.get(start..start + 34)?.iter().any(|byte| *byte != 0) {
        return None;
    }
    let header = start + 34;
    if data.get(header..header + 4)? != b"ATTR" {
        return None;
    }
    let total = u32_at(data, header + 8)? as usize;
    let data_start = u32_at(data, header + 12)? as usize;
    let data_length = u32_at(data, header + 16)? as usize;
    let flags = u16_at(data, header + 32)?;
    let attributes = u16_at(data, header + 34)?;
    if total != end || flags != 0 || attributes != 1 {
        return None;
    }
    let entry = header + 36;
    let value_start = u32_at(data, entry)? as usize;
    let value_length = u32_at(data, entry + 4)? as usize;
    let name_length = usize::from(*data.get(entry + 10)?);
    let name_end = entry + 11 + name_length;
    let name = data.get(entry + 11..name_end)?;
    Some(
        u16_at(data, entry + 8)? == 0
            && name.strip_suffix(b"\0") == Some(PROVENANCE)
            && data_start >= name_end
            && value_start == data_start
            && value_length == data_length
            && data_start.checked_add(data_length)? <= total,
    )
}

/// An empty fork is no bytes at all, or the 286 that macOS writes for one.
fn is_empty_resource_fork(fork: &[u8]) -> bool {
    const TAG: &[u8] = b"This resource fork intentionally left blank   ";
    const LENGTH: usize = 286;
    if fork.is_empty() {
        return true;
    }
    if fork.len() != LENGTH {
        return false;
    }
    // Offsets of the data and the map, their lengths, and the empty map.
    let head = [0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 30];
    let mut blank = [0; LENGTH];
    blank[..16].copy_from_slice(&head);
    blank[16..16 + TAG.len()].copy_from_slice(TAG);
    blank[256..272].copy_from_slice(&head);
    blank[280..].copy_from_slice(&[0, 28, 0, 30, 255, 255]);
    fork == blank
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn volume(path: &Path) -> Option<(String, PathBuf)> {
    let path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stats = std::mem::MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: the path ends in a null byte and statfs fills `stats` on success.
    if unsafe { libc::statfs(path.as_ptr(), stats.as_mut_ptr()) } != 0 {
        return None;
    }
    // SAFETY: filled above; both names end in a null byte.
    let stats = unsafe { stats.assume_init() };
    let (format, mount) = unsafe {
        (
            CStr::from_ptr(stats.f_fstypename.as_ptr()),
            CStr::from_ptr(stats.f_mntonname.as_ptr()),
        )
    };
    Some((
        format.to_str().ok()?.to_string(),
        PathBuf::from(OsStr::from_bytes(mount.to_bytes())),
    ))
}

/// Gives way to everything else on the Mac, for the processor and the disk.
pub fn run_in_background() {
    #[cfg(target_os = "macos")]
    // SAFETY: setpriority with 0 is about this process only.
    unsafe {
        libc::setpriority(libc::PRIO_DARWIN_PROCESS, 0, libc::PRIO_DARWIN_BG);
    }
}
