use super::*;

pub fn validate_drive_letter(raw: &str) -> Result<String> {
    let clean = raw.trim().trim_end_matches(':').to_ascii_uppercase();
    if clean.len() != 1 {
        bail!("drive letter must be a single letter D..Y (got {raw:?})");
    }
    let ch = clean.chars().next().unwrap();
    if !ch.is_ascii_uppercase() {
        bail!("drive letter must be an ASCII letter D..Y (got {raw:?})");
    }
    if matches!(ch, 'A' | 'B' | 'C' | 'Z') {
        bail!("drive letter {ch}: is reserved by Wine (use D: through Y:)");
    }
    Ok(clean)
}

fn plain_directory(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

fn volume_alias(prefix: &Path, name: &str) -> Option<PathBuf> {
    let parent = prefix.join("drive_c/Volumes");
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains('/')
        || !plain_directory(&prefix.join("drive_c"))
        || !plain_directory(&parent)
    {
        return None;
    }
    Some(parent.join(name))
}

// An automatic mount cannot take over another mapping. Wine's reserved
// letters and an explicit per-environment mapping can retarget a link.
#[cfg(unix)]
fn ensure_drive_link(link: &Path, target: &Path, replace: bool) -> std::io::Result<()> {
    use std::os::unix::fs::symlink;
    let prior = fs::read_link(link).ok();
    if prior.as_deref() == Some(target) {
        return Ok(());
    }
    if let Some(old) = prior.filter(|_| replace) {
        fs::remove_file(link)?;
        if let Err(error) = symlink(target, link) {
            let _ = symlink(old, link);
            return Err(error);
        }
        return Ok(());
    }
    // An existing file or directory is left in place.
    symlink(target, link)
}

fn unlink_target(link: &Path, target: &Path) -> bool {
    fs::read_link(link).is_ok_and(|old| old == target) && fs::remove_file(link).is_ok()
}

pub(super) fn detach_drive(prefix: &Path, letter: &str, target: &Path) {
    let Ok(_edit) = crate::json_file::lock(&prefix.join("system.reg")) else {
        return;
    };
    let devices = prefix.join("dosdevices");
    if plain_directory(&devices) && unlink_target(&devices.join(format!("{letter}:")), target) {
        remove_wine_drive_registry_entry(prefix, letter);
    }
}

/// Wine may skip creating the base links if dosdevices already exists.
pub fn ensure_prefix_dosdevices_base_links(prefix_dir: &Path) -> Result<()> {
    let drive_c = prefix_dir.join("drive_c");
    let devices = prefix_dir.join("dosdevices");
    for dir in [&drive_c, &devices] {
        fs::create_dir_all(dir)?;
        anyhow::ensure!(
            plain_directory(dir),
            "expected a directory at {}",
            dir.display()
        );
    }
    #[cfg(unix)]
    {
        let c = devices.join("c:");
        if fs::read_link(&c).ok().as_deref() != Some(&drive_c) {
            ensure_drive_link(&c, Path::new("../drive_c"), true)?;
        }
        ensure_drive_link(&devices.join("z:"), Path::new("/"), true)?;
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PersistedExternalDrive {
    pub id: String,
    pub name: String,
    pub host_path: String,
    pub drive_letter: String,
    #[serde(default = "default_true")]
    pub auto_mount: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalDriveStatus {
    pub id: String,
    pub name: String,
    pub host_path: String,
    pub drive_letter: String,
    pub connected: bool,
    pub mounted: bool,
    pub auto_mount: bool,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub mounted_container_count: usize,
    pub is_custom_folder: bool,
}

pub fn external_volumes_root_dir() -> PathBuf {
    if let Some(ovr) = std::env::var_os("EXEVERY_EXTERNAL_VOLUMES_ROOT").filter(|v| !v.is_empty()) {
        return PathBuf::from(ovr);
    }
    PathBuf::from("/Volumes")
}

pub fn is_excluded_system_or_dmg_volume_name(name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.starts_with('.') {
        return true;
    }
    let low = nfc_lower(trimmed);
    matches!(
        low.as_str(),
        "macintosh hd"
            | "macintosh hd - data"
            | "macintosh hd - 데이터"
            | "preboot"
            | "recovery"
            | "vm"
            | "update"
            | "xarts"
            | "iscpreboot"
            | "hardware"
            | "home"
            | "net"
            | "timemachine"
            | "mobilebackups"
            | "exevery"
            | "exevery community"
            | "exevery storage"
    ) || low.starts_with("com.apple.")
        || low.contains("time machine")
        || ["exevery ", "exevery community ", "exevery storage "]
            .iter()
            .any(|prefix| {
                low.strip_prefix(prefix).is_some_and(|suffix| {
                    suffix.starts_with(|ch: char| ch.is_ascii_digit())
                        && suffix.chars().all(|ch| ch.is_ascii_digit() || ch == '.')
                })
            })
}

pub fn query_volume_capacity_bytes(path: &Path) -> (u64, u64) {
    #[cfg(unix)]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        if let Ok(c_path) = CString::new(path.as_os_str().as_bytes()) {
            unsafe {
                let mut stat: libc::statvfs = std::mem::zeroed();
                if libc::statvfs(c_path.as_ptr(), &mut stat) == 0 {
                    let frsize = if stat.f_frsize > 0 {
                        stat.f_frsize as u64
                    } else {
                        stat.f_bsize as u64
                    };
                    let total = (stat.f_blocks as u64).saturating_mul(frsize);
                    let avail = (stat.f_bavail as u64).saturating_mul(frsize);
                    return (total, avail);
                }
            }
        }
    }
    (0, 0)
}

/// Written by the macOS shell at the root of the APFS volume it makes for
/// Windows environments on a non-APFS drive (`Exevery Storage.sparsebundle`).
/// Never auto-assign that volume to all environments.
const STORAGE_VOLUME_MARKER: &str = ".exevery-storage.json";

#[cfg(unix)]
pub(super) fn device_of(path: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    fs::metadata(path).ok().map(|m| m.dev())
}

pub fn discover_host_external_volumes() -> Vec<(String, PathBuf, u64, u64)> {
    let volumes_root = external_volumes_root_dir();
    let Ok(entries) = fs::read_dir(&volumes_root) else {
        return Vec::new();
    };
    #[cfg(unix)]
    let system_disk = std::env::var_os("EXEVERY_EXTERNAL_VOLUMES_ROOT")
        .is_none_or(|v| v.is_empty())
        .then(|| device_of(&volumes_root))
        .flatten();
    let mut results = Vec::new();
    for entry in entries.flatten() {
        let raw_name = entry.file_name().to_string_lossy().to_string();
        let name = nfc_string(&raw_name);
        if is_excluded_system_or_dmg_volume_name(&name) {
            continue;
        }
        let path = entry.path();
        let Ok(sym_meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        // Skip `/Volumes/Macintosh HD -> /` root symlink.
        if sym_meta.file_type().is_symlink() {
            if let Ok(target) = fs::read_link(&path) {
                if target == Path::new("/") {
                    continue;
                }
            }
        }
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if !meta.is_dir() || path.join(STORAGE_VOLUME_MARKER).is_file() {
            continue;
        }
        // A folder left behind where a disk was once mounted, or a link into
        // the system disk, is no external drive.
        #[cfg(unix)]
        if system_disk.is_some() && device_of(&path) == system_disk {
            continue;
        }
        let (total_bytes, free_bytes) = query_volume_capacity_bytes(&path);
        results.push((name, path, total_bytes, free_bytes));
    }
    results.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    results
}

pub fn external_drives_config_path(data_dir: &Path) -> PathBuf {
    data_dir.join("external-drives.json")
}

fn replace_drive_file(path: &Path, contents: &[u8]) -> Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    if path.is_symlink() {
        bail!("refusing to replace a linked file");
    }
    let ext = path.extension().unwrap_or_default().to_string_lossy();
    // A stale temporary file may be a symlink or a hard link to user data.
    let tmp = path.with_extension(format!("{ext}.{}.tmp", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    let save = || -> Result<()> {
        use std::io::Write;
        file.write_all(contents)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)?;
        Ok(())
    };
    if let Err(err) = save() {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

// The shell and the core both discover drives. Lock the entire edit, including
// its initial read, and leave damaged or unreadable tables untouched.
fn update_external_drives<T>(
    data_dir: &Path,
    edit: impl FnOnce(&mut Vec<PersistedExternalDrive>) -> Result<T>,
) -> Result<T> {
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;
    fs::create_dir_all(data_dir)?;
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .custom_flags(libc::O_NOFOLLOW)
        .mode(0o600)
        .open(data_dir.join(".external-drives.lock"))?;
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let path = external_drives_config_path(data_dir);
    let raw: Vec<serde_json::Value> = match fs::read(&path) {
        Ok(data) => serde_json::from_slice(&data)?,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(err) => return Err(err.into()),
    };
    let original: Vec<PersistedExternalDrive> = raw
        .iter()
        .map(PersistedExternalDrive::deserialize)
        .collect::<serde_json::Result<_>>()?;
    let mut drives = original.clone();
    let result = edit(&mut drives)?;
    if drives != original {
        let mut paths = HashSet::new();
        if original
            .iter()
            .any(|p| !paths.insert(external_path_key(&p.host_path)))
        {
            bail!("ambiguous external drive path");
        }
        // Retain fields added by a newer version of the app.
        let mut rows = Vec::new();
        for drive in &drives {
            let mut row = serde_json::to_value(drive)?;
            if let Some(i) = original.iter().position(|p| p.host_path == drive.host_path)
                && let (Some(old), Some(fields)) = (raw[i].as_object(), row.as_object_mut())
            {
                for (key, val) in old {
                    fields.entry(key).or_insert_with(|| val.clone());
                }
            }
            rows.push(row);
        }
        replace_drive_file(&path, &serde_json::to_vec_pretty(&rows)?)?;
    }
    Ok(result)
}

fn external_path_key(path: &str) -> String {
    nfc_string(path.trim_end_matches('/'))
}

fn external_drive_id(path: &str) -> String {
    use sha2::{Digest, Sha256};
    format!(
        "ext-{:x}",
        Sha256::digest(external_path_key(path).as_bytes())
    )
}

fn external_letter(value: &str) -> Option<String> {
    validate_drive_letter(value).ok().filter(|l| l != "D")
}

/// D: is the portable game folder and Z: is `/`, so external drives take E: through Y:.
pub(super) const EXTERNAL_DRIVE_LETTERS: std::ops::RangeInclusive<char> = 'E'..='Y';

pub(super) fn free_external_drive_letter(used_letters: &HashSet<String>) -> Option<String> {
    EXTERNAL_DRIVE_LETTERS
        .map(|c| c.to_string())
        .find(|s| !used_letters.contains(s))
        .map(|s| format!("{s}:"))
}

/// Keep pinned letters, including unplugged drives. When the table fills up,
/// an offline volume can give up its letter without losing its other settings.
pub(super) fn pin_discovered_external_drive_letters(
    persisted: &mut Vec<PersistedExternalDrive>,
    discovered: &[(String, PathBuf, u64, u64)],
    volumes_root: &Path,
) -> bool {
    let mut changed = false;
    let mut used = HashSet::new();
    let mut unassigned = Vec::new();
    for (i, drive) in persisted.iter().enumerate() {
        if !external_letter(&drive.drive_letter).is_some_and(|letter| used.insert(letter)) {
            unassigned.push(i);
        }
    }
    for i in unassigned {
        let drive = &mut persisted[i];
        if let Some(letter) = free_external_drive_letter(&used) {
            used.insert(letter.trim_end_matches(':').to_owned());
            drive.drive_letter = letter;
            changed = true;
        } else if !drive.drive_letter.is_empty() {
            drive.drive_letter.clear();
            changed = true;
        }
    }
    for (vol_name, vol_path, _, _) in discovered {
        let path = vol_path.to_string_lossy();
        let key = external_path_key(&path);
        let index = persisted
            .iter()
            .position(|p| external_path_key(&p.host_path) == key);
        if index.is_some_and(|i| !persisted[i].drive_letter.is_empty()) {
            continue;
        }
        let letter = match free_external_drive_letter(&used) {
            Some(letter) => letter,
            None => {
                let Some(offline) = persisted.iter_mut().find(|p| {
                    let path = Path::new(&p.host_path);
                    !p.drive_letter.is_empty()
                        && path.parent() == Some(volumes_root)
                        && matches!(path.try_exists(), Ok(false))
                }) else {
                    continue;
                };
                std::mem::take(&mut offline.drive_letter)
            }
        };
        used.insert(letter.trim_end_matches(':').to_owned());
        if let Some(i) = index {
            persisted[i].drive_letter = letter;
        } else {
            persisted.push(PersistedExternalDrive {
                id: external_drive_id(&path),
                name: vol_name.clone(),
                host_path: path.into_owned(),
                drive_letter: letter,
                auto_mount: true,
            });
        }
        changed = true;
    }
    changed
}

pub(super) fn infer_data_dir_from_prefix(prefix_dir: &Path) -> Option<PathBuf> {
    if let Some(instance) = super::prefix_move::library_instance_dir(prefix_dir) {
        return instance.parent()?.parent().map(Path::to_path_buf);
    }
    // `<data_dir>/instances/<id>/prefix`, `<data_dir>/prefixes/<id>` or
    // `<data_dir>/store-prefixes/<id>`.
    let parent = prefix_dir.parent()?;
    let gp = parent.parent()?;
    let ggp = gp.parent();
    if gp.file_name().and_then(|n| n.to_str()) == Some("instances") {
        return ggp.map(Path::to_path_buf);
    }
    if matches!(
        parent.file_name().and_then(|n| n.to_str()),
        Some("prefixes" | "store-prefixes")
    ) {
        return Some(gp.to_path_buf());
    }
    None
}

pub(super) fn infer_instance_dir_from_prefix(prefix_dir: &Path) -> Option<PathBuf> {
    if let Some(instance) = super::prefix_move::library_instance_dir(prefix_dir) {
        return Some(instance);
    }
    let parent = prefix_dir.parent()?;
    if parent.file_name().and_then(|n| n.to_str()) == Some("store-prefixes") {
        if let (Some(data_dir), Some(slug)) = (
            parent.parent(),
            prefix_dir.file_name().and_then(|n| n.to_str()),
        ) {
            let default_inst = data_dir.join("instances").join(format!("{slug}.default"));
            if default_inst.is_dir() {
                return Some(default_inst);
            }
            let direct_inst = data_dir.join("instances").join(slug);
            if direct_inst.is_dir() {
                return Some(direct_inst);
            }
        }
    }
    Some(parent.to_path_buf())
}

pub(super) fn count_mounted_containers_for_drive(
    data_dir: &Path,
    letter: &str,
    host_path: &Path,
) -> usize {
    let clean_letter = letter.trim().trim_end_matches(':').to_ascii_lowercase();
    let link_name = format!("{clean_letter}:");
    let instances_dir = data_dir.join("instances");
    let Ok(entries) = fs::read_dir(&instances_dir) else {
        return 0;
    };
    let mut count = 0usize;
    for entry in entries.flatten() {
        let inst_dir = entry.path();
        if !inst_dir.is_dir() {
            continue;
        }
        let prefix_dir = read_instance(&inst_dir)
            .ok()
            .and_then(|rec| resolve_container_prefix_dir(&inst_dir, &rec).ok())
            .unwrap_or_else(|| inst_dir.join("prefix"));
        let link_path = prefix_dir.join("dosdevices").join(&link_name);
        if let Ok(target) = fs::read_link(&link_path) {
            if target == host_path {
                count += 1;
            }
        }
    }
    count
}

fn pinned_drives(data_dir: &Path) -> Result<Vec<PersistedExternalDrive>> {
    let discovered = discover_host_external_volumes();
    let volumes_root = external_volumes_root_dir();
    update_external_drives(data_dir, |drives| {
        pin_discovered_external_drive_letters(drives, &discovered, &volumes_root);
        Ok(drives.clone())
    })
}

pub fn list_external_drives_status(data_dir: &Path) -> Vec<ExternalDriveStatus> {
    let volumes_root = external_volumes_root_dir();
    let persisted = pinned_drives(data_dir).unwrap_or_default();
    let mut statuses = Vec::new();
    for p in &persisted {
        let Some(clean_letter) = external_letter(&p.drive_letter) else {
            continue;
        };
        let host_path_buf = PathBuf::from(&p.host_path);
        let exists = host_path_buf.is_dir();
        let (total_bytes, free_bytes) = if exists {
            query_volume_capacity_bytes(&host_path_buf)
        } else {
            (0, 0)
        };
        let drive_letter = format!("{clean_letter}:");
        let mounted_count = if exists && p.auto_mount {
            count_mounted_containers_for_drive(data_dir, &drive_letter, &host_path_buf)
        } else {
            0
        };
        let is_custom = !host_path_buf.starts_with(&volumes_root)
            || host_path_buf.parent() != Some(volumes_root.as_path());
        statuses.push(ExternalDriveStatus {
            id: p.id.clone(),
            name: p.name.clone(),
            host_path: p.host_path.clone(),
            drive_letter,
            connected: exists,
            mounted: exists && p.auto_mount,
            auto_mount: p.auto_mount,
            total_bytes,
            free_bytes,
            mounted_container_count: mounted_count,
            is_custom_folder: is_custom,
        });
    }

    statuses
}

pub(super) fn upsert_wine_drives_registry_entries(
    prefix_dir: &Path,
    letter_types: &[(String, &str)],
) {
    if letter_types.is_empty() {
        return;
    }
    let system_reg = prefix_dir.join("system.reg");
    let content = match fs::read_to_string(&system_reg) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            String::from("WINE REGISTRY Version 2\n;; All keys relative to \\\\Machine\n\n")
        }
        Err(_) => return,
    };
    let updated = with_drive_types(content.clone(), letter_types);
    if content != updated {
        let _ = replace_drive_file(&system_reg, updated.as_bytes());
    }
}

fn with_drive_types(mut content: String, letter_types: &[(String, &str)]) -> String {
    let header = "[Software\\\\Wine\\\\Drives]";
    if let Some(pos) = content.find(header) {
        let section_start = pos;
        let rest = &content[section_start..];
        let section_end = rest
            .find("\n[")
            .map(|rel| section_start + rel)
            .unwrap_or(content.len());
        let mut section = content[section_start..section_end].to_string();
        for (letter, dtype) in letter_types {
            let key = format!("\"{letter}:\"=");
            let line = format!("\"{letter}:\"=\"{dtype}\"");
            if let Some(kpos) = section.find(&key) {
                let line_end = section[kpos..]
                    .find('\n')
                    .map(|rel| kpos + rel)
                    .unwrap_or(section.len());
                section.replace_range(kpos..line_end, &line);
            } else {
                if !section.ends_with('\n') {
                    section.push('\n');
                }
                section.push_str(&line);
                section.push('\n');
            }
        }
        content.replace_range(section_start..section_end, &section);
    } else {
        if !content.ends_with('\n') {
            content.push('\n');
        }
        content.push_str("\n# Exevery Wine External Drives\n[Software\\\\Wine\\\\Drives] 1700000000\n\"c:\"=\"hd\"\n\"z:\"=\"hd\"\n");
        for (letter, dtype) in letter_types {
            content.push_str(&format!("\"{letter}:\"=\"{dtype}\"\n"));
        }
    }
    content
}

pub(super) fn remove_wine_drive_registry_entry(prefix_dir: &Path, letter_lower: &str) {
    let system_reg = prefix_dir.join("system.reg");
    let Ok(content) = fs::read_to_string(&system_reg) else {
        return;
    };
    let filtered = without_drive_type(&content, letter_lower);
    if filtered != content {
        let _ = replace_drive_file(&system_reg, filtered.as_bytes());
    }
}

fn without_drive_type(content: &str, letter_lower: &str) -> String {
    let target_prefix = format!("\"{letter_lower}:\"=");
    let mut drives = false;
    let filtered: String = content
        .split_inclusive('\n')
        .filter(|line| {
            if line.starts_with('[') {
                drives = line.starts_with("[Software\\\\Wine\\\\Drives]");
            }
            !drives || !line.trim_start().starts_with(&target_prefix)
        })
        .collect();
    filtered
}

pub fn sync_all_active_prefixes_external_drives(data_dir: &Path) {
    let instances_dir = data_dir.join("instances");
    if let Ok(entries) = fs::read_dir(&instances_dir) {
        for entry in entries.flatten() {
            let inst_dir = entry.path();
            if !inst_dir.is_dir() {
                continue;
            }
            if let Ok(rec) = read_instance(&inst_dir) {
                if let Ok(prefix_dir) = resolve_container_prefix_dir(&inst_dir, &rec) {
                    if prefix_dir.is_dir() {
                        let _ = sync_container_drive_mounts(
                            &prefix_dir,
                            &rec.container_config.drive_mounts,
                        );
                    }
                }
            } else {
                let fallback_prefix = inst_dir.join("prefix");
                if fallback_prefix.is_dir() {
                    let _ = sync_container_drive_mounts(&fallback_prefix, &[]);
                }
            }
        }
    }
}

pub fn connect_external_drive(
    data_dir: &Path,
    host_path: &Path,
    preferred_letter: Option<&str>,
) -> Result<ExternalDriveStatus> {
    let clean_str = host_path.to_string_lossy().trim().to_string();
    if clean_str.is_empty() {
        bail!("external drive host_path must not be empty");
    }
    let target_path = PathBuf::from(&clean_str);
    let key = external_path_key(&clean_str);
    let preferred = preferred_letter.map(str::trim).filter(|s| !s.is_empty());
    let preferred = preferred
        .map(|s| {
            external_letter(s)
                .ok_or_else(|| anyhow::anyhow!("use an external drive letter from E: through Y:"))
        })
        .transpose()?;
    update_external_drives(data_dir, |drives| {
        let mut matching = drives
            .iter()
            .enumerate()
            .filter(|(_, p)| external_path_key(&p.host_path) == key);
        let existing = matching.next().map(|(i, _)| i);
        if matching.next().is_some() {
            bail!("ambiguous external drive path");
        }
        let used = drives
            .iter()
            .enumerate()
            .filter(|(i, _)| Some(*i) != existing)
            .filter_map(|(_, p)| external_letter(&p.drive_letter))
            .collect::<HashSet<_>>();
        let current = existing.and_then(|i| external_letter(&drives[i].drive_letter));
        let letter = if let Some(requested) = preferred.as_ref() {
            if current.as_ref().is_some_and(|old| old != requested) || used.contains(requested) {
                bail!("the requested drive letter is no longer available");
            }
            format!("{requested}:")
        } else {
            current
                .filter(|l| !used.contains(l))
                .map(|l| format!("{l}:"))
                .or_else(|| free_external_drive_letter(&used))
                .ok_or_else(|| anyhow::anyhow!("all external drive letters are in use"))?
        };
        if !target_path.exists() {
            // Creating a missing mount point would hide the real drive on its return.
            if is_external_volume_path(&target_path) {
                bail!(
                    "The external drive is not connected: {}",
                    target_path.display()
                );
            }
            fs::create_dir_all(&target_path).with_context(|| {
                format!("External drive path not found: {}", target_path.display())
            })?;
        }
        if !target_path.is_dir() {
            bail!(
                "external drive path is not a directory: {}",
                target_path.display()
            );
        }
        if let Some(i) = existing {
            drives[i].drive_letter = letter;
            drives[i].auto_mount = true;
        } else {
            let name = target_path
                .file_name()
                .and_then(|n| n.to_str())
                .map(nfc_string)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| clean_str.clone());
            drives.push(PersistedExternalDrive {
                id: external_drive_id(&clean_str),
                name,
                host_path: clean_str.clone(),
                drive_letter: letter,
                auto_mount: true,
            });
        }
        Ok(())
    })?;
    sync_all_active_prefixes_external_drives(data_dir);

    let statuses = list_external_drives_status(data_dir);
    statuses
        .into_iter()
        .find(|s| external_path_key(&s.host_path) == key)
        .ok_or_else(|| anyhow::anyhow!("failed to resolve connected external drive status"))
}

pub fn disconnect_external_drive(
    data_dir: &Path,
    target_id_or_path_or_letter: &str,
) -> Result<Vec<ExternalDriveStatus>> {
    let needle = target_id_or_path_or_letter.trim();
    if needle.is_empty() {
        bail!("disconnect target must not be empty");
    }
    let volumes_root = external_volumes_root_dir();
    let discovered = discover_host_external_volumes();
    let removed = update_external_drives(data_dir, |drives| {
        // Resolve a stale request against the original letters. Never move a
        // duplicate mapping out of the way just to disambiguate the request.
        if drives.is_empty() {
            pin_discovered_external_drive_letters(drives, &discovered, &volumes_root);
        }
        let mut matches = drives.iter().enumerate().filter(|(_, item)| {
            if Path::new(needle).is_absolute() {
                return external_path_key(&item.host_path) == external_path_key(needle);
            }
            item.id.eq_ignore_ascii_case(needle)
                || item.name.eq_ignore_ascii_case(needle)
                || external_letter(needle)
                    .is_some_and(|l| Some(l) == external_letter(&item.drive_letter))
        });
        let Some((i, item)) = matches.next() else {
            bail!("external drive not found")
        };
        if matches.next().is_some() {
            bail!("ambiguous external drive, select its path")
        }
        let removed = item.clone();
        if Path::new(&item.host_path).parent() == Some(volumes_root.as_path()) {
            drives[i].auto_mount = false;
        } else {
            drives.remove(i);
        }
        Ok(removed)
    })?;
    let removed_letters: Vec<_> = external_letter(&removed.drive_letter)
        .into_iter()
        .map(|l| l.to_ascii_lowercase())
        .collect();
    let removed_names = vec![removed.name];
    let removed_paths = vec![removed.host_path];

    let instances_dir = data_dir.join("instances");
    if let Ok(entries) = fs::read_dir(&instances_dir) {
        for entry in entries.flatten() {
            let inst_dir = entry.path();
            if !inst_dir.is_dir() {
                continue;
            }
            let rec = read_instance(&inst_dir).ok();
            let prefix_dir = match &rec {
                Some(record) => match resolve_container_prefix_dir(&inst_dir, record) {
                    Ok(path) => path,
                    Err(_) => continue,
                },
                None if !inst_dir.join("instance.json").exists() => inst_dir.join("prefix"),
                None => continue,
            };
            if !prefix_dir.is_dir() {
                continue;
            }
            for ((letter, name), path) in removed_letters
                .iter()
                .zip(&removed_names)
                .zip(&removed_paths)
            {
                // A local mapping owns its letter even when it happens to point
                // to the same shared folder or the volume is offline.
                if rec.as_ref().is_some_and(|record| {
                    record.container_config.drive_mounts.iter().any(|mount| {
                        external_letter(&mount.letter)
                            .is_some_and(|l| l.eq_ignore_ascii_case(letter))
                    })
                }) {
                    continue;
                }
                let target = Path::new(path);
                detach_drive(&prefix_dir, letter, target);
                if let Some(alias) = volume_alias(&prefix_dir, name) {
                    unlink_target(&alias, target);
                }
            }
        }
    }

    sync_all_active_prefixes_external_drives(data_dir);
    Ok(list_external_drives_status(data_dir))
}

#[cfg(unix)]
#[derive(Serialize, Deserialize, PartialEq)]
struct LibraryDrive {
    library_id: String,
    letter: String,
    root: PathBuf,
}

/// Wine may already have given the hosting disk image a letter (x: for
/// the mount, x:: for the device). Preserve that assignment across reconnects
/// without exposing the image to unrelated prefixes or trusting a reused disk number.
#[cfg(unix)]
fn sync_library_drive(
    prefix: &Path,
    active: &HashSet<String>,
) -> Result<Option<(String, PathBuf)>> {
    let Some((id, root)) =
        super::prefix_move::library_image_root(prefix, &external_volumes_root_dir())
    else {
        return Ok(None);
    };
    let Some(instance) = super::prefix_move::library_instance_dir(prefix) else {
        return Ok(None);
    };
    let devices = prefix.join("dosdevices");
    let receipt = instance.join("library-drive.json");
    let saved = crate::instance::read_optional_json_file::<LibraryDrive>(&receipt)?
        .filter(|prev| prev.library_id == id);
    let letter = if let Some(prev) = &saved {
        validate_drive_letter(&prev.letter)?.to_ascii_lowercase()
    } else {
        // An orphan x:: alone can now refer to an entirely different disk.
        let mut candidates = ('d'..='y').filter(|ch| {
            let name = format!("{ch}:");
            !active.contains(&name)
                && devices.join(format!("{ch}::")).is_symlink()
                && fs::read_link(devices.join(name)).is_ok_and(|target| target == root)
        });
        let Some(ch) = candidates.next() else {
            return Ok(None);
        };
        if candidates.next().is_some() {
            return Ok(None);
        }
        ch.to_string()
    };
    let name = format!("{letter}:");
    if active.contains(&name) || (letter == "d" && instance.join("shared/primary-asset").is_dir()) {
        return Ok(None);
    }
    let link = devices.join(&name);
    match fs::read_link(&link) {
        Ok(path) if path == root => {}
        Ok(path) if saved.as_ref().is_some_and(|prev| path == prev.root) => {
            let temp = devices.join(format!(".library-{letter}-{}", std::process::id()));
            std::os::unix::fs::symlink(&root, &temp)?;
            if let Err(error) = fs::rename(&temp, &link) {
                let _ = fs::remove_file(temp);
                return Err(error.into());
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && saved.is_some() => {
            std::os::unix::fs::symlink(&root, &link)?;
        }
        _ => return Ok(None),
    }
    let current = LibraryDrive {
        library_id: id.to_owned(),
        letter: letter.clone(),
        root: root.clone(),
    };
    if saved.as_ref() != Some(&current) {
        crate::instance::write_json_file_atomic(&receipt, &current)?;
    }
    Ok(Some((letter, root)))
}

/// Brings the `<prefix>/dosdevices/<letter>:` links in line with `drive_mounts`,
/// the persisted `external-drives.json` and the drives in `/Volumes`.
pub fn sync_container_drive_mounts(
    prefix_dir: &Path,
    mounts: &[DriveMount],
) -> Result<Vec<String>> {
    let _edit = crate::json_file::lock(&prefix_dir.join("system.reg"))?;
    ensure_prefix_dosdevices_base_links(prefix_dir)?;
    let dosdevices_dir = prefix_dir.join("dosdevices");
    let volumes_bridge_dir = prefix_dir.join("drive_c/Volumes");
    let _ = fs::create_dir_all(&volumes_bridge_dir);

    let mut active_letters = HashSet::new();
    let mut mounted = Vec::new();
    let mut reg_drive_entries: Vec<(String, &str)> = Vec::new();

    for mount in mounts {
        let letter = validate_drive_letter(&mount.letter)?;
        let letter_low = letter.to_ascii_lowercase();
        let link_name = format!("{letter_low}:");
        let link_path = dosdevices_dir.join(&link_name);
        let target_path = PathBuf::from(mount.host_path.trim());
        prepare_mount_target(&target_path, &letter)?;

        #[cfg(unix)]
        ensure_drive_link(&link_path, &target_path, true)
            .with_context(|| format!("failed to map drive {letter}:"))?;
        active_letters.insert(link_name.clone());
        reg_drive_entries.push((letter_low, "hd"));
        mounted.push(format!("{letter}: -> {}", target_path.display()));
    }

    let data_dir_opt = infer_data_dir_from_prefix(prefix_dir);
    let drives = if let Some(ref data_dir) = data_dir_opt {
        pinned_drives(data_dir).unwrap_or_default()
    } else {
        let mut used = HashSet::new();
        for l in &active_letters {
            used.insert(l.trim_end_matches(':').to_ascii_uppercase());
        }
        discover_host_external_volumes()
            .into_iter()
            .filter_map(|(name, path, _, _)| {
                let dl = free_external_drive_letter(&used)?;
                used.insert(dl.trim_end_matches(':').to_string());
                Some(PersistedExternalDrive {
                    id: external_drive_id(&path.to_string_lossy()),
                    name,
                    host_path: path.to_string_lossy().to_string(),
                    drive_letter: dl,
                    auto_mount: true,
                })
            })
            .collect()
    };

    for ext in &drives {
        if !ext.auto_mount {
            continue;
        }
        let Some(letter) = external_letter(&ext.drive_letter) else {
            continue;
        };
        let letter_low = letter.to_ascii_lowercase();
        let link_name = format!("{letter_low}:");
        if active_letters.contains(&link_name) {
            continue;
        }
        let target_path = PathBuf::from(ext.host_path.trim());
        if !target_path.is_dir() {
            continue;
        }
        let link_path = dosdevices_dir.join(&link_name);
        #[cfg(unix)]
        {
            if ensure_drive_link(&link_path, &target_path, false).is_err() {
                // Only reuse an offline drive when its alias confirms the former owner.
                let Ok(old) = fs::read_link(&link_path) else {
                    continue;
                };
                let released = drives.iter().any(|p| {
                    p.drive_letter.is_empty()
                        && p.auto_mount
                        && old == Path::new(&p.host_path)
                        && matches!(old.try_exists(), Ok(false))
                        && volume_alias(prefix_dir, &p.name)
                            .and_then(|a| fs::read_link(a).ok())
                            .as_ref()
                            == Some(&old)
                });
                if !released || ensure_drive_link(&link_path, &target_path, true).is_err() {
                    continue;
                }
            }
            if let Some(alias) = volume_alias(prefix_dir, &ext.name) {
                let _ = ensure_drive_link(&alias, &target_path, false);
            }
        }
        active_letters.insert(link_name);
        reg_drive_entries.push((letter_low, "hd"));
        mounted.push(format!("{letter}: -> {}", target_path.display()));
    }

    #[cfg(unix)]
    if let Some((letter, root)) = sync_library_drive(prefix_dir, &active_letters)? {
        active_letters.insert(format!("{letter}:"));
        mounted.push(format!(
            "{}: -> {}",
            letter.to_ascii_uppercase(),
            root.display()
        ));
        reg_drive_entries.push((letter, "hd"));
    }

    let primary_asset_dir = prefix_dir
        .parent()
        .map(|inst| inst.join("shared/primary-asset"));
    if let Some(ref primary) = primary_asset_dir {
        if !active_letters.contains("d:")
            && (primary.is_dir() || dosdevices_dir.join("d:").exists())
        {
            reg_drive_entries.push(("d".to_string(), "hd"));
        }
    }

    upsert_wine_drives_registry_entries(prefix_dir, &reg_drive_entries);

    // Only an explicit removal can identify the prior target. Unrelated
    // links may belong to Wine, another tool or an offline drive.
    Ok(mounted)
}

pub fn is_external_volume_path(path: &Path) -> bool {
    let volumes_root = external_volumes_root_dir();
    if let Ok(rel) = path.strip_prefix(&volumes_root) {
        if let Some(first_comp) = rel.components().next() {
            let vol_name = nfc_string(&first_comp.as_os_str().to_string_lossy());
            return !is_excluded_system_or_dmg_volume_name(&vol_name);
        }
    }
    false
}

pub fn extract_external_volume_root(raw_path: &str) -> Option<(String, PathBuf)> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return None;
    }
    let path = PathBuf::from(trimmed);
    let volumes_root = external_volumes_root_dir();
    if let Ok(rel) = path.strip_prefix(&volumes_root) {
        if let Some(first_comp) = rel.components().next() {
            let vol_name = nfc_string(&first_comp.as_os_str().to_string_lossy());
            if !is_excluded_system_or_dmg_volume_name(&vol_name) {
                return Some((vol_name.clone(), volumes_root.join(&vol_name)));
            }
        }
    }
    None
}

// Only the selected, installed program can make its old installer optional.
// A portable source folder, a mapped drive or a linked asset is still required.
fn installed_executable(inst_dir: &Path, selected: Option<&str>) -> bool {
    let Some(store) = read_registrations(inst_dir).ok().flatten() else {
        return false;
    };
    let id = selected.unwrap_or(&store.primary_registration_id);
    let Some(reg) = store.registrations.iter().find(|r| r.id == id) else {
        return false;
    };
    let Ok(record) = read_instance(inst_dir) else {
        return false;
    };
    let Ok(prefix) = resolve_container_prefix_dir(inst_dir, &record) else {
        return false;
    };
    let path = reg.path.replace('\\', "/");
    if !path.to_ascii_lowercase().ends_with(".exe") {
        return false;
    }
    let drive = prefix.join("drive_c");
    let host = if path.get(..3).is_some_and(|s| s.eq_ignore_ascii_case("c:/")) {
        super::prefix::windows_drive_host_path(&drive, &path[3..])
    } else {
        PathBuf::from(path)
    };
    host.is_file()
        && matches!((host.canonicalize(), drive.canonicalize()),
        (Ok(file), Ok(root)) if file.starts_with(&root))
}

pub(super) fn check_launch_drives(
    inst_dir: &Path,
    selected: Option<&str>,
    utility: bool,
) -> Result<()> {
    let mut installed = None;
    let mut needed_source = |path: &str| {
        !matches!(
            path.rsplit('.')
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase()
                .as_str(),
            "exe" | "msi" | "msix" | "msu"
        ) || utility
            || !*installed.get_or_insert_with(|| installed_executable(inst_dir, selected))
    };
    let mut candidate_raw_paths = Vec::new();
    if let Ok(raw_src) = fs::read_to_string(inst_dir.join("source-folder.txt")) {
        let t = raw_src.trim().to_string();
        if !t.is_empty() {
            candidate_raw_paths.push(t);
        }
    }
    if let Ok(raw_onb) = fs::read_to_string(inst_dir.join("onboarding.json")) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw_onb) {
            for ptr in [
                "/primary_asset/source_path",
                "/plan_snapshot/primary_asset/source_path",
                "/sourceFolderPath",
                "/source_folder",
            ] {
                if let Some(s) = val.pointer(ptr).and_then(|v| v.as_str()) {
                    let t = s.trim().to_string();
                    if !t.is_empty() && (!ptr.ends_with("/source_path") || needed_source(&t)) {
                        candidate_raw_paths.push(t);
                    }
                }
            }
        }
    }
    if let Ok(rec) = read_instance(inst_dir) {
        if let Some(inst_path) = rec.installer_path {
            let t = inst_path.trim().to_string();
            if !t.is_empty() && needed_source(&t) {
                candidate_raw_paths.push(t);
            }
        }
        // A drive letter mapped onto an external volume (a Steam library on
        // D:, say) needs that volume as much as the install source does.
        for mount in &rec.container_config.drive_mounts {
            candidate_raw_paths.push(mount.host_path.trim().to_string());
        }
    }

    for raw in candidate_raw_paths {
        if let Some((vol_name, vol_root)) = extract_external_volume_root(&raw) {
            if !vol_root.is_dir() {
                bail!(
                    "The external drive (/Volumes/{vol_name}) is not connected. Connect it and try again."
                );
            }
        }
    }

    // Links inside `shared/primary-asset` can point to a drive as well.
    let primary_dir = inst_dir.join("shared/primary-asset");
    if let Ok(entries) = fs::read_dir(&primary_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Ok(target) = fs::read_link(&p) {
                if let Some((vol_name, vol_root)) =
                    extract_external_volume_root(&target.to_string_lossy())
                {
                    if !vol_root.is_dir() {
                        bail!(
                            "The external drive (/Volumes/{vol_name}) is not connected. Connect it and try again."
                        );
                    }
                }
            }
        }
    }

    Ok(())
}

pub(super) fn link_dosdevices_d_to_game_dir(prefix_dir: &Path, game_dir: &Path) {
    if ensure_prefix_dosdevices_base_links(prefix_dir).is_err() {
        return;
    }
    #[cfg(unix)]
    {
        let dosdevices_dir = prefix_dir.join("dosdevices");
        let link_d = dosdevices_dir.join("d:");
        if ensure_drive_link(&link_d, game_dir, true).is_err() {
            return;
        }
        for name in ["d::", "D:", "D::"] {
            let path = dosdevices_dir.join(name);
            if let Ok(old) = fs::read_link(&path) {
                if name != "D:" || old != game_dir {
                    let _ = fs::remove_file(path);
                }
            }
        }
    }
}

fn prepare_mount_target(target_path: &Path, letter: &str) -> Result<()> {
    if target_path.as_os_str().is_empty() {
        bail!("drive mount {letter}: host_path must not be empty");
    }
    // Never create the folder of a volume that is not mounted: it would fail
    // or put a stray folder on the startup disk where the volume belongs.
    if let Some((vol_name, vol_root)) =
        extract_external_volume_root(target_path.to_string_lossy().as_ref())
    {
        if !vol_root.is_dir() {
            bail!(
                "The external drive (/Volumes/{vol_name}) is not connected. Connect it and try again."
            );
        }
    }
    fs::create_dir_all(target_path).with_context(|| {
        format!(
            "failed to ensure host directory {} for drive {letter}:",
            target_path.display()
        )
    })?;
    Ok(())
}

// An explicit edit touches only this letter. Discovery and automatic mounts
// are separate operations and must not run midway through a manual edit.
pub(super) fn commit_drive_edit(
    inst: &Path,
    record: &InstanceRecord,
    letter: &str,
    old: Option<&Path>,
    new: Option<&Path>,
) -> Result<Vec<String>> {
    let prefix = resolve_container_prefix_dir(inst, record)?;
    let _session = metal_instance_control::snapshot_guard(inst, &prefix, false)?;
    let registry = prefix.join("system.reg");
    let _edit = crate::json_file::lock(&registry)?;
    let devices = prefix.join("dosdevices");
    fs::create_dir_all(&devices)?;
    if !plain_directory(&devices) {
        bail!("Invalid drive directory")
    }
    let path = inst.join("instance.json");
    let original = fs::read(&path)?;
    let mut document: serde_json::Value = serde_json::from_slice(&original)?;
    document["container_config"]["drive_mounts"] = json!(record.container_config.drive_mounts);
    document["updated_at"] = json!(record.updated_at);
    let pending =
        crate::json_file::PendingFile::prepare(&path, &serde_json::to_vec_pretty(&document)?)?;
    apply_drive_change(&prefix, &letter.to_ascii_lowercase(), old, new, || {
        if fs::read(&path)? != original {
            bail!("Environment changed during drive edit")
        }
        pending.publish()
    })?;
    Ok(record
        .container_config
        .drive_mounts
        .iter()
        .filter(|m| {
            let link = devices.join(format!("{}:", m.letter.to_ascii_lowercase()));
            fs::read_link(link).is_ok_and(|p| p == Path::new(m.host_path.trim()))
        })
        .map(|m| format!("{}: -> {}", m.letter, m.host_path))
        .collect())
}

fn link_target(path: &Path) -> Result<Option<PathBuf>> {
    match fs::read_link(path) {
        Ok(dest) => Ok(Some(dest)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn change_link(link: &Path, expected: Option<&Path>, new: Option<&Path>) -> Result<()> {
    if link_target(link)?.as_deref() != expected {
        bail!("Drive mapping changed")
    }
    if new != expected {
        if let Some(dest) = new {
            ensure_drive_link(link, dest, true)?;
        } else if let Some(target) = expected {
            if !unlink_target(link, target) {
                bail!("Could not remove drive mapping")
            }
        }
    }
    Ok(())
}

fn read_registry(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(content) => Ok(Some(content)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn apply_drive_change(
    prefix: &Path,
    letter: &str,
    old: Option<&Path>,
    new: Option<&Path>,
    publish: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let link = prefix.join("dosdevices").join(format!("{letter}:"));
    let previous = link_target(&link)?;
    let before = previous.as_deref();
    if before.is_some() && before != old && before != new {
        bail!("Drive {letter}: is already mapped")
    }
    if old.is_none() && new.is_none() {
        return publish();
    }
    let registry = prefix.join("system.reg");
    let prior = read_registry(&registry)?;
    let content = if new.is_some() {
        with_drive_types(
            prior.clone().unwrap_or_else(|| {
                "WINE REGISTRY Version 2\n;; All keys relative to \\\\Machine\n\n".into()
            }),
            &[(letter.to_owned(), "hd")],
        )
    } else {
        without_drive_type(prior.as_deref().unwrap_or_default(), letter)
    };
    let staged = if content != prior.as_deref().unwrap_or_default() {
        Some(crate::json_file::PendingFile::prepare(
            &registry,
            content.as_bytes(),
        )?)
    } else {
        None
    };
    if let Some(target) = new {
        prepare_mount_target(target, letter)?;
    }
    change_link(&link, before, new)?;
    let mut changed = false;
    let result = (|| {
        if read_registry(&registry)? != prior {
            bail!("Drive registry changed")
        }
        if let Some(pending) = staged {
            pending.publish()?;
            changed = true;
        }
        publish()
    })();
    if let Err(err) = result {
        let restore_link = change_link(&link, new, before);
        if changed {
            if read_registry(&registry)?.as_ref() != Some(&content) {
                bail!("{err}: registry changed during rollback")
            }
            match prior {
                Some(data) => replace_drive_file(&registry, data.as_bytes())?,
                None => fs::remove_file(&registry)?,
            }
        }
        restore_link.context("Could not restore drive link")?;
        return Err(err);
    }
    Ok(())
}
