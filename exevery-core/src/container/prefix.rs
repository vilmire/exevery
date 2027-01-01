use super::*;

/// The effective `WINEPREFIX` directory of a container, created when missing:
/// `<instance>/prefix-arm64-fex`, or with a prefix override the sibling
/// `<override>-arm64-fex`.
///
/// Older versions kept a prefix of another engine in `<instance>/prefix` (or the
/// override itself). That directory is never linked, moved or deleted here.
pub fn resolve_container_prefix_dir(
    instance_dir: &Path,
    record: &InstanceRecord,
) -> Result<PathBuf> {
    resolve_arm64_fex_prefix_dir(instance_dir, record)
}

/// Leading token of the refusal for an app that keeps private known folders.
pub const PRIVATE_KNOWN_FOLDERS_UNSUPPORTED: &str = "private_known_folders_unsupported";

pub(super) fn resolve_arm64_fex_prefix_dir(
    instance_dir: &Path,
    record: &InstanceRecord,
) -> Result<PathBuf> {
    // Refuse rather than open the app without the privacy it was made with: the
    // engine cannot keep Windows' user folders inside the prefix, so the app
    // would see the Mac user's own.
    anyhow::ensure!(
        !record.container_config.private_known_folders,
        "{PRIVATE_KNOWN_FOLDERS_UNSUPPORTED}: this app keeps its Windows user folders private, which the ARM64 engine does not support yet, so it is not opened (that would expose your Mac folders to it). Its files are untouched in {}. Add the program again as a new app without private folders to run it.",
        instance_dir.join("prefix").display()
    );
    let prefix = engine_prefix_dir(instance_dir, record);
    if super::prefix_move::is_managed_location(&prefix) {
        super::prefix_move::check_managed_location(&prefix, record)?;
    } else if record
        .prefix_path_override
        .as_deref()
        .is_some_and(|value| !value.trim().is_empty())
    {
        fs::create_dir_all(&prefix)
            .with_context(|| format!("failed to create ARM64 prefix dir {}", prefix.display()))?;
    }
    Ok(prefix)
}

/// Check whether `<prefix_dir>` is fully initialized and healthy:
/// - `<prefix>/system.reg` exists and is non-empty
/// - `<prefix>/dosdevices/c:` resolves to `drive_c`
/// - `<prefix>/dosdevices/z:` resolves to `/`
/// - `<prefix>/drive_c/windows/system32/kernel32.dll` exists
/// - `<prefix>/drive_c/windows/syswow64/kernel32.dll` exists (when runtime has `i386-windows/kernel32.dll`)
/// - the prefix is not 32-bit (`win32`): file presence alone would call one healthy,
///   but the runtime's 64-bit loader cannot run it
pub fn is_host_metal_prefix_healthy(prefix_dir: &Path, runtime_dir: Option<&Path>) -> bool {
    if crate::host_metal_policy::check_prefix_architecture_compatible(prefix_dir).is_err() {
        return false;
    }
    let system_reg = prefix_dir.join("system.reg");
    let system_reg_ok = fs::metadata(&system_reg)
        .map(|m| m.is_file() && m.len() > 0)
        .unwrap_or(false);
    if !system_reg_ok {
        return false;
    }

    let drive_c_dir = prefix_dir.join("drive_c");
    let dosdevices_dir = prefix_dir.join("dosdevices");
    #[cfg(unix)]
    {
        let link_c = dosdevices_dir.join("c:");
        let c_ok = link_c.is_dir()
            && fs::read_link(&link_c)
                .map(|target| target == Path::new("../drive_c") || target == drive_c_dir)
                .unwrap_or(false);
        let link_z = dosdevices_dir.join("z:");
        let z_ok = link_z.is_dir()
            && fs::read_link(&link_z)
                .map(|target| target == Path::new("/"))
                .unwrap_or(false);
        if !c_ok || !z_ok {
            return false;
        }
    }

    if !drive_c_dir.join("windows/system32/kernel32.dll").is_file() {
        return false;
    }

    let requires_syswow64 = runtime_dir
        .map(|rt| rt.join("wine/lib/wine/i386-windows/kernel32.dll").is_file())
        .unwrap_or(true);
    if requires_syswow64 && !drive_c_dir.join("windows/syswow64/kernel32.dll").is_file() {
        return false;
    }

    true
}

/// Records which runtime the prefix's copies of Wine's builtins were last made
/// to match: the sha256 of the runtime's `wine/runtime.json`, which lists every
/// file of the bundle with its own sha256.
pub const PREFIX_BUILTIN_COPIES_STAMP: &str = ".exevery-builtin-copies-runtime";

/// The prefix directories that hold copies of Wine's builtins, and the runtime
/// directory each comes from. `system32` holds the ARM64X builtins of
/// `aarch64-windows`.
pub(super) const ARM64_FEX_PREFIX_BUILTIN_COPY_DIRS: &[(&str, &str)] = &[
    ("system32", "aarch64-windows"),
    ("system32/drivers", "aarch64-windows"),
    ("system32/WindowsPowerShell/v1.0", "aarch64-windows"),
    ("syswow64", "i386-windows"),
    ("syswow64/drivers", "i386-windows"),
    ("syswow64/WindowsPowerShell/v1.0", "i386-windows"),
    // The Windows folder itself has programs of both kinds; only files built for
    // the same processor are replaced there.
    ("", "aarch64-windows"),
    ("", "i386-windows"),
];

/// Drivers that came to the runtime after prefixes had been made with an older
/// one. A driver is found only where Windows has it, so an existing prefix gets
/// a copy of those it lacks. The runtime may have none of them.
const ARM64_FEX_ADDED_DRIVERS: &[&str] = &[
    "acpi.sys",
    "afd.sys",
    "beep.sys",
    "cdrom.sys",
    "clfs.sys",
    "cng.sys",
    "disk.sys",
    "dxgkrnl.sys",
    "exkbdprt.sys",
    "exmouprt.sys",
    "fwpkclnt.sys",
    "kbdclass.sys",
    "ksecdd.sys",
    "mouclass.sys",
    "msfs.sys",
    "mssmbios.sys",
    "mup.sys",
    "netbt.sys",
    "npfs.sys",
    "ntfs.sys",
    "null.sys",
    "partmgr.sys",
    "pci.sys",
    "processr.sys",
    "tcpip.sys",
    "tdx.sys",
    "volmgr.sys",
    "volume.sys",
    "watchdog.sys",
    "wdf01000.sys",
    "wdfldr.sys",
];

/// The same for files that Windows has in `system32` itself.
const ARM64_FEX_ADDED_SYSTEM_FILES: &[&str] = &[
    "ci.dll",
    "csrss.exe",
    "smss.exe",
    "win32k.sys",
    "win32kbase.sys",
    "win32kfull.sys",
    "wininit.exe",
    "winlogon.exe",
];

/// Bumped when what [`sync_arm64_fex_prefix_builtin_copies`] writes changes, so
/// prefixes synced by an older core are synced again.
const ARM64_FEX_BUILTIN_COPIES_FORMAT: &str = "ntdll-x64-view-3";

pub(super) fn files_have_same_bytes(a: &Path, b: &Path) -> bool {
    let (Ok(ma), Ok(mb)) = (fs::metadata(a), fs::metadata(b)) else {
        return false;
    };
    if ma.len() != mb.len() {
        return false;
    }
    match (fs::read(a), fs::read(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// Brings the prefix's copies of Wine's builtins in line with the runtime's
/// files and returns how many were replaced. `system32\ntdll.dll` is written in
/// its x64 view ([`arm64x_x64_view`]).
///
/// ntdll is the one builtin the loader never maps from the prefix, so its copy
/// there is only ever read as data, and the programs that read it are x64: they
/// see an x64 image in memory and need the file to be the same.
pub(super) fn sync_arm64_fex_prefix_builtin_copies(prefix_dir: &Path, runtime_dir: &Path) -> usize {
    let system32 = prefix_dir.join("drive_c/windows/system32");
    for (dir, names) in [
        (system32.join("drivers"), ARM64_FEX_ADDED_DRIVERS),
        (system32, ARM64_FEX_ADDED_SYSTEM_FILES),
    ] {
        if !dir.is_dir() {
            continue;
        }
        for name in names {
            let src = runtime_dir.join("wine/lib/wine/aarch64-windows").join(name);
            let dest = dir.join(name);
            if fs::symlink_metadata(&dest).is_err() && is_wine_builtin_pe(&src) {
                let _ = clone_or_copy_file(&src, &dest);
            }
        }
    }
    sync_builtin_copies(
        prefix_dir,
        runtime_dir,
        ARM64_FEX_PREFIX_BUILTIN_COPY_DIRS,
        Some(ARM64_FEX_BUILTIN_COPIES_FORMAT),
        |sub, name| {
            (*sub == "system32" && name.eq_ignore_ascii_case("ntdll.dll"))
                .then_some(arm64x_x64_view as fn(&[u8]) -> Option<Vec<u8>>)
        },
    )
}

fn sync_builtin_copies(
    prefix_dir: &Path,
    runtime_dir: &Path,
    dirs: &[(&str, &str)],
    format: Option<&str>,
    transform: impl Fn(&&str, &str) -> Option<fn(&[u8]) -> Option<Vec<u8>>>,
) -> usize {
    let manifest = runtime_dir.join("wine/runtime.json");
    let Ok(manifest_bytes) = fs::read(&manifest) else {
        return 0;
    };
    let digest = <sha2::Sha256 as sha2::Digest>::digest(&manifest_bytes);
    let stamp = match format {
        Some(f) => format!("{digest:x} {f}\n"),
        None => format!("{digest:x}\n"),
    };
    let stamp_path = prefix_dir.join(PREFIX_BUILTIN_COPIES_STAMP);
    if fs::read_to_string(&stamp_path).is_ok_and(|s| s == stamp) {
        return 0;
    }
    let windows = prefix_dir.join("drive_c/windows");
    let lib = runtime_dir.join("wine/lib/wine");
    let mut replaced = 0;
    let mut complete = true;
    for (sub, arch) in dirs {
        let dir = windows.join(sub);
        let src_dir = lib.join(arch);
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let dest = entry.path();
            let is_file = fs::symlink_metadata(&dest).is_ok_and(|m| m.file_type().is_file());
            let src = src_dir.join(entry.file_name());
            if !is_file || !src.is_file() || !is_wine_builtin_pe(&dest) || !is_wine_builtin_pe(&src)
            {
                continue;
            }
            if sub.is_empty() && pe_is_i386(&dest) != pe_is_i386(&src) {
                continue;
            }
            let name = entry.file_name();
            let wanted = match transform(sub, &name.to_string_lossy()) {
                Some(view) => match fs::read(&src).ok().and_then(|b| view(&b)) {
                    Some(bytes) => Some(bytes),
                    None => {
                        complete = false;
                        continue;
                    }
                },
                None => None,
            };
            let same = match &wanted {
                Some(bytes) => fs::read(&dest).is_ok_and(|d| &d == bytes),
                None => files_have_same_bytes(&dest, &src),
            };
            if same {
                continue;
            }
            let tmp = dest.with_extension("exevery-sync-tmp");
            let _ = fs::remove_file(&tmp);
            let written = match &wanted {
                Some(bytes) => fs::write(&tmp, bytes).is_ok(),
                None => clone_or_copy_file(&src, &tmp).is_ok(),
            };
            if written && fs::rename(&tmp, &dest).is_ok() {
                replaced += 1;
            } else {
                let _ = fs::remove_file(&tmp);
                complete = false;
            }
        }
    }
    if complete {
        let _ = fs::write(&stamp_path, stamp);
    }
    replaced
}

pub(super) fn merge_dir_entries_into(src_dir: &Path, dst_dir: &Path) {
    let _ = fs::create_dir_all(dst_dir);
    let Ok(entries) = fs::read_dir(src_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let src_path = entry.path();
        let dst_path = dst_dir.join(entry.file_name());
        let Ok(src_meta) = fs::symlink_metadata(&src_path) else {
            continue;
        };
        if !dst_path.exists() && fs::symlink_metadata(&dst_path).is_err() {
            let _ = fs::rename(&src_path, &dst_path);
        } else if src_meta.is_dir() && !src_meta.file_type().is_symlink() && dst_path.is_dir() {
            merge_dir_entries_into(&src_path, &dst_path);
            let _ = fs::remove_dir(&src_path);
        }
    }
}

/// The Windows user name older runtimes gave a prefix: `$USER`, else this
/// account's login name, with any path separators cut off.
pub(super) fn arm64_fex_legacy_user_name() -> Option<String> {
    let mut name = std::env::var("USER").ok().filter(|n| !n.is_empty());
    #[cfg(unix)]
    if name.is_none() {
        unsafe {
            let pw = libc::getpwuid(libc::getuid());
            if !pw.is_null() && !(*pw).pw_name.is_null() {
                name = Some(
                    std::ffi::CStr::from_ptr((*pw).pw_name)
                        .to_string_lossy()
                        .into_owned(),
                );
            }
        }
    }
    let name = name?;
    let name = name.rsplit(['/', '\\']).next().unwrap_or("").to_string();
    (!name.is_empty()
        && !["user", "public", "default", "crossover"]
            .contains(&name.to_ascii_lowercase().as_str()))
    .then_some(name)
}

/// Moves the Windows profile of a prefix made by an older runtime, which named
/// the user after the login, to `drive_c/users/user`: the launchers' sign-ins,
/// settings and caches are under its AppData. `users/<login> -> user` stays for
/// paths programs wrote into their own files, and the registry is pointed at the
/// new folder. Nothing is overwritten: when `users/user` already exists, only
/// entries it lacks are moved and the rest stay where they are. Returns whether
/// anything moved.
pub(super) fn migrate_arm64_fex_login_user_dir(prefix_dir: &Path, login: &str) -> bool {
    let users_root = prefix_dir.join("drive_c/users");
    let legacy = users_root.join(login);
    let user_dir = users_root.join("user");
    let Ok(meta) = fs::symlink_metadata(&legacy) else {
        return false;
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return false;
    }
    if fs::symlink_metadata(&user_dir).is_err() {
        if fs::rename(&legacy, &user_dir).is_err() {
            return false;
        }
    } else if user_dir.is_dir() {
        merge_dir_entries_into(&legacy, &user_dir);
        // Whatever could not move (a name both have) stays in place.
        if fs::remove_dir(&legacy).is_err() {
            migrate_legacy_user_registry(prefix_dir, login);
            return true;
        }
    } else {
        return false;
    }
    #[cfg(unix)]
    {
        let _ = std::os::unix::fs::symlink("user", &legacy);
    }
    migrate_legacy_user_registry(prefix_dir, login);
    true
}

/// Points a prefix's registry from `C:\users\<legacy>` to `C:\users\user`.
fn migrate_legacy_user_registry(prefix_dir: &Path, legacy: &str) {
    for reg_name in ["system.reg", "user.reg", "userdef.reg"] {
        let reg_path = prefix_dir.join(reg_name);
        let Ok(raw) = fs::read_to_string(&reg_path) else {
            continue;
        };
        let mut updated = raw.clone();
        for (from, to) in [
            (
                format!("\\\\users\\\\{legacy}\\\\"),
                "\\\\users\\\\user\\\\".to_string(),
            ),
            (
                format!("\\\\users\\\\{legacy}\""),
                "\\\\users\\\\user\"".to_string(),
            ),
            (
                format!("\"USERNAME\"=\"{legacy}\""),
                "\"USERNAME\"=\"user\"".to_string(),
            ),
            (
                format!("[Software\\\\Wine\\\\Crypto\\\\RSA\\\\{legacy}]"),
                "[Software\\\\Wine\\\\Crypto\\\\RSA\\\\user]".to_string(),
            ),
        ] {
            updated = updated.replace(&from, &to);
        }
        if updated != raw {
            let _ = fs::write(&reg_path, updated);
        }
    }
}

pub(crate) fn windows_drive_host_path(drive: &Path, relative: &str) -> PathBuf {
    let path = drive.join(relative);
    #[cfg(target_os = "macos")]
    if !path.exists()
        && let Some(resolved) = resolve_wine_relative_links(drive, Path::new(relative))
    {
        return resolved;
    }
    path
}

#[cfg(target_os = "macos")]
fn resolve_wine_relative_links(drive: &Path, relative: &Path) -> Option<std::path::PathBuf> {
    use std::collections::VecDeque;
    use std::path::Component;

    let root = drive.canonicalize().ok()?;
    let mut resolved = root.clone();
    let mut pending: VecDeque<_> = relative.iter().map(|part| part.to_owned()).collect();
    let mut links_left = 16u8;
    while let Some(part) = pending.pop_front() {
        match Path::new(&part).components().next()? {
            Component::CurDir => continue,
            Component::ParentDir if resolved != root => {
                resolved.pop();
                continue;
            }
            Component::Normal(_) => {}
            _ => return None,
        }
        let candidate = resolved.join(&part);
        match candidate.canonicalize() {
            Ok(path) if path.starts_with(&root) => resolved = path,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                links_left = links_left.checked_sub(1)?;
                let target = wine_relative_link_target(&candidate)?;
                for component in Path::new(&target).iter().rev() {
                    pending.push_front(component.to_owned());
                }
            }
            _ => return None,
        }
    }
    Some(resolved)
}

/// Wine saves Windows symbolic-link reparse data on a sibling with a '?' suffix.
/// Only relative directory links in the mapped drive are needed for preflight.
#[cfg(target_os = "macos")]
fn wine_relative_link_target(path: &Path) -> Option<String> {
    let mut entry = path.as_os_str().to_owned();
    entry.push("?");
    let entry = std::ffi::CString::new(entry.as_encoded_bytes()).ok()?;
    let mut bytes = [0u8; 16 * 1024];
    let length = unsafe {
        libc::getxattr(
            entry.as_ptr(),
            c"user.WINEREPARSE".as_ptr(),
            bytes.as_mut_ptr().cast(),
            bytes.len(),
            0,
            libc::XATTR_NOFOLLOW,
        )
    };
    let data = bytes.get(..usize::try_from(length).ok()?)?;
    let word = |offset| {
        Some(u16::from_le_bytes(
            data.get(offset..offset + 2)?.try_into().ok()?,
        ))
    };
    if data.get(..4)? != 0xa000000cu32.to_le_bytes() || data.get(16..20)? != 1u32.to_le_bytes() {
        return None;
    }
    let start = 20 + usize::from(word(8)?);
    let size = usize::from(word(10)?);
    if start % 2 != 0 || size == 0 || size % 2 != 0 || start + size > 8 + usize::from(word(4)?) {
        return None;
    }
    let units: Vec<_> = data
        .get(start..start + size)?
        .chunks_exact(2)
        .map(|unit| u16::from_le_bytes([unit[0], unit[1]]))
        .collect();
    let target = String::from_utf16(&units).ok()?.replace('\\', "/");
    if target.starts_with('/') || target.contains([':', '\0']) {
        return None;
    }
    Some(target)
}

pub(super) fn map_win_path_in_prefix(prefix_dir: &Path, raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim().trim_matches('"');
    let direct = Path::new(trimmed);
    if direct.is_file() {
        return Some(direct.to_path_buf());
    }
    let normalized = trimmed.replace('\\', "/");
    if let Some(rest) = normalized
        .strip_prefix("C:/")
        .or_else(|| normalized.strip_prefix("c:/"))
    {
        return Some(windows_drive_host_path(&prefix_dir.join("drive_c"), rest));
    }
    if let Some(rest) = normalized
        .strip_prefix("D:/")
        .or_else(|| normalized.strip_prefix("d:/"))
    {
        let via_dosdevice = prefix_dir.join("dosdevices/d:").join(rest);
        if via_dosdevice.is_file() {
            return Some(via_dosdevice);
        }
        if let Some(inst_dir) = infer_instance_dir_from_prefix(prefix_dir) {
            let shared_dir = inst_dir.join("shared/primary-asset");
            if let Some(found) = find_file_case_or_nfc_insensitive(&shared_dir, rest) {
                return Some(found);
            }
        }
    }
    // External game libraries can use any mapped letter. Keep Wine's Z:
    // host root out of resolution, and never walk outside a drive.
    if let Some((drive, _)) = normalized.split_once(":/")
        && let Ok(letter) = validate_drive_letter(drive)
    {
        let root = prefix_dir
            .join("dosdevices")
            .join(format!("{}:", letter.to_ascii_lowercase()));
        return installed_path(&[(format!("{letter}:"), root)], &normalized);
    }
    if normalized.starts_with("/mnt/exevery/") {
        if let Some((_, rel_under_prefix)) = normalized.split_once("/prefix/") {
            let candidate = prefix_dir.join(rel_under_prefix);
            if candidate.exists() {
                return Some(candidate);
            }
        }
        if let Some((_, rel_under_drive_c)) = normalized.split_once("/drive_c/") {
            let candidate = prefix_dir.join("drive_c").join(rel_under_drive_c);
            if candidate.exists() {
                return Some(candidate);
            }
        }
        if let Some(after_mnt) = normalized.strip_prefix(STORED_INSTANCES_ROOT) {
            if let Some((_inst_id, rel_inside)) = after_mnt.split_once('/') {
                if let Some(inst_dir) = infer_instance_dir_from_prefix(prefix_dir) {
                    let candidate = inst_dir.join(rel_inside);
                    if candidate.exists() {
                        return Some(candidate);
                    }
                    if let (Some(parent), Some(fname)) = (
                        candidate.parent(),
                        candidate.file_name().and_then(|n| n.to_str()),
                    ) {
                        if let Some(found) = find_file_case_or_nfc_insensitive(parent, fname) {
                            return Some(found);
                        }
                    }
                }
            }
        }
    }
    let lower = normalized.to_ascii_lowercase();
    if let Some(idx) = lower.find("z:/exeveryshare/") {
        let rel_shared = &normalized[idx + "z:/exeveryshare/".len()..];
        if let Some(inst_dir) = infer_instance_dir_from_prefix(prefix_dir) {
            let candidate = inst_dir.join("shared").join(rel_shared);
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    None
}
