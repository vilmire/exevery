use super::*;

use super::launcher_library::call;

pub(crate) fn library_directories(kind: &str) -> Vec<String> {
    call("directories", kind)
}

#[derive(Deserialize)]
pub(crate) struct SnapshotRules {
    pub reason: String,
    pub marker: String,
    pub marker_reason: String,
    pub folder: String,
    pub skip: String,
    pub submarker: String,
    pub subreason: String,
}
pub(crate) fn library_snapshot_rules() -> SnapshotRules {
    super::launcher_library::decode("snapshot_rules", ())
}

pub(super) fn push_library_candidates(candidates: &mut Vec<PathBuf>, root: &Path) {
    for rel in library_directories("candidates") {
        candidates.push(root.join(rel));
    }
    if root
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| call("common_name", n))
    {
        candidates.push(root.to_path_buf());
    }
    if let Some(parent) = root.parent() {
        if parent
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| call("common_name", n))
        {
            candidates.push(parent.to_path_buf());
        }
    }
}

pub(crate) fn library_index_paths(raw: &str, content: bool) -> Vec<String> {
    call("index_paths", (raw, content))
}

pub(crate) fn library_content_dirs(prefix_dir: &Path) -> Vec<PathBuf> {
    let mut dirs = BTreeSet::new();
    for index in library_directories("indexes") {
        let Ok(raw) = fs::read_to_string(prefix_dir.join(index)) else {
            continue;
        };
        for content in library_index_paths(&raw, true) {
            dirs.extend(map_win_path_in_prefix(prefix_dir, &content));
        }
    }
    dirs.into_iter().filter(|dir| dir.is_dir()).collect()
}

pub fn library_game_dirs(prefix_dir: &Path) -> Vec<PathBuf> {
    let mut candidates: Vec<_> = library_directories("installed")
        .iter()
        .map(|p| prefix_dir.join(p))
        .collect();
    let dosdevices_dir = prefix_dir.join("dosdevices");
    if let Ok(entries) = fs::read_dir(&dosdevices_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name.len() == 2 && name.ends_with(':') && name != "c:" && name != "z:" {
                if let Ok(target) = fs::read_link(entry.path()) {
                    let resolved = if target.is_absolute() {
                        target
                    } else {
                        dosdevices_dir.join(target)
                    };
                    push_library_candidates(&mut candidates, &resolved);
                }
            }
        }
    }

    for index in library_directories("indexes") {
        let index_path = prefix_dir.join(index);
        if let Ok(raw) = fs::read_to_string(&index_path) {
            for path in library_index_paths(&raw, false) {
                if let Some(mapped) = map_win_path_in_prefix(prefix_dir, &path) {
                    push_library_candidates(&mut candidates, &mapped);
                }
            }
        }
    }

    if let Some(inst_dir) = infer_instance_dir_from_prefix(prefix_dir) {
        if let Some(recipe) = read_compatibility_recipe(&inst_dir) {
            if let Some(wdir) = recipe
                .working_dir
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                push_library_candidates(&mut candidates, Path::new(wdir));
            }
        }
        if let Ok(Some(reg_store)) = read_registrations(&inst_dir) {
            for reg in &reg_store.registrations {
                let norm = reg.path.replace('\\', "/");
                if let Some(root) = call::<Option<String>>("common_root", norm) {
                    let common_prefix = root.as_str();
                    if Path::new(common_prefix).is_absolute() {
                        candidates.push(PathBuf::from(common_prefix));
                    } else if let Some(mapped) = map_win_path_in_prefix(prefix_dir, common_prefix) {
                        candidates.push(mapped);
                    }
                }
            }
        }
    }

    let volumes_root = external_volumes_root_dir();
    if let Ok(entries) = fs::read_dir(&volumes_root) {
        for entry in entries.flatten() {
            let vol_name = nfc_string(&entry.file_name().to_string_lossy());
            if is_excluded_system_or_dmg_volume_name(&vol_name) {
                continue;
            }
            let vol_path = entry.path();
            if vol_path.is_dir() {
                push_library_candidates(&mut candidates, &vol_path);
                if let Ok(sub_entries) = fs::read_dir(&vol_path) {
                    for sub_entry in sub_entries.flatten() {
                        let sub_name = sub_entry.file_name().to_string_lossy().to_string();
                        if sub_name.starts_with('.') {
                            continue;
                        }
                        let sub_path = sub_entry.path();
                        if sub_path.is_dir() {
                            candidates.extend(
                                library_directories("nested")
                                    .iter()
                                    .map(|rel| sub_path.join(rel)),
                            );
                        }
                    }
                }
            }
        }
    }

    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for dir in candidates {
        if dir.is_dir() {
            let canon = fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
            if seen.insert(canon) {
                out.push(dir);
            }
        }
    }
    out
}
