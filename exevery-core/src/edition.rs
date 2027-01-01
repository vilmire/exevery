//! What an edition of this program allows. This one allows everything: every
//! check below says yes and nothing is asked of anyone. A program built on
//! this library may bring an [`Edition`] of its own
//! ([`crate::ExtraCommands::edition`]).

use crate::container::{ContainerConfig, controller::ControllerTarget};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::OnceLock,
};

/// What an edition may limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapabilityKey {
    GameModeRendererSelection,
    GameModePerformancePresets,
    GameModeMultiInstance,
    GameModeControllerMapping,
    CustomAppInstall,
    ConcurrentSessionLimit,
}

impl CapabilityKey {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::GameModeRendererSelection => "game_mode_renderer_selection",
            Self::GameModePerformancePresets => "game_mode_performance_presets",
            Self::GameModeMultiInstance => "game_mode_multi_instance",
            Self::GameModeControllerMapping => "game_mode_controller_mapping",
            Self::CustomAppInstall => "custom_app_install",
            Self::ConcurrentSessionLimit => "concurrent_session_limit",
        }
    }
}

use crate::environments::settings::{ExecutableRegistration, InstanceRecord, RegistrationStore};

/// An edition may supply temporary launch resources. Drop releases an unaccepted request.
pub trait LaunchChange {
    fn set_rules(
        &self,
        session: &Path,
        prefix: &Path,
        registration: &ExecutableRegistration,
        runtime: Option<&Path>,
        env: &mut BTreeMap<String, String>,
    ) -> Result<()>;
    fn accepted(self: Box<Self>);
}

pub trait Edition: Sync {
    /// Additional settings requests are unknown to a standalone build.
    fn plan_program(
        &self,
        _data: &Path,
        _instance: &str,
        _id: &str,
        _request: &str,
    ) -> Result<serde_json::Value> {
        anyhow::bail!("Unknown settings request")
    }

    /// Called with the resolved program under the environment action lock.
    fn prepare_program(
        &self,
        _data: &Path,
        _dir: &Path,
        _record: &InstanceRecord,
        _store: &RegistrationStore,
        _selected: &mut ExecutableRegistration,
        _live: bool,
    ) -> Result<Option<Box<dyn LaunchChange>>> {
        Ok(None)
    }

    /// What `exevery-core edition` answers.
    fn name(&self) -> &'static str;

    /// The app's name as its user knows it; its logs are in a folder of that name.
    fn app_name(&self) -> &'static str;

    /// Its folder in `~/Library/Application Support`, for environments, runtimes
    /// and settings. The shell of the same app uses the same one.
    fn data_folder(&self) -> &'static str;

    /// Refuses `capability` with a [`CapabilityGateError`]. `current_count` is
    /// given for a capability that is a number, such as programs running now.
    fn check(
        &self,
        data_dir: &Path,
        capability: CapabilityKey,
        current_count: Option<u32>,
    ) -> Result<()>;

    /// Refuses to open an environment.
    fn check_launch(&self, _data_dir: &Path, _instance_id: &str) -> Result<()> {
        Ok(())
    }

    /// Changes `config` by a setting of this program's own
    /// (`container config-set --setting name=value`). False when there is none
    /// of that name.
    fn change_setting(
        &self,
        _data_dir: &Path,
        _config: &mut ContainerConfig,
        _name: &str,
        _value: &str,
    ) -> Result<bool> {
        Ok(false)
    }

    /// Leaves out of `config`, a launch's own copy, what this Mac may not use
    /// now. Names what was left out.
    fn leave_out(
        &self,
        _data_dir: &Path,
        _config: &mut ContainerConfig,
    ) -> Result<Vec<&'static str>> {
        Ok(Vec::new())
    }

    /// Additional per-program fields have fixed storage locations and validators.
    fn program_field(&self, _field: &str) -> Option<ProgramField> {
        None
    }

    /// Refuse settings already managed by another editor in the same program.
    fn check_program_ini(
        &self,
        _data: &Path,
        _instance: &str,
        _registration: &str,
        _exe: &str,
        _fields: &[(String, String)],
    ) -> Result<()> {
        Ok(())
    }

    /// How controllers act in an environment, as winebus reads it; none for as
    /// they are.
    fn controller_conf(&self, _target: &ControllerTarget<'_>) -> Result<Option<String>> {
        Ok(None)
    }

    /// The Mac Driver's values for keys that act as others. `modifiers` are
    /// what the Option and Command keys need of the first of them.
    fn key_registry(
        &self,
        _config: &ContainerConfig,
        _modifiers: &[(u8, String)],
    ) -> Result<Option<KeyRegistry>> {
        Ok(None)
    }

    /// Added to the environment of every program that is opened.
    fn launch_environment(&self, _data_dir: &Path) -> Vec<(&'static str, &'static str)> {
        Vec::new()
    }

    /// Whether an environment that is about to start uses the runtime's modules
    /// that are not open source, and puts what they need into `prefix_dir`: none
    /// for no, or the parts of them it goes without. `config` is none where there
    /// is no record, as for the .NET base.
    fn closed_modules(
        &self,
        _data_dir: &Path,
        _prefix_dir: &Path,
        _config: Option<&ContainerConfig>,
    ) -> Option<Vec<String>> {
        None
    }

    /// An environment's programs have ended.
    fn stopped(&self, _prefix_dir: &Path) {}

    /// Addresses to fetch a runtime's files from, by file name, when they are
    /// not to come from the manifest's own `artifact_base_url`.
    fn runtime_artifact_urls(
        &self,
        _runtime: &RuntimeArtifacts<'_>,
    ) -> Result<Option<BTreeMap<String, String>>> {
        Ok(None)
    }
}

/// Registry text: lines for the Mac Driver's own key, and whole sections for
/// single programs.
#[derive(Debug, Default)]
pub struct KeyRegistry {
    pub driver: String,
    pub programs: String,
}

pub struct RuntimeArtifacts<'a> {
    pub runtime_id: &'a str,
    pub revision: &'a str,
    pub filenames: Vec<String>,
    /// The manifest's own `artifact_base_url`.
    pub base_url: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityGateError {
    pub capability_key: String,
    pub required_tier: String,
    pub effective_tier: String,
    pub max_limit: Option<u32>,
    pub current_count: Option<u32>,
    pub message: String,
}

impl std::fmt::Display for CapabilityGateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let (Some(limit_val), Some(current_count)) = (self.max_limit, self.current_count) {
            write!(
                f,
                "EXEVERY_ENTITLEMENT_ERROR code=capability_tier_required error_code=capability_tier_required http_status=403 capability_key={} required_tier={} effective_tier={} max_limit={} current_count={} [capability_tier_required:{}] message={}",
                self.capability_key,
                self.required_tier,
                self.effective_tier,
                limit_val,
                current_count,
                self.capability_key,
                self.message,
            )
        } else {
            write!(
                f,
                "EXEVERY_ENTITLEMENT_ERROR code=capability_tier_required error_code=capability_tier_required http_status=403 capability_key={} required_tier={} effective_tier={} [capability_tier_required:{}] message={}",
                self.capability_key,
                self.required_tier,
                self.effective_tier,
                self.capability_key,
                self.message,
            )
        }
    }
}

impl std::error::Error for CapabilityGateError {}

static EDITION: OnceLock<&'static dyn Edition> = OnceLock::new();

/// Sets whose rules apply from now on. [`crate::main_with`] calls it once.
pub fn set_edition(edition: &'static dyn Edition) {
    let _ = EDITION.set(edition);
}

pub fn app_name() -> &'static str {
    EDITION
        .get()
        .map_or("Exevery Community", |edition| edition.app_name())
}

/// A path in this app's folder in `home`'s Application Support.
pub fn app_folder(home: &Path, path: &str) -> PathBuf {
    let folder = EDITION
        .get()
        .map_or("Exevery Community", |edition| edition.data_folder());
    let folder = home.join("Library/Application Support").join(folder);
    if path.is_empty() {
        folder
    } else {
        folder.join(path)
    }
}

/// `exevery-core edition`: which edition this program is.
pub(crate) fn cmd_edition() -> Result<()> {
    let name = EDITION.get().map_or("free", |edition| edition.name());
    println!("{}", serde_json::json!({ "edition": name }));
    Ok(())
}

fn check(data_dir: &Path, key: CapabilityKey, current_count: Option<u32>) -> Result<()> {
    match EDITION.get() {
        Some(edition) => edition.check(data_dir, key, current_count),
        None => Ok(()),
    }
}

pub(crate) fn enforce_capability_flag(data_dir: &Path, key: CapabilityKey) -> Result<()> {
    check(data_dir, key, None)
}

pub(crate) fn enforce_capability_limit(
    data_dir: &Path,
    key: CapabilityKey,
    current_count: u32,
) -> Result<()> {
    check(data_dir, key, Some(current_count))
}

pub(crate) fn check_launch(data_dir: &Path, instance_id: &str) -> Result<()> {
    match EDITION.get() {
        Some(edition) => edition.check_launch(data_dir, instance_id),
        None => Ok(()),
    }
}

pub(crate) fn change_setting(
    data_dir: &Path,
    config: &mut ContainerConfig,
    name: &str,
    value: &str,
) -> Result<()> {
    let known = match EDITION.get() {
        Some(edition) => edition.change_setting(data_dir, config, name, value)?,
        None => false,
    };
    if !known {
        anyhow::bail!("there is no setting {name:?}");
    }
    Ok(())
}

pub(crate) fn leave_out(
    data_dir: &Path,
    config: &mut ContainerConfig,
) -> Result<Vec<&'static str>> {
    match EDITION.get() {
        Some(edition) => edition.leave_out(data_dir, config),
        None => Ok(Vec::new()),
    }
}

pub type ProgramField = (&'static str, fn(&serde_json::Value) -> bool);

pub(crate) fn program_field(field: &str) -> Option<ProgramField> {
    EDITION.get()?.program_field(field)
}

pub(crate) fn check_program_ini(
    data: &Path,
    instance: &str,
    registration: &str,
    exe: &str,
    fields: &[(String, String)],
) -> Result<()> {
    if let Some(edition) = EDITION.get() {
        edition.check_program_ini(data, instance, registration, exe, fields)?;
    }
    Ok(())
}

pub(crate) fn controller_conf(target: &ControllerTarget<'_>) -> Result<Option<String>> {
    match EDITION.get() {
        Some(edition) => edition.controller_conf(target),
        None => Ok(None),
    }
}

pub(crate) fn key_registry(
    config: &ContainerConfig,
    modifiers: &[(u8, String)],
) -> Result<KeyRegistry> {
    let given = match EDITION.get() {
        Some(edition) => edition.key_registry(config, modifiers)?,
        None => None,
    };
    Ok(given.unwrap_or_else(|| {
        let mut map: Vec<String> = modifiers
            .iter()
            .map(|(code, action)| format!("{code:X}={action}"))
            .collect();
        map.sort();
        KeyRegistry {
            driver: format!("\"KeyMap\"=\"{}\"\r\n", map.join(",")),
            programs: String::new(),
        }
    }))
}

pub(crate) fn launch_environment(data_dir: &Path) -> Vec<(&'static str, &'static str)> {
    EDITION
        .get()
        .map(|edition| edition.launch_environment(data_dir))
        .unwrap_or_default()
}

/// The variable that switches the runtime's closed modules, always set: absent
/// means on to the runtime. `0` is off, `1` on, `1-<part>-<part>` on without
/// these parts.
pub(crate) fn closed_modules_env(
    data_dir: &Path,
    prefix_dir: &Path,
    config: Option<&ContainerConfig>,
) -> (&'static str, String) {
    let without = EDITION
        .get()
        .and_then(|edition| edition.closed_modules(data_dir, prefix_dir, config));
    let value = without.map_or("0".to_owned(), |parts| {
        parts
            .iter()
            .fold("1".to_owned(), |on, part| on + "-" + part)
    });
    ("WINE_EXEVERY_KERNEL", value)
}

pub(crate) fn stopped(prefix_dir: &Path) {
    if let Some(edition) = EDITION.get() {
        edition.stopped(prefix_dir);
    }
}

pub(crate) fn runtime_artifact_urls(
    runtime: &RuntimeArtifacts<'_>,
) -> Result<Option<BTreeMap<String, String>>> {
    match EDITION.get() {
        Some(edition) => edition.runtime_artifact_urls(runtime),
        None => Ok(None),
    }
}

pub(crate) fn plan_program(
    data: &Path,
    instance: &str,
    id: &str,
    request: &str,
) -> Result<serde_json::Value> {
    let edition = EDITION
        .get()
        .ok_or_else(|| anyhow::anyhow!("Unknown settings request"))?;
    edition.plan_program(data, instance, id, request)
}

pub(crate) fn prepare_program(
    data: &Path,
    dir: &Path,
    record: &InstanceRecord,
    store: &RegistrationStore,
    selected: &mut ExecutableRegistration,
    live: bool,
) -> Result<Option<Box<dyn LaunchChange>>> {
    let Some(edition) = EDITION.get() else {
        return Ok(None);
    };
    edition.prepare_program(data, dir, record, store, selected, live)
}
