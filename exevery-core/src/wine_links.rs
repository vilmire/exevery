//! Windows symbolic links and junctions, as Wine keeps them on the disk: an
//! entry named `name?` whose `user.WINEREPARSE` attribute is the reparse data.
//! The Mac does not follow them by itself.

use std::path::{Component, Path, PathBuf};

const JUNCTION: u32 = 0xA000_0003;
const SYMLINK: u32 = 0xA000_000C;
/// Wine and Windows give up on a loop too.
const DEPTH: u8 = 8;

/// Where `relative`, a path below `drive_c`, is on the disk. A part that is not
/// there, or a link that leaves `drive_c`, stays as written.
pub(crate) fn follow(drive_c: &Path, relative: &str) -> PathBuf {
    walk(drive_c, Path::new(relative), DEPTH).unwrap_or_else(|| drive_c.join(relative))
}

fn walk(drive_c: &Path, relative: &Path, depth: u8) -> Option<PathBuf> {
    let mut at = drive_c.to_path_buf();
    for part in relative.components() {
        match part {
            Component::Normal(name) => {
                let direct = at.join(name);
                if direct.exists() {
                    at = direct;
                    continue;
                }
                let mut marked = name.to_os_string();
                marked.push("?");
                let Some(data) = reparse_data(&at.join(marked)) else {
                    at = direct;
                    continue;
                };
                let (target, from_drive) = target(&data)?;
                let mut inside = if from_drive {
                    PathBuf::new()
                } else {
                    at.strip_prefix(drive_c).ok()?.to_path_buf()
                };
                for step in target.split('\\') {
                    match step {
                        "" | "." => {}
                        ".." => {
                            if !inside.pop() {
                                return None;
                            }
                        }
                        step if step.contains(['/', ':']) => return None,
                        step => inside.push(step),
                    }
                }
                at = walk(drive_c, &inside, depth.checked_sub(1)?)?;
            }
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(at)
}

/// The target, and whether it is counted from the root of C:.
fn target(data: &[u8]) -> Option<(String, bool)> {
    let word = |at: usize| Some(u16::from_le_bytes([*data.get(at)?, *data.get(at + 1)?]));
    let tag = u32::from(word(0)?) | u32::from(word(2)?) << 16;
    let (names, relative) = match tag {
        SYMLINK => (20, word(16)? & 1 == 1),
        JUNCTION => (16, false),
        _ => return None,
    };
    let start = names + usize::from(word(8)?);
    let name = data.get(start..start + usize::from(word(10)?))?;
    let units: Vec<u16> = name
        .chunks_exact(2)
        .map(|unit| u16::from_le_bytes([unit[0], unit[1]]))
        .collect();
    let name = String::from_utf16(&units).ok()?;
    if relative {
        // A leading backslash is the root of the drive the link is on.
        let from_drive = name.starts_with('\\');
        return Some((name, from_drive));
    }
    let path = name.strip_prefix(r"\??\")?;
    let path = path
        .strip_prefix("C:")
        .or_else(|| path.strip_prefix("c:"))?;
    Some((path.to_owned(), true))
}

#[cfg(target_os = "macos")]
fn reparse_data(path: &Path) -> Option<Vec<u8>> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    // Windows limits reparse data to 16 KiB.
    let mut data = vec![0u8; 16 * 1024];
    // SAFETY: both names end in NUL and the buffer is as large as the size given.
    let length = unsafe {
        libc::getxattr(
            path.as_ptr(),
            c"user.WINEREPARSE".as_ptr(),
            data.as_mut_ptr().cast(),
            data.len(),
            0,
            libc::XATTR_NOFOLLOW,
        )
    };
    data.truncate(usize::try_from(length).ok()?);
    Some(data)
}

#[cfg(not(target_os = "macos"))]
fn reparse_data(_: &Path) -> Option<Vec<u8>> {
    None
}
