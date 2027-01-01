//! Whether a program declares its DPI awareness.
//!
//! A program that says so sees every pixel of the display already; one that
//! does not is shown a display of 96 DPI and enlarged, as on Windows. Only the
//! latter gains from a game's full display resolution
//! (`ContainerConfig::game_render_scales`, 100). Windows and Wine read the
//! manifest inside the program first and `<program>.manifest` beside it only
//! without one. A program can also declare itself with a call as it starts,
//! which cannot be told from the file.

use std::fs::{File, OpenOptions};
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::Path;

const HEADERS: usize = 4096;
const RESOURCES: usize = 256 * 1024;
const MANIFEST: usize = 256 * 1024;
const RT_MANIFEST: u32 = 24;

/// `None` when the file cannot be read or is no Windows program.
pub(super) fn declares_dpi_awareness(exe: &Path) -> Option<bool> {
    let file = open_file(exe)?;
    let head = read(&file, 0, HEADERS)?;
    let pe = u32_at(&head, 0x3c)? as usize;
    if head.get(..2)? != b"MZ" || head.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let manifest = embedded_manifest(&file, &head, pe).or_else(|| {
        let mut beside = exe.as_os_str().to_owned();
        beside.push(".manifest");
        let text = read(&open_file(Path::new(&beside))?, 0, MANIFEST + 1)?;
        (text.len() <= MANIFEST).then_some(text)
    });
    Some(manifest.is_some_and(|text| manifest_is_aware(&text)))
}

/// A regular file, or a link to one. A game's folder can hold anything, and
/// opening a pipe or a device must not wait: the open file is asked what it is.
fn open_file(path: &Path) -> Option<File> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    file.metadata().ok()?.is_file().then_some(file)
}

fn read(file: &File, offset: u64, max: usize) -> Option<Vec<u8>> {
    let mut data = vec![0; max];
    let mut have = 0;
    while have < max {
        match file.read_at(&mut data[have..], offset + have as u64).ok()? {
            0 => break,
            n => have += n,
        }
    }
    data.truncate(have);
    Some(data)
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        data.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        data.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

fn embedded_manifest(file: &File, head: &[u8], pe: usize) -> Option<Vec<u8>> {
    let options = pe + 24;
    let directories = options
        + match u16_at(head, options)? {
            0x010b => 96,
            0x020b => 112,
            _ => return None,
        };
    let root = u32_at(head, directories + 2 * 8)?;
    if root == 0 {
        return None;
    }
    let sections = options + u16_at(head, pe + 20)? as usize;
    // Where the bytes at an address lie in the file, and how many follow.
    let offset = |rva: u32| {
        (0..u16_at(head, pe + 6)? as usize).find_map(|i| {
            let section = sections + i * 40;
            let start = u32_at(head, section + 12)?;
            let size = u32_at(head, section + 16)?;
            let within = rva.checked_sub(start).filter(|n| *n < size)?;
            Some((
                u64::from(u32_at(head, section + 20)?) + u64::from(within),
                (size - within) as usize,
            ))
        })
    };
    let (at, left) = offset(root)?;
    let tree = read(file, at, left.min(RESOURCES))?;
    // Type, then name, then language; the first of each names the manifest.
    let entry = |directory: usize, id: Option<u32>| {
        let count =
            u16_at(&tree, directory + 12)? as usize + u16_at(&tree, directory + 14)? as usize;
        (0..count).find_map(|i| {
            let entry = directory + 16 + i * 8;
            let found = u32_at(&tree, entry)?;
            (id.is_none() || id == Some(found))
                .then(|| u32_at(&tree, entry + 4))
                .flatten()
        })
    };
    let below = |value: u32| (value & 0x7fff_ffff) as usize;
    let names = entry(0, Some(RT_MANIFEST))?;
    let languages = entry(below(names), None)?;
    let data = below(entry(below(languages), None)?);
    let (at, left) = offset(u32_at(&tree, data)?)?;
    let size = u32_at(&tree, data + 4)? as usize;
    read(file, at, size.min(left).min(MANIFEST))
}

/// `dpiAwareness` (2016) goes before `dpiAware` (2005) where a manifest has
/// both, as in Wine's `SYSPARAMS_Init`.
fn manifest_is_aware(manifest: &[u8]) -> bool {
    let text = if manifest.starts_with(&[0xff, 0xfe]) {
        let units: Vec<u16> = manifest[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(manifest).into_owned()
    }
    .to_ascii_lowercase();
    let known = ["unaware", "system", "permonitor", "permonitorv2"];
    if let Some(first) = element(&text, "dpiawareness")
        .and_then(|value| value.split(',').map(str::trim).find(|v| known.contains(v)))
    {
        return first != "unaware";
    }
    element(&text, "dpiaware")
        .is_some_and(|value| ["true", "true/pm", "per monitor"].contains(&value.trim()))
}

/// The text of the first element of that name, whatever its prefix.
fn element<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = text;
    while let Some(at) = rest.find(name) {
        let (before, after) = (&rest[..at], &rest[at + name.len()..]);
        rest = after;
        let tag = before.rfind('<').map(|i| &before[i + 1..]);
        let opens = tag.is_some_and(|prefix| {
            prefix.is_empty()
                || prefix.strip_suffix(':').is_some_and(|p| {
                    p.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                })
        });
        if opens && after.starts_with(|c: char| c == '>' || c.is_ascii_whitespace()) {
            let open = after.find('>')?;
            if after[..open].ends_with('/') {
                continue;
            }
            let value = &after[open + 1..];
            return Some(&value[..value.find('<')?]);
        }
    }
    None
}
