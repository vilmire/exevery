//! Explicit offline choices for one program. No installer, system folder,
//! environment variable or arbitrary registry path is part of a recipe.
use super::*;
use crate::redist::{self, Arch};
use std::io::Read;
use std::os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt};

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    component: Option<Installed>,
    registry: Option<Registry>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Installed {
    pack: String,
    files: BTreeMap<String, String>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Registry {
    created: bool,
    values: BTreeMap<String, Entry>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    before: Option<String>,
    after: String,
}

fn open_file(path: &Path, limit: u64) -> Result<(fs::File, u64)> {
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.nlink() == 1 && meta.len() <= limit,
        "Expected a private regular file"
    );
    Ok((file, meta.len()))
}

pub fn read_file(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let (file, length) = open_file(path, limit)?;
    let mut bytes = Vec::with_capacity(length as usize);
    file.take(length).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 == length, "File changed while reading");
    Ok(bytes)
}

fn program(exe: &Path, imports: bool) -> Result<(Arch, Vec<String>)> {
    // The address-space override only needs the headers.
    let (file, length) = open_file(exe, u64::MAX)?;
    let mut header = [0u8; 64];
    file.read_exact_at(&mut header, 0)?;
    let pe = u32::from_le_bytes(header[60..64].try_into()?) as usize;
    let mut coff = [0u8; 24];
    file.read_exact_at(&mut coff, pe as u64)?;
    ensure!(
        header.starts_with(b"MZ")
            && coff.starts_with(b"PE\0\0")
            && (u16::from_le_bytes(coff[22..24].try_into()?) & 0x2000) == 0,
        "Expected an executable"
    );
    let arch = Arch::from_pe_machine(u16::from_le_bytes(coff[4..6].try_into()?))
        .context("Unsupported program architecture")?;
    let names = if imports {
        // A string in a data section is not evidence the program imports a DLL.
        ensure!(
            length <= 512 << 20,
            "Program too large for import inspection"
        );
        let mut bytes = vec![0u8; length as usize];
        file.read_exact_at(&mut bytes, 0)?;
        pe::parse_pe_import_and_resource_tables(&bytes, pe).0
    } else {
        Vec::new()
    };
    Ok((arch, names))
}

pub fn checksum(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn dedicated_folder(exe: &Path) -> Result<PathBuf> {
    let folder = exe.parent().context("Missing program folder")?;
    for item in fs::read_dir(folder)? {
        let name = item?.file_name();
        let lower = name
            .to_string_lossy()
            .trim_end_matches([' ', '.'])
            .to_ascii_lowercase();
        if lower.ends_with(".exe") || lower.ends_with(".com") || lower.ends_with(".scr") {
            ensure!(
                Some(name.as_os_str()) == exe.file_name(),
                "Programs share this folder"
            );
        }
    }
    Ok(folder.to_owned())
}

pub fn local_file(folder: &Path, name: &str) -> Result<Option<Vec<u8>>> {
    let mut present = false;
    for item in fs::read_dir(folder)? {
        let filename = item?.file_name();
        let actual = filename.to_string_lossy();
        if actual
            .trim_end_matches([' ', '.'])
            .eq_ignore_ascii_case(name)
        {
            ensure!(actual == name && !present, "Conflicting program file");
            present = true;
        }
    }
    if present {
        Ok(Some(read_file(&folder.join(name), 32 << 20)?))
    } else {
        Ok(None)
    }
}

fn cached_files(
    data: &Path,
    pack: &str,
    arch: Arch,
) -> Result<(PathBuf, BTreeMap<String, String>)> {
    ensure!(
        matches!(
            pack,
            "vcrun6" | "vcrun2010" | "vcrun2012" | "vcrun2013" | "vcrun2022" | "vb6run"
        ),
        "Unsupported component"
    );
    let spec = redist::pack(pack).context("Unknown pack")?;
    let cache = redist::cache_dir(data, pack);
    let source = arch.pack_subdir(&cache);
    for dir in [&data.join("redist"), &cache, &source] {
        ensure!(
            fs::symlink_metadata(dir)?.is_dir(),
            "Missing local component cache"
        );
    }
    let mut files = BTreeMap::new();
    for download in spec.downloads {
        let available = download.files(arch);
        if available.is_empty() {
            continue;
        }
        let pin = &download.sources[0].sha256[..12];
        let record = read_file(&cache.join(format!("SOURCE-{pin}.json")), 256 << 10)?;
        let manifest: Value = serde_json::from_slice(&record)?;
        ensure!(
            manifest["pack_id"] == pack
                && download
                    .sources
                    .iter()
                    .any(|s| manifest["url"] == s.url && manifest["sha256"] == s.sha256),
            "Unrecognized component source"
        );
        let rows = manifest["files"]
            .as_array()
            .context("Missing component file list")?;
        for row in rows.iter().filter(|row| row["arch"] == json!(arch)) {
            let name = row["file"].as_str().context("Missing component name")?;
            let sha = row["sha256"].as_str().context("Missing component hash")?;
            ensure!(
                available.contains(&name)
                    && sha.len() == 64
                    && sha.bytes().all(|b| b.is_ascii_hexdigit())
                    && files.insert(name.to_owned(), sha.to_owned()).is_none(),
                "Invalid component manifest"
            );
        }
        ensure!(
            available.iter().all(|name| files.contains_key(*name)),
            "Incomplete component manifest"
        );
    }
    ensure!(!files.is_empty(), "No matching component architecture");
    Ok((source, files))
}

/// Resolve the exact offline files and import table, without modifying the prefix.
pub fn component_files(
    data: &Path,
    exe: &Path,
    pack: &str,
) -> Result<(
    PathBuf,
    Arch,
    Vec<String>,
    PathBuf,
    BTreeMap<String, String>,
)> {
    let folder = dedicated_folder(exe)?;
    let (arch, imports) = program(exe, true)?;
    let (source, known) = cached_files(data, pack, arch).context("Local component unavailable")?;
    Ok((folder, arch, imports, source, known))
}

fn restore_component(plan: &mut Plan, data: &Path, exe: &Path, prior: &Installed) -> Result<()> {
    let folder = dedicated_folder(exe)?;
    let arch = program(exe, false)?.0;
    let pack = &prior.pack;
    let (_, known) = cached_files(data, pack, arch).context("Local component unavailable")?;
    ensure!(!prior.files.is_empty(), "Empty component receipt");
    for (name, hash) in &prior.files {
        ensure!(
            known.get(name) == Some(hash),
            "Unrecognized component receipt"
        );
        if let Some(bytes) = local_file(&folder, name)? {
            if checksum(&bytes) == *hash {
                let path = folder.join(name);
                ensure!(
                    !fs::symlink_metadata(&path)?.permissions().readonly(),
                    "Read-only component"
                );
                plan.files.push((path, Some(bytes), None));
            }
        }
    }
    if !plan.files.is_empty() {
        plan.changes
            .push(json!({"field":"component", "before":pack, "after":null}));
    }
    Ok(())
}

const APP_DEFAULTS: &str = r"Software\\Wine\\AppDefaults\\";
const OPTIONS: [(&str, &str); 2] = [
    ("windowsVersion", "Version"),
    ("largeAddressAware", "LargeAddressAware"),
];

fn encode_name(name: &str) -> String {
    name.encode_utf16()
        .map(|c| {
            if c < 128 {
                (c as u8 as char).to_string()
            } else {
                format!("\\x{c:04x}")
            }
        })
        .collect()
}

fn section(lines: &[&str], exe: &str) -> Result<Option<std::ops::Range<usize>>> {
    let mut found: Option<std::ops::Range<usize>> = None;
    for (index, line) in lines.iter().enumerate() {
        let Some(header) = line.trim_start().strip_prefix('[') else {
            continue;
        };
        if let Some(range) = &mut found {
            range.end = range.end.min(index);
        }
        let (path, stamp) = header
            .rsplit_once(']')
            .context("Invalid registry section")?;
        if !path
            .get(..APP_DEFAULTS.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(APP_DEFAULTS))
        {
            continue;
        }
        let name = &path[APP_DEFAULTS.len()..];
        if name.contains(r"\\") {
            continue;
        }
        let decoded = fonts::cjk_wine_value_name(&format!("\"{name}\""))
            .context("Unrecognized program name")?;
        if decoded.to_lowercase() == exe.to_lowercase() {
            ensure!(
                found.is_none() && stamp.trim().bytes().all(|b| b.is_ascii_digit()),
                "Ambiguous registry section"
            );
            found = Some(index..lines.len());
        }
    }
    Ok(found)
}

fn encoded_value(key: &str, value: &Value) -> Result<String> {
    let rhs = match key {
        "Version" if value == "win7" || value == "win10" => value.to_string(),
        "LargeAddressAware" if value.is_boolean() => {
            format!("dword:{:08x}", u32::from(value == true))
        }
        _ => bail!("Unsupported program setting"),
    };
    Ok(format!("\"{key}\"={rhs}"))
}

fn registry_value(key: &str, line: &str) -> Result<Value> {
    ensure!(!line.contains(['\r', '\n', '\0']), "Invalid registry entry");
    let (name, rhs) = line.split_once('=').context("Invalid registry entry")?;
    ensure!(
        name.trim().eq_ignore_ascii_case(&format!("\"{key}\"")),
        "Invalid registry entry"
    );
    match (key, rhs.trim()) {
        ("Version", "\"win7\"") => Ok(json!("win7")),
        ("Version", "\"win10\"") => Ok(json!("win10")),
        ("LargeAddressAware", "dword:00000000") => Ok(json!(false)),
        ("LargeAddressAware", "dword:00000001") => Ok(json!(true)),
        _ => bail!("Preserving an unrecognized registry value"),
    }
}

fn registry(
    plan: &mut Plan,
    prefix: &Path,
    exe: &Path,
    recipe: &Value,
    undo: Option<&Registry>,
) -> Result<Option<Registry>> {
    if let Some(prior) = undo {
        ensure!(
            !prior.values.is_empty()
                && prior
                    .values
                    .keys()
                    .all(|f| OPTIONS.iter().any(|(field, _)| f == field)),
            "Invalid program defaults receipt"
        );
    } else if recipe.get("largeAddressAware").is_some() {
        ensure!(
            program(exe, false)?.0 == Arch::X86,
            "Requires a 32-bit application"
        );
    }
    let name = exe
        .file_name()
        .and_then(|s| s.to_str())
        .context("Missing executable name")?;
    ensure!(performance_exe(name), "Invalid program name");
    let path = prefix.join("user.reg");
    let bytes = read_file(&path, 64 << 20)?;
    let text = std::str::from_utf8(&bytes)?;
    ensure!(
        text.lines().next() == Some("WINE REGISTRY Version 2")
            && text.ends_with('\n')
            && !text.contains('\0'),
        "Invalid Wine registry"
    );
    let newline = if text.starts_with("WINE REGISTRY Version 2\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let lines: Vec<_> = text.split_inclusive('\n').collect();
    let range = section(&lines, name)?;
    if range.is_none() && undo.is_some() {
        return Ok(None);
    }
    let created = range.is_none();
    let range = range.unwrap_or(lines.len()..lines.len());
    let mut receipt = Registry {
        created,
        ..Default::default()
    };
    let header = format!("[{APP_DEFAULTS}{}] 0{newline}", encode_name(name));
    let mut body: Vec<_> = lines[range.clone()].iter().map(|s| s.to_string()).collect();
    if created {
        body.push(header.clone());
    }
    for (field, key) in OPTIONS {
        let prior = undo.and_then(|r| r.values.get(field));
        if prior.is_none() && (undo.is_some() || recipe.get(field).is_none()) {
            continue;
        }
        let next = if let Some(old) = prior {
            registry_value(key, &old.after)?;
            if let Some(before) = &old.before {
                registry_value(key, before)?;
            }
            old.before.clone()
        } else {
            Some(encoded_value(key, &recipe[field])?)
        };
        let mut index = None;
        for (i, line) in body.iter().enumerate().skip(1) {
            if let Some((lhs, _)) = line.split_once('=') {
                if lhs.trim().starts_with('"') {
                    ensure!(!lhs.contains('\\'), "Ambiguous registry entry");
                }
                if lhs.trim().eq_ignore_ascii_case(&format!("\"{key}\"")) {
                    ensure!(index.is_none(), "Duplicate registry setting");
                    index = Some(i);
                }
            }
        }
        let old = index.map(|i| body[i].trim_end_matches(['\r', '\n']).to_owned());
        if let Some(prior) = prior {
            if old.as_ref() != Some(&prior.after) {
                continue;
            }
        }
        let value = |row: Option<&String>| -> Result<Value> {
            row.map_or(Ok(Value::Null), |s| registry_value(key, s))
        };
        let before = value(old.as_ref())?;
        let after = value(next.as_ref())?;
        if before == after {
            if undo.is_none() {
                if let Some(line) = &old {
                    receipt.values.insert(
                        field.to_string(),
                        Entry {
                            before: Some(line.clone()),
                            after: line.clone(),
                        },
                    );
                }
            }
            continue;
        }
        let ending = index
            .map(|i| {
                if body[i].ends_with("\r\n") {
                    "\r\n"
                } else {
                    "\n"
                }
            })
            .unwrap_or(newline);
        let at = index.unwrap_or(body.len());
        if index.is_some() {
            body.remove(at);
        }
        if let Some(line) = next {
            body.insert(at, format!("{line}{ending}"));
            receipt.values.insert(
                field.to_string(),
                Entry {
                    before: old,
                    after: line,
                },
            );
        }
        plan.changes
            .push(json!({"field":field,"before":before,"after":after}));
    }
    if undo.is_some_and(|r| r.created) && body.len() == 1 && body[0] == header {
        body.clear();
    }
    let original = lines[range.clone()].concat();
    let updated = body.concat();
    if original != updated {
        ensure!(
            !fs::symlink_metadata(&path)?.permissions().readonly(),
            "Read-only registry"
        );
        let mut out = lines[..range.start].concat();
        out.push_str(&updated);
        out.push_str(&lines[range.end..].concat());
        plan.files.push((path, Some(bytes), Some(out.into_bytes())));
    }
    Ok((undo.is_none() && !receipt.values.is_empty()).then_some(receipt))
}

pub fn plan(
    data: &Path,
    prefix: &Path,
    exe: &Path,
    recipe: &Value,
    previous: Option<&Value>,
    extension: Option<&dyn ProgramEdits>,
) -> Result<Plan> {
    let mut plan = Plan::default();
    let previous = previous
        .cloned()
        .map(serde_json::from_value::<Receipt>)
        .transpose()?;
    let mut receipt = Receipt::default();
    if let Some(prior) = previous {
        ensure!(
            prior.component.is_some() || prior.registry.is_some(),
            "Empty program receipt"
        );
        if let Some(ref installed) = prior.component {
            restore_component(&mut plan, data, exe, installed)?;
        }
        if let Some(ref options) = prior.registry {
            registry(&mut plan, prefix, exe, recipe, Some(options))?;
        }
    } else {
        if let Some(value) = recipe.get("component") {
            let writer = extension.context("Unknown settings request")?;
            receipt.component = writer
                .component(
                    &mut plan,
                    data,
                    exe,
                    value.as_str().context("Invalid component")?,
                )?
                .map(serde_json::from_value)
                .transpose()?;
        }
        if OPTIONS.iter().any(|(field, _)| recipe.get(field).is_some()) {
            receipt.registry = registry(&mut plan, prefix, exe, recipe, None)?;
        }
        if receipt.registry.is_some() || receipt.component.is_some() {
            let dest = if plan.files.is_empty() {
                &mut plan.retained
            } else {
                &mut plan.receipt
            };
            *dest = serde_json::to_value(receipt)?;
        }
    }
    Ok(plan)
}
