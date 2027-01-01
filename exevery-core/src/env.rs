//! Envs: named sets of metadata an instance is bound to, `default` unless the
//! user picks another. Each lives in `<data-dir>/envs/<id>/`.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// The env with no extras. Instance records without an env id read as this one.
pub const DEFAULT_ENV_ID: &str = "default";

/// On-disk record of an env, at `<data-dir>/envs/<id>/env.json`. `runtime_lock`
/// is the runtime manifest and revision the env was created against.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EnvRecord {
    pub schema_version: u32,
    pub id: String,
    pub display_name: String,
    pub description: String,
    pub runtime_lock: EnvRuntimeLock,
    pub created_at_unix_seconds: u64,
    pub updated_at_unix_seconds: u64,
    /// Folder for the env's own files, relative to `<data-dir>/envs/<id>/`.
    pub overlay_subdir: String,
    /// Free-form tags of installed extras, such as "fonts:kr-noto".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extras: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EnvRuntimeLock {
    pub manifest_id: String,
    pub manifest_revision: String,
    pub translation_engine: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EnvSummary {
    pub id: String,
    pub display_name: String,
    pub description: String,
    pub runtime_lock: EnvRuntimeLock,
    pub overlay_path: String,
    pub overlay_bytes: u64,
}

pub fn envs_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("envs")
}

pub fn env_dir(data_dir: &Path, env_id: &str) -> PathBuf {
    envs_dir(data_dir).join(env_id)
}

fn env_record_path(data_dir: &Path, env_id: &str) -> PathBuf {
    env_dir(data_dir, env_id).join("env.json")
}

/// Same rules as profile slugs, `[a-z0-9][a-z0-9._-]{0,63}`: an id is a
/// directory name and is used in URLs and on command lines.
pub fn validate_env_id(env_id: &str) -> Result<()> {
    if env_id.is_empty() || env_id.len() > 64 {
        bail!("env id must be 1..=64 chars long");
    }
    let mut chars = env_id.chars();
    let first = chars.next().unwrap();
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        bail!("env id must start with [a-z0-9]: {env_id}");
    }
    for ch in chars {
        if !(ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '.' || ch == '_' || ch == '-')
        {
            bail!("env id contains illegal character {ch:?}: {env_id}");
        }
    }
    Ok(())
}

pub fn read_env_record(data_dir: &Path, env_id: &str) -> Result<EnvRecord> {
    validate_env_id(env_id)?;
    let path = env_record_path(data_dir, env_id);
    let text = fs::read_to_string(&path)
        .with_context(|| format!("failed to read env record {}", path.display()))?;
    let record: EnvRecord = serde_json::from_str(&text)
        .with_context(|| format!("failed to parse env record {}", path.display()))?;
    if record.id != env_id {
        bail!(
            "env record id {} does not match directory id {} at {}",
            record.id,
            env_id,
            path.display()
        );
    }
    if record.schema_version != 1 {
        bail!(
            "env record schema_version {} is not supported (expected 1) at {}",
            record.schema_version,
            path.display()
        );
    }
    Ok(record)
}

pub fn list_env_records(data_dir: &Path) -> Result<Vec<EnvRecord>> {
    let dir = envs_dir(data_dir);
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in
        fs::read_dir(&dir).with_context(|| format!("failed to read envs dir {}", dir.display()))?
    {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        // Skip dotfiles and what a partial create left behind.
        if name_str.starts_with('.') {
            continue;
        }
        match read_env_record(data_dir, name_str) {
            Ok(record) => out.push(record),
            Err(err) => eprintln!(
                "warning: skipping unreadable env {} at {}: {err:#}",
                name_str,
                entry.path().display()
            ),
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

#[derive(Debug, Clone)]
pub struct CreateEnvRequest {
    pub id: String,
    pub display_name: String,
    pub description: String,
    pub runtime_lock: EnvRuntimeLock,
    pub extras: Vec<String>,
}

/// Creates an env record on disk. Refuses to overwrite an existing env.
pub fn create_env(data_dir: &Path, request: CreateEnvRequest) -> Result<EnvRecord> {
    validate_env_id(&request.id)?;
    let target_dir = env_dir(data_dir, &request.id);
    if target_dir.exists() {
        bail!(
            "env {} already exists at {}",
            request.id,
            target_dir.display()
        );
    }
    fs::create_dir_all(&target_dir)
        .with_context(|| format!("failed to create {}", target_dir.display()))?;
    let overlay_subdir = "overlay";
    fs::create_dir_all(target_dir.join(overlay_subdir)).with_context(|| {
        format!(
            "failed to create env overlay dir under {}",
            target_dir.display()
        )
    })?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .with_context(|| "system clock is before unix epoch")?
        .as_secs();
    let record = EnvRecord {
        schema_version: 1,
        id: request.id.clone(),
        display_name: request.display_name,
        description: request.description,
        runtime_lock: request.runtime_lock,
        created_at_unix_seconds: now,
        updated_at_unix_seconds: now,
        overlay_subdir: overlay_subdir.to_string(),
        extras: request.extras,
    };
    let record_path = env_record_path(data_dir, &request.id);
    fs::write(&record_path, serde_json::to_vec_pretty(&record)?)
        .with_context(|| format!("failed to write {}", record_path.display()))?;
    Ok(record)
}

/// Deletes an env, refusing the default env and any env an installed instance
/// refers to. The caller passes those instance ids as `referencing`.
pub fn delete_env(data_dir: &Path, env_id: &str, referencing: &[String]) -> Result<()> {
    validate_env_id(env_id)?;
    if env_id == DEFAULT_ENV_ID {
        bail!(
            "refusing to delete the default env (id={DEFAULT_ENV_ID}); it is the implicit fallback for apps without an env of their own"
        );
    }
    if !referencing.is_empty() {
        bail!(
            "refusing to delete env {} — still referenced by {} instance(s): {}",
            env_id,
            referencing.len(),
            referencing.join(", ")
        );
    }
    let target_dir = env_dir(data_dir, env_id);
    if !target_dir.exists() {
        bail!("env {} does not exist at {}", env_id, target_dir.display());
    }
    fs::remove_dir_all(&target_dir)
        .with_context(|| format!("failed to remove {}", target_dir.display()))?;
    Ok(())
}

pub fn overlay_host_path(data_dir: &Path, record: &EnvRecord) -> PathBuf {
    env_dir(data_dir, &record.id).join(&record.overlay_subdir)
}

/// An env for display, with the size of its folder.
pub fn summarize_env(data_dir: &Path, record: &EnvRecord) -> Result<EnvSummary> {
    let overlay_path = overlay_host_path(data_dir, record);
    let overlay_bytes = if overlay_path.is_dir() {
        directory_size_bytes(&overlay_path)?
    } else {
        0
    };
    Ok(EnvSummary {
        id: record.id.clone(),
        display_name: record.display_name.clone(),
        description: record.description.clone(),
        runtime_lock: record.runtime_lock.clone(),
        overlay_path: overlay_path.to_string_lossy().to_string(),
        overlay_bytes,
    })
}

fn directory_size_bytes(path: &Path) -> Result<u64> {
    let mut total = 0u64;
    for entry in fs::read_dir(path).with_context(|| format!("failed to read {}", path.display()))? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            total = total.saturating_add(directory_size_bytes(&entry.path())?);
        } else if file_type.is_file() {
            total = total.saturating_add(entry.metadata()?.len());
        }
    }
    Ok(total)
}

/// Creates the default envs, `default` and `kr-default`, where they are
/// missing. Existing envs are left alone.
pub fn ensure_seed_envs(data_dir: &Path, runtime_lock: &EnvRuntimeLock) -> Result<Vec<EnvRecord>> {
    let mut created = Vec::new();
    for (id, display, description) in &[
        (DEFAULT_ENV_ID, "Default", "No extras."),
        ("kr-default", "Korean default", "For Korean apps."),
    ] {
        let target_dir = env_dir(data_dir, id);
        if target_dir.exists() {
            continue;
        }
        let record = create_env(
            data_dir,
            CreateEnvRequest {
                id: id.to_string(),
                display_name: display.to_string(),
                description: description.to_string(),
                runtime_lock: runtime_lock.clone(),
                extras: Vec::new(),
            },
        )?;
        created.push(record);
    }
    Ok(created)
}
