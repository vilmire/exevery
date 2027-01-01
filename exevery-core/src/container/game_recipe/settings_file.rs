//! A recipe can change an existing, unambiguous display setting. It cannot
//! name a file, section or key, create settings, or supply text to insert.
use super::*;
use std::{
    io::Read,
    ops::Range,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
};

const FIELDS: [&str; 4] = [
    "iniVsync",
    "iniFullscreen",
    "iniFps",
    "iniHardwareAcceleration",
];
const SECTIONS: [&str; 5] = ["display", "graphics", "video", "rendering", "window"];
const LIMIT: u64 = 256 * 1024;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    file: String,
    edits: Vec<Edit>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    section: String,
    key: String,
    before: String,
    after: String,
}

pub fn field(key: &str) -> Option<&'static str> {
    Some(match key {
        "vsync" => "iniVsync",
        "fullscreen" | "windowed" => "iniFullscreen",
        "maxfps" => "iniFps",
        "hardwareacceleration" => "iniHardwareAcceleration",
        _ => return None,
    })
}

// Preserve the program's spelling, including the polarity of Windowed.
fn scalar(key: &str, original: &str, wanted: &Value) -> Result<(Value, String)> {
    if key == "maxfps" {
        let old = original.parse::<u64>()?;
        let new = wanted.as_u64().context("Expected a frame limit")?;
        ensure!(
            old.to_string() == original && old <= 360 && (new == 0 || (15..=360).contains(&new)),
            "Unsupported frame limit"
        );
        return Ok((json!(old), new.to_string()));
    }
    let inverted = key == "windowed";
    let on = wanted.as_bool().context("Expected an on/off choice")? ^ inverted;
    for (yes, no) in [
        ("1", "0"),
        ("True", "False"),
        ("true", "false"),
        ("TRUE", "FALSE"),
        ("On", "Off"),
        ("on", "off"),
        ("ON", "OFF"),
        ("Yes", "No"),
        ("yes", "no"),
        ("YES", "NO"),
    ] {
        if original == yes || original == no {
            return Ok((
                json!((original == yes) ^ inverted),
                (if on { yes } else { no }).into(),
            ));
        }
    }
    bail!("Unknown on/off value")
}

/// Names accepted by the settings editor and other writers sharing its history.
pub fn program_ini_filenames(stem: &str) -> Vec<String> {
    let mut names = vec![String::from("settings.ini"), String::from("config.ini")];
    let own = format!("{}.ini", stem.nfc().collect::<String>().to_lowercase());
    if !matches!(
        own.as_str(),
        "ddraw.ini" | "desktop.ini" | "system.ini" | "win.ini"
    ) && !names.contains(&own)
    {
        names.push(own);
    }
    names
}

fn settings(exe: &Path) -> Result<(PathBuf, String)> {
    let dir = exe.parent().context("Missing application folder")?;
    ensure!(
        fs::symlink_metadata(dir)?.is_dir(),
        "Invalid application folder"
    );
    let stem = exe
        .file_stem()
        .and_then(|s| s.to_str())
        .context("Missing executable name")?;
    let names = program_ini_filenames(stem);
    let mut path = None;
    for item in fs::read_dir(dir)? {
        let item = item?;
        let name = item.file_name();
        let Some(name) = name.to_str() else { continue };
        let folded = name.nfc().collect::<String>().to_lowercase();
        let plain = folded.trim_end_matches([' ', '.']);
        if names.iter().any(|name| name == plain) {
            ensure!(plain == folded && path.is_none(), "Ambiguous settings file");
            path = Some(item.path());
        }
    }
    let path = path.context("No supported settings file")?;
    let original = fs::symlink_metadata(&path)?;
    ensure!(original.is_file(), "Expected a settings file");
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file()
            && meta.nlink() == 1
            && !meta.permissions().readonly()
            && meta.len() <= LIMIT
            && (meta.dev(), meta.ino()) == (original.dev(), original.ino()),
        "Unsafe or unsupported settings file"
    );
    let mut text = String::new();
    file.take(LIMIT + 1).read_to_string(&mut text)?;
    ensure!(
        text.len() as u64 == meta.len() && !text.contains('\0'),
        "Invalid settings file"
    );
    Ok((path, text))
}

struct Entry {
    section: String,
    key: String,
    span: Range<usize>,
}

// Keep offsets into the original UTF-8 bytes. Formatting, comments, BOM and
// line endings are not reconstructed, including during a later undo.
fn entries(text: &str) -> Result<BTreeMap<&'static str, Entry>> {
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut offset = text.len() - body.len();
    let mut section = String::new();
    let mut seen = BTreeSet::new();
    let mut out = BTreeMap::new();
    for raw in body.split_inclusive('\n') {
        let start = offset;
        offset += raw.len();
        let line = raw.trim_end_matches('\n');
        let line = line.strip_suffix('\r').unwrap_or(line);
        ensure!(!line.contains(['\r', '\u{feff}']), "Invalid settings line");
        let content = line.split([';', '#']).next().unwrap_or_default();
        let trimmed = content.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(header) = trimmed.strip_prefix('[') {
            let title = header
                .strip_suffix(']')
                .context("Invalid settings section")?;
            ensure!(!title.contains(['[', ']']), "Invalid settings section");
            section = title.trim().to_ascii_lowercase();
            if SECTIONS.contains(&section.as_str()) {
                ensure!(seen.insert(section.clone()), "Duplicate settings section");
            }
            continue;
        }
        if !SECTIONS.contains(&section.as_str()) {
            continue;
        }
        let (name, rhs) = content
            .split_once('=')
            .context("Unsupported settings line")?;
        let key = name.trim().to_ascii_lowercase();
        let Some(field) = field(&key) else { continue };
        let pos = start + content.len() - rhs.trim_start().len();
        let entry = Entry {
            section: section.clone(),
            key,
            span: pos..pos + rhs.trim().len(),
        };
        ensure!(out.insert(field, entry).is_none(), "Ambiguous settings key");
    }
    Ok(out)
}

pub(super) fn plan(
    _prefix: &Path,
    exe: &Path,
    recipe: &Value,
    previous: Option<&Value>,
) -> Result<Plan> {
    let mut plan = Plan::default();
    if previous.is_none() && !FIELDS.iter().any(|&f| recipe.get(f).is_some()) {
        return Ok(plan);
    }
    let (path, text) = settings(exe)?;
    let identity = digest(&json!(path));
    // Expose the selected setting, keeping the host path private.
    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .context("Invalid settings file")?;
    let entries = entries(&text)?;
    let mut replacements = Vec::new();
    if let Some(receipt) = previous {
        let receipt: Receipt = serde_json::from_value(receipt.clone())?;
        ensure!(
            receipt.file == identity && !receipt.edits.is_empty(),
            "Settings file changed"
        );
        let mut seen = BTreeSet::new();
        for edit in receipt.edits {
            let field = field(&edit.key).context("Invalid settings history")?;
            ensure!(
                seen.insert(field) && SECTIONS.contains(&edit.section.as_str()),
                "Invalid settings history"
            );
            let sample = if field == "iniFps" {
                json!(0)
            } else {
                json!(false)
            };
            let (after, _) = scalar(&edit.key, &edit.after, &sample)?;
            let (before, expected) = scalar(&edit.key, &edit.before, &after)?;
            ensure!(expected == edit.after, "Invalid settings history");
            if before == after {
                continue;
            }
            let Some(entry) = entries.get(field) else {
                continue;
            };
            if entry.key != edit.key
                || entry.section != edit.section
                || text[entry.span.clone()] != edit.after
            {
                continue;
            }
            plan.changes
                .push(json!({"field":field,"before":after,"after":before,"target":format!("{filename} [{}] {}: {} → {}",entry.section,entry.key,edit.after,edit.before)}));
            replacements.push((entry.span.clone(), edit.before));
        }
    } else {
        let mut edits = Vec::new();
        for field in FIELDS {
            let Some(wanted) = recipe.get(field) else {
                continue;
            };
            let entry = entries.get(field).context("Setting is unavailable")?;
            let old = &text[entry.span.clone()];
            let (before, next) = scalar(&entry.key, old, wanted)?;
            edits.push(Edit {
                section: entry.section.clone(),
                key: entry.key.clone(),
                before: old.into(),
                after: next.clone(),
            });
            if old == next {
                continue;
            }
            plan.changes
                .push(json!({"field":field,"before":before,"after":wanted,"target":format!("{filename} [{}] {}: {old} → {next}",entry.section,entry.key)}));
            replacements.push((entry.span.clone(), next));
        }
        if !edits.is_empty() {
            let dest = if replacements.is_empty() {
                &mut plan.retained
            } else {
                &mut plan.receipt
            };
            *dest = serde_json::to_value(Receipt {
                file: identity,
                edits,
            })?;
        }
    }
    if !replacements.is_empty() {
        let mut next = text.clone();
        replacements.sort_by_key(|(span, _)| std::cmp::Reverse(span.start));
        for (span, replacement) in replacements {
            next.replace_range(span, &replacement);
        }
        ensure!(next.len() as u64 <= LIMIT, "Settings file too large");
        plan.files
            .push((path, Some(text.into_bytes()), Some(next.into_bytes())));
    }
    Ok(plan)
}

// The history panel needs at most one bounded file read per program.
pub(super) struct Snapshot {
    file: String,
    text: String,
    map: BTreeMap<&'static str, Entry>,
}
impl Snapshot {
    pub(super) fn read(exe: &Path) -> Result<Self> {
        let (path, text) = settings(exe)?;
        let map = entries(&text)?;
        Ok(Self {
            file: digest(&json!(path)),
            text,
            map,
        })
    }
    pub(super) fn current(&self, receipt: &Value, name: &str) -> Result<Value> {
        ensure!(receipt["file"] == self.file, "Settings file changed");
        let entry = self.map.get(name).context("Setting is unavailable")?;
        let edits = receipt["edits"]
            .as_array()
            .context("Invalid settings history")?;
        ensure!(
            edits
                .iter()
                .any(|e| e["key"] == entry.key && e["section"] == entry.section),
            "Settings file changed"
        );
        let sample = if name == "iniFps" {
            json!(0)
        } else {
            json!(false)
        };
        Ok(scalar(&entry.key, &self.text[entry.span.clone()], &sample)?.0)
    }
}
