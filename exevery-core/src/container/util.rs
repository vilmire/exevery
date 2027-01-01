use super::*;

pub(super) fn nfc_string(value: &str) -> String {
    value.nfc().collect()
}

pub(super) fn nfc_lower(value: &str) -> String {
    value.nfc().collect::<String>().to_lowercase()
}

pub(super) fn find_file_case_or_nfc_insensitive(dir: &Path, target_name: &str) -> Option<PathBuf> {
    let direct = dir.join(target_name);
    if direct.is_file() {
        return Some(direct);
    }
    let want = nfc_lower(target_name);
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() {
            if let Some(fname) = p.file_name().and_then(|n| n.to_str()) {
                if nfc_lower(fname) == want {
                    return Some(p);
                }
            }
        }
    }
    None
}

pub(super) fn read_file_sig(path: &Path) -> Option<(u64, Vec<u8>)> {
    use std::io::Read;
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 {
        return None;
    }
    let mut f = fs::File::open(path).ok()?;
    let mut buf = vec![0u8; meta.len().min(4096) as usize];
    let n = f.read(&mut buf).ok()?;
    buf.truncate(n);
    Some((meta.len(), buf))
}

#[cfg(unix)]
pub(super) fn paths_share_storage(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    let Ok(ma) = fs::metadata(a) else {
        return false;
    };
    let Ok(mb) = fs::metadata(b) else {
        return false;
    };
    use std::os::unix::fs::MetadataExt;
    ma.dev() == mb.dev() && ma.ino() == mb.ino()
}

#[cfg(not(unix))]
pub(super) fn paths_share_storage(a: &Path, b: &Path) -> bool {
    a == b
}

/// Create `dst` as a fresh owned file from `src`. The destination entry must not
/// exist yet; no hard links or symlinks into user-owned trees are created.
pub fn copy_exclusive_owned_file(src: &Path, dst: &Path) -> std::io::Result<u64> {
    if let Some(parent) = dst.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    if fs::symlink_metadata(dst).is_ok() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            format!("destination already exists: {}", dst.display()),
        ));
    }
    let src_meta = fs::metadata(src)?;
    if !src_meta.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("source is not a regular file: {}", src.display()),
        ));
    }
    let len = src_meta.len();
    if copy_exclusive_owned_file_clone(src, dst).is_ok() {
        return Ok(len);
    }
    copy_exclusive_owned_file_stream(src, dst)
}

pub(crate) fn copy_exclusive_owned_file_stream(src: &Path, dst: &Path) -> std::io::Result<u64> {
    let mut input = fs::File::open(src)?;
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dst)?;
    std::io::copy(&mut input, &mut output)
}

#[cfg(target_os = "macos")]
pub(super) fn copy_exclusive_owned_file_clone(src: &Path, dst: &Path) -> std::io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let src_c = CString::new(src.as_os_str().as_bytes()).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "invalid source path for clonefile",
        )
    })?;
    let dst_c = CString::new(dst.as_os_str().as_bytes()).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "invalid destination path for clonefile",
        )
    })?;
    let rc = unsafe { libc::clonefile(src_c.as_ptr(), dst_c.as_ptr(), 0) };
    if rc == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(not(target_os = "macos"))]
pub(super) fn copy_exclusive_owned_file_clone(_src: &Path, _dst: &Path) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "clonefile is only available on macOS",
    ))
}

#[cfg(unix)]
pub(super) fn chmod_user_writable_if_regular_file(path: &Path, bits: u32) {
    use std::os::unix::fs::PermissionsExt;
    let Ok(meta) = fs::symlink_metadata(path) else {
        return;
    };
    if !meta.is_file() || meta.file_type().is_symlink() {
        return;
    }
    if let Ok(meta) = fs::metadata(path) {
        let mut perms = meta.permissions();
        perms.set_mode(perms.mode() | bits);
        let _ = fs::set_permissions(path, perms);
    }
}

/// Clones `src` to `dst` with `clonefile(2)`, or copies it where the volume
/// cannot clone or `dst` is on another one.
pub fn clone_or_copy_file(src: &Path, dst: &Path) -> std::io::Result<u64> {
    if paths_share_storage(src, dst) {
        return fs::metadata(src).map(|m| m.len());
    }
    if let Some(parent) = dst.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            let _ = fs::create_dir_all(parent);
        }
    }
    // Replace `dst` as a directory entry rather than writing or chmod-ing
    // through it: a symlink or hard link at `dst` would otherwise carry the
    // change to a file outside the prefix, such as a runtime DLL.
    if fs::symlink_metadata(dst).is_ok_and(|m| !m.is_dir()) {
        let _ = fs::remove_file(dst);
    }
    #[cfg(target_os = "macos")]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        use std::os::unix::fs::PermissionsExt;

        if let (Ok(src_c), Ok(dst_c)) = (
            CString::new(src.as_os_str().as_bytes()),
            CString::new(dst.as_os_str().as_bytes()),
        ) {
            let rc = unsafe { libc::clonefile(src_c.as_ptr(), dst_c.as_ptr(), 0) };
            if rc == 0 {
                if let Ok(meta) = fs::metadata(dst) {
                    let mut perms = meta.permissions();
                    let mode = perms.mode();
                    if mode & 0o200 == 0 {
                        perms.set_mode(mode | 0o200);
                        let _ = fs::set_permissions(dst, perms);
                    }
                    return Ok(meta.len());
                }
                return Ok(0);
            }
        }
    }
    #[cfg(unix)]
    chmod_user_writable_if_regular_file(dst, 0o600);
    // A copy a full disk cut short would pass for the whole file later.
    let copied = fs::copy(src, dst).inspect_err(|_| {
        let _ = fs::remove_file(dst);
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(dst) {
            let mut perms = meta.permissions();
            let mode = perms.mode();
            if mode & 0o200 == 0 {
                perms.set_mode(mode | 0o200);
                let _ = fs::set_permissions(dst, perms);
            }
        }
    }
    Ok(copied)
}
