use super::*;

pub(super) fn directory_has_sibling_game_data(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let fname = nfc_lower(path.file_name().and_then(|n| n.to_str()).unwrap_or(""));
        if fname.is_empty() || fname.starts_with('.') {
            continue;
        }
        if fname == "ddraw.dll" || fname == "ddraw.ini" {
            continue;
        }
        if path.is_dir() {
            if matches!(
                fname.as_str(),
                "errors" | "logs" | "log" | "temp" | "tmp" | "crash" | "crashes"
            ) {
                continue;
            }
            return true;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(
            ext.as_str(),
            "exe" | "msi" | "dmg" | "zip" | "7z" | "rar" | "err" | "log" | "dmp"
        ) {
            return true;
        }
    }
    false
}

pub(super) fn copy_game_folder_contents_writable(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(dst) {
            let mut perms = meta.permissions();
            perms.set_mode(perms.mode() | 0o700);
            let _ = fs::set_permissions(dst, perms);
        }
    }
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let fname = entry.file_name();
        let fname_str = nfc_string(&fname.to_string_lossy());
        let fname_low = nfc_lower(&fname_str);
        if fname_str == ".DS_Store"
            || fname_str == ".exevery-ddraw-staged"
            || matches!(
                fname_low.as_str(),
                "errors" | "logs" | "log" | "temp" | "tmp" | "crash" | "crashes"
            )
        {
            continue;
        }
        let src_path = entry.path();
        let dst_path = find_file_case_or_nfc_insensitive(dst, &fname_str)
            .unwrap_or_else(|| dst.join(&fname_str));
        let ftype = entry.file_type()?;
        if ftype.is_dir() {
            copy_game_folder_contents_writable(&src_path, &dst_path)?;
        } else if ftype.is_file() {
            let src_len = entry.metadata().map(|m| m.len()).unwrap_or(0);
            let dst_len = fs::metadata(&dst_path).map(|m| m.len()).unwrap_or(0);
            if src_len == 0 && dst_path.is_file() && dst_len > 0 {
                continue;
            }
            #[cfg(unix)]
            chmod_user_writable_if_regular_file(&dst_path, 0o600);
            let _ = clone_or_copy_file(&src_path, &dst_path);
            #[cfg(unix)]
            if !fs::symlink_metadata(&dst_path)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false)
            {
                use std::os::unix::fs::PermissionsExt;
                if let Ok(meta) = fs::metadata(&dst_path) {
                    let mut perms = meta.permissions();
                    perms.set_mode(perms.mode() | 0o600);
                    let _ = fs::set_permissions(&dst_path, perms);
                }
            }
        }
    }
    Ok(())
}

/// Whether `dst` (`shared/primary-asset`) must be synced from `src` (the source
/// folder): an entry of `src` is missing in `dst` (`Errors/`, `Logs/`,
/// `.DS_Store`, `ddraw.dll` and `ddraw.ini` aside), a staged file is empty while
/// its source is not, or a staged `.exe` is a stub while its source is not.
pub(super) fn portable_asset_dir_needs_sync(src: &Path, dst: &Path) -> bool {
    if !src.is_dir() {
        return false;
    }
    if !dst.is_dir() {
        return true;
    }
    let Ok(entries) = fs::read_dir(src) else {
        return false;
    };
    for entry in entries.flatten() {
        let fname_str = nfc_string(&entry.file_name().to_string_lossy());
        let fname_low = nfc_lower(&fname_str);
        if fname_str.is_empty()
            || fname_str.starts_with('.')
            || fname_low == "ddraw.dll"
            || fname_low == "ddraw.ini"
            || matches!(
                fname_low.as_str(),
                "errors" | "logs" | "log" | "temp" | "tmp" | "crash" | "crashes"
            )
        {
            continue;
        }
        let src_path = entry.path();
        let Some(dst_path) = find_file_case_or_nfc_insensitive(dst, &fname_str) else {
            return true;
        };
        if src_path.is_dir() {
            if !dst_path.is_dir() || portable_asset_dir_needs_sync(&src_path, &dst_path) {
                return true;
            }
        } else if src_path.is_file() {
            let src_len = fs::metadata(&src_path).map(|m| m.len()).unwrap_or(0);
            let dst_len = fs::metadata(&dst_path).map(|m| m.len()).unwrap_or(0);
            if src_len > 0 && dst_len == 0 {
                return true;
            }
            if fname_low.ends_with(".exe")
                && !is_generic_autorun_stub_exe(&src_path)
                && is_generic_autorun_stub_exe(&dst_path)
            {
                return true;
            }
        }
    }
    false
}

/// Removes from `primary_dir` the `.exe` files that are not the game's: empty
/// ones, unreferenced byte-identical duplicates and, when `src_dir` is known,
/// those it lacks that are not child programs extracted from one of its own.
pub fn prune_fabricated_exes_in_primary_dir(
    src_dir_opt: Option<&Path>,
    primary_dir: &Path,
    display_name: &str,
    onboarding_display_name: Option<&str>,
) {
    if !primary_dir.is_dir() {
        return;
    }
    if let Some(src_dir) = src_dir_opt.filter(|d| d.is_dir() && *d != primary_dir) {
        let mut allowed_exes_lower: Vec<String> = Vec::new();
        let src_has_non_penalized = directory_has_non_penalized_game_exe(src_dir);
        if let Ok(entries) = fs::read_dir(src_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file()
                    && p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
                {
                    let len = p.metadata().map(|m| m.len()).unwrap_or(0);
                    if len == 0 {
                        continue;
                    }
                    if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                        let nlow = nfc_lower(name);
                        allowed_exes_lower.push(nlow.clone());
                        if !src_has_non_penalized || exe_candidate_penalty_tier(&nlow) == 0 {
                            for child in extract_embedded_pe_child_exe_names(&p) {
                                let clow = nfc_lower(&child);
                                if !allowed_exes_lower.contains(&clow) {
                                    allowed_exes_lower.push(clow);
                                }
                            }
                        }
                    }
                }
            }
        }
        if !allowed_exes_lower.is_empty() {
            if let Ok(dst_entries) = fs::read_dir(primary_dir) {
                for entry in dst_entries.flatten() {
                    let p = entry.path();
                    if p.is_file()
                        && p.extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
                    {
                        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
                            continue;
                        };
                        let nlow = nfc_lower(name);
                        let dst_len = p.metadata().map(|m| m.len()).unwrap_or(0);
                        if nlow != "primary-installer.exe"
                            && (!allowed_exes_lower.contains(&nlow) || dst_len == 0)
                        {
                            let _ = fs::remove_file(&p);
                        }
                    }
                }
            }
        }
    }

    // Without a source folder, empty .exe files still go when a real one is there.
    let mut non_empty_exe_count = 0usize;
    let mut zero_byte_exes: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = fs::read_dir(primary_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            {
                let len = p.metadata().map(|m| m.len()).unwrap_or(0);
                if len > 0 {
                    non_empty_exe_count += 1;
                } else {
                    zero_byte_exes.push(p);
                }
            }
        }
    }
    if non_empty_exe_count > 0 {
        for zpath in zero_byte_exes {
            let _ = fs::remove_file(zpath);
        }
    }

    // So do byte-identical duplicates of the program that matches the container's
    // display name, unless they are its embedded child programs.
    let mut exes: Vec<(PathBuf, String, Option<(u64, Vec<u8>)>)> = Vec::new();
    if let Ok(entries) = fs::read_dir(primary_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            {
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    let name_nfc = nfc_string(name);
                    let sig = read_file_sig(&p);
                    exes.push((p, name_nfc, sig));
                }
            }
        }
    }
    if exes.len() >= 2 {
        let dn_low = nfc_lower(display_name.trim());
        let ob_low = onboarding_display_name
            .map(|s| nfc_lower(s.trim()))
            .unwrap_or_default();
        let canonical = exes.iter().find(|(_, name, sig)| {
            sig.is_some() && {
                let nlow = nfc_lower(name);
                let stem = nlow.strip_suffix(".exe").unwrap_or(&nlow);
                (!dn_low.is_empty() && (dn_low == nlow || dn_low == stem || dn_low.contains(stem)))
                    || (!ob_low.is_empty()
                        && (ob_low == nlow || ob_low == stem || ob_low.contains(stem)))
            }
        });
        if let Some((canon_path, canon_name, Some(canon_sig))) = canonical.cloned() {
            let embedded: Vec<String> = extract_embedded_pe_child_exe_names(&canon_path)
                .into_iter()
                .map(|s| nfc_lower(&s))
                .collect();
            for (other_path, other_name, other_sig) in exes {
                if other_path == canon_path || other_name.eq_ignore_ascii_case(&canon_name) {
                    continue;
                }
                if other_sig.as_ref() == Some(&canon_sig) {
                    let olow = nfc_lower(&other_name);
                    if !embedded.contains(&olow) {
                        let _ = fs::remove_file(&other_path);
                    }
                }
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SourceFolderComparison {
    pub in_sync: bool,
    pub healed_files_count: usize,
    pub missing_in_container: Vec<String>,
    pub size_mismatches: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SynchronizedEntrypoint {
    pub relative_exe: String,
    pub primary_asset_path: String,
    pub launch_command: String,
    pub guest_exe_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_folder_path: Option<String>,
}

pub fn resolve_instance_source_folder(inst_dir: &Path) -> Option<PathBuf> {
    if crate::known_folders::instance_is_private(inst_dir) {
        return None;
    }
    let primary_dir = inst_dir.join("shared/primary-asset");
    let check_candidate = |raw: &str| -> Option<PathBuf> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        let p = PathBuf::from(trimmed);
        let dir_cand = if p.is_dir() {
            Some(p)
        } else if p.is_file() {
            p.parent().map(Path::to_path_buf)
        } else {
            None
        }?;
        if dir_cand.is_dir() && dir_cand != primary_dir && !dir_cand.starts_with(inst_dir) {
            Some(dir_cand)
        } else {
            None
        }
    };

    if let Ok(raw_src) = fs::read_to_string(inst_dir.join("source-folder.txt")) {
        if let Some(d) = check_candidate(&raw_src) {
            return Some(d);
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
                    if let Some(d) = check_candidate(s) {
                        return Some(d);
                    }
                }
            }
        }
    }
    if let Ok(rec) = read_instance(inst_dir) {
        if let Some(ref inst_path) = rec.installer_path {
            if let Some(d) = check_candidate(inst_path) {
                if !is_common_loose_search_root(&d) && directory_has_sibling_game_data(&d) {
                    return Some(d);
                }
            }
        }
    }
    None
}

pub(super) fn heal_and_compare_portable_tree(
    src_root: &Path,
    src_cur: &Path,
    dst_cur: &Path,
    comp: &mut SourceFolderComparison,
) {
    let _ = fs::create_dir_all(dst_cur);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(dst_cur) {
            let mut perms = meta.permissions();
            perms.set_mode(perms.mode() | 0o755);
            let _ = fs::set_permissions(dst_cur, perms);
        }
    }
    let Ok(entries) = fs::read_dir(src_cur) else {
        return;
    };
    for entry in entries.flatten() {
        let fname = entry.file_name();
        let fname_str = nfc_string(&fname.to_string_lossy());
        let fname_low = nfc_lower(&fname_str);
        if fname_str.is_empty()
            || fname_str == ".DS_Store"
            || fname_str == ".exevery-ddraw-staged"
            || matches!(
                fname_low.as_str(),
                "errors" | "logs" | "log" | "temp" | "tmp" | "crash" | "crashes"
            )
        {
            continue;
        }
        let src_path = entry.path();
        let dst_path = find_file_case_or_nfc_insensitive(dst_cur, &fname_str)
            .unwrap_or_else(|| dst_cur.join(&fname_str));
        let Ok(ftype) = entry.file_type() else {
            continue;
        };
        if ftype.is_dir() {
            heal_and_compare_portable_tree(src_root, &src_path, &dst_path, comp);
        } else if ftype.is_file() {
            let src_len = entry.metadata().map(|m| m.len()).unwrap_or(0);
            if fname_low.ends_with(".exe") && src_len == 0 {
                continue;
            }
            let dst_exists = dst_path.is_file();
            let dst_len = if dst_exists {
                fs::metadata(&dst_path).map(|m| m.len()).unwrap_or(0)
            } else {
                0
            };
            let is_exe_or_dll = fname_low.ends_with(".exe")
                || fname_low.ends_with(".dll")
                || fname_low.ends_with(".bat")
                || fname_low.ends_with(".cmd");
            let needs_heal = !dst_exists
                || (src_len > 0 && dst_len == 0)
                || (fname_low.ends_with(".exe")
                    && !is_generic_autorun_stub_exe(&src_path)
                    && is_generic_autorun_stub_exe(&dst_path));

            if needs_heal {
                #[cfg(unix)]
                if dst_exists
                    && fs::symlink_metadata(&dst_path)
                        .map(|m| m.file_type().is_symlink())
                        .unwrap_or(false)
                {
                    let _ = fs::remove_file(&dst_path);
                } else {
                    #[cfg(unix)]
                    chmod_user_writable_if_regular_file(&dst_path, 0o600);
                }
                if clone_or_copy_file(&src_path, &dst_path).is_ok() {
                    comp.healed_files_count += 1;
                }
                #[cfg(unix)]
                if !fs::symlink_metadata(&dst_path)
                    .map(|m| m.file_type().is_symlink())
                    .unwrap_or(false)
                {
                    use std::os::unix::fs::PermissionsExt;
                    if let Ok(meta) = fs::metadata(&dst_path) {
                        let mut perms = meta.permissions();
                        let target_mode = if is_exe_or_dll { 0o755 } else { 0o644 };
                        perms.set_mode(perms.mode() | target_mode);
                        let _ = fs::set_permissions(&dst_path, perms);
                    }
                }
            } else if dst_exists
                && !fs::symlink_metadata(&dst_path)
                    .map(|m| m.file_type().is_symlink())
                    .unwrap_or(false)
            {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if let Ok(meta) = fs::metadata(&dst_path) {
                        let mut perms = meta.permissions();
                        let mode = perms.mode();
                        if mode & 0o200 == 0 {
                            let target_mode = if is_exe_or_dll { 0o755 } else { 0o644 };
                            perms.set_mode(mode | target_mode);
                            let _ = fs::set_permissions(&dst_path, perms);
                        }
                    }
                }
            }

            let rel_str = src_path
                .strip_prefix(src_root)
                .map(|r| nfc_string(&r.to_string_lossy().replace('\\', "/")))
                .unwrap_or_else(|_| fname_str.clone());
            if !dst_path.is_file() {
                comp.missing_in_container.push(rel_str);
            } else if fname_low != "ddraw.dll" && fname_low != "ddraw.ini" {
                let after_len = fs::metadata(&dst_path).map(|m| m.len()).unwrap_or(0);
                let is_save_dir = rel_str.to_ascii_lowercase().starts_with("savedata/")
                    || rel_str.to_ascii_lowercase().starts_with("save/");
                if (src_len > 0 && after_len == 0) || (!is_save_dir && after_len != src_len) {
                    comp.size_mismatches.push(serde_json::json!({
                        "relativePath": rel_str,
                        "sourceBytes": src_len,
                        "containerBytes": after_len,
                    }));
                }
            }
        }
    }
}

pub fn auto_heal_missing_portable_folder_assets(inst_dir: &Path) -> SourceFolderComparison {
    if crate::known_folders::instance_is_private(inst_dir) {
        return SourceFolderComparison {
            in_sync: false,
            healed_files_count: 0,
            missing_in_container: Vec::new(),
            size_mismatches: Vec::new(),
        };
    }
    // A program the user picked keeps its registration, but its folder still
    // gets back the files an interrupted copy left out.
    let repairable = can_repair_entrypoint(inst_dir);
    if !repairable && !runs_from_copied_folder(inst_dir) {
        return SourceFolderComparison {
            in_sync: true,
            healed_files_count: 0,
            missing_in_container: Vec::new(),
            size_mismatches: Vec::new(),
        };
    }
    let primary_dir = inst_dir.join("shared/primary-asset");
    let src_dir_opt = resolve_instance_source_folder(inst_dir);
    let display_name = read_instance(inst_dir)
        .map(|r| r.display_name)
        .unwrap_or_default();
    let onboarding_display_name = crate::onboarding::read_onboarding(inst_dir)
        .ok()
        .flatten()
        .map(|o| o.primary_asset.display_name);

    if repairable {
        prune_fabricated_exes_in_primary_dir(
            src_dir_opt.as_deref(),
            &primary_dir,
            &display_name,
            onboarding_display_name.as_deref(),
        );
    }

    let mut comp = SourceFolderComparison {
        in_sync: true,
        healed_files_count: 0,
        missing_in_container: Vec::new(),
        size_mismatches: Vec::new(),
    };

    if let Some(ref src_dir) = src_dir_opt {
        heal_and_compare_portable_tree(src_dir, src_dir, &primary_dir, &mut comp);
        if comp.healed_files_count > 0 {
            let _ = fs::remove_file(primary_dir.join(".exevery-ddraw-staged"));
        }
        comp.in_sync = comp.missing_in_container.is_empty() && comp.size_mismatches.is_empty();
    }

    if repairable && primary_dir.is_dir() {
        if let Some(best_exe) = find_primary_exe_in_dir(&primary_dir) {
            let _ = ensure_embedded_pe_exe_aliases(&primary_dir.join(&best_exe));
        }
    }

    comp
}

pub fn strip_trailing_installer_utility_dirs(raw_dir: &str) -> String {
    let uses_backslash = raw_dir.contains('\\') && !raw_dir.contains('/');
    let norm = raw_dir.trim().replace('\\', "/");
    let leading_slash = norm.starts_with('/');
    let mut comps: Vec<&str> = norm.split('/').filter(|s| !s.is_empty()).collect();
    while let Some(&last) = comps.last() {
        let low = last.to_ascii_lowercase();
        if matches!(
            low.as_str(),
            "__installer"
                | "installer"
                | "redist"
                | "_commonredist"
                | "support"
                | "directx"
                | "vcredist"
                | "customcomponent"
                | "eaanticheat"
                | "battleye"
                | "uncheater"
                | "xigncode"
                | "vc"
                | "vc2015"
                | "vc2017"
                | "vc2019"
                | "vc2022"
                | "x64"
                | "x86"
                | "core"
        ) {
            comps.pop();
        } else {
            break;
        }
    }
    let joined = if leading_slash {
        format!("/{}", comps.join("/"))
    } else {
        comps.join("/")
    };
    if uses_backslash {
        joined.replace('/', "\\")
    } else {
        joined
    }
}

pub fn heal_excluded_installer_path_for_instance(
    inst_dir: &Path,
    raw_path: &str,
) -> Option<String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() || !is_excluded_installer_or_utility_exe_path(trimmed) {
        return None;
    }
    let uses_backslash = trimmed.contains('\\') && !trimmed.contains('/');
    let normalized = trimmed.replace('\\', "/");
    let primary_dir = inst_dir.join("shared/primary-asset");
    let prefix_dir = read_instance(inst_dir)
        .ok()
        .and_then(|r| resolve_container_prefix_dir(inst_dir, &r).ok())
        .unwrap_or_else(|| inst_dir.join("prefix"));

    if normalized.contains('/') {
        let mut comps: Vec<&str> = normalized.split('/').collect();
        comps.pop(); // remove filename
        let raw_parent = comps.join("/");
        let base_prefix = strip_trailing_installer_utility_dirs(&raw_parent);

        let host_game_dir: Option<PathBuf> = if let Some(idx) =
            base_prefix.find("shared/primary-asset")
        {
            let after = base_prefix[idx + "shared/primary-asset".len()..].trim_start_matches('/');
            Some(if after.is_empty() {
                primary_dir.clone()
            } else {
                primary_dir.join(after)
            })
        } else if base_prefix.starts_with('/') {
            Some(PathBuf::from(&base_prefix))
        } else if base_prefix.len() >= 2 && base_prefix.as_bytes()[1] == b':' {
            map_win_path_in_prefix(&prefix_dir, &base_prefix).or_else(|| {
                if base_prefix[..2].eq_ignore_ascii_case("D:") && primary_dir.is_dir() {
                    let after_d = base_prefix[2..].trim_start_matches('/');
                    Some(if after_d.is_empty() {
                        primary_dir.clone()
                    } else {
                        primary_dir.join(after_d)
                    })
                } else {
                    None
                }
            })
        } else {
            None
        };

        if let Some(ref game_dir) = host_game_dir {
            if game_dir.is_dir() {
                if let Some(best_rel) = find_primary_exe_in_dir(game_dir) {
                    if !is_excluded_installer_or_utility_exe_path(&best_rel) {
                        let healed = format!(
                            "{}/{}",
                            base_prefix.trim_end_matches('/'),
                            best_rel.trim_start_matches('/')
                        );
                        return Some(if uses_backslash {
                            healed.replace('/', "\\")
                        } else {
                            healed
                        });
                    }
                }
            }
        }
    }

    let mut candidate_dirs: Vec<PathBuf> = Vec::new();
    if let Some(recipe) = read_compatibility_recipe(inst_dir) {
        if let Some(ref wd) = recipe.working_dir {
            let clean_wd = strip_trailing_installer_utility_dirs(wd);
            if !clean_wd.is_empty() {
                let wd_path = PathBuf::from(&clean_wd);
                if wd_path.is_dir() {
                    candidate_dirs.push(wd_path);
                } else if let Some(mapped) = map_win_path_in_prefix(&prefix_dir, &clean_wd) {
                    if mapped.is_dir() {
                        candidate_dirs.push(mapped);
                    }
                }
            }
        }
    }
    if let Some(src_dir) = resolve_instance_source_folder(inst_dir) {
        if src_dir.is_dir() {
            candidate_dirs.push(src_dir);
        }
    }
    if primary_dir.is_dir() {
        candidate_dirs.push(primary_dir.clone());
    }

    for dir in candidate_dirs {
        if let Some(best_rel) = find_primary_exe_in_dir(&dir) {
            if !is_excluded_installer_or_utility_exe_path(&best_rel) {
                return Some(if uses_backslash {
                    best_rel.replace('/', "\\")
                } else {
                    best_rel
                });
            }
        }
    }

    None
}

// A repair writes several linked records. A user choice or a store scan
// owns its registration even if the selected executable is currently absent.
fn can_repair_entrypoint(inst_dir: &Path) -> bool {
    match read_registrations(inst_dir) {
        Ok(None) => true,
        Ok(Some(store)) => store.registrations.iter().all(|reg| {
            !reg.is_user_choice()
                && (reg.id != store.primary_registration_id
                    || reg.source != RegistrationSource::AutoDiscovered)
        }),
        Err(_) => false,
    }
}

/// The primary program is in the instance's copy of the user's folder.
fn runs_from_copied_folder(inst_dir: &Path) -> bool {
    read_registrations(inst_dir)
        .ok()
        .flatten()
        .is_some_and(|store| {
            store
                .primary_registration()
                .is_ok_and(|reg| reg.path.contains("/shared/primary-asset/"))
        })
}

pub fn synchronize_instance_entrypoints(
    inst_dir: &Path,
    explicit_target_exe: Option<&str>,
) -> Option<SynchronizedEntrypoint> {
    if crate::known_folders::instance_is_private(inst_dir) {
        return None;
    }
    if !can_repair_entrypoint(inst_dir) {
        return None;
    }
    let primary_dir = inst_dir.join("shared/primary-asset");
    let inst_id = inst_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("instance")
        .to_string();

    // Repair a Steam launcher registration that points into the portable game
    // folder, and any registration that points to an installer or wrapper
    // instead of the game.
    if let Ok(Some(mut reg_store)) = read_registrations(inst_dir) {
        let mut healed_launcher = false;
        for reg in &mut reg_store.registrations {
            if reg.is_user_choice() || reg.source == RegistrationSource::AutoDiscovered {
                continue;
            }
            let (path, args): (Option<String>, Option<Vec<String>>) =
                super::launcher_library::call("repair", (&*reg.id, &*reg.path));
            if let Some(path) = path {
                reg.path = path;
                if reg.args.is_empty() {
                    reg.args = args.unwrap_or_default();
                }
                healed_launcher = true;
            } else if !super::launcher_library::call::<bool>("protected", &*reg.id)
                && !reg.path.ends_with("/primary-installer.exe")
                && is_excluded_installer_or_utility_exe_path(&reg.path)
            {
                if let Some(healed_path) =
                    heal_excluded_installer_path_for_instance(inst_dir, &reg.path)
                {
                    if healed_path != reg.path {
                        reg.path = healed_path;
                        healed_launcher = true;
                    }
                }
            }
        }
        if healed_launcher {
            let _ = write_registrations(inst_dir, &reg_store);
        }
    }

    // The same for the recipe's targetExe and workingDir.
    if let Some(mut recipe) = read_compatibility_recipe(inst_dir) {
        let mut recipe_changed = false;
        if let Some(ref wd) = recipe.working_dir {
            let cleaned_wd = strip_trailing_installer_utility_dirs(wd);
            if !cleaned_wd.is_empty() && &cleaned_wd != wd {
                recipe.working_dir = Some(cleaned_wd);
                recipe_changed = true;
            }
        }
        if let Some(ref t) = recipe.target_exe.clone() {
            if is_excluded_installer_or_utility_exe_path(t) {
                if let Some(healed_t) = heal_excluded_installer_path_for_instance(inst_dir, t) {
                    if &healed_t != t {
                        recipe.target_exe = Some(healed_t);
                        recipe_changed = true;
                    }
                }
            }
        }
        if recipe_changed {
            let _ = write_compatibility_recipe(inst_dir, &recipe);
        }
    }

    let extract_rel_from_path_or_name = |raw: &str| -> Option<String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        let normalized = trimmed.replace('\\', "/");
        if let Some(idx) = normalized.find("shared/primary-asset/") {
            let after = &normalized[idx + "shared/primary-asset/".len()..];
            let clean = after.trim_start_matches('/');
            if !clean.is_empty() {
                return Some(nfc_string(clean));
            }
        }
        if normalized.starts_with("D:/") || normalized.starts_with("d:/") {
            let after = &normalized[3..];
            let clean = after.trim_start_matches('/');
            if !clean.is_empty()
                && primary_dir.is_dir()
                && (primary_dir.join(clean).is_file()
                    || find_file_case_or_nfc_insensitive(&primary_dir, clean).is_some())
            {
                return Some(nfc_string(clean));
            }
            return None;
        }
        if !normalized.contains('/') && normalized.to_ascii_lowercase().ends_with(".exe") {
            return Some(nfc_string(&normalized));
        }
        if !normalized.starts_with('/')
            && !normalized.starts_with("C:")
            && !normalized.starts_with("c:")
            && normalized.to_ascii_lowercase().ends_with(".exe")
        {
            return Some(nfc_string(normalized.trim_start_matches('/')));
        }
        None
    };

    let candidate_exists_and_valid = |rel: &str| -> bool {
        if !primary_dir.is_dir() {
            return false;
        }
        let Some(found) = find_file_case_or_nfc_insensitive(&primary_dir, rel).or_else(|| {
            let p = primary_dir.join(rel);
            if p.is_file() { Some(p) } else { None }
        }) else {
            return false;
        };
        let len = found.metadata().map(|m| m.len()).unwrap_or(0);
        if len == 0 {
            return false;
        }
        if exe_candidate_penalty_tier(rel) > 0 && directory_has_non_penalized_game_exe(&primary_dir)
        {
            return false;
        }
        if is_generic_autorun_stub_exe(&found)
            && find_primary_exe_in_dir(&primary_dir)
                .is_some_and(|best| !is_generic_autorun_stub_exe(&primary_dir.join(best)))
        {
            return false;
        }
        true
    };

    // 1. An explicit target_exe, e.g. from a recipe patch.
    let mut resolved_rel: Option<String> = explicit_target_exe
        .and_then(extract_rel_from_path_or_name)
        .filter(|rel| {
            if is_excluded_installer_or_utility_exe_path(rel)
                && primary_dir.is_dir()
                && directory_has_non_penalized_game_exe(&primary_dir)
            {
                return false;
            }
            if !primary_dir.is_dir() {
                return true;
            }
            find_file_case_or_nfc_insensitive(&primary_dir, rel)
                .or_else(|| {
                    let p = primary_dir.join(rel);
                    if p.is_file() { Some(p) } else { None }
                })
                .is_some_and(|p| p.metadata().map(|m| m.len() > 0).unwrap_or(false))
                || !primary_dir.exists()
        })
        .or_else(|| {
            explicit_target_exe
                .and_then(extract_rel_from_path_or_name)
                .filter(|rel| {
                    !(is_excluded_installer_or_utility_exe_path(rel)
                        && primary_dir.is_dir()
                        && directory_has_non_penalized_game_exe(&primary_dir))
                })
        });

    // 2. The recipe's targetExe.
    if resolved_rel.is_none() {
        if let Some(recipe) = read_compatibility_recipe(inst_dir) {
            if let Some(ref t) = recipe.target_exe {
                if let Some(rel) = extract_rel_from_path_or_name(t) {
                    if candidate_exists_and_valid(&rel) {
                        resolved_rel = Some(rel);
                    }
                }
            }
        }
    }

    // 3. The primary asset in onboarding.json.
    let onboarding_file = inst_dir.join("onboarding.json");
    let raw_onboarding_val: Option<serde_json::Value> = fs::read_to_string(&onboarding_file)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok());

    if resolved_rel.is_none() {
        if let Some(ref val) = raw_onboarding_val {
            let top_pa_cand = if let Some(s) = val.get("primary_asset").and_then(|v| v.as_str()) {
                extract_rel_from_path_or_name(s)
            } else if let Some(pa_obj) = val.get("primary_asset").and_then(|v| v.as_object()) {
                pa_obj
                    .get("entrypoint")
                    .and_then(|v| v.as_str())
                    .and_then(extract_rel_from_path_or_name)
                    .or_else(|| {
                        pa_obj
                            .get("path")
                            .and_then(|v| v.as_str())
                            .and_then(extract_rel_from_path_or_name)
                    })
            } else {
                None
            };
            if let Some(rel) = top_pa_cand {
                if candidate_exists_and_valid(&rel) {
                    resolved_rel = Some(rel);
                }
            }
        }
    }

    // 4. The primary registration.
    if resolved_rel.is_none() {
        if let Ok(Some(reg_store)) = read_registrations(inst_dir) {
            if let Ok(reg) = reg_store.primary_registration() {
                if let Some(rel) = extract_rel_from_path_or_name(&reg.path) {
                    if !rel.eq_ignore_ascii_case("primary-installer.exe")
                        && candidate_exists_and_valid(&rel)
                    {
                        resolved_rel = Some(rel);
                    }
                }
            }
        }
    }

    // 5. The best executable in the source folder, before child aliases.
    if resolved_rel.is_none() {
        if let Some(src_dir) = resolve_instance_source_folder(inst_dir) {
            if let Some(rel) = find_primary_exe_in_dir(&src_dir) {
                if candidate_exists_and_valid(&rel) {
                    resolved_rel = Some(rel);
                }
            }
        }
    }

    // 6. The best executable in shared/primary-asset.
    if resolved_rel.is_none() && primary_dir.is_dir() {
        resolved_rel = find_primary_exe_in_dir(&primary_dir);
    }

    let rel_exe = resolved_rel?;
    let actual_rel = if primary_dir.is_dir() {
        find_file_case_or_nfc_insensitive(&primary_dir, &rel_exe)
            .and_then(|p| {
                p.strip_prefix(&primary_dir)
                    .ok()
                    .map(|r| nfc_string(&r.to_string_lossy().replace('\\', "/")))
            })
            .unwrap_or_else(|| rel_exe.trim_start_matches(['/', '\\']).replace('\\', "/"))
    } else {
        rel_exe.trim_start_matches(['/', '\\']).replace('\\', "/")
    };

    let win_rel = actual_rel.replace('/', "\\");
    let launch_cmd = format!("D:\\{win_rel}");
    let full_primary_asset_exe_path = primary_dir.join(&actual_rel).to_string_lossy().to_string();
    let guest_exe_path =
        format!("{STORED_INSTANCES_ROOT}{inst_id}/shared/primary-asset/{actual_rel}");
    let source_folder_path =
        resolve_instance_source_folder(inst_dir).map(|p| p.to_string_lossy().to_string());

    if let Some(mut val) = raw_onboarding_val {
        if let Some(root_obj) = val.as_object_mut() {
            let is_string_pa = root_obj.get("primary_asset").is_some_and(|v| v.is_string());
            if is_string_pa {
                root_obj.insert(
                    "primary_asset".to_string(),
                    serde_json::Value::String(full_primary_asset_exe_path.clone()),
                );
            } else if let Some(pa_obj) = root_obj
                .get_mut("primary_asset")
                .and_then(|v| v.as_object_mut())
            {
                if primary_dir.is_dir() {
                    pa_obj.insert(
                        "kind".to_string(),
                        serde_json::Value::String("folder".to_string()),
                    );
                    pa_obj.insert(
                        "stored_path".to_string(),
                        serde_json::Value::String("shared/primary-asset".to_string()),
                    );
                }
                pa_obj.insert(
                    "entrypoint".to_string(),
                    serde_json::Value::String(actual_rel.clone()),
                );
                pa_obj.insert(
                    "path".to_string(),
                    serde_json::Value::String(full_primary_asset_exe_path.clone()),
                );
                if let Some(ref sf) = source_folder_path {
                    pa_obj.insert(
                        "source_path".to_string(),
                        serde_json::Value::String(sf.clone()),
                    );
                }
            }

            if let Some(ps_obj) = root_obj
                .get_mut("plan_snapshot")
                .and_then(|v| v.as_object_mut())
            {
                ps_obj.insert(
                    "launch_command".to_string(),
                    serde_json::Value::String(launch_cmd.clone()),
                );
                if !ps_obj.get("primary_asset").is_some_and(|v| v.is_object()) {
                    ps_obj.insert(
                        "primary_asset".to_string(),
                        serde_json::json!({
                            "entrypoint": actual_rel,
                            "path": full_primary_asset_exe_path,
                        }),
                    );
                }
                if let Some(ps_pa) = ps_obj
                    .get_mut("primary_asset")
                    .and_then(|v| v.as_object_mut())
                {
                    if primary_dir.is_dir() && ps_pa.contains_key("stored_path") {
                        ps_pa.insert(
                            "kind".to_string(),
                            serde_json::Value::String("folder".to_string()),
                        );
                        ps_pa.insert(
                            "stored_path".to_string(),
                            serde_json::Value::String("shared/primary-asset".to_string()),
                        );
                    }
                    ps_pa.insert(
                        "entrypoint".to_string(),
                        serde_json::Value::String(actual_rel.clone()),
                    );
                    ps_pa.insert(
                        "path".to_string(),
                        serde_json::Value::String(full_primary_asset_exe_path.clone()),
                    );
                    if let Some(ref sf) = source_folder_path {
                        ps_pa.insert(
                            "source_path".to_string(),
                            serde_json::Value::String(sf.clone()),
                        );
                    }
                }
            }
            if let Ok(serialized) = serde_json::to_string_pretty(&val) {
                let _ = fs::write(&onboarding_file, format!("{serialized}\n"));
            }
        }
    }

    // registrations.json, as a RegistrationStore or with exePath/executablePath.
    let is_store_launcher_reg_id =
        |id: &str| super::launcher_library::call::<bool>("is_preset", id);
    let primary_exe_exists_on_disk = Path::new(&full_primary_asset_exe_path).is_file();
    if primary_exe_exists_on_disk {
        if let Ok(Some(mut store)) = read_registrations(inst_dir) {
            if let Some(reg) = store
                .registrations
                .iter_mut()
                .find(|r| r.id == store.primary_registration_id)
            {
                if !is_store_launcher_reg_id(&reg.id)
                    && !reg.is_user_choice()
                    && reg.source != RegistrationSource::AutoDiscovered
                    && reg.path != guest_exe_path
                    && (reg.path.contains("/shared/primary-asset/")
                        || reg.path.ends_with("/primary-installer.exe")
                        || explicit_target_exe.is_some())
                {
                    reg.path = guest_exe_path.clone();
                    let _ = write_registrations(inst_dir, &store);
                }
            }
        }
    }

    // A recipe that still points to an installer utility gets launch_cmd.
    if let Some(mut recipe) = read_compatibility_recipe(inst_dir) {
        let mut recipe_changed = false;
        if let Some(ref t) = recipe.target_exe {
            if is_excluded_installer_or_utility_exe_path(t) && t != &launch_cmd {
                recipe.target_exe = Some(launch_cmd.clone());
                recipe_changed = true;
            }
        }
        if let Some(ref wd) = recipe.working_dir {
            let cleaned_wd = strip_trailing_installer_utility_dirs(wd);
            if !cleaned_wd.is_empty() && &cleaned_wd != wd {
                recipe.working_dir = Some(cleaned_wd);
                recipe_changed = true;
            }
        }
        if recipe_changed {
            let _ = write_compatibility_recipe(inst_dir, &recipe);
        }
    }

    Some(SynchronizedEntrypoint {
        relative_exe: actual_rel,
        primary_asset_path: full_primary_asset_exe_path,
        launch_command: launch_cmd,
        guest_exe_path,
        source_folder_path,
    })
}

pub(super) fn is_common_loose_search_root(dir: &Path) -> bool {
    let dname = nfc_lower(dir.file_name().and_then(|n| n.to_str()).unwrap_or(""));
    matches!(
        dname.as_str(),
        "downloads" | "desktop" | "documents" | "games" | "applications" | "tmp" | "users"
    )
}

pub fn auto_heal_single_file_portable_instance(inst_dir: &Path, record: &mut InstanceRecord) {
    if crate::known_folders::instance_is_private(inst_dir) {
        return;
    }
    if !can_repair_entrypoint(inst_dir) {
        auto_heal_missing_portable_folder_assets(inst_dir);
        return;
    }
    let is_custom_or_portable = record.profile_slug == "raw-onboarding"
        || record.profile_slug.is_empty()
        || (!is_store_game_container(
            &record.profile_slug,
            &record.instance_id,
            record.container_config.store_preset.as_deref(),
        ));

    // Records of older versions can name another backend; the only one is
    // host-metal-v1.
    if is_custom_or_portable
        && (record.backend == "local-stub"
            || record.backend.starts_with("vm-guest")
            || record.container_config.engine_backend != ENGINE_HOST_METAL_V1)
    {
        record.backend = ENGINE_HOST_METAL_V1.to_string();
        record.container_config.engine_backend = ENGINE_HOST_METAL_V1.to_string();
        if record.container_config.graphics_backend == GraphicsBackend::Wined3d {
            record.container_config.graphics_backend = GraphicsBackend::Dxmt;
        }
        if !matches!(record.status.as_str(), "installed" | "verified" | "running") {
            record.status = "installed".to_string();
        }
        record.last_error = None;
        let _ = write_instance(inst_dir, record);
    }

    if !is_custom_or_portable {
        return;
    }

    let primary_dir = inst_dir.join("shared/primary-asset");
    let onboarding = crate::onboarding::read_onboarding(inst_dir).ok().flatten();
    let mut direct_source_folder: Option<PathBuf> = None;
    if let Ok(raw_src) = fs::read_to_string(inst_dir.join("source-folder.txt")) {
        let trimmed = raw_src.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            let dir_cand = if p.is_dir() {
                Some(p)
            } else {
                p.parent().map(|par| par.to_path_buf())
            };
            if let Some(d) = dir_cand {
                if d.is_dir()
                    && !is_common_loose_search_root(&d)
                    && directory_has_sibling_game_data(&d)
                {
                    direct_source_folder = Some(d);
                }
            }
        }
    }
    if direct_source_folder.is_none() {
        if let Some(ref inst_path) = record.installer_path {
            let p = PathBuf::from(inst_path);
            let dir_cand = if p.is_dir() {
                Some(p)
            } else {
                p.parent().map(|par| par.to_path_buf())
            };
            if let Some(d) = dir_cand {
                if d.is_dir()
                    && !is_common_loose_search_root(&d)
                    && directory_has_sibling_game_data(&d)
                {
                    direct_source_folder = Some(d);
                }
            }
        }
    }

    let _ = auto_heal_missing_portable_folder_assets(inst_dir);

    if let Some(ref src_dir) = direct_source_folder {
        if portable_asset_dir_needs_sync(src_dir, &primary_dir) {
            let _ = copy_game_folder_contents_writable(src_dir, &primary_dir);
            let _ = fs::remove_file(primary_dir.join(".exevery-ddraw-staged"));
        }
    }

    let primary_best_exe = direct_source_folder
        .as_ref()
        .and_then(|d| find_primary_exe_in_dir(d))
        .filter(|rel| {
            find_file_case_or_nfc_insensitive(&primary_dir, rel)
                .is_some_and(|p| !is_generic_autorun_stub_exe(&p))
        })
        .or_else(|| {
            find_primary_exe_in_dir(&primary_dir).filter(|rel| {
                let p = primary_dir.join(rel);
                !is_generic_autorun_stub_exe(&p)
            })
        });

    if directory_has_sibling_game_data(&primary_dir) && primary_best_exe.is_some() {
        let best_exe = primary_best_exe.unwrap();
        let _ = ensure_embedded_pe_exe_aliases(&primary_dir.join(&best_exe));
        let needs_reg_repair = match read_registrations(inst_dir).ok().flatten() {
            None => true,
            Some(store) => store
                .primary_registration()
                .map(|r| {
                    let p_low = nfc_lower(&r.path);
                    if p_low.ends_with("/primary-installer.exe")
                        && best_exe != "primary-installer.exe"
                    {
                        return true;
                    }
                    let reg_fname = Path::new(&r.path)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("");
                    match find_file_case_or_nfc_insensitive(&primary_dir, reg_fname) {
                        None => true,
                        Some(existing_reg_exe) => is_generic_autorun_stub_exe(&existing_reg_exe),
                    }
                })
                .unwrap_or(true),
        };
        if needs_reg_repair {
            let clean = best_exe.trim_start_matches('/').replace('\\', "/");
            let path = format!(
                "{STORED_INSTANCES_ROOT}{}/shared/primary-asset/{clean}",
                record.instance_id
            );
            let store = match read_registrations(inst_dir) {
                Ok(Some(mut store)) => {
                    for reg in &mut store.registrations {
                        if reg.id == store.primary_registration_id {
                            if reg.is_user_choice()
                                || reg.source == RegistrationSource::AutoDiscovered
                            {
                                return;
                            }
                            reg.path = path;
                            break;
                        }
                    }
                    store
                }
                Ok(None) => RegistrationStore {
                    original: None,
                    primary_registration_id: "main".to_string(),
                    registrations: vec![ExecutableRegistration {
                        id: "main".to_string(),
                        label: record.display_name.clone(),
                        path,
                        args: Vec::new(),
                        source: RegistrationSource::ProfileHint,
                        confidence: RegistrationConfidence::High,
                        launch_override: None,
                        icon_path: None,
                    }],
                },
                Err(_) => return,
            };
            let _ = write_registrations(inst_dir, &store);
            if let Some(mut ob) = onboarding {
                ob.primary_asset.kind = crate::onboarding::AssetKind::Folder;
                ob.primary_asset.stored_path = "shared/primary-asset".to_string();
                ob.primary_asset.entrypoint = Some(clean);
                let _ = crate::onboarding::write_onboarding(inst_dir, &ob);
            }
        }
        let _ = synchronize_instance_entrypoints(inst_dir, None);
        return;
    }

    // Nothing else is searched: a folder the user picked is re-synced above, and
    // anything else is the user's to pick again.
}

pub(super) fn recover_missing_registration_for_host_metal<'a>(
    inst_dir: &Path,
    record: &'a InstanceRecord,
) -> Option<(&'static str, &'a str, String, Vec<String>)> {
    let mut win_rel_path: Option<String> = None;

    if let Some(onboarding) = crate::onboarding::read_onboarding(inst_dir).ok().flatten() {
        if let Some(ep) = onboarding
            .primary_asset
            .entrypoint
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let clean = ep.trim_start_matches('/').replace('\\', "/");
            if inst_dir.join("shared/primary-asset").join(&clean).is_file() {
                win_rel_path = Some(format!(
                    "{STORED_INSTANCES_ROOT}{}/shared/primary-asset/{clean}",
                    record.instance_id
                ));
            }
        }
        if win_rel_path.is_none() {
            let stored = inst_dir.join(&onboarding.primary_asset.stored_path);
            if stored.is_file()
                && stored
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            {
                let file_name = Path::new(&onboarding.primary_asset.display_name)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .filter(|s| !s.is_empty() && s.to_ascii_lowercase().ends_with(".exe"))
                    .unwrap_or("primary-installer.exe");
                let dest_dir = inst_dir.join("shared/primary-asset");
                let _ = fs::create_dir_all(&dest_dir);
                let dest_exe = dest_dir.join(file_name);
                if !dest_exe.is_file() {
                    let _ = fs::copy(&stored, &dest_exe);
                }
                if dest_exe.is_file() {
                    win_rel_path = Some(format!(
                        "{STORED_INSTANCES_ROOT}{}/shared/primary-asset/{file_name}",
                        record.instance_id
                    ));
                }
            }
        }
    }

    if win_rel_path.is_none() {
        let primary_dir = inst_dir.join("shared/primary-asset");
        if primary_dir.is_dir() {
            if let Some(rel) = find_primary_exe_in_dir(&primary_dir) {
                let clean = rel.trim_start_matches('/').replace('\\', "/");
                win_rel_path = Some(format!(
                    "{STORED_INSTANCES_ROOT}{}/shared/primary-asset/{clean}",
                    record.instance_id
                ));
            }
        }
    }

    let recovered_path = win_rel_path?;
    let reg = ExecutableRegistration {
        id: "main".to_string(),
        label: record.display_name.clone(),
        path: recovered_path.clone(),
        args: Vec::new(),
        source: RegistrationSource::UserSelected,
        confidence: RegistrationConfidence::UserConfirmed,
        launch_override: None,
        icon_path: None,
    };
    let store = RegistrationStore {
        original: None,
        primary_registration_id: "main".to_string(),
        registrations: vec![reg],
    };
    let _ = crate::registration::write_registrations(inst_dir, &store);
    Some((
        "main",
        record.display_name.as_str(),
        recovered_path,
        Vec::new(),
    ))
}
