//! What Exevery uses on this Mac: disk, memory and processor.
//!
//! The `metrics` commands and the app's dashboard read the same JSON document.
//! Sizes are bytes and processor use is an integer; presentation is the
//! reader's. If `ps` or a folder walk fails, the report carries a warning and
//! what could be measured.
//!
//! Everything is measured on demand, except directory sizes in
//! `collect_metrics`, which come from `cache/metrics-sizes-v1.json` for up to
//! `SIZE_CACHE_TTL_SECONDS` (see `SizeCache`).

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

/// User-facing settings stored next to data_dir as `settings.json`. A missing
/// file means the defaults.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ExeverySettings {
    /// Upper limit on the total disk footprint in bytes; `0` or absent means
    /// none. Checked when something is installed (`ensure_within_quota`).
    #[serde(default)]
    pub disk_quota_bytes: u64,
    /// User-chosen global shared folder; empty or absent means the default one.
    /// An instance's `share_dir_override` takes precedence.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub share_dir: String,
    /// Fetch common Windows runtimes (VC6 MFC42) from Microsoft and give them
    /// to every app. Absent means on; see `redist`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub common_windows_runtimes: Option<bool>,
    /// Give new apps Microsoft's .NET Framework 4.8 (fetched from Microsoft
    /// once) in place of Wine Mono. Absent means on; see `dotnet`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub microsoft_dotnet: Option<bool>,
}

fn settings_path(data_dir: &Path) -> PathBuf {
    data_dir.join("settings.json")
}

pub fn read_settings(data_dir: &Path) -> Result<ExeverySettings> {
    let path = settings_path(data_dir);
    if !path.is_file() {
        return Ok(ExeverySettings::default());
    }
    let text =
        fs::read_to_string(&path).with_context(|| format!("failed to read {}", path.display()))?;
    let settings: ExeverySettings = serde_json::from_str(&text)
        .with_context(|| format!("failed to parse {}", path.display()))?;
    Ok(settings)
}

pub fn update_settings(
    data_dir: &Path,
    change: impl FnOnce(&mut ExeverySettings),
) -> Result<ExeverySettings> {
    crate::json_file::edit_json_object(&settings_path(data_dir), |fields| {
        let mut settings: ExeverySettings =
            serde_json::from_value(serde_json::Value::Object(fields.clone()))?;
        let before = serde_json::to_value(&settings)?;
        change(&mut settings);
        for key in before.as_object().unwrap().keys() {
            fields.remove(key);
        }
        if let serde_json::Value::Object(values) = serde_json::to_value(&settings)? {
            fields.extend(values);
        }
        Ok(settings)
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct DiskLayerUsage {
    pub label: String,
    pub path: String,
    pub bytes: u64,
    /// "ready" if the path exists and was sized, "missing" otherwise, so the UI
    /// can show "—" instead of "0 B".
    pub state: String,
}

/// One installed app instance's disk footprint: how much it takes, how much of
/// that is the Windows environment, and what removing it would free.
#[derive(Debug, Clone, Serialize)]
pub struct InstanceUsage {
    pub instance_id: String,
    pub bytes: u64,
    /// Estimated space held exclusively by this environment, including a moved prefix.
    pub exclusive_bytes: Option<u64>,
    /// Estimated exclusive space in `drive_c/windows`, included in `exclusive_bytes`.
    pub windows_files_bytes: Option<u64>,
    /// Logical size of Windows folders, including cloned files.
    pub windows_folder_bytes: Option<u64>,
    /// Remaining environment files. This is not a physical free-space estimate.
    pub additional_bytes: Option<u64>,
    /// Size of the installer files retained with the environment.
    pub installer_bytes: u64,
    pub has_external_prefix: bool,
    /// Bytes of the instance's prefixes, its staged and external ones included.
    pub prefix_bytes: u64,
    /// Bytes that uninstalling this instance would free: the instance directory
    /// plus its staged copy on the share.
    pub reclaimable_bytes: u64,
    /// Bytes of the instance's staged copy on the share.
    pub share_bytes: u64,
    /// What the automatic backups (`backups/`) occupy on their own, which is
    /// what deleting them would free. They are APFS clones of the prefix, so
    /// their files' full size would count shared blocks again.
    #[serde(default)]
    pub backups_bytes: u64,
    /// The folder has no readable `instance.json`: an install that died early.
    /// The app list cannot show it, so this row is where a user can see and
    /// delete it.
    pub incomplete: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiskUsage {
    pub total_bytes: u64,
    /// Folder size of the separately stored, reusable Windows/.NET templates.
    pub windows_base_bytes: u64,
    pub quota_bytes: u64,
    /// Quota usage in thousandths, capped at 1000. `None` when no quota is set.
    pub quota_ratio_permille: Option<u32>,
    pub layers: Vec<DiskLayerUsage>,
    /// Per-instance breakdown of the `instances` layer, largest first.
    #[serde(default)]
    pub instances: Vec<InstanceUsage>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HostProcessUsage {
    pub pid: u32,
    pub command: String,
    pub rss_bytes: u64,
    pub cpu_percent_x10: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcessUsage {
    pub host_processes: Vec<HostProcessUsage>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MetricsReport {
    pub schema_version: u32,
    pub captured_at_unix_seconds: u64,
    pub data_dir: String,
    pub settings: ExeverySettings,
    pub disk: DiskUsage,
    pub processes: ProcessUsage,
    pub warnings: Vec<String>,
}

/// Refuse an operation that would grow the footprint past the configured quota.
///
/// `additional_bytes` is what the caller is about to add; pass 0 to check the
/// current state. No quota set means no limit.
pub fn ensure_within_quota(data_dir: &Path, additional_bytes: u64) -> Result<()> {
    let settings = read_settings(data_dir)?;
    if settings.disk_quota_bytes == 0 {
        return Ok(());
    }
    let mut warnings = Vec::new();
    // Sized live: a cached size, up to 10 minutes old, could let an install
    // through.
    let usage = collect_disk_usage(data_dir, &settings, &mut warnings);
    let projected = usage.total_bytes.saturating_add(additional_bytes);
    if projected <= settings.disk_quota_bytes {
        return Ok(());
    }

    let gib = |b: u64| b as f64 / (1024.0 * 1024.0 * 1024.0);
    // Name the largest instance, so the message says what can be done.
    let hint = usage
        .instances
        .first()
        .map(|i| {
            format!(
                " The largest installed app is {} at {:.2} GiB; uninstalling it would free that.",
                i.instance_id,
                gib(i.reclaimable_bytes)
            )
        })
        .unwrap_or_default();

    bail!(
        "disk quota exceeded: Exevery uses {:.2} GiB and this would take it to {:.2} GiB, \
         over the {:.2} GiB limit.{hint} Raise or clear the limit with \
         `exevery-core metrics quota --set-gb <N>` (0 removes it).",
        gib(usage.total_bytes),
        gib(projected),
        gib(settings.disk_quota_bytes)
    )
}

pub fn collect_metrics(data_dir: &Path) -> Result<MetricsReport> {
    let mut warnings = Vec::new();
    let settings = read_settings(data_dir).unwrap_or_else(|err| {
        warnings.push(format!("failed to read settings.json: {err:#}"));
        ExeverySettings::default()
    });

    // The web UI polls this every few seconds, and a full walk of a game
    // library is hundreds of thousands of stats. Directory sizes come from an
    // on-disk cache; processor and memory use stay live.
    // Whoever comes while the folders are walked waits and uses that result.
    let walk = lock_size_cache(data_dir)
        .inspect_err(|err| warnings.push(format!("failed to lock the metrics size cache: {err:#}")))
        .ok();
    let mut sizes = SizeCache::load(data_dir, unix_now(), SIZE_CACHE_TTL_SECONDS);
    let disk = collect_disk_usage_with(data_dir, &settings, &mut warnings, &mut |p, k| {
        sizes.size(p, k)
    });
    if let Err(err) = sizes.save() {
        warnings.push(format!("failed to write metrics size cache: {err:#}"));
    }
    drop(walk);
    let processes = collect_process_usage(&mut warnings);

    let now = unix_now();

    Ok(MetricsReport {
        schema_version: 1,
        captured_at_unix_seconds: now,
        data_dir: data_dir.to_string_lossy().to_string(),
        settings,
        disk,
        processes,
        warnings,
    })
}

mod storage;

pub use storage::collect_storage_locations;

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// How long a cached directory size is trusted before it is walked again.
const SIZE_CACHE_TTL_SECONDS: u64 = 10 * 60;

fn size_cache_path(data_dir: &Path) -> PathBuf {
    data_dir.join("cache").join("metrics-sizes-v1.json")
}

/// How a directory is sized. `Private` counts only the bytes a file does not
/// share with an APFS clone, which is what deleting it frees.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SizeKind {
    Logical,
    Private,
    VolumePrivate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SizeCacheEntry {
    bytes: u64,
    computed_at_unix: u64,
    /// The directory's own mtime when it was sized. It changes only when an
    /// entry directly inside it is added, removed or renamed, so it is a cheap
    /// early-invalidation hint, not a guarantee; the TTL bounds the rest.
    mtime_unix_nanos: Option<u128>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct SizeCacheFile {
    entries: BTreeMap<String, SizeCacheEntry>,
}

/// Held while sizes are read and written, so only one process walks the folders.
fn lock_size_cache(data_dir: &Path) -> Result<fs::File> {
    let path = size_cache_path(data_dir).with_extension("json.lock");
    fs::create_dir_all(path.parent().context("no folder for the size cache")?)?;
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    lock.lock()?;
    Ok(lock)
}

/// Directory sizes for `metrics report`, cached on disk per path.
///
/// Only paths sized during this run are written back, so uninstalled instances
/// drop out. A failed walk is never cached, so its warning shows every time.
struct SizeCache {
    path: PathBuf,
    now: u64,
    ttl: u64,
    old: BTreeMap<String, SizeCacheEntry>,
    used: BTreeMap<String, SizeCacheEntry>,
}

impl SizeCache {
    fn load(data_dir: &Path, now: u64, ttl: u64) -> Self {
        Self::load_path(size_cache_path(data_dir), now, ttl)
    }

    fn load_path(path: PathBuf, now: u64, ttl: u64) -> Self {
        // An unreadable or corrupt cache just means walking everything once.
        let old = fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice::<SizeCacheFile>(&b).ok())
            .map(|f| f.entries)
            .unwrap_or_default();
        Self {
            path,
            now,
            ttl,
            old,
            used: BTreeMap::new(),
        }
    }

    fn size(&mut self, path: &Path, kind: SizeKind) -> Result<u64> {
        let mut key = path.to_string_lossy().to_string();
        key.push_str(match kind {
            SizeKind::Logical => "",
            SizeKind::Private => "#private",
            SizeKind::VolumePrivate => "#volume-private",
        });
        let mtime = fs::symlink_metadata(path)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos());
        if let Some(entry) = self.old.get(&key) {
            let fresh = self.now >= entry.computed_at_unix
                && self.now - entry.computed_at_unix < self.ttl
                && entry.mtime_unix_nanos == mtime;
            if fresh {
                let entry = entry.clone();
                let bytes = entry.bytes;
                self.used.insert(key, entry);
                return Ok(bytes);
            }
        }
        let bytes = match kind {
            SizeKind::Logical => directory_size_bytes(path)?,
            SizeKind::Private => directory_private_bytes(path)?,
            SizeKind::VolumePrivate => {
                let metadata = fs::symlink_metadata(path)?;
                private_bytes_on_device(path, file_device(&metadata))?
            }
        };
        self.used.insert(
            key,
            SizeCacheEntry {
                bytes,
                computed_at_unix: self.now,
                mtime_unix_nanos: mtime,
            },
        );
        Ok(bytes)
    }

    /// Write via temp + rename so a concurrent reader never sees a torn file.
    fn save(&self) -> Result<()> {
        let parent = self
            .path
            .parent()
            .context("metrics size cache path has no parent")?;
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
        let file = SizeCacheFile {
            entries: self.used.clone(),
        };
        let tmp = self
            .path
            .with_extension(format!("json.{}.tmp", std::process::id()));
        fs::write(&tmp, serde_json::to_vec(&file)?)
            .with_context(|| format!("failed to write {}", tmp.display()))?;
        fs::rename(&tmp, &self.path).with_context(|| {
            let _ = fs::remove_file(&tmp);
            format!("failed to replace {}", self.path.display())
        })?;
        Ok(())
    }
}

fn collect_disk_usage(
    data_dir: &Path,
    settings: &ExeverySettings,
    warnings: &mut Vec<String>,
) -> DiskUsage {
    collect_disk_usage_with(data_dir, settings, warnings, &mut |p, k| match k {
        SizeKind::Logical => directory_size_bytes(p),
        SizeKind::Private => directory_private_bytes(p),
        SizeKind::VolumePrivate => unreachable!("quota does not use volume measurements"),
    })
}

fn collect_disk_usage_with(
    data_dir: &Path,
    settings: &ExeverySettings,
    warnings: &mut Vec<String>,
    size_of: &mut dyn FnMut(&Path, SizeKind) -> Result<u64>,
) -> DiskUsage {
    // The runtime cache and the share live under the app's folder. The data dir
    // is either that folder itself or `data` inside it (see `ShellRuntimePaths`
    // in the macOS shell).
    let exevery_root = if data_dir.file_name().and_then(|n| n.to_str()) == Some("data") {
        data_dir
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| data_dir.to_path_buf())
    } else {
        data_dir.to_path_buf()
    };
    let runtime_cache = std::env::var_os("EXEVERY_RUNTIME_CACHE_DIR")
        .filter(|directory| !directory.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| exevery_root.join("runtimes"));

    // "share" and "sessions" are folders that only older versions wrote.
    let candidates = [
        ("instances", data_dir.join("instances")),
        ("envs", data_dir.join("envs")),
        ("runtimes", runtime_cache),
        ("share", exevery_root.join("share")),
        ("logs", data_dir.join("logs")),
        ("sessions", data_dir.join("runtime-v2-sessions")),
    ];

    let mut total: u64 = 0;
    let mut layers = Vec::with_capacity(candidates.len());
    for (label, path) in &candidates {
        if !path.exists() {
            layers.push(DiskLayerUsage {
                label: (*label).to_string(),
                path: path.to_string_lossy().to_string(),
                bytes: 0,
                state: "missing".to_string(),
            });
            continue;
        }
        let bytes = match size_of(path, SizeKind::Logical) {
            Ok(b) => b,
            Err(err) => {
                warnings.push(format!("failed to size {}: {err:#}", path.display()));
                0
            }
        };
        total = total.saturating_add(bytes);
        layers.push(DiskLayerUsage {
            label: (*label).to_string(),
            path: path.to_string_lossy().to_string(),
            bytes,
            state: "ready".to_string(),
        });
    }

    let mut instances = Vec::new();
    let mut backups_overcount: u64 = 0;
    let share_root = if settings.share_dir.trim().is_empty() {
        exevery_root.join("share")
    } else {
        PathBuf::from(settings.share_dir.trim())
    };
    let instances_dir = data_dir.join("instances");
    if instances_dir.is_dir() {
        match fs::read_dir(&instances_dir) {
            Ok(entries) => {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                        continue;
                    }
                    let Some(instance_id) = path.file_name().and_then(|n| n.to_str()) else {
                        continue;
                    };
                    let logical = size_of(&path, SizeKind::Logical).unwrap_or(0);
                    // Backups are clones of the prefix: count what they hold
                    // on their own, not their files' full size.
                    let mut backups_logical = 0u64;
                    let mut backups_bytes = 0u64;
                    for folder in ["backups", "save-backups"] {
                        let backups = path.join(folder);
                        if fs::symlink_metadata(&backups).is_ok_and(|m| m.is_dir()) {
                            backups_logical = backups_logical
                                .saturating_add(size_of(&backups, SizeKind::Logical).unwrap_or(0));
                            backups_bytes = backups_bytes
                                .saturating_add(size_of(&backups, SizeKind::Private).unwrap_or(0));
                        }
                    }
                    let overcount = backups_logical.saturating_sub(backups_bytes);
                    backups_overcount = backups_overcount.saturating_add(overcount);
                    let local_bytes = logical.saturating_sub(overcount);
                    // An app from an older version can have two prefixes.
                    let external_prefix = crate::instance::read_instance(&path)
                        .ok()
                        .map(|record| crate::container::engine_prefix_dir(&path, &record))
                        .filter(|prefix| !prefix.starts_with(&path));
                    let mut windows = vec![path.join("prefix"), path.join("prefix-arm64-fex")];
                    windows.extend(external_prefix.iter().cloned());
                    // A staged copy on the share, where there is one.
                    let staged = share_root.join("instances").join(instance_id);
                    let share_bytes = size_of(&staged, SizeKind::Logical).unwrap_or(0);
                    windows.push(staged.join("prefix-overlay"));
                    let prefix_bytes = windows.iter().fold(0u64, |total, prefix| {
                        total.saturating_add(size_of(prefix, SizeKind::Logical).unwrap_or(0))
                    });
                    let system_folders: Vec<_> = windows
                        .iter()
                        .map(|prefix| prefix.join("drive_c/windows"))
                        .collect();
                    let external_unavailable = external_prefix
                        .as_ref()
                        .is_some_and(|prefix| !prefix.is_dir());
                    let windows_files_bytes = if external_unavailable {
                        None
                    } else {
                        sum_existing_sizes(&system_folders, SizeKind::Private, size_of)
                    };
                    let mut owned = vec![path.clone(), staged.clone()];
                    owned.extend(external_prefix.iter().cloned());
                    // The history beside an external prefix does not consume Mac quota.
                    let mut external_backups = 0;
                    if external_prefix.is_some()
                        && !external_unavailable
                        && let Some(history) = crate::snapshot::external_backup_dir(&path)
                    {
                        external_backups = size_of(&history, SizeKind::Private).unwrap_or(0);
                        backups_bytes = backups_bytes.saturating_add(external_backups);
                        owned.push(history);
                    }
                    let exclusive_bytes = if external_unavailable {
                        None
                    } else {
                        sum_existing_sizes(&owned, SizeKind::Private, size_of)
                    };
                    let external_bytes = external_prefix
                        .as_ref()
                        .and_then(|prefix| size_of(prefix, SizeKind::Logical).ok())
                        .unwrap_or(0);
                    let bytes = local_bytes
                        .saturating_add(share_bytes)
                        .saturating_add(external_bytes)
                        .saturating_add(external_backups);
                    // Measure the Windows tree actually present in this environment.
                    // A template from a different revision can be larger than the entire app.
                    let windows_folder_bytes = if external_unavailable {
                        None
                    } else {
                        sum_existing_sizes(&system_folders, SizeKind::Logical, size_of)
                            .filter(|size| *size <= bytes)
                    };
                    instances.push(InstanceUsage {
                        instance_id: instance_id.to_string(),
                        bytes,
                        windows_folder_bytes,
                        additional_bytes: windows_folder_bytes.map(|size| bytes - size),
                        exclusive_bytes,
                        windows_files_bytes,
                        installer_bytes: size_of(&path.join("installers"), SizeKind::Logical)
                            .unwrap_or(0),
                        has_external_prefix: external_prefix.is_some(),
                        prefix_bytes,
                        // Uninstall removes both sides.
                        reclaimable_bytes: local_bytes.saturating_add(share_bytes),
                        share_bytes,
                        backups_bytes,
                        incomplete: !path.join("instance.json").is_file(),
                    });
                }
            }
            Err(err) => warnings.push(format!(
                "failed to enumerate {}: {err:#}",
                instances_dir.display()
            )),
        }
    }
    // The instances layer was sized as plain files above; take back what the
    // backups' clones were counted for twice.
    if backups_overcount > 0 {
        if let Some(layer) = layers.iter_mut().find(|l| l.label == "instances") {
            layer.bytes = layer.bytes.saturating_sub(backups_overcount);
        }
        total = total.saturating_sub(backups_overcount);
    }
    instances.sort_by(|a, b| {
        b.exclusive_bytes
            .unwrap_or(b.bytes)
            .cmp(&a.exclusive_bytes.unwrap_or(a.bytes))
            .then(a.instance_id.cmp(&b.instance_id))
    });

    let quota_bytes = settings.disk_quota_bytes;
    let quota_ratio_permille = if quota_bytes == 0 {
        None
    } else {
        // Capped at 1000 (100 %) for the bar; the raw bytes and the quota show
        // by how much it is exceeded.
        let raw = ((total as u128) * 1000) / (quota_bytes as u128);
        Some(raw.min(1000) as u32)
    };

    DiskUsage {
        total_bytes: total,
        windows_base_bytes: size_of(&data_dir.join("dotnet-base"), SizeKind::Logical).unwrap_or(0),
        quota_bytes,
        quota_ratio_permille,
        layers,
        instances,
    }
}

fn sum_existing_sizes(
    paths: &[PathBuf],
    kind: SizeKind,
    size_of: &mut dyn FnMut(&Path, SizeKind) -> Result<u64>,
) -> Option<u64> {
    paths
        .iter()
        .try_fold(0u64, |total, path| match fs::symlink_metadata(path) {
            Ok(_) => size_of(path, kind)
                .ok()
                .map(|bytes| total.saturating_add(bytes)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(total),
            Err(_) => None,
        })
}

fn directory_size_bytes(path: &Path) -> Result<u64> {
    // Symlinks are not followed, so nothing is counted twice. APFS clones count
    // at their full size here; `directory_private_bytes` leaves shared blocks
    // out.
    let metadata = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(err) => {
            anyhow::bail!("failed to stat {}: {err}", path.display())
        }
    };
    if metadata.file_type().is_symlink() {
        return Ok(0);
    }
    if metadata.is_file() {
        return Ok(metadata.len());
    }
    let mut total = 0u64;
    for entry in fs::read_dir(path).with_context(|| format!("failed to read {}", path.display()))? {
        let entry = entry?;
        let ft = entry.file_type()?;
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            total = total.saturating_add(directory_size_bytes(&entry.path())?);
        } else if ft.is_file() {
            total = total.saturating_add(entry.metadata()?.len());
        }
    }
    Ok(total)
}

/// Like [`directory_size_bytes`], but each file counts only the bytes it does
/// not share with an APFS clone (its private size): what deleting the tree
/// would actually free. Falls back to the file's allocated blocks where the
/// volume does not report a private size.
fn directory_private_bytes(path: &Path) -> Result<u64> {
    private_bytes_on_device(path, None)
}

fn private_bytes_on_device(path: &Path, device: Option<u64>) -> Result<u64> {
    let metadata =
        fs::symlink_metadata(path).with_context(|| format!("failed to stat {}", path.display()))?;
    if metadata.file_type().is_symlink()
        || device.is_some_and(|id| file_device(&metadata) != Some(id))
    {
        return Ok(0);
    }
    if metadata.is_file() {
        return Ok(file_private_size(path).unwrap_or_else(|| allocated_file_bytes(&metadata)));
    }
    let mut total = 0u64;
    for entry in fs::read_dir(path).with_context(|| format!("failed to read {}", path.display()))? {
        let entry = entry?;
        let ft = entry.file_type()?;
        if ft.is_symlink() {
            continue;
        }
        let p = entry.path();
        if ft.is_dir() {
            total = total.saturating_add(private_bytes_on_device(&p, device)?);
        } else if ft.is_file() {
            let metadata = entry.metadata()?;
            if device.is_some_and(|id| file_device(&metadata) != Some(id)) {
                continue;
            }
            total = total.saturating_add(
                file_private_size(&p).unwrap_or_else(|| allocated_file_bytes(&metadata)),
            );
        }
    }
    Ok(total)
}

#[cfg(unix)]
fn file_device(metadata: &fs::Metadata) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    Some(metadata.dev())
}

#[cfg(not(unix))]
fn file_device(_metadata: &fs::Metadata) -> Option<u64> {
    None
}

#[cfg(unix)]
fn allocated_file_bytes(metadata: &fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    metadata.blocks().saturating_mul(512)
}

#[cfg(not(unix))]
fn allocated_file_bytes(metadata: &fs::Metadata) -> u64 {
    metadata.len()
}

/// `ATTR_CMNEXT_PRIVATESIZE`: the bytes of this file no APFS clone shares.
#[cfg(target_os = "macos")]
fn file_private_size(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: attrlist is a plain C struct; all-zero is a valid empty request.
    let mut request: libc::attrlist = unsafe { std::mem::zeroed() };
    request.bitmapcount = libc::ATTR_BIT_MAP_COUNT;
    request.forkattr = libc::ATTR_CMNEXT_PRIVATESIZE;
    // The reply is the total length, then the attribute, 4-byte aligned.
    #[repr(C, packed(4))]
    struct Reply {
        length: u32,
        private_size: libc::off_t,
    }
    let mut reply = Reply {
        length: 0,
        private_size: 0,
    };
    // SAFETY: the pointers are valid for the sizes given for the call's duration.
    let rc = unsafe {
        libc::getattrlist(
            c_path.as_ptr(),
            &mut request as *mut libc::attrlist as *mut libc::c_void,
            &mut reply as *mut Reply as *mut libc::c_void,
            std::mem::size_of::<Reply>(),
            libc::FSOPT_ATTR_CMN_EXTENDED | libc::FSOPT_NOFOLLOW,
        )
    };
    let length = reply.length as usize;
    let size = reply.private_size;
    (rc == 0 && length >= std::mem::size_of::<Reply>()).then(|| size.max(0) as u64)
}

#[cfg(not(target_os = "macos"))]
fn file_private_size(_path: &Path) -> Option<u64> {
    None
}

fn collect_process_usage(warnings: &mut Vec<String>) -> ProcessUsage {
    let output = Command::new("ps")
        .args(["-axo", "pid,rss,pcpu,comm"])
        .output();
    let root = std::env::current_exe().map(|exe| own_programs_dir(&exe));
    let host_processes = match output {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout)
            .lines()
            .skip(1)
            .filter_map(|line| host_process(line, root.as_deref().ok()?))
            .collect(),
        Ok(o) => {
            warnings.push(format!(
                "ps exited with status {}: {}",
                o.status,
                String::from_utf8_lossy(&o.stderr).trim()
            ));
            Vec::new()
        }
        Err(err) => {
            warnings.push(format!("failed to run ps: {err:#}"));
            Vec::new()
        }
    };
    ProcessUsage { host_processes }
}

/// The folder that holds Exevery's own programs: the app this one is part of,
/// or, outside an app, the folder it is in.
fn own_programs_dir(exe: &Path) -> PathBuf {
    exe.ancestors()
        .filter(|dir| dir.extension().is_some_and(|ext| ext == "app"))
        .last()
        .or(exe.parent())
        .unwrap_or(exe)
        .to_path_buf()
}

/// One line of `ps` (process id, resident kilobytes, processor percentage,
/// program), when the program is in `root`.
fn host_process(line: &str, root: &Path) -> Option<HostProcessUsage> {
    // Columns are padded with runs of spaces; the program's path is last and
    // may have spaces of its own.
    let (pid, rest) = line.trim().split_once(' ')?;
    let (rss_kb, rest) = rest.trim_start().split_once(' ')?;
    let (cpu, program) = rest.trim_start().split_once(' ')?;
    let program = Path::new(program.trim_start());
    if !program.starts_with(root) {
        return None;
    }
    Some(HostProcessUsage {
        pid: pid.parse().ok()?,
        command: program.file_name()?.to_string_lossy().to_string(),
        rss_bytes: rss_kb.parse::<u64>().unwrap_or(0).saturating_mul(1024),
        cpu_percent_x10: (cpu.parse::<f64>().unwrap_or(0.0) * 10.0).round().max(0.0) as u32,
    })
}
