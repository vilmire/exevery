use super::{SIZE_CACHE_TTL_SECONDS, SizeCache, SizeKind, unix_now};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Serialize)]
pub struct StorageLocations {
    locations: Vec<StorageLocation>,
}

#[derive(Debug, Serialize)]
struct StorageLocation {
    category: &'static str,
    path: PathBuf,
    mount_path: PathBuf,
    bytes: Option<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    image_volumes: Vec<StorageImageVolume>,
}

#[derive(Debug, Serialize)]
struct StorageImageVolume {
    mount_path: PathBuf,
    total_bytes: u64,
    free_bytes: u64,
}

pub fn collect_storage_locations(
    data_dir: &Path,
    runtime_cache_dir: &Path,
    app_bundle: Option<&Path>,
    image_mounts: &[PathBuf],
    refresh: bool,
) -> StorageLocations {
    let mut candidates = BTreeMap::new();
    add_location(&mut candidates, runtime_cache_dir, "runtime");
    if let Some(bundle) = app_bundle {
        add_location(&mut candidates, bundle, "app");
    }
    for (dir, category) in [
        ("instances", "environments"),
        ("envs", "environments"),
        ("portable-singles", "environments"),
        ("dotnet-base", "windows"),
        ("redist", "windows"),
        ("logs", "app-data"),
        ("cache", "cache"),
        ("runtime-v2-sessions", "app-data"),
    ] {
        add_location(&mut candidates, &data_dir.join(dir), category);
    }
    add_registered_libraries(data_dir, &mut candidates);
    if let Ok(entries) = fs::read_dir(data_dir.join("instances")) {
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            let instance_dir = entry.path();
            let Ok(record) = crate::instance::read_instance(&instance_dir) else {
                continue;
            };
            let prefix = crate::container::engine_prefix_dir(&instance_dir, &record);
            add_location(&mut candidates, &prefix, "environments");
            for game in
                crate::container::registered_game_storage_dirs(&instance_dir, &prefix, &record)
            {
                add_location(&mut candidates, &game, "games");
            }
        }
    }

    // This cache is independent of the frequently polled metrics report.
    let mut sizes = SizeCache::load_path(
        data_dir.join("cache").join("storage-locations-v1.json"),
        unix_now(),
        if refresh { 0 } else { SIZE_CACHE_TTL_SECONDS },
    );
    let mut locations: Vec<StorageLocation> = Vec::new();
    // Canonical paths remove aliases before this pass. Paths sort with the
    // parent before any descendant.
    for (path, category) in candidates {
        let Some(mount_path) = volume_mount_path(&path) else {
            continue;
        };
        if path == mount_path || path == Path::new("/") {
            continue;
        }
        if locations
            .iter()
            .any(|row| row.mount_path == mount_path && path.starts_with(&row.path))
        {
            continue;
        }
        let bytes = sizes.size(&path, SizeKind::VolumePrivate).ok();
        locations.push(StorageLocation {
            category,
            path,
            mount_path,
            bytes,
            image_volumes: Vec::new(),
        });
    }
    let tracked_mounts: std::collections::BTreeSet<_> = locations
        .iter()
        .map(|location| location.mount_path.clone())
        .collect();
    let mut images: BTreeMap<PathBuf, Vec<StorageImageVolume>> = BTreeMap::new();
    for image in image_mounts.chunks_exact(2) {
        let [mount, backing] = image else { continue };
        if !tracked_mounts.contains(mount) {
            continue;
        }
        let Ok(path) = fs::canonicalize(backing) else {
            continue;
        };
        if let Some(volume) = mounted_image_volume(mount) {
            images.entry(path).or_default().push(volume);
        }
    }
    for (path, image_volumes) in images {
        let Some(mount_path) = volume_mount_path(&path) else {
            continue;
        };
        if image_volumes
            .iter()
            .any(|volume| volume.mount_path == mount_path)
            || locations
                .iter()
                .any(|row| row.mount_path == mount_path && path.starts_with(&row.path))
        {
            continue;
        }
        locations.push(StorageLocation {
            category: "disk-image",
            bytes: sizes.size(&path, SizeKind::VolumePrivate).ok(),
            path,
            mount_path,
            image_volumes,
        });
    }
    if data_dir.is_dir() {
        let _ = sizes.save();
    }
    locations.sort_by(|a, b| b.bytes.cmp(&a.bytes).then(a.path.cmp(&b.path)));
    StorageLocations { locations }
}

fn add_registered_libraries(data_dir: &Path, candidates: &mut BTreeMap<PathBuf, &'static str>) {
    let Ok(entries) = fs::read_dir(data_dir.join("prefix-libraries")) else {
        return;
    };
    for entry in entries.flatten() {
        let folder = entry.path().join("library");
        let expected_id = entry.file_name();
        let marker = folder.join(".exevery-library.json");
        // Check the marker before counting a folder through the saved library alias.
        if !fs::symlink_metadata(&marker)
            .is_ok_and(|metadata| metadata.is_file() && metadata.len() <= 4096)
        {
            continue;
        }
        let Ok(raw) = fs::read(&marker) else { continue };
        let Ok(value) = serde_json::from_slice::<serde_json::Value>(&raw) else {
            continue;
        };
        if value["schemaVersion"].as_u64() == Some(1)
            && value["id"].as_str().is_some_and(|id| {
                expected_id
                    .to_str()
                    .is_some_and(|expected| id.eq_ignore_ascii_case(expected))
            })
        {
            add_location(candidates, &folder, "environments");
        }
    }
}

fn add_location(
    candidates: &mut BTreeMap<PathBuf, &'static str>,
    path: &Path,
    category: &'static str,
) {
    if let Ok(path) = fs::canonicalize(path) {
        if path.is_dir() {
            candidates.entry(path).or_insert(category);
        }
    }
}

#[cfg(target_os = "macos")]
fn mounted_image_volume(path: &Path) -> Option<StorageImageVolume> {
    let (mount_path, total_bytes, free_bytes) = volume_info(path)?;
    if mount_path != path || total_bytes == 0 {
        return None;
    }
    Some(StorageImageVolume {
        mount_path,
        total_bytes,
        free_bytes,
    })
}

#[cfg(not(target_os = "macos"))]
fn mounted_image_volume(_path: &Path) -> Option<StorageImageVolume> {
    None
}

#[cfg(target_os = "macos")]
fn volume_mount_path(path: &Path) -> Option<PathBuf> {
    volume_info(path).map(|(mount_path, _, _)| mount_path)
}

#[cfg(target_os = "macos")]
fn volume_info(path: &Path) -> Option<(PathBuf, u64, u64)> {
    use std::{
        ffi::{CStr, CString, OsStr},
        os::unix::ffi::OsStrExt,
    };
    let path = CString::new(path.as_os_str().as_bytes()).ok()?;
    // statfs initializes the output on success.
    let mut stats = std::mem::MaybeUninit::uninit();
    if unsafe { libc::statfs(path.as_ptr(), stats.as_mut_ptr()) } != 0 {
        return None;
    }
    let stats = unsafe { stats.assume_init() };
    let mount = unsafe { CStr::from_ptr(stats.f_mntonname.as_ptr()) };
    let block_bytes = u64::from(stats.f_bsize);
    let total = stats.f_blocks.checked_mul(block_bytes)?;
    let free = stats.f_bfree.min(stats.f_blocks) * block_bytes;
    Some((
        PathBuf::from(OsStr::from_bytes(mount.to_bytes())),
        total,
        free,
    ))
}

#[cfg(not(target_os = "macos"))]
fn volume_mount_path(_path: &Path) -> Option<PathBuf> {
    Some(PathBuf::from("/"))
}
