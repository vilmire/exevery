//! Signed launcher modules and user-approved per-installation pins. The
//! installation receipt and the user's drive grant are never rewritten.
use super::*;
use anyhow::ensure;
use ed25519_dalek::{Signature, VerifyingKey};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::Read;

const KEY: &str = include_str!("launcher_recipes/key.hex");
const PIN: &str = "launcher-recipe.json";

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    body: String,
    signature: String,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Package {
    pub id: String,
    pub version: u64,
    pub policy: String,
    pub scan: String,
    programs: Vec<String>,
}

fn hex<const N: usize>(text: &str) -> Result<[u8; N]> {
    ensure!(text.len() == N * 2 && text.is_ascii(), "Invalid signature");
    let mut bytes = [0; N];
    for (i, n) in bytes.iter_mut().enumerate() {
        *n = u8::from_str_radix(&text[2 * i..2 * i + 2], 16)?;
    }
    Ok(bytes)
}

impl Envelope {
    pub fn verify(&self) -> Result<Package> {
        self.verify_with(&VerifyingKey::from_bytes(&hex(KEY.trim())?)?)
    }

    fn verify_with(&self, key: &VerifyingKey) -> Result<Package> {
        ensure!(self.body.len() <= 96 * 1024, "Large launcher recipe");
        key.verify_strict(
            format!("exevery-launcher-v1\n{}", self.body).as_bytes(),
            &Signature::from_bytes(&hex(&self.signature)?),
        )?;
        let p: Package = serde_json::from_str(&self.body)?;
        ensure!(
            (1..=u32::MAX as u64).contains(&p.version)
                && (1..=64).contains(&p.id.len())
                && p.id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                && !p.policy.is_empty()
                && p.scan.len() <= 16384,
            "Invalid launcher recipe"
        );
        Ok(p)
    }
}

#[derive(Serialize, Deserialize, Default)]
struct Pin {
    instance_id: String,
    created_at: String,
    current: Option<Envelope>,
    previous: Option<Envelope>,
    highest: u64,
}

fn read(dir: &Path, record: &InstanceRecord) -> Result<Pin> {
    let file = dir.join(PIN);
    match file.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Pin {
                instance_id: record.instance_id.clone(),
                created_at: record.created_at.clone(),
                ..Default::default()
            });
        }
        m => {
            let m = m?;
            ensure!(m.is_file() && m.len() <= 512 * 1024, "Invalid recipe file");
        }
    }
    let pin: Pin = serde_json::from_reader(fs::File::open(file)?.take(512 * 1024 + 1))?;
    ensure!(
        pin.instance_id == record.instance_id && pin.created_at == record.created_at,
        "Installation changed"
    );
    Ok(pin)
}

pub(super) fn active(dir: &Path, record: &InstanceRecord) -> Result<Option<Package>> {
    let pin = read(dir, record)?;
    let Some(signed) = pin.current else {
        return Ok(None);
    };
    let p = signed.verify()?;
    ensure!(
        matches_installation(dir, record, &p)?,
        "Recipe does not match this launcher"
    );
    Ok(Some(p))
}

fn matches_installation(dir: &Path, record: &InstanceRecord, p: &Package) -> Result<bool> {
    let cfg = &record.container_config;
    if !cfg.game_launcher && cfg.store_preset.is_none() {
        return Ok(false);
    }
    let Some(store) = read_registrations(dir)? else {
        return Ok(false);
    };
    let primary = store.primary_registration()?;
    let exe = primary.path.rsplit(['/', '\\']).next().unwrap_or_default();
    if !p.programs.iter().any(|s| s.eq_ignore_ascii_case(exe)) {
        return Ok(false);
    }
    if let Some(slug) = &cfg.store_preset {
        return Ok(*slug == p.id);
    }
    let Some(scan) = super::library_scan::load(dir, record)? else {
        return Ok(false);
    };
    if let Some(id) = scan
        .source
        .trim()
        .strip_prefix("-- exevery-official-scan: ")
    {
        return Ok(id == p.id);
    }
    let namespace = |text: &str| {
        text.lines()
            .next()
            .and_then(|s| s.trim().strip_prefix("-- games: "))
            .map(str::to_owned)
    };
    Ok(namespace(&p.scan).is_some() && namespace(&p.scan) == namespace(&scan.source))
}

pub fn catalog(value: &Value) -> Result<Vec<(Envelope, Package)>> {
    let entries = value.as_array().context("Missing launcher recipes")?;
    ensure!(entries.len() <= 128, "Too many launcher recipes");
    let mut ids = HashSet::new();
    entries
        .iter()
        .map(|v| {
            let envelope: Envelope = serde_json::from_value(v.clone())?;
            let p = envelope.verify()?;
            ensure!(ids.insert(p.id.clone()), "Duplicate launcher recipe");
            Ok((envelope, p))
        })
        .collect()
}

pub fn stamp(value: &Value) -> String {
    format!("{:x}", Sha256::digest(value.to_string()))
}

fn inspect(
    dir: &Path,
    id: &str,
    request: &Value,
    entries: &[(Envelope, Package)],
) -> Result<Option<Value>> {
    use crate::instance::{InstanceActionLock, validate_instance_id_shape, write_json_file_atomic};
    validate_instance_id_shape(id)?;
    ensure!(
        dir.symlink_metadata()?.is_dir(),
        "Invalid installation directory"
    );
    let action = request["action"].as_str().unwrap_or("");
    let commit = matches!(action, "apply" | "rollback");
    let _lock = commit
        .then(|| InstanceActionLock::acquire(dir, id))
        .transpose()?;
    let record = read_instance(dir)?;
    ensure!(record.instance_id == id, "Installation changed");
    let cfg = &record.container_config;
    if !cfg.game_launcher && cfg.store_preset.is_none() {
        return Ok(None);
    }
    let mut pin = read(dir, &record)?;
    let current = pin.current.as_ref().map(Envelope::verify).transpose()?;
    let version = current.as_ref().map_or(0, |p| p.version);
    let mut candidates = entries.iter().filter(|(_, p)| {
        p.version > version
            && p.version >= pin.highest
            && current.as_ref().is_none_or(|old| old.id == p.id)
            && matches_installation(dir, &record, p).unwrap_or(false)
    });
    let next = candidates.next();
    ensure!(candidates.next().is_none(), "Ambiguous recipe");
    let Some(package) = next.map(|e| &e.1).or(current.as_ref()) else {
        return Ok(None);
    };
    let saved = super::library_scan::load(dir, &record)?;
    let drives = saved.as_ref().and_then(|s| s.drive_access) == Some(true);
    let revision = stamp(&json!([
        &pin,
        &record.display_name,
        &cfg.store_preset,
        read_registrations(dir)?,
        saved.as_ref().map(|s| (&s.source, s.drive_access)),
        next.map(|e| &e.0)
    ]));
    let mut row = json!({"ok":true,"instance":id,"name":record.display_name,"launcher":package.id,"current":version,
        "version":next.map(|e|e.1.version),"drives":drives,"revision":revision,
        "restore":pin.previous.as_ref().map(Envelope::verify).transpose()?.map_or(0,|p|p.version)});
    if action == "list" {
        return Ok(Some(row));
    }
    if action == "review" {
        let default = crate::launcher_catalog::RECIPES
            .iter()
            .find(|e| e.0 == package.id)
            .map_or("", |e| e.1);
        row["oldPolicy"] = json!(current.as_ref().map_or(default, |p| p.policy.as_str()));
        row["oldScan"] = json!(
            current
                .as_ref()
                .map(|p| p.scan.as_str())
                .or_else(|| saved.as_ref().map(|s| s.source.as_str()))
                .or_else(|| crate::launcher_catalog::library_script(&package.id))
        );
        if let Some((_, candidate)) = next {
            row["policy"] = json!(candidate.policy);
            row["scan"] = json!(candidate.scan);
        }
        return Ok(Some(row));
    }
    ensure!(
        commit && request["revision"] == revision && request["approved"] == true,
        "Review this update again"
    );
    let _session =
        metal_instance_control::try_session_read_lock(dir)?.context("Environment is busy")?;
    let prefix = resolve_container_prefix_dir(dir, &record)?;
    ensure!(
        metal_instance_control::last_session_ended(dir)?
            && !super::session::is_host_metal_prefix_running(&prefix),
        "Stop the environment first"
    );
    if action == "rollback" {
        ensure!(current.is_some(), "No recipe to restore");
        pin.current = pin.previous.take();
    } else {
        let (signed, candidate) = next.context("No update available")?;
        ensure!(request["version"] == candidate.version, "Version changed");
        super::launcher_library::check(candidate.clone())?;
        super::library_scan::validate_update(&candidate.scan)?;
        pin.highest = candidate.version;
        pin.previous = pin.current.replace(signed.clone());
    }
    write_json_file_atomic(&dir.join(PIN), &pin)?;
    Ok(Some(json!({"ok":true})))
}

pub fn runner_defaults() -> Value {
    super::launcher_library::runner_defaults()
}

pub fn view(data: &Path, id: &str) -> Result<Value> {
    crate::instance::validate_instance_id_shape(id)?;
    let dir = instance_dir(data, id);
    let record = read_instance(&dir)?;
    ensure!(record.instance_id == id, "Installation changed");
    let _scope = super::launcher_library::enter(&dir, &record)?;
    Ok(super::launcher_library::view())
}

/// Only the native shell supplies the signed catalog. Listing and reviewing
/// never execute a remote module or write to an installation.
pub fn request(data: &Path, request: &Value, entries: &[(Envelope, Package)]) -> Result<Value> {
    if request["action"] == "list" {
        let mut items = Vec::new();
        let base = data.join("instances");
        if base.try_exists()? {
            for entry in fs::read_dir(base)?.flatten() {
                if let Ok(Some(row)) = inspect(
                    &entry.path(),
                    &entry.file_name().to_string_lossy(),
                    request,
                    entries,
                ) {
                    items.push(row);
                }
            }
        }
        return Ok(json!({"ok":true,"items":items}));
    }
    let id = request["instance"]
        .as_str()
        .context("Missing installation")?;
    inspect(&instance_dir(data, id), id, request, entries)?.context("No matching recipe")
}
