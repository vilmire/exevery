use super::*;

/// Verify that `path` is a non-empty file starting with the DOS/PE `MZ` (`0x4D, 0x5A`) header.
pub fn is_valid_mz_executable(path: &Path) -> bool {
    use std::io::Read;
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.len() < 2 {
        return false;
    }
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 2];
    if f.read_exact(&mut magic).is_err() {
        return false;
    }
    magic == *b"MZ"
}

pub(super) fn is_valid_embedded_exe_filename(candidate: &str) -> bool {
    let trimmed = candidate.trim();
    if trimmed.len() < 5 || trimmed.len() > 64 {
        return false;
    }
    if !trimmed.to_ascii_lowercase().ends_with(".exe") {
        return false;
    }
    if trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains(':')
        || trimmed.contains('%')
        || trimmed.contains('*')
        || trimmed.contains('?')
        || trimmed.contains('"')
        || trimmed.contains('<')
        || trimmed.contains('>')
        || trimmed.contains('|')
    {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if is_launcher_or_system_exe(&lower)
        || exe_candidate_penalty_tier(&lower) > 0
        || matches!(
            lower.as_str(),
            "rundll32.exe"
                | "wineboot.exe"
                | "start.exe"
                | "notepad.exe"
                | "hh.exe"
                | "winhlp32.exe"
        )
    {
        return false;
    }
    trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ' '))
}

pub(super) fn extract_embedded_pe_drive_exe_names_from_bytes(buf: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push_unique = |name: String| {
        if is_valid_embedded_exe_filename(&name)
            && !out
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(&name))
        {
            out.push(name);
        }
    };

    // 1a. ASCII [A-Za-z]:[\ /]<Child>.exe
    let mut i = 0;
    while i + 7 <= buf.len() {
        let b0 = buf[i];
        let b1 = buf[i + 1];
        let b2 = buf[i + 2];
        if b0.is_ascii_alphabetic() && b1 == b':' && (b2 == b'\\' || b2 == b'/') {
            let start = i + 3;
            let mut end = start;
            while end < buf.len()
                && (end - start) <= 64
                && (buf[end].is_ascii_alphanumeric() || matches!(buf[end], b'_' | b'-' | b'.'))
            {
                end += 1;
            }
            if end > start + 4 {
                if let Ok(s) = std::str::from_utf8(&buf[start..end]) {
                    if s.to_ascii_lowercase().ends_with(".exe") {
                        push_unique(s.to_string());
                    }
                }
            }
            i = end;
        } else {
            i += 1;
        }
    }

    // 1b. UTF-16LE [A-Za-z]:[\ /]<Child>.exe
    let mut u = 0;
    while u + 14 <= buf.len() {
        let c0 = buf[u];
        let c1 = buf[u + 2];
        let c2 = buf[u + 4];
        if buf[u + 1] == 0
            && buf[u + 3] == 0
            && buf[u + 5] == 0
            && c0.is_ascii_alphabetic()
            && c1 == b':'
            && (c2 == b'\\' || c2 == b'/')
        {
            let start = u + 6;
            let mut cur = start;
            let mut chars = String::new();
            while cur + 1 < buf.len() && chars.len() <= 64 {
                let lo = buf[cur];
                let hi = buf[cur + 1];
                if hi == 0 && (lo.is_ascii_alphanumeric() || matches!(lo, b'_' | b'-' | b'.')) {
                    chars.push(lo as char);
                    cur += 2;
                } else {
                    break;
                }
            }
            if chars.to_ascii_lowercase().ends_with(".exe") {
                push_unique(chars);
            }
            u = cur.max(u + 2);
        } else {
            u += 1;
        }
    }

    out
}

const PE_SCAN_LIMIT: u64 = 4 * 1024 * 1024;

fn pe_header(path: &Path, stub_only: bool) -> Option<Vec<u8>> {
    use std::io::Read;
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let limit = if stub_only && meta.len() > PE_SCAN_LIMIT {
        2
    } else {
        PE_SCAN_LIMIT
    };
    let file = fs::File::open(path).ok()?;
    let mut bytes = Vec::with_capacity(meta.len().min(limit) as usize);
    file.take(limit).read_to_end(&mut bytes).ok()?;
    bytes.starts_with(b"MZ").then_some(bytes)
}

/// Extract embedded child `.exe` filenames from a PE binary:
/// 1. Embedded `[A-Za-z]:\<Child>.exe` or `[A-Za-z]:/<Child>.exe` strings (ASCII or UTF-16LE).
/// 2. `VS_VERSION_INFO` `OriginalFilename` `<Child>.exe` (UTF-16LE).
pub fn extract_embedded_pe_child_exe_names(path: &Path) -> Vec<String> {
    let Some(buf) = pe_header(path, false) else {
        return Vec::new();
    };
    let mut out = extract_embedded_pe_drive_exe_names_from_bytes(&buf);
    let mut push_unique = |name: String| {
        if is_valid_embedded_exe_filename(&name)
            && !out
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(&name))
        {
            out.push(name);
        }
    };

    // 2. UTF-16LE VS_VERSION_INFO OriginalFilename
    let orig_key_u16: Vec<u8> = "OriginalFilename\0"
        .encode_utf16()
        .flat_map(|w| w.to_le_bytes())
        .collect();
    if buf.len() > orig_key_u16.len() {
        for pos in 0..=(buf.len() - orig_key_u16.len()) {
            if &buf[pos..pos + orig_key_u16.len()] == orig_key_u16.as_slice() {
                let mut cur = pos + orig_key_u16.len();
                let mut pad = 0;
                while cur + 1 < buf.len() && buf[cur] == 0 && buf[cur + 1] == 0 && pad < 8 {
                    cur += 2;
                    pad += 1;
                }
                let mut val = String::new();
                while cur + 1 < buf.len() && val.len() <= 64 {
                    let lo = buf[cur];
                    let hi = buf[cur + 1];
                    if lo == 0 && hi == 0 {
                        break;
                    }
                    if hi == 0 && (0x20..0x7f).contains(&lo) {
                        val.push(lo as char);
                        cur += 2;
                    } else {
                        val.clear();
                        break;
                    }
                }
                if val.to_ascii_lowercase().ends_with(".exe") {
                    push_unique(val.trim().to_string());
                }
            }
        }
    }

    out
}

/// Whether `path` is a generic CD-ROM autorun or launcher stub, or not a valid
/// `.exe` at all. A program that imports a graphics or engine DLL (`ddraw.dll`,
/// `d3d*.dll`, `opengl32.dll`, `wing32.dll`, `sdl2.dll`) never is.
pub fn is_generic_autorun_stub_exe(path: &Path) -> bool {
    let Some(buf) = pe_header(path, true) else {
        return true;
    };
    if buf.len() == 2 {
        return false;
    }

    let imports_graphics_engine = [
        &b"ddraw.dll"[..],
        &b"d3d8.dll"[..],
        &b"d3d9.dll"[..],
        &b"d3d10.dll"[..],
        &b"d3d11.dll"[..],
        &b"d3d12.dll"[..],
        &b"opengl32.dll"[..],
        &b"wing32.dll"[..],
        &b"sdl2.dll"[..],
    ]
    .iter()
    .any(|dll| contains_ascii_subslice_case_insensitive(&buf, dll));
    if imports_graphics_engine {
        return false;
    }

    if contains_ascii_subslice_case_insensitive(&buf, b"autorun.inf")
        || contains_utf16le_subslice_case_insensitive(&buf, b"autorun.inf")
    {
        return true;
    }

    let self_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    extract_embedded_pe_drive_exe_names_from_bytes(&buf)
        .iter()
        .any(|child| !child.eq_ignore_ascii_case(self_name))
}

pub fn is_excluded_installer_or_utility_exe_path(fname_or_rel: &str) -> bool {
    let normalized = nfc_lower(&fname_or_rel.replace('\\', "/"));
    let filename = normalized.rsplit('/').next().unwrap_or(&normalized).trim();
    let stem = filename.strip_suffix(".exe").unwrap_or(filename);

    if matches!(
        filename,
        "primary-installer.exe"
            | "eaanticheat.installer.exe"
            | "eaanticheat.installer.tool.exe"
            | "cleanup.exe"
            | "touchup.exe"
            | "activationui.exe"
            | "link2ea.exe"
            | "dxsetup.exe"
            | "beservice.exe"
            | "beservice_x64.exe"
            | "beservice_x86.exe"
            | "beclient_x64.dll"
            | "beclient.dll"
            | "zksvc.exe"
            | "unrealcefsubprocess.exe"
            | "unrealcefsubp.exe"
    ) || stem.contains("installer")
        || stem.contains("vcredist")
        || stem.contains("vc_redist")
        || stem.starts_with("ucldr_")
        || stem.contains("crashreporter")
        || stem.contains("cefsubprocess")
        || stem.starts_with("unrealcefsubprocess")
        || stem.starts_with("unrealcefsubp")
    {
        return true;
    }

    if normalized.contains('/') {
        let mut comps: Vec<&str> = normalized.split('/').collect();
        comps.pop();
        for dir_comp in comps {
            if matches!(
                dir_comp,
                "__installer"
                    | "installer"
                    | "redist"
                    | "_commonredist"
                    | "support"
                    | "directx"
                    | "vcredist"
                    | "battleye"
                    | "uncheater"
                    | "xigncode"
            ) {
                return true;
            }
        }
    }

    false
}

pub fn is_excluded_installer_or_support_exe(fname_or_rel: &str) -> bool {
    is_excluded_installer_or_utility_exe_path(fname_or_rel)
}

/// Whether `path` is a protection service's wrapper of the program beside it:
/// `Game_BE.exe` next to `Game.exe`.
fn wraps_the_program_beside_it(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    ["_be.exe", "_uc.exe", "_zk.exe"]
        .iter()
        .any(|tail| lower.ends_with(tail))
        && path.parent().is_some_and(|dir| {
            let program = format!("{}.exe", &name[..name.len() - "_be.exe".len()]);
            find_file_case_or_nfc_insensitive(dir, &program).is_some()
        })
}

pub fn exe_candidate_penalty_tier(fname_or_rel: &str) -> u8 {
    let normalized = nfc_lower(&fname_or_rel.replace('\\', "/"));
    let filename = normalized.rsplit('/').next().unwrap_or(&normalized).trim();
    if is_excluded_installer_or_utility_exe_path(fname_or_rel) {
        return 3;
    }
    if (filename == "eaanticheat.gameservicelauncher.exe" || filename == "start_protected_game.exe")
        && !normalized.contains('/')
    {
        return 0;
    }
    let stem = filename.strip_suffix(".exe").unwrap_or(filename);

    if normalized.contains('/') {
        let mut comps: Vec<&str> = normalized.split('/').collect();
        comps.pop();
        for dir_comp in comps {
            if matches!(
                dir_comp,
                "dosbox"
                    | "__installer"
                    | "installer"
                    | "redist"
                    | "_commonredist"
                    | "vcredist"
                    | "support"
                    | "directx"
                    | "tools"
                    | "streamingassets"
                    | "monobleedingedge"
                    | "errors"
                    | "logs"
                    | "battleye"
                    | "uncheater"
                    | "xigncode"
            ) {
                return 2;
            }
        }
    }

    // Editors, configuration tools, installers, patchers and anti-cheat wrappers.
    if filename == "setup.exe"
        || filename == "install.exe"
        || filename == "installer.exe"
        || filename == "cleanup.exe"
        || filename == "touchup.exe"
        || filename == "activationui.exe"
        || filename == "link2ea.exe"
        || filename == "config.exe"
        || filename == "settings.exe"
        || filename == "bnupdate.exe"
        || filename == "patch_rt.exe"
        || filename == "wupdater.exe"
        || filename == "dosbox.exe"
        || filename.contains(".editor")
        || stem.contains("editor")
        || stem.contains("에디터")
        || stem.contains("mapedit")
        // Editors are commonly named *Edit (StarEdit, SavEdit) as well as *Editor.
        || stem.ends_with("edit")
        || stem.contains("savedit")
        || stem.contains("patch")
        || stem.contains("config")
        || stem.contains("setup")
        || stem.contains("unins")
        || stem.contains("dosbox")
        || stem.contains("crash")
        || stem.contains("update")
    {
        return 2;
    }

    // A generic launcher or autorun program beside a real game.
    if filename == "autorun.exe"
        || filename == "wlauncher.exe"
        || filename == "launcher.exe"
        || stem.contains("launcher")
        || stem.contains("autorun")
    {
        return 1;
    }

    0
}

pub fn directory_has_non_penalized_game_exe(dir: &Path) -> bool {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file()
                && path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            {
                let fname = nfc_lower(path.file_name().and_then(|n| n.to_str()).unwrap_or(""));
                if exe_candidate_penalty_tier(&fname) == 0
                    && is_valid_mz_executable(&path)
                    && !is_generic_autorun_stub_exe(&path)
                {
                    return true;
                }
            }
        }
    }
    find_primary_exe_in_dir(dir).is_some_and(|best| {
        exe_candidate_penalty_tier(&best) == 0 && !is_excluded_installer_or_utility_exe_path(&best)
    })
}

pub(super) fn score_game_pe_candidate(
    root: &Path,
    path: &Path,
    depth: usize,
    referenced_child_exes_lower: &HashSet<String>,
) -> (u8, i64) {
    let rel_str = path
        .strip_prefix(root)
        .map(|r| nfc_string(&r.to_string_lossy().replace('\\', "/")))
        .unwrap_or_else(|_| nfc_string(path.file_name().and_then(|n| n.to_str()).unwrap_or("")));
    let fname_lower = nfc_lower(path.file_name().and_then(|n| n.to_str()).unwrap_or(""));
    let mut penalty = exe_candidate_penalty_tier(&rel_str);
    if penalty == 0 && is_generic_autorun_stub_exe(path) {
        penalty = 1;
    }

    let mut bonus: i64 = 0;
    if is_excluded_installer_or_utility_exe_path(&rel_str)
        || is_excluded_installer_or_utility_exe_path(&fname_lower)
        || wraps_the_program_beside_it(path)
    {
        penalty = 3;
        bonus -= 1000;
    } else if depth == 0 {
        if fname_lower == "eaanticheat.gameservicelauncher.exe"
            || fname_lower == "start_protected_game.exe"
        {
            bonus += 10;
        } else if penalty == 0 {
            bonus += 20;
        }
    }
    if depth == 0 && directory_has_sibling_game_data(root) && penalty == 0 {
        bonus += 15;
    }
    if referenced_child_exes_lower.contains(&fname_lower) {
        bonus += 35;
    }
    let own_embedded = extract_embedded_pe_child_exe_names(path);
    if own_embedded.iter().any(|c| nfc_lower(c) == fname_lower) {
        bonus += 25;
    }

    if let Ok(mut f) = fs::File::open(path) {
        use std::io::Read;
        let mut bytes = Vec::with_capacity(64 * 1024);
        let _ = f.by_ref().take(512 * 1024).read_to_end(&mut bytes);
        let pe = analyze_pe_bytes(path, &bytes);
        if pe.is_16bit_or_dos {
            penalty = penalty.max(2);
        } else {
            let has_ddraw_or_d3d = pe.imported_dlls.iter().any(|d| {
                matches!(
                    d.to_ascii_lowercase().as_str(),
                    "ddraw.dll"
                        | "d3d8.dll"
                        | "d3d9.dll"
                        | "d3d10.dll"
                        | "d3d10core.dll"
                        | "d3d11.dll"
                        | "d3d12.dll"
                        | "dxgi.dll"
                        | "opengl32.dll"
                        | "vulkan-1.dll"
                )
            });
            let has_audio_or_mm = pe.imported_dlls.iter().any(|d| {
                matches!(
                    d.to_ascii_lowercase().as_str(),
                    "dsound.dll" | "winmm.dll" | "sdl2.dll"
                )
            });
            if has_ddraw_or_d3d {
                bonus += 30;
            }
            if has_audio_or_mm {
                bonus += 15;
            }
        }
    }

    (penalty, bonus)
}

pub fn find_primary_exe_in_dir(dir: &Path) -> Option<String> {
    if !dir.is_dir() {
        return None;
    }
    let mut referenced_children = HashSet::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            {
                let self_name = nfc_lower(p.file_name().and_then(|n| n.to_str()).unwrap_or(""));
                for child in extract_embedded_pe_child_exe_names(&p) {
                    let clow = nfc_lower(&child);
                    if clow != self_name {
                        referenced_children.insert(clow);
                    }
                }
            }
        }
    }

    let mut candidates: Vec<(u8, usize, i64, u64, String)> = Vec::new();
    collect_exe_candidates(dir, dir, 0, &referenced_children, true, &mut candidates);
    if candidates.is_empty() {
        collect_exe_candidates(dir, dir, 0, &referenced_children, false, &mut candidates);
    }
    // Games before utilities, then the shallowest, then the best import and
    // metadata score, then the largest.
    candidates.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| b.2.cmp(&a.2))
            .then_with(|| b.3.cmp(&a.3))
            .then_with(|| a.4.cmp(&b.4))
    });
    candidates.into_iter().next().map(|(_, _, _, _, rel)| rel)
}

pub(super) fn collect_exe_candidates(
    root: &Path,
    current: &Path,
    depth: usize,
    referenced_children: &HashSet<String>,
    require_mz: bool,
    out: &mut Vec<(u8, usize, i64, u64, String)>,
) {
    if depth > 5 {
        return;
    }
    let Ok(entries) = fs::read_dir(current) else {
        return;
    };
    let entries_vec: Vec<_> = entries.flatten().collect();

    for entry in entries_vec {
        let path = entry.path();
        if path.is_dir() {
            let dname_lower = nfc_lower(path.file_name().and_then(|n| n.to_str()).unwrap_or(""));
            if dname_lower == "streamingassets"
                || dname_lower == "monobleedingedge"
                || dname_lower == "__installer"
                || dname_lower == "installer"
                || dname_lower == "redist"
                || dname_lower == "_commonredist"
                || dname_lower == "vcredist"
                || dname_lower == "support"
                || dname_lower == "directx"
                || dname_lower == "errors"
                || dname_lower == "battleye"
                || dname_lower == "uncheater"
                || dname_lower == "xigncode"
            {
                continue;
            }
            collect_exe_candidates(root, &path, depth + 1, referenced_children, require_mz, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("exe"))
            .unwrap_or(false)
        {
            let fname_lower = nfc_lower(path.file_name().and_then(|n| n.to_str()).unwrap_or(""));
            if fname_lower.contains("unins")
                || fname_lower.contains("crash")
                || fname_lower.contains("redist")
                || fname_lower.contains("dxsetup")
                || fname_lower.contains("easyanticheat")
                || fname_lower.contains("battleye")
                || fname_lower.contains("replication-server")
                || is_excluded_installer_or_utility_exe_path(&fname_lower)
            {
                continue;
            }
            if let Ok(rel) = path.strip_prefix(root) {
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                if size == 0 || (require_mz && !is_valid_mz_executable(&path)) {
                    continue;
                }
                let (penalty, bonus) =
                    score_game_pe_candidate(root, &path, depth, referenced_children);
                if penalty >= 3 {
                    continue;
                }
                out.push((
                    penalty,
                    depth,
                    bonus,
                    size,
                    nfc_string(&rel.to_string_lossy().replace('\\', "/")),
                ));
            }
        }
    }
}

/// Resolves the primary executable in `target_exe`'s directory and copies it to
/// each child name found in the binary itself (see
/// [`extract_embedded_pe_child_exe_names`]). The user's own executable keeps its
/// name and window title.
pub(crate) fn ensure_embedded_pe_exe_aliases(target_exe: &Path) -> Option<PathBuf> {
    let (game_dir, explicit_exe) = if target_exe.is_dir() {
        (target_exe.to_path_buf(), None)
    } else {
        (target_exe.parent()?.to_path_buf(), Some(target_exe))
    };
    if !game_dir.is_dir() {
        return None;
    }

    let resolved_exe = if let Some(exe) = explicit_exe {
        let is_placeholder = exe
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("primary-installer.exe"));
        if exe.is_file() && !is_placeholder && !is_generic_autorun_stub_exe(exe) {
            exe.to_path_buf()
        } else {
            let embedded_existing = if exe.is_file() {
                extract_embedded_pe_child_exe_names(exe)
                    .into_iter()
                    .find_map(|child| {
                        find_file_case_or_nfc_insensitive(&game_dir, &child)
                            .filter(|p| !is_generic_autorun_stub_exe(p))
                    })
            } else {
                None
            };
            embedded_existing.or_else(|| {
                let rel = find_primary_exe_in_dir(&game_dir)?;
                let p = game_dir.join(rel);
                if p.is_file() && !is_generic_autorun_stub_exe(&p) {
                    Some(p)
                } else {
                    None
                }
            })?
        }
    } else {
        let rel = find_primary_exe_in_dir(&game_dir)?;
        let p = game_dir.join(rel);
        if p.is_file() && !is_generic_autorun_stub_exe(&p) {
            p
        } else {
            return None;
        }
    };

    let mut alias_names = extract_embedded_pe_child_exe_names(&resolved_exe);
    if let Some(orig_exe) = explicit_exe {
        if orig_exe != resolved_exe && orig_exe.is_file() {
            for extra in extract_embedded_pe_child_exe_names(orig_exe) {
                if !alias_names.iter().any(|n| n.eq_ignore_ascii_case(&extra)) {
                    alias_names.push(extra);
                }
            }
        }
    }

    let resolved_fname = resolved_exe
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    for alias_name in alias_names {
        if alias_name.eq_ignore_ascii_case(resolved_fname) {
            continue;
        }
        let alias_path = game_dir.join(&alias_name);
        if find_file_case_or_nfc_insensitive(&game_dir, &alias_name).is_none() {
            let _ = copy_missing_alias(&resolved_exe, &alias_path);
        }
    }
    Some(resolved_exe)
}

// A heuristic match must not replace an existing program, even one that
// looks like a stub. Publish only a complete copy under an unused name.
fn copy_missing_alias(source: &Path, destination: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let tmp = destination.with_file_name(format!(
        ".alias-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut input = fs::File::open(source)?;
    let mut output = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o700)
        .open(&tmp)?;
    let result = std::io::copy(&mut input, &mut output).and_then(|_| {
        #[cfg(target_os = "macos")]
        {
            super::prefix_move::rename_exclusive(&tmp, destination)
        }
        #[cfg(not(target_os = "macos"))]
        {
            fs::hard_link(&tmp, destination)
        }
    });
    if result.is_err() || !cfg!(target_os = "macos") {
        let _ = fs::remove_file(&tmp);
    }
    result
}
