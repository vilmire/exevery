//! Per-instance snapshots stored on the same volume as the Windows environment.
//!
//! A snapshot is an APFS clone of the prefix (`prefix/`) plus `snapshot.json`.
//! It leaves out what is recreated or too large to be worth keeping twice:
//! the per-runtime `.exevery-runtime-links`, and game library trees that the
//! launchers install into the prefix (Steam's `steamapps/common`, Blizzard
//! games, Epic games). Symlinks — the `dosdevices` drive links above all,
//! `z:` points at `/` — are cloned as links and never followed.
//!
//! Nothing here stops a running app: a snapshot or restore is refused while
//! the instance has a launch in progress, an unfinished runner generation, or
//! a live wineserver (see [`metal_instance_control::snapshot_guard`]).
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::container::metal_instance_control;

mod history;
mod inventory;
use inventory::inventory;
#[cfg(target_os = "macos")]
pub(crate) mod transfer;
use crate::container::prefix_move;
pub(crate) use history::{History, external_history};

pub const SNAPSHOT_META: &str = "snapshot.json";
pub const SNAPSHOT_PREFIX_DIR: &str = "prefix";
/// Snapshots kept per instance by [`apply_retention`], besides the oldest
/// pre-migration one.
pub const RETAIN: usize = 5;
pub const REASON_PRE_MIGRATION: &str = "pre-migration";
pub const REASON_PRE_INSTALL: &str = "pre-install";
pub const REASON_PRE_RESTORE: &str = "pre-restore";
const RUNTIME_LINKS: &str = ".exevery-runtime-links";
const LAST_AUTO: &str = ".last-auto-snapshot.json";

pub const ERR_NOT_FOUND: &str = "snapshot_not_found";
pub const ERR_INVALID: &str = "invalid_snapshot_request";
pub const ERR_SPACE: &str = "snapshot_insufficient_space";
pub const ERR_UNSUPPORTED: &str = "snapshot_unsupported_prefix";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Exclusion {
    /// Relative to the prefix, `/`-separated.
    pub path: String,
    /// `runtime_links`, `steam_library`, `blizzard_game` or `epic_game`.
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotMeta {
    pub schema_version: u32,
    pub id: String,
    pub instance_id: String,
    pub reason: String,
    pub created_at: String,
    pub created_at_unix: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tree_digest: Option<String>,
    pub runtime_id: Option<String>,
    pub runtime_revision: Option<String>,
    pub file_count: u64,
    pub dir_count: u64,
    pub symlink_count: u64,
    /// Logical size of the files kept; with APFS clones the space actually
    /// used is far smaller until the prefix and snapshot diverge.
    pub bytes: u64,
    pub exclusions: Vec<Exclusion>,
    /// `clone`, `copy` (no clone support), or `move` (a pre-restore entry,
    /// which is the replaced prefix itself).
    pub method: String,
}

/// Fixed values in place of the disk's free space and the clock; none by default.
#[derive(Debug, Default, Clone)]
pub(crate) struct Options {
    pub available_bytes: Option<u64>,
    pub now_unix: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AutoOutcome {
    Created(String),
    Skipped(String),
}

#[derive(Debug, Default, Clone, Copy)]
struct Stats {
    files: u64,
    dirs: u64,
    symlinks: u64,
    bytes: u64,
}

fn now_unix(opts: &Options) -> u64 {
    opts.now_unix.unwrap_or_else(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
    })
}

fn validate_reason(reason: &str) -> Result<()> {
    let ok = !reason.is_empty()
        && reason.len() <= 32
        && !reason.starts_with('-')
        && reason
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !ok {
        bail!(
            "{ERR_INVALID}: reason must be 1-32 lowercase letters, digits or hyphens (got {reason:?})"
        );
    }
    Ok(())
}

fn validate_snapshot_id(id: &str) -> Result<()> {
    let ok = !id.is_empty()
        && id.len() <= 64
        && !id.starts_with('-')
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if !ok {
        bail!("{ERR_INVALID}: invalid snapshot id {id:?}");
    }
    Ok(())
}

/// Resolve external storage through the registered library and its owner,
/// never by trusting an arbitrary override or creating a missing folder.
fn instance_prefix(instance_dir: &Path) -> Result<PathBuf> {
    let record = crate::instance::read_instance(instance_dir)?;
    anyhow::ensure!(
        record.instance_id == instance_id_of(instance_dir),
        "{ERR_INVALID}: mismatched instance"
    );
    anyhow::ensure!(
        !record.container_config.private_known_folders,
        "{}",
        crate::container::PRIVATE_KNOWN_FOLDERS_UNSUPPORTED
    );
    let prefix = crate::container::engine_prefix_dir(instance_dir, &record);
    if record
        .prefix_path_override
        .as_deref()
        .is_some_and(|p| !p.trim().is_empty())
    {
        anyhow::ensure!(
            prefix_move::is_managed_location(&prefix),
            "{ERR_UNSUPPORTED}: unmanaged location"
        );
        prefix_move::check_managed_location(&prefix, &record)?;
        let physical = prefix.canonicalize()?;
        anyhow::ensure!(
            physical
                .parent()
                .is_some_and(|p| clone_capable(&physical, p)),
            "{ERR_UNSUPPORTED}: snapshots require an APFS library"
        );
        return Ok(physical);
    }
    match fs::symlink_metadata(&prefix) {
        Ok(m) if m.is_dir() => Ok(prefix),
        Ok(_) => bail!("{ERR_UNSUPPORTED}: {} is not a directory", prefix.display()),
        Err(e) => {
            Err(e).with_context(|| format!("{ERR_UNSUPPORTED}: no prefix at {}", prefix.display()))
        }
    }
}

fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

/// A restored Windows folder can be a link to a Mac folder. Never move
/// live game data through such a link, including an intermediate one.
fn real_subdirectory(root: &Path, relative: &Path, create: bool) -> bool {
    let mut dir = root.to_owned();
    for part in relative.components() {
        let std::path::Component::Normal(name) = part else {
            return false;
        };
        dir.push(name);
        match fs::symlink_metadata(&dir) {
            Ok(m) if m.is_dir() => {}
            Err(e) if create && e.kind() == std::io::ErrorKind::NotFound => {
                if fs::create_dir(&dir).is_err() {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

pub(crate) fn external_backup_dir(instance: &Path) -> Option<PathBuf> {
    let history = History::open(instance).ok()?;
    (history.legacy.is_some() && is_real_dir(&history.root)).then_some(history.root)
}

/// Game library trees inside the prefix, found by what the launchers leave
/// in them rather than by guessing names: Steam's library folders, a
/// Blizzard game's `.build.info`, an Epic game's `.egstore`.
pub(crate) fn game_tree_exclusions(prefix: &Path) -> Vec<Exclusion> {
    game_trees_for_restore(prefix, None)
}

fn game_trees_for_restore(prefix: &Path, restoring: Option<&Path>) -> Vec<Exclusion> {
    let mut out = Vec::new();
    let mut push = |rel: String, kind: &str| {
        if !out.iter().any(|e: &Exclusion| e.path == rel) {
            out.push(Exclusion {
                path: rel,
                kind: kind.to_string(),
            });
        }
    };
    let policy = crate::container::library_snapshot_rules();
    let mut libraries: Vec<_> = crate::container::library_directories("snapshot")
        .into_iter()
        .map(PathBuf::from)
        .collect();
    // Resolve both indexes against the live prefix, never a metadata path.
    for source in std::iter::once(prefix).chain(restoring) {
        for index in &crate::container::library_directories("indexes") {
            let rel = Path::new(index);
            if !rel
                .parent()
                .is_some_and(|dir| real_subdirectory(source, dir, false))
                || !fs::symlink_metadata(source.join(rel)).is_ok_and(|m| m.is_file())
            {
                continue;
            }
            let Ok(raw) = fs::read_to_string(source.join(rel)) else {
                continue;
            };
            for path in crate::container::library_index_paths(&raw, false) {
                let windows = path.replace('\\', "/");
                if let Some(local) = windows
                    .strip_prefix("C:/")
                    .or_else(|| windows.strip_prefix("c:/"))
                    && !Path::new(local).is_absolute()
                {
                    libraries.push(Path::new("drive_c").join(local));
                }
            }
        }
    }
    // Match the spelling returned by read_dir, even on case-insensitive APFS.
    if let Ok(base) = prefix.canonicalize() {
        let payload = crate::container::library_directories("payload");
        for root in libraries {
            for lib in &payload {
                let path = root.join(lib);
                if real_subdirectory(prefix, &path, false)
                    && let Ok(actual) = prefix.join(path).canonicalize()
                    && let Ok(rel) = actual.strip_prefix(&base)
                    && let Some(rel) = rel.to_str()
                {
                    push(rel.to_owned(), &policy.reason);
                }
            }
        }
    }
    for root in [
        "drive_c/Program Files",
        "drive_c/Program Files (x86)",
        "drive_c",
    ] {
        let root_dir = prefix.join(root);
        if !real_subdirectory(prefix, Path::new(root), false) {
            continue;
        }
        let Ok(entries) = fs::read_dir(&root_dir) else {
            continue;
        };
        let mut names: Vec<String> = entries
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        for name in names {
            let child = root_dir.join(&name);
            // A stray marker cannot turn an entire Windows system or user
            // directory into an excluded game.
            if root == "drive_c"
                && [
                    "users",
                    "windows",
                    "ProgramData",
                    "Program Files",
                    "Program Files (x86)",
                ]
                .iter()
                .any(|system| name.eq_ignore_ascii_case(system))
            {
                continue;
            }
            if fs::symlink_metadata(child.join(&policy.marker)).is_ok_and(|m| m.is_file()) {
                push(format!("{root}/{name}"), &policy.marker_reason);
            }
            if name == policy.folder {
                let Ok(games) = fs::read_dir(&child) else {
                    continue;
                };
                let mut games: Vec<String> = games
                    .flatten()
                    .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .filter(|n| n != &policy.skip)
                    .collect();
                games.sort();
                for game in games {
                    if is_real_dir(&child.join(&game).join(&policy.submarker)) {
                        push(format!("{root}/{name}/{game}"), &policy.subreason);
                    }
                }
            }
        }
    }
    // Move nested libraries once, with their outer directory.
    let paths: BTreeSet<_> = out.iter().map(|e| PathBuf::from(&e.path)).collect();
    out.retain(|e| {
        !Path::new(&e.path)
            .ancestors()
            .skip(1)
            .any(|p| paths.contains(p))
    });
    out
}

fn all_exclusions(prefix: &Path) -> Vec<Exclusion> {
    let mut out = vec![Exclusion {
        path: RUNTIME_LINKS.to_string(),
        kind: "runtime_links".to_string(),
    }];
    out.extend(game_tree_exclusions(prefix));
    out
}

struct Plan {
    excluded: BTreeSet<PathBuf>,
    ancestors: BTreeSet<PathBuf>,
}

impl Plan {
    fn new(exclusions: &[Exclusion]) -> Self {
        let excluded: BTreeSet<PathBuf> =
            exclusions.iter().map(|e| PathBuf::from(&e.path)).collect();
        let mut ancestors = BTreeSet::new();
        ancestors.insert(PathBuf::new());
        for path in &excluded {
            let mut p = path.as_path();
            while let Some(parent) = p.parent() {
                ancestors.insert(parent.to_path_buf());
                p = parent;
            }
        }
        Self {
            excluded,
            ancestors,
        }
    }
}

/// `clonefile(2)` without following a link at `src`. Clones a whole
/// directory hierarchy too, symlinks inside it staying symlinks.
#[cfg(target_os = "macos")]
fn clone_entry(src: &Path, dst: &Path) -> std::io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    const CLONE_NOFOLLOW: u32 = 0x0001;
    let s = CString::new(src.as_os_str().as_bytes())?;
    let d = CString::new(dst.as_os_str().as_bytes())?;
    if unsafe { libc::clonefile(s.as_ptr(), d.as_ptr(), CLONE_NOFOLLOW) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(not(target_os = "macos"))]
fn clone_entry(_src: &Path, _dst: &Path) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "clonefile is only available on macOS",
    ))
}

#[derive(Default)]
struct CopyMethod {
    copied: bool,
}

/// Recreates `src` (a real directory) at `dst`, which must not exist,
/// leaving out `plan.excluded`. A subtree with nothing excluded below it is
/// cloned in one call; otherwise entries are cloned one by one, falling back
/// to a plain copy where cloning is not possible.
fn clone_tree(
    src: &Path,
    dst: &Path,
    rel: &Path,
    plan: &Plan,
    method: &mut CopyMethod,
) -> Result<()> {
    if !plan.ancestors.contains(rel) && clone_entry(src, dst).is_ok() {
        return Ok(());
    }
    let meta = fs::symlink_metadata(src)?;
    fs::create_dir(dst).with_context(|| format!("create {}", dst.display()))?;
    for entry in fs::read_dir(src).with_context(|| format!("read {}", src.display()))? {
        let entry = entry?;
        let name = entry.file_name();
        let child_rel = rel.join(&name);
        if plan.excluded.contains(&child_rel) {
            continue;
        }
        let from = entry.path();
        let to = dst.join(&name);
        let ft = fs::symlink_metadata(&from)?.file_type();
        if ft.is_symlink() {
            let target = fs::read_link(&from)?;
            #[cfg(unix)]
            std::os::unix::fs::symlink(&target, &to)
                .with_context(|| format!("link {}", to.display()))?;
        } else if ft.is_dir() {
            clone_tree(&from, &to, &child_rel, plan, method)?;
        } else if ft.is_file() {
            if clone_entry(&from, &to).is_err() {
                method.copied = true;
                fs::copy(&from, &to)
                    .with_context(|| format!("copy {} to {}", from.display(), to.display()))?;
            }
        }
        // Sockets and FIFOs are not prefix content; they are left out.
    }
    fs::set_permissions(dst, meta.permissions())?;
    Ok(())
}

/// Whether `prefix` can be cloned into `dest_dir`: same volume, and APFS.
fn clone_capable(prefix: &Path, dest_dir: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        use std::{ffi::CString, os::unix::ffi::OsStrExt, os::unix::fs::MetadataExt};
        let (Ok(a), Ok(b)) = (fs::metadata(prefix), fs::metadata(dest_dir)) else {
            return false;
        };
        if a.dev() != b.dev() {
            return false;
        }
        let Ok(c) = CString::new(dest_dir.as_os_str().as_bytes()) else {
            return false;
        };
        let mut st: libc::statfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statfs(c.as_ptr(), &mut st) } != 0 {
            return false;
        }
        let name = unsafe { std::ffi::CStr::from_ptr(st.f_fstypename.as_ptr()) };
        name.to_bytes() == b"apfs"
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (prefix, dest_dir);
        false
    }
}

fn required_bytes(stats: &Stats, clone: bool) -> u64 {
    let metadata = stats
        .files
        .saturating_add(stats.dirs)
        .saturating_add(stats.symlinks)
        .saturating_mul(4096)
        .saturating_add(64 * 1024 * 1024);
    if clone {
        metadata
    } else {
        stats
            .bytes
            .saturating_add(stats.bytes / 10)
            .saturating_add(metadata)
    }
}

fn check_space(dest_dir: &Path, stats: &Stats, clone: bool, opts: &Options) -> Result<()> {
    let needed = required_bytes(stats, clone);
    let available = match opts.available_bytes {
        Some(v) => v,
        None => crate::runtime::query_available_disk_bytes(dest_dir)?,
    };
    if available < needed {
        bail!(
            "{ERR_SPACE}: a snapshot needs about {} MB free and {} MB is available",
            needed / (1024 * 1024),
            available / (1024 * 1024)
        );
    }
    Ok(())
}

fn runtime_of(prefix: &Path) -> (Option<String>, Option<String>) {
    match crate::host_metal_policy::prefix_runtime_record(prefix) {
        Some((id, rev)) => (Some(id), Some(rev)),
        None => (None, None),
    }
}

fn unique_id(root: &Path, legacy: Option<&Path>, now: u64, reason: &str) -> String {
    let stamp = crate::event::format_utc_iso8601(now).replace(['-', ':'], "");
    let base = format!("{stamp}-{reason}");
    let mut id = base.clone();
    let mut n = 2;
    while std::iter::once(root).chain(legacy).any(|root| {
        fs::symlink_metadata(root.join(&id)).is_ok()
            || fs::symlink_metadata(root.join(format!(".{id}.partial"))).is_ok()
    }) {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

fn write_meta(dir: &Path, meta: &SnapshotMeta) -> Result<()> {
    crate::instance::write_json_file_atomic(&dir.join(SNAPSHOT_META), meta)
}

fn instance_id_of(instance_dir: &Path) -> String {
    instance_dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Makes a snapshot. The caller holds the [`snapshot_guard`] lock.
///
/// [`snapshot_guard`]: metal_instance_control::snapshot_guard
fn create_locked(
    instance_dir: &Path,
    history: &History,
    prefix: &Path,
    reason: &str,
    opts: &Options,
) -> Result<SnapshotMeta> {
    validate_reason(reason)?;
    history.ensure_root()?;
    let backups = &history.root;
    let exclusions = all_exclusions(prefix);
    let plan = Plan::new(&exclusions);
    let (stats, digest) = inventory(prefix, &plan)?;
    let clone = clone_capable(prefix, backups);
    check_space(backups, &stats, clone, opts)?;

    let now = now_unix(opts);
    let id = unique_id(&history.root, history.legacy.as_deref(), now, reason);
    let partial = backups.join(format!(".{id}.partial"));
    fs::create_dir(&partial)?;
    let result = (|| -> Result<SnapshotMeta> {
        let mut method = CopyMethod::default();
        clone_tree(
            prefix,
            &partial.join(SNAPSHOT_PREFIX_DIR),
            Path::new(""),
            &plan,
            &mut method,
        )?;
        let (runtime_id, runtime_revision) = runtime_of(prefix);
        let meta = SnapshotMeta {
            schema_version: 2,
            id: id.clone(),
            instance_id: instance_id_of(instance_dir),
            reason: reason.to_string(),
            created_at: crate::event::format_utc_iso8601(now),
            created_at_unix: now,
            sequence: Some(history.next_sequence(now)?),
            tree_digest: Some(digest),
            runtime_id,
            runtime_revision,
            file_count: stats.files,
            dir_count: stats.dirs,
            symlink_count: stats.symlinks,
            bytes: stats.bytes,
            // Only what was actually there is recorded as left out.
            exclusions: exclusions
                .iter()
                .filter(|e| fs::symlink_metadata(prefix.join(&e.path)).is_ok())
                .cloned()
                .collect(),
            method: if method.copied || !clone {
                "copy"
            } else {
                "clone"
            }
            .to_string(),
        };
        write_meta(&partial, &meta)?;
        publish(&partial, &backups.join(&id))?;
        Ok(meta)
    })();
    if result.is_err() {
        let _ = remove_tree(&partial);
    }
    result
}

/// Removes a snapshot tree. Directories copied read-only from the prefix are
/// made writable first; links are removed, never followed.
pub(crate) fn remove_tree(path: &Path) -> Result<()> {
    fn make_writable(dir: &Path) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(m) = fs::symlink_metadata(dir) {
                if m.is_dir() {
                    let mut p = m.permissions();
                    p.set_mode(p.mode() | 0o700);
                    let _ = fs::set_permissions(dir, p);
                    if let Ok(entries) = fs::read_dir(dir) {
                        for e in entries.flatten() {
                            if e.file_type().is_ok_and(|t| t.is_dir()) {
                                make_writable(&e.path());
                            }
                        }
                    }
                }
            }
        }
    }
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
        Ok(m) if !m.is_dir() => return Ok(fs::remove_file(path)?),
        Ok(_) => {}
    }
    make_writable(path);
    fs::remove_dir_all(path).with_context(|| format!("remove {}", path.display()))
}

/// Keeps the newest [`RETAIN`] snapshots and the oldest pre-migration one;
/// deletes the rest. Only entries with a valid `snapshot.json` are touched.
fn apply_retention(history: &History, protected: &[&str]) -> Result<Vec<String>> {
    let metas = history.metas()?;
    let oldest_pre_migration = metas
        .iter()
        .rev()
        .find(|m| m.reason == REASON_PRE_MIGRATION)
        .map(|m| m.id.clone());
    let mut deleted = Vec::new();
    for meta in metas.iter().skip(RETAIN) {
        if Some(&meta.id) == oldest_pre_migration.as_ref() || protected.contains(&meta.id.as_str())
        {
            continue;
        }
        let dir = history.entry(&meta.id)?;
        // Older restores could leave a live game behind on a move conflict.
        if meta.method == "move" && meta.tree_digest.is_none() {
            let saved = dir.join(SNAPSHOT_PREFIX_DIR);
            if !is_real_dir(&saved) || !game_tree_exclusions(&saved).is_empty() {
                continue;
            }
        }
        remove_tree(&dir)?;
        deleted.push(meta.id.clone());
    }
    Ok(deleted)
}

fn instance_dir_checked(data_dir: &Path, instance_id: &str) -> Result<PathBuf> {
    crate::instance::validate_instance_id_shape(instance_id)?;
    if instance_id.chars().all(|c| c == '.') {
        bail!("{ERR_INVALID}: invalid instance id {instance_id:?}");
    }
    let dir = crate::instance::instance_dir(data_dir, instance_id);
    if !dir.join("instance.json").is_file() {
        bail!("instance_not_found: {instance_id}");
    }
    Ok(dir)
}

fn create(
    instance_dir: &Path,
    instance_id: &str,
    review: Option<&str>,
    reason: &str,
    opts: &Options,
) -> Result<serde_json::Value> {
    validate_reason(reason)?;
    let _action = crate::instance::InstanceActionLock::acquire(instance_dir, instance_id)
        .map_err(|e| anyhow::anyhow!("{}: {e:#}", metal_instance_control::INSTANCE_RUNNING))?;
    crate::instance::check_reviewed_instance(instance_dir, instance_id, review)?;
    let _scope = crate::container::launcher_library::enter(
        instance_dir,
        &crate::instance::read_instance(instance_dir)?,
    )?;
    let prefix = instance_prefix(instance_dir)?;
    let _guard = metal_instance_control::snapshot_guard(instance_dir, &prefix, false)?;
    let history = &History::open(instance_dir)?;
    let meta = create_locked(instance_dir, history, &prefix, reason, opts)?;
    let deleted = apply_retention(history, &[&meta.id])?;
    Ok(json!({
        "ok": true,
        "instance_id": instance_id,
        "snapshot": meta,
        "retention_deleted": deleted,
    }))
}

fn list(instance_dir: &Path, instance_id: &str) -> Result<serde_json::Value> {
    let history = History::open(instance_dir)?;
    Ok(json!({
        "ok": true,
        "instance_id": instance_id,
        "snapshots": history.metas()?,
        "retention": { "keep": RETAIN, "keeps_oldest_pre_migration": true },
        "last_auto": history.last_auto(),
    }))
}

fn delete(
    instance_dir: &Path,
    instance_id: &str,
    review: Option<&str>,
    id: &str,
) -> Result<serde_json::Value> {
    let _action = crate::instance::InstanceActionLock::acquire(instance_dir, instance_id)
        .map_err(|e| anyhow::anyhow!("{}: {e:#}", metal_instance_control::INSTANCE_RUNNING))?;
    crate::instance::check_reviewed_instance(instance_dir, instance_id, review)?;
    let _guard = crate::instance::idle_session_guard(instance_dir)?;
    let dir = History::open(instance_dir)?.entry(id)?;
    remove_tree(&dir)?;
    Ok(json!({ "ok": true, "instance_id": instance_id, "deleted": id }))
}

#[cfg(target_os = "macos")]
fn atomic_rename(staged: &Path, target: &Path, replace: bool) -> Result<()> {
    use std::ffi::CString;
    let from = CString::new(staged.as_os_str().as_encoded_bytes())?;
    let to = CString::new(target.as_os_str().as_encoded_bytes())?;
    let flags = if replace {
        libc::RENAME_SWAP
    } else {
        libc::RENAME_EXCL
    };
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), flags) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn atomic_rename(_: &Path, _: &Path, _: bool) -> Result<()> {
    bail!("{ERR_INVALID}: atomic restore requires macOS")
}

fn publish(from: &Path, to: &Path) -> Result<()> {
    #[cfg(target_os = "macos")]
    return atomic_rename(from, to, false);
    #[cfg(not(target_os = "macos"))]
    {
        anyhow::ensure!(
            fs::symlink_metadata(to).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound),
            "{ERR_INVALID}: destination occupied"
        );
        Ok(fs::rename(from, to)?)
    }
}

fn prepare_library(staged: &Path, path: &str) -> Result<()> {
    let parent = Path::new(path).parent().context("Missing library parent")?;
    anyhow::ensure!(
        real_subdirectory(staged, parent, true),
        "{ERR_INVALID}: unsafe library parent"
    );
    let target = staged.join(path);
    match fs::symlink_metadata(&target) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Ok(m) if m.is_dir() => fs::remove_dir(target)
            .with_context(|| format!("{ERR_INVALID}: game library destination is not empty")),
        _ => bail!("{ERR_INVALID}: game library destination is occupied"),
    }
}

/// The exchange puts the old prefix directly into its undo directory.
/// If publishing fails, reverse the moves before reversing the exchange.
fn activate_restore(
    prefix: &Path,
    partial: &Path,
    destination: &Path,
    libraries: &[Exclusion],
) -> Result<()> {
    let staged = partial.join(SNAPSHOT_PREFIX_DIR);
    if let Err(error) = atomic_rename(&staged, prefix, true) {
        let _ = remove_tree(partial);
        return Err(error);
    }
    let mut moved = 0;
    let commit = (|| -> Result<()> {
        for tree in libraries {
            publish(&staged.join(&tree.path), &prefix.join(&tree.path))?;
            moved += 1;
        }
        publish(partial, destination)
    })();
    if let Err(error) = commit {
        let rollback = (|| -> Result<()> {
            for tree in libraries[..moved].iter().rev() {
                publish(&prefix.join(&tree.path), &staged.join(&tree.path))?;
            }
            atomic_rename(&staged, prefix, true)
        })();
        // Do not clean up either tree if the undo itself was interrupted.
        rollback.with_context(|| {
            format!(
                "Restore failed ({error:#}), undo incomplete at {}",
                partial.display()
            )
        })?;
        let _ = remove_tree(partial);
        return Err(error);
    }
    Ok(())
}

fn restore(
    instance_dir: &Path,
    instance_id: &str,
    review: Option<&str>,
    id: &str,
    opts: &Options,
) -> Result<serde_json::Value> {
    let _action = crate::instance::InstanceActionLock::acquire(instance_dir, instance_id)
        .map_err(|e| anyhow::anyhow!("{}: {e:#}", metal_instance_control::INSTANCE_RUNNING))?;
    crate::instance::check_reviewed_instance(instance_dir, instance_id, review)?;
    let history = &History::open(instance_dir)?;
    let snap_dir = history.entry(id)?;
    let snap_prefix = snap_dir.join(SNAPSHOT_PREFIX_DIR);
    anyhow::ensure!(
        is_real_dir(&snap_prefix),
        "{ERR_NOT_FOUND}: snapshot {id:?} has no prefix"
    );
    let snap_meta = history.read_meta(&snap_dir)?;
    let record = crate::instance::read_instance(instance_dir)?;
    let _scope = crate::container::launcher_library::enter(
        instance_dir,
        &crate::instance::read_instance(instance_dir)?,
    )?;
    let prefix = instance_prefix(instance_dir)?;
    // Refuse before anything changes; then retire the finished runner record,
    // which is bound to the inode this restore replaces.
    let guard = metal_instance_control::snapshot_guard(instance_dir, &prefix, true)?;

    let snap_stats = Stats {
        files: snap_meta.file_count,
        dirs: snap_meta.dir_count,
        symlinks: snap_meta.symlink_count,
        bytes: snap_meta.bytes,
    };
    history.ensure_root()?;
    check_space(
        &history.root,
        &snap_stats,
        clone_capable(&snap_prefix, &history.root),
        opts,
    )?;

    let game_trees = game_trees_for_restore(&prefix, Some(&snap_prefix));
    let (pre_stats, digest) = inventory(&prefix, &Plan::new(&game_trees))?;
    let (runtime_id, runtime_revision) = runtime_of(&prefix);
    let now = now_unix(opts);
    let pre_id = unique_id(
        &history.root,
        history.legacy.as_deref(),
        now,
        REASON_PRE_RESTORE,
    );
    let pre_meta = SnapshotMeta {
        schema_version: 2,
        id: pre_id.clone(),
        instance_id: instance_id.to_string(),
        reason: REASON_PRE_RESTORE.to_string(),
        created_at: crate::event::format_utc_iso8601(now),
        created_at_unix: now,
        sequence: Some(history.next_sequence(now)?),
        tree_digest: Some(digest),
        runtime_id,
        runtime_revision,
        file_count: pre_stats.files,
        dir_count: pre_stats.dirs,
        symlink_count: pre_stats.symlinks,
        bytes: pre_stats.bytes,
        exclusions: game_trees,
        method: "move".to_string(),
    };

    // Prepare both the restored tree and the undo metadata before touching
    // the live prefix. A partial directory might hold an interrupted undo.
    let partial = history.root.join(format!(".{pre_id}.partial"));
    fs::create_dir(&partial)?;
    let staged = partial.join(SNAPSHOT_PREFIX_DIR);
    let prepare = (|| -> Result<()> {
        clone_tree(
            &snap_prefix,
            &staged,
            Path::new(""),
            &Plan::new(&[]),
            &mut CopyMethod::default(),
        )?;
        snap_meta.verify(&staged)?;
        remove_tree(&staged.join(RUNTIME_LINKS))?;
        if history.legacy.is_some() {
            prefix_move::stamp_owner(&staged, &record)?;
        }
        for tree in &pre_meta.exclusions {
            prepare_library(&staged, &tree.path)?;
        }
        write_meta(&partial, &pre_meta)
    })();
    if let Err(error) = prepare {
        let _ = remove_tree(&partial);
        return Err(error);
    }
    activate_restore(
        &prefix,
        &partial,
        &history.root.join(&pre_id),
        &pre_meta.exclusions,
    )?;
    let kept: Vec<_> = pre_meta.exclusions.iter().map(|tree| {
        json!({ "path": tree.path, "kind": tree.kind, "status": "moved_into_restored_prefix" })
    }).collect();

    // The swap is done. The action lock still keeps launches out; the launch
    // lock is let go so a migration below can take its own snapshot.
    drop(guard);

    // Re-run the runtime record step exactly as on launch: a new prefix is
    // recorded, one already on the engine passes, and one from another
    // engine is reported, not rewritten.
    let host_metal = record.backend == crate::container::ENGINE_HOST_METAL_V1
        || record.container_config.engine_backend == crate::container::ENGINE_HOST_METAL_V1
        || fs::symlink_metadata(prefix.join(crate::host_metal_policy::PREFIX_RUNTIME_RECORD))
            .is_ok();
    let runtime_record = if host_metal {
        match crate::host_metal_policy::record_prefix_runtime_for(
            &crate::host_metal_policy::ARM64_FEX,
            &prefix,
        ) {
            Ok(changed) => json!({ "ok": true, "changed": changed }),
            Err(e) => json!({ "ok": false, "error": format!("{e:#}") }),
        }
    } else {
        json!({ "ok": true, "changed": false, "skipped": "not a host-metal prefix" })
    };

    // A private prefix's seal is bound to its path, which is unchanged;
    // check it holds for the restored tree.
    let private = record.container_config.private_known_folders;
    let private_check = if private || crate::known_folders::is_sealed(&prefix) {
        match crate::known_folders::validate(&prefix, private) {
            Ok(()) => json!({ "checked": true, "ok": true }),
            Err(e) => json!({ "checked": true, "ok": false, "error": format!("{e:#}") }),
        }
    } else {
        json!({ "checked": false })
    };

    let deleted = apply_retention(history, &[&pre_id, id])?;
    Ok(json!({
        "ok": true,
        "instance_id": instance_id,
        "restored": id,
        "pre_restore": pre_id,
        "game_trees": kept,
        "runtime_record": runtime_record,
        "private_known_folders": private_check,
        "retention_deleted": deleted,
    }))
}

fn write_last_auto(instance_dir: &Path, reason: &str, outcome: &AutoOutcome, now: u64) {
    let value = match outcome {
        AutoOutcome::Created(id) => json!({
            "reason": reason, "at": crate::event::format_utc_iso8601(now),
            "status": "created", "snapshot": id,
        }),
        AutoOutcome::Skipped(why) => json!({
            "reason": reason, "at": crate::event::format_utc_iso8601(now),
            "status": "skipped", "skipped_reason": why,
        }),
    };
    if let Ok(history) = History::open(instance_dir)
        && history.ensure_root().is_ok()
    {
        let file = history.root.join(LAST_AUTO);
        let temp = history.root.join(".auto-writing");
        if let Ok(output) = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp)
        {
            if serde_json::to_writer(output, &value).is_ok() {
                let _ = fs::rename(&temp, file);
            }
            let _ = fs::remove_file(temp);
        }
    }
}

/// An automatic snapshot, such as before an installer runs. It never fails the
/// operation it precedes: a refusal, a shortage of space or an error is
/// reported as `Skipped` with its reason, on stderr and in
/// the active history directory when it is accessible.
pub(crate) fn auto_snapshot(instance_dir: &Path, reason: &str, opts: &Options) -> AutoOutcome {
    if !instance_dir.join("instance.json").is_file() {
        return AutoOutcome::Skipped("not an app instance".into());
    }
    let outcome = (|| -> Result<String> {
        let _scope = crate::container::launcher_library::enter(
            instance_dir,
            &crate::instance::read_instance(instance_dir)?,
        )?;
        let prefix = instance_prefix(instance_dir)?;
        let _guard = metal_instance_control::snapshot_guard(instance_dir, &prefix, false)?;
        let history = &History::open(instance_dir)?;
        let meta = create_locked(instance_dir, history, &prefix, reason, opts)?;
        apply_retention(history, &[&meta.id])?;
        Ok(meta.id)
    })();
    let outcome = match outcome {
        Ok(id) => {
            eprintln!("EXEVERY_SNAPSHOT_CREATED reason={reason} id={id}");
            AutoOutcome::Created(id)
        }
        Err(e) => {
            let why = format!("{e:#}");
            eprintln!("EXEVERY_SNAPSHOT_SKIPPED reason={reason} why={why}");
            AutoOutcome::Skipped(why)
        }
    };
    write_last_auto(instance_dir, reason, &outcome, now_unix(opts));
    outcome
}

/// Before an installer runs in an existing app: snapshot the prefix if it
/// has been initialised (a fresh prefix has nothing worth keeping).
pub(crate) fn auto_snapshot_before_install(instance_dir: &Path) -> Option<AutoOutcome> {
    instance_prefix(instance_dir)
        .ok()?
        .join("system.reg")
        .is_file()
        .then(|| auto_snapshot(instance_dir, REASON_PRE_INSTALL, &Options::default()))
}

pub fn cmd_create(
    data_dir: &Path,
    instance_id: &str,
    reason: &str,
    review: Option<&str>,
) -> Result<()> {
    let dir = instance_dir_checked(data_dir, instance_id)?;
    crate::instance::write_json(&create(
        &dir,
        instance_id,
        review,
        reason,
        &Options::default(),
    )?)
}

pub fn cmd_list(data_dir: &Path, instance_id: &str) -> Result<()> {
    let dir = instance_dir_checked(data_dir, instance_id)?;
    crate::instance::write_json(&list(&dir, instance_id)?)
}

pub fn cmd_restore(
    data_dir: &Path,
    instance_id: &str,
    snapshot_id: &str,
    review: Option<&str>,
) -> Result<()> {
    let dir = instance_dir_checked(data_dir, instance_id)?;
    crate::instance::write_json(&restore(
        &dir,
        instance_id,
        review,
        snapshot_id,
        &Options::default(),
    )?)
}

pub fn cmd_delete(
    data_dir: &Path,
    instance_id: &str,
    snapshot_id: &str,
    review: Option<&str>,
) -> Result<()> {
    let dir = instance_dir_checked(data_dir, instance_id)?;
    crate::instance::write_json(&delete(&dir, instance_id, review, snapshot_id)?)
}
