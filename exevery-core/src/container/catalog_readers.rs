//! Read-only format adapters for library scripts. No database or registry
//! handle crosses the script boundary.
use super::*;
use bson::raw::RawDocument;
use mlua::{Lua, Table};
use rusqlite::{Connection, OpenFlags};
use std::io::Read;
pub(super) fn read_bounded(path: &Path, limit: u64) -> Option<Vec<u8>> {
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

fn field<'a>(input: &mut &'a [u8]) -> Option<&'a [u8]> {
    let mut len = 0usize;
    for shift in (0..32).step_by(7) {
        let (&byte, rest) = input.split_first()?;
        *input = rest;
        len |= usize::from(byte & 127) << shift;
        if byte < 128 {
            let (value, rest) = input.split_at_checked(len)?;
            *input = rest;
            return Some(value);
        }
    }
    None
}

// MMKV appends replacements and tombstones. Ignore unused pages (including
// stale paths) and reject partial snapshots rather than pruning on a bad read.
pub(super) fn catalog(bytes: &[u8]) -> Option<BTreeMap<&str, serde_json::Value>> {
    let size = u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
    let mut input = bytes[4..].get(..size)?;
    // MMKV's initial map size is a varint placeholder, not the current length.
    let skip = input.iter().take(5).position(|b| *b < 128)? + 1;
    input = &input[skip..];
    let mut games = BTreeMap::new();
    while !input.is_empty() {
        let key = std::str::from_utf8(field(&mut input)?).ok()?;
        let mut value = field(&mut input)?;
        if value.is_empty() {
            games.remove(key);
            continue;
        }
        let game: serde_json::Value = serde_json::from_slice(field(&mut value)?).ok()?;
        if !value.is_empty() {
            return None;
        }
        games.insert(key, game);
        if games.len() > 256 {
            return None;
        }
    }
    Some(games)
}

// Only the local target and the one game selector are relevant. Never execute
// the .lnk or forward arbitrary arguments, icon paths or working directories.
pub(super) fn shortcut_matches(bytes: &[u8], launcher: &str, selector: &str) -> Option<bool> {
    fn u32_at(b: &[u8], offset: usize) -> Option<usize> {
        Some(u32::from_le_bytes(b.get(offset..offset + 4)?.try_into().ok()?) as usize)
    }
    fn take_string<'a>(b: &mut &'a [u8], width: usize) -> Option<&'a [u8]> {
        let len = u16::from_le_bytes(b.get(..2)?.try_into().ok()?) as usize;
        let (s, rest) = b[2..].split_at_checked(len * width)?;
        *b = rest;
        Some(s)
    }
    if u32_at(bytes, 0)? != 76
        || bytes.get(4..20)? != [1, 20, 2, 0, 0, 0, 0, 0, 192, 0, 0, 0, 0, 0, 0, 70]
    {
        return None;
    }
    let flags = u32_at(bytes, 20)?;
    if flags & 0xa2 != 0xa2 {
        return None;
    }
    let mut tail = bytes.get(76..)?;
    if flags & 1 != 0 {
        take_string(&mut tail, 1)?;
    }
    let (info, rest) = tail.split_at_checked(u32_at(tail, 0)?)?;
    if u32_at(info, 8)? & 1 == 0 {
        return None;
    }
    let local = info.get(u32_at(info, 16)?..)?;
    let target = std::str::from_utf8(local.split(|b| *b == 0).next()?).ok()?;
    if !target.replace('\\', "/").eq_ignore_ascii_case(launcher) {
        return None;
    }
    tail = rest;
    for bit in [4, 8, 16] {
        if flags & bit != 0 {
            take_string(&mut tail, 2)?;
        }
    }
    let arg = take_string(&mut tail, 2)?;
    let arg = arg.strip_suffix(&[0, 0]).unwrap_or(arg);
    Some(
        arg.chunks_exact(2)
            .map(|u| u16::from_le_bytes([u[0], u[1]]))
            .eq(selector.encode_utf16()),
    )
}

fn identifier(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

// Keep the WAL view of a running app. A script names a table, a column, the
// column that gives a row its type and the types wanted. It never writes SQL.
// Two string fields are projected instead of decoding full documents.
pub(super) fn pairs(
    path: &Path,
    source: &[String],
    fields: Vec<String>,
) -> Option<Vec<(String, String)>> {
    let [value, items, meta, first, second] = fields.as_slice() else {
        return None;
    };
    let [table, column, kind, types @ ..] = source else {
        return None;
    };
    if ![table, column, kind].iter().all(|n| identifier(n)) || !(1..=8).contains(&types.len()) {
        return None;
    }
    let marks = vec!["?"; types.len()].join(",");
    let sql = format!(
        "SELECT \"{column}\" FROM \"{table}\" WHERE \"{kind}\" IN ({marks}) \
         AND typeof(\"{column}\")='blob' AND length(\"{column}\") BETWEEN 5 AND 4194304 LIMIT 2048"
    );
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    db.busy_timeout(std::time::Duration::from_millis(100))
        .ok()?;
    // Whatever the database holds, the read ends: the watch interrupts it.
    let interrupt = db.get_interrupt_handle();
    let (done, waiting) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        if waiting.recv_timeout(std::time::Duration::from_secs(2))
            == Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        {
            interrupt.interrupt();
        }
    });
    let _done = done;
    let mut stmt = db.prepare(&sql).ok()?;
    let mut rows = stmt.query(rusqlite::params_from_iter(types)).ok()?;
    let mut out = vec![];
    while let Some(row) = rows.next().ok()? {
        let Ok(bytes) = row.get_ref(0).ok()?.as_blob() else {
            continue;
        };
        let Ok(doc) = RawDocument::from_bytes(bytes) else {
            continue;
        };
        let mut visit = |record: &RawDocument| {
            let Ok(entries) = record.get_array(items) else {
                return;
            };
            for entry in entries
                .into_iter()
                .flatten()
                .filter_map(|e| e.as_document())
            {
                let Ok(data) = entry.get_document(meta) else {
                    continue;
                };
                if let (Ok(a), Ok(b)) = (data.get_str(first), data.get_str(second))
                    && a.len() <= 256
                    && b.len() <= 256
                    && out.len() < 16384
                {
                    out.push((a.to_owned(), b.to_owned()));
                }
            }
        };
        if let Ok(item) = doc.get_document(value) {
            visit(item)
        } else if let Ok(array) = doc.get_array(value) {
            for item in array.into_iter().flatten().filter_map(|e| e.as_document()) {
                visit(item)
            }
        }
    }
    Some(out)
}

pub(super) fn sections(
    lua: &Lua,
    prefix: &Path,
    parents: Vec<String>,
    expand: bool,
) -> mlua::Result<Table> {
    let result = lua.create_table()?;
    let Ok(raw) = fs::read_to_string(prefix.join("system.reg")) else {
        return Ok(result);
    };
    for section in raw.trim_start_matches('[').split("\n[") {
        let Some((key, values)) = section.split_once(']') else {
            continue;
        };
        let Some((parent, name)) = key.rsplit_once(r"\\") else {
            continue;
        };
        let normalized = parent.replace(r"\\", "/").to_ascii_lowercase();
        let Some(parent) = normalized.strip_prefix("software/") else {
            continue;
        };
        let parent = parent.strip_prefix("wow6432node/").unwrap_or(parent);
        if !parents.iter().any(|p| p == parent) || !open_parent(parent) {
            continue;
        }
        let row = lua.create_table()?;
        row.set("name", name)?;
        row.set("parent", parent)?;
        let fields = lua.create_table()?;
        for line in values.lines() {
            let Some((key, v)) = line.split_once('=') else {
                continue;
            };
            let Some(key) = key.strip_prefix('"').and_then(|k| k.strip_suffix('"')) else {
                continue;
            };
            let v = if expand {
                v.strip_prefix("str(2):").unwrap_or(v)
            } else {
                v
            };
            if let Some(value) = super::fonts::cjk_wine_value_name(v)
                && !value.trim().is_empty()
                && !value.chars().any(char::is_control)
            {
                fields.set(key.to_ascii_lowercase(), value)?;
            }
        }
        row.set("fields", fields)?;
        result.raw_push(row)?;
    }
    Ok(result)
}

fn open_parent(parent: &str) -> bool {
    let own = ["microsoft", "wine", "classes", "policies"];
    parent == "microsoft/windows/currentversion/uninstall"
        || !own.contains(&parent.split('/').next().unwrap_or(""))
}
