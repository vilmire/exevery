use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::Path};

use crate::instance::{read_optional_json_file, registrations_path};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegistrationSource {
    ProfileHint,
    PresetHint,
    AutoDiscovered,
    UserSelected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegistrationConfidence {
    High,
    Medium,
    UserConfirmed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutableRegistration {
    pub id: String,
    pub label: String,
    pub path: String,
    #[serde(default)]
    pub args: Vec<String>,
    pub source: RegistrationSource,
    pub confidence: RegistrationConfidence,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch_override: Option<crate::container::GameLaunchOverride>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegistrationStore {
    // Compare against the exact document this edit was based on.
    #[serde(skip)]
    pub original: Option<Value>,
    pub primary_registration_id: String,
    #[serde(default)]
    pub registrations: Vec<ExecutableRegistration>,
}

impl PartialEq for RegistrationStore {
    fn eq(&self, other: &Self) -> bool {
        self.primary_registration_id == other.primary_registration_id
            && self.registrations == other.registrations
    }
}
impl Eq for RegistrationStore {}

impl RegistrationStore {
    pub(crate) fn validate(&self) -> Result<()> {
        ensure_non_empty("primary_registration_id", &self.primary_registration_id)?;
        if self.registrations.is_empty() {
            bail!("registrations must contain at least one entry")
        }

        let mut seen_ids = HashSet::new();
        let mut primary_seen = false;
        for (index, registration) in self.registrations.iter().enumerate() {
            registration.validate(index)?;
            if !seen_ids.insert(registration.id.clone()) {
                bail!("duplicate registration id persisted: {}", registration.id)
            }
            if registration.id == self.primary_registration_id {
                primary_seen = true;
            }
        }

        if !primary_seen {
            bail!(
                "primary_registration_id must point at a persisted registration: {}",
                self.primary_registration_id
            )
        }
        Ok(())
    }

    pub(crate) fn primary_registration(&self) -> Result<&ExecutableRegistration> {
        self.registrations
            .iter()
            .find(|registration| registration.id == self.primary_registration_id)
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "primary_registration_id must point at a persisted registration: {}",
                    self.primary_registration_id
                )
            })
    }
}

impl ExecutableRegistration {
    pub(crate) fn is_user_choice(&self) -> bool {
        self.source == RegistrationSource::UserSelected
            || self.confidence == RegistrationConfidence::UserConfirmed
    }

    fn validate(&self, index: usize) -> Result<()> {
        ensure_non_empty(&format!("registrations[{index}].id"), &self.id)?;
        ensure_non_empty(&format!("registrations[{index}].label"), &self.label)?;
        ensure_non_empty(&format!("registrations[{index}].path"), &self.path)?;
        for (arg_index, argument) in self.args.iter().enumerate() {
            ensure_non_empty(
                &format!("registrations[{index}].args[{arg_index}]"),
                argument,
            )?;
        }
        Ok(())
    }
}

pub fn read_registrations(instance_dir: &Path) -> Result<Option<RegistrationStore>> {
    let Some(raw) = read_optional_json_file::<Value>(&registrations_path(instance_dir))? else {
        return Ok(None);
    };
    decode_registrations(raw).map(Some)
}

// The digest and the edited document must come from the same read.
pub(crate) fn reviewed_registrations(dir: &Path, revision: &str) -> Result<RegistrationStore> {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(registrations_path(dir))?;
    anyhow::ensure!(
        format!("{:x}", Sha256::digest(&bytes)) == revision,
        "The list of apps changed. Reopen the settings."
    );
    decode_registrations(serde_json::from_slice(&bytes)?)
}

fn decode_registrations(raw: Value) -> Result<RegistrationStore> {
    let mut store: RegistrationStore = serde_json::from_value(raw.clone())?;
    store.validate()?;
    store.original = Some(raw);
    Ok(store)
}

// Retain fields unknown to this version, but let the editor clear known fields.
fn retain_extensions(new: &mut Value, raw: &Value, known: &Value) {
    if let (Some(dest), Some(src)) = (new.as_object_mut(), raw.as_object()) {
        for (k, v) in src {
            if known.get(k).is_none() {
                dest.entry(k).or_insert_with(|| v.clone());
            }
        }
    }
}

pub fn write_registrations(instance_dir: &Path, store: &RegistrationStore) -> Result<()> {
    store.validate()?;
    let path = registrations_path(instance_dir);
    let _lock = crate::json_file::lock(&path)?;
    let current = read_optional_json_file::<Value>(&path)?;
    if current != store.original {
        bail!("Registrations changed. Reload before saving.")
    }
    let mut next = serde_json::to_value(store)?;
    if let Some(raw) = current {
        let old: RegistrationStore = serde_json::from_value(raw.clone())?;
        let known = serde_json::to_value(&old)?;
        retain_extensions(&mut next, &raw, &known);
        let indexes: std::collections::HashMap<_, _> = old
            .registrations
            .iter()
            .enumerate()
            .map(|(i, row)| (row.id.as_str(), i))
            .collect();
        for (i, row) in store.registrations.iter().enumerate() {
            let Some(&j) = indexes.get(row.id.as_str()) else {
                continue;
            };
            let dest = &mut next["registrations"][i];
            let src = &raw["registrations"][j];
            let keys = &known["registrations"][j];
            retain_extensions(dest, src, keys);
            if let Some(overrides) = dest.get_mut("launch_override") {
                retain_extensions(overrides, &src["launch_override"], &keys["launch_override"]);
            }
        }
    }
    crate::container::game_recipe::publish_registrations(
        instance_dir,
        store,
        &serde_json::to_vec_pretty(&next)?,
    )
}

fn ensure_non_empty(field_name: &str, value: &str) -> Result<()> {
    if value.trim().is_empty() {
        bail!("{field_name} must not be empty")
    }
    Ok(())
}
