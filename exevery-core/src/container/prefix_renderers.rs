use super::*;

pub(crate) const PE_MACHINE_I386: u16 = 0x014c;
pub(crate) const PE_MACHINE_AMD64: u16 = 0x8664;

/// What a Wine prefix's `drive_c/windows/system32` holds. A pure `win32`
/// prefix has no `syswow64`: its `system32` is the 32-bit directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PrefixArch {
    Win32,
    Win64,
}

/// COFF machine of a PE image, or `None` when `path` is not a PE file.
pub(crate) fn read_pe_machine(path: &Path) -> Option<u16> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = fs::File::open(path).ok()?;
    let mut dos = [0u8; 64];
    f.read_exact(&mut dos).ok()?;
    if &dos[0..2] != b"MZ" {
        return None;
    }
    let pe_off = u32::from_le_bytes([dos[60], dos[61], dos[62], dos[63]]) as u64;
    f.seek(SeekFrom::Start(pe_off)).ok()?;
    let mut sig = [0u8; 6];
    f.read_exact(&mut sig).ok()?;
    if &sig[0..4] != b"PE\0\0" {
        return None;
    }
    Some(u16::from_le_bytes([sig[4], sig[5]]))
}

/// The two independent architecture signals of a prefix: Wine's `#arch=` tag
/// in the `system.reg` header, and the machine of `system32/kernel32.dll`.
/// Either is `None` when absent or unreadable.
pub(crate) fn prefix_arch_signals(prefix_dir: &Path) -> (Option<PrefixArch>, Option<PrefixArch>) {
    use std::io::Read;
    // The tag sits in the header; a hive can be tens of MB, so read only the head.
    let mut head = Vec::new();
    let tagged = fs::File::open(prefix_dir.join("system.reg"))
        .and_then(|f| f.take(8192).read_to_end(&mut head))
        .ok()
        .and_then(|_| {
            String::from_utf8_lossy(&head)
                .lines()
                .find_map(|line| match line.trim() {
                    "#arch=win32" => Some(PrefixArch::Win32),
                    "#arch=win64" => Some(PrefixArch::Win64),
                    _ => None,
                })
        });
    let from_kernel32 =
        match read_pe_machine(&prefix_dir.join("drive_c/windows/system32/kernel32.dll")) {
            Some(PE_MACHINE_I386) => Some(PrefixArch::Win32),
            Some(PE_MACHINE_AMD64) => Some(PrefixArch::Win64),
            _ => None,
        };
    (tagged, from_kernel32)
}

/// Atomically install or restore DXMT's `nvngx.dll` (DLSS calls answered with MetalFX) as
/// `<prefix>/drive_c/windows/system32/nvngx.dll`, where DXMT's NGXCore `FullPath` points.
pub(super) fn sync_metalfx_nvngx_dll(
    prefix_dir: &Path,
    rt_dir: Option<&Path>,
    enable_dxmt_metalfx: bool,
) {
    let sys32_dir = prefix_dir.join("drive_c").join("windows").join("system32");
    if !sys32_dir.is_dir() {
        return;
    }
    let target_nvngx = sys32_dir.join("nvngx.dll");
    let backup_dir = prefix_dir
        .join(".exevery-runtime-links")
        .join("metalfx-backup");
    let backup_nvngx = backup_dir.join("nvngx.dll.wine-placeholder");
    let marker_file = backup_dir.join("nvngx.metalfx-installed");

    let source = rt_dir.and_then(|rt| {
        [
            rt.join("renderers/dxmt/x86_64-windows/nvngx.dll"),
            rt.join("renderers/dxmt/nvngx.dll"),
            rt.join("wine/lib/wine/x86_64-windows/nvngx.dll"),
            rt.join("wine/lib/wine/dxgi/dxmt/aarch64-windows/nvngx.dll"),
        ]
        .into_iter()
        .find(|p| p.is_file())
    });
    let _ = sync_metalfx_file(
        &target_nvngx,
        &backup_nvngx,
        &marker_file,
        source.as_deref(),
        enable_dxmt_metalfx,
    );
}

fn sync_metalfx_file(
    target: &Path,
    backup: &Path,
    marker: &Path,
    source: Option<&Path>,
    enable: bool,
) -> anyhow::Result<()> {
    use crate::redist::sha256_file;
    let installed = marker.try_exists()?;
    if !enable && !installed {
        return Ok(());
    }
    let present = target.try_exists()?;
    if installed && present {
        // Only undo our own installation. Older markers contained just "1",
        // so we can only identify those files with the matching runtime.
        let fingerprint = fs::read_to_string(marker)?;
        let expected = if fingerprint == "1" {
            let Some(source) = source else { return Ok(()) };
            sha256_file(source)?
        } else {
            fingerprint
        };
        if sha256_file(target)? != expected {
            return Ok(());
        }
        if enable && source.is_some_and(|p| sha256_file(p).is_ok_and(|s| s == expected)) {
            return Ok(());
        }
    }
    if enable {
        let Some(source) = source else { return Ok(()) };
        if let Some(dir) = marker.parent() {
            fs::create_dir_all(dir)?;
        }
        if !installed && present {
            if backup.try_exists()? {
                return Ok(());
            }
            copy_metalfx_file(target, backup)?;
        }
        let fingerprint = sha256_file(source)?;
        copy_metalfx_file(source, target)?;
        fs::write(marker, fingerprint)?;
    } else {
        // No backup means no DLL existed before MetalFX was enabled.
        if backup.try_exists()? {
            copy_metalfx_file(backup, target)?;
            fs::remove_file(backup)?;
        } else if present {
            fs::remove_file(target)?;
        }
        fs::remove_file(marker)?;
    }
    Ok(())
}

fn copy_metalfx_file(from: &Path, to: &Path) -> std::io::Result<()> {
    let tmp = to.with_extension("exevery-tmp");
    let result = fs::copy(from, &tmp).and_then(|_| fs::rename(&tmp, to));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
