use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::{
    catalog, event, onboarding, onboarding::write_onboarding, profile, registration,
    runtime::LocalStubBackend, script,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UninstallMode {
    RemoveEntry,
    RemovePrefix,
    RemoveEverything,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReinstallMode {
    KeepData,
    CleanPrefix,
    CleanEverything,
}

#[derive(Debug, Clone, Copy)]
pub enum ResetTarget {
    Prefix,
    Settings,
    RuntimeCache,
    Logs,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstanceLastError {
    pub action: String,
    pub exit_code: i32,
    pub category: String,
    pub message: String,
    pub updated_at: String,
}

fn resolve_install_instance_id(
    profile_slug: &str,
    requested_instance_id: Option<&str>,
) -> Result<String> {
    let Some(instance_id) = requested_instance_id else {
        return Ok(format!("{profile_slug}.default"));
    };

    validate_instance_id_for_profile(profile_slug, instance_id)?;
    Ok(instance_id.to_string())
}

pub(crate) fn validate_instance_id_shape(instance_id: &str) -> Result<()> {
    if instance_id.trim().is_empty() {
        bail!("instance id must not be empty");
    }
    if instance_id.contains('/') || instance_id.contains('\\') {
        bail!("instance id must not contain path separators");
    }
    if !instance_id
        .chars()
        .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '.' | '-' | '_'))
    {
        bail!(
            "instance id may only contain lowercase letters, numbers, dots, underscores, and hyphens"
        );
    }
    Ok(())
}

fn validate_instance_id_for_profile(profile_slug: &str, instance_id: &str) -> Result<()> {
    let required_prefix = format!("{profile_slug}.");
    if !instance_id.starts_with(&required_prefix) {
        bail!("instance id must start with {required_prefix}");
    }
    if instance_id.len() <= required_prefix.len() {
        bail!("instance id must include a non-empty instance name after {required_prefix}");
    }
    validate_instance_id_shape(instance_id)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstanceRecord {
    pub instance_id: String,
    pub profile_id: String,
    pub profile_slug: String,
    pub display_name: String,
    pub status: String,
    pub support_level_at_install: String,
    pub created_at: String,
    pub updated_at: String,
    pub backend: String,
    pub profile_package_dir: String,
    /// The env (see [`crate::env`]) this instance is bound to. Records without
    /// the field read as `crate::env::DEFAULT_ENV_ID`.
    #[serde(default = "default_env_id")]
    pub env_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installer_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<InstanceLastError>,
    /// Per-instance shared folder. When set, it takes precedence over the
    /// global setting and `EXEVERY_SHARE_DIR`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share_dir_override: Option<String>,
    /// Folder for the prefix outside the instance, such as on an external
    /// drive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix_path_override: Option<String>,
    /// Runtime and graphics settings, drives and registered programs.
    #[serde(default)]
    pub container_config: crate::container::ContainerConfig,
}

fn default_env_id() -> String {
    crate::env::DEFAULT_ENV_ID.to_string()
}

/// The env id for a new install. A requested env must already exist, so the
/// record never names a missing one; the default needs none, as its folder is
/// created lazily.
fn resolve_install_env_id(data_dir: &Path, requested: Option<&str>) -> Result<String> {
    let trimmed = requested.map(|s| s.trim()).filter(|s| !s.is_empty());
    let Some(id) = trimmed else {
        return Ok(crate::env::DEFAULT_ENV_ID.to_string());
    };
    if id == crate::env::DEFAULT_ENV_ID {
        return Ok(id.to_string());
    }
    let known: Vec<crate::env::EnvRecord> =
        crate::env::list_env_records(data_dir).unwrap_or_default();
    if !known.iter().any(|r| r.id == id) {
        bail!("env_id {id} is not registered; run `exevery-core env create --id {id}` first");
    }
    Ok(id.to_string())
}

#[derive(Debug, Clone, Serialize)]
struct AppCloneResult {
    source_instance_id: String,
    source_instance_dir: String,
    target_instance_id: String,
    target_instance_dir: String,
    status: String,
}

pub(crate) fn cmd_install(
    profiles_dir: &Path,
    data_dir: &Path,
    profile_slug: &str,
    requested_instance_id: Option<&str>,
    installer: Option<&Path>,
    env_id: Option<&str>,
    host_engine: Option<&str>,
    prefix_library: Option<&str>,
) -> Result<()> {
    // `--host-engine` stays for callers that pass it; anything but `arm64-fex`
    // is refused.
    if let Some(engine) = host_engine.map(str::trim).filter(|e| !e.is_empty()) {
        crate::container::validate_requested_host_engine(engine)?;
    }

    // Installing is what grows the disk use, so the quota is checked here,
    // before any directory is created: a refusal leaves nothing behind.
    crate::metrics::ensure_within_quota(data_dir, 0)?;

    let package = catalog::find_profile(profiles_dir, profile_slug)?;
    let instance_id = resolve_install_instance_id(&package.profile.slug, requested_instance_id)?;
    let instance_dir = instance_dir(data_dir, &instance_id);
    validate_purge_boundaries(data_dir, &instance_id, None)?;
    let selected_env = resolve_install_env_id(data_dir, env_id)?;
    if let Some(path) = installer {
        anyhow::ensure!(path.is_file(), "missing installer {}", path.display());
    }
    if !crate::container::is_launcher_container(&package.profile.slug, &instance_id, None) {
        crate::edition::enforce_capability_flag(
            data_dir,
            crate::edition::CapabilityKey::CustomAppInstall,
        )?;
    }
    if installer.is_none() && package.profile.recipe.is_some() && !instance_dir.exists() {
        anyhow::bail!("missing_installer_path: choose a local file or approve the recipe download");
    }
    if let Some(id) = prefix_library {
        anyhow::ensure!(
            crate::container::prefix_move::valid_library_id(id),
            "Invalid prefix library ID."
        );
    }
    // Claim a new instance exclusively. An interrupted installation can already
    // contain a library, so a retry must preserve its identity and settings.
    fs::create_dir_all(data_dir.join("instances"))?;
    let retry = match fs::create_dir(&instance_dir) {
        Ok(()) => false,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => true,
        Err(e) => return Err(e.into()),
    };
    let external = if retry {
        None
    } else if let Some(library) = prefix_library {
        Some(
            crate::container::prefix_move::NewPrefix::reserve(data_dir, &instance_id, library)
                .inspect_err(|_| {
                    let _ = fs::remove_dir(&instance_dir);
                })?,
        )
    } else {
        None
    };
    let _lock = InstanceActionLock::acquire(&instance_dir, &instance_id)?;
    if retry {
        let mut record = read_instance(&instance_dir)?;
        if let Some(library) = prefix_library {
            let prefix = crate::container::engine_prefix_dir(&instance_dir, &record);
            let expected = data_dir
                .canonicalize()?
                .join("prefix-libraries")
                .join(library)
                .join("library");
            anyhow::ensure!(
                prefix.parent() == Some(expected.as_path())
                    && crate::container::prefix_move::is_managed_location(&prefix),
                "prefix_location_unavailable: retry must use the original library"
            );
            crate::container::prefix_move::check_managed_location(&prefix, &record)?;
        }
        anyhow::ensure!(
            record.instance_id == instance_id
                && record.profile_slug == package.profile.slug
                && matches!(
                    record.status.as_str(),
                    "install_failed" | "cancelled" | "uninstalled"
                ),
            "instance {instance_id} already exists at {}",
            instance_dir.display()
        );
        if env_id.is_some() {
            record.env_id = selected_env;
        }
        return reinstall_locked(
            data_dir,
            record,
            Some(package),
            ReinstallMode::KeepData,
            installer,
        );
    }
    create_instance_dirs(&instance_dir)?;
    let locked_profile_dir = instance_dir.join("profile");
    copy_dir(Path::new(&package.dir), &locked_profile_dir)?;
    fs::copy(
        Path::new(&package.dir).join("profile.yaml"),
        instance_dir.join("profile.lock.yaml"),
    )
    .with_context(|| "failed to write profile.lock.yaml")?;

    let copied_installer = if let Some(installer) = installer {
        let file_name = installer
            .file_name()
            .ok_or_else(|| anyhow::anyhow!("installer path has no filename"))?;
        let dest = instance_dir.join("installers").join(file_name);
        fs::copy(installer, &dest).with_context(|| {
            format!(
                "failed to copy installer {} to {}",
                installer.display(),
                dest.display()
            )
        })?;
        Some(dest)
    } else {
        None
    };

    let now = now_string();
    let mut record = InstanceRecord {
        instance_id: instance_id.clone(),
        profile_id: package.profile.id.clone(),
        profile_slug: package.profile.slug.clone(),
        display_name: package.profile.display_name.clone(),
        status: "installing".to_string(),
        support_level_at_install: package.profile.support_level.clone(),
        created_at: now.clone(),
        updated_at: now,
        backend: LocalStubBackend::default().name,
        profile_package_dir: locked_profile_dir.to_string_lossy().to_string(),
        env_id: selected_env,
        installer_path: copied_installer
            .as_ref()
            .map(|path| path.to_string_lossy().to_string()),
        last_error: None,
        share_dir_override: None,
        prefix_path_override: None,
        container_config: crate::container::ContainerConfig::for_profile_slug(
            &package.profile.slug,
        ),
    };
    if let Some(prefix) = external {
        prefix.save(&instance_dir, &mut record)?;
    } else {
        write_instance(&instance_dir, &record)?;
    }

    run_instance_action_locked(data_dir, &instance_dir, &instance_id, "install")
}

use crate::container::list_containers;

pub fn cmd_list(data_dir: &Path) -> Result<()> {
    let low_latency = crate::container::low_latency_supported(data_dir);
    let picture_scaling = crate::container::picture_scaling_supported(data_dir);
    let overlay_choices = crate::container::overlay_choices_supported(data_dir);
    let instances = list_containers(data_dir)?
        .into_iter()
        .map(|record| {
            let mut config =
                crate::container::low_latency::shown_config(&record.container_config, low_latency)?;
            if overlay_choices {
                config["overlay_choices_supported"] = json!(true);
            }
            if picture_scaling {
                config["picture_scaling_supported"] = json!(true);
                // One app whose files cannot be read must not empty the list.
                if let Ok(games) = crate::container::picture_scaling_idle_games(data_dir, &record) {
                    config["picture_scaling_idle_games"] = json!(games);
                }
            }
            let mut item = serde_json::to_value(record)?;
            item["container_config"] = config;
            Ok(item)
        })
        .collect::<Result<Vec<_>>>()?;
    write_json(&json!({ "instances": instances }))
}

pub fn cmd_set_share_dir_override(
    data_dir: &Path,
    instance_id: &str,
    value: &str,
    expected: Option<(&str, &str)>,
) -> Result<()> {
    validate_instance_id_shape(instance_id)?;
    crate::container::validate_share_selection(value)?;
    let instance_dir = instance_dir(data_dir, instance_id);
    if !instance_dir.is_dir() {
        bail!(
            "instance {} not found under {}",
            instance_id,
            data_dir.display()
        )
    }
    anyhow::ensure!(
        !crate::known_folders::instance_is_private(&instance_dir),
        "private known folders forbid share overrides"
    );
    let _action = InstanceActionLock::acquire(&instance_dir, instance_id)?;
    let record = read_instance(&instance_dir)?;
    if let Some((created, previous)) = expected {
        anyhow::ensure!(
            created == record.created_at
                && previous == record.share_dir_override.as_deref().unwrap_or(""),
            "The app or its settings changed. Refresh before trying again."
        );
    }
    // Keep nested settings from newer versions intact, including during reset.
    let path = instance_dir.join("instance.json");
    let mut document: serde_json::Value = read_required_json_file(&path)?;
    let trimmed = value.trim();
    if trimmed.is_empty() {
        document
            .as_object_mut()
            .context("invalid instance")?
            .remove("share_dir_override");
    } else {
        document["share_dir_override"] = json!(trimmed);
    }
    document["updated_at"] = json!(now_string());
    write_json_file_atomic(&path, &document)?;
    write_json(&json!({
        "ok": true,
        "instance_id": instance_id,
        "share_dir_override": document.get("share_dir_override"),
    }))
}

pub fn cmd_show(data_dir: &Path, instance_id: &str) -> Result<()> {
    let instance_dir = instance_dir(data_dir, instance_id);
    let record = read_instance(&instance_dir)?;
    let (onboarding_state, registrations, verification) =
        read_app_show_sidecars(&instance_dir, &record)?;
    write_json(&json!({
        "instance": record,
        "paths": instance_paths_json(&instance_dir),
        "onboarding": onboarding_state,
        "registrations": registrations,
        "verification": verification,
    }))
}

pub fn cmd_clone(
    data_dir: &Path,
    source_instance_id: &str,
    target_instance_id: &str,
) -> Result<()> {
    if source_instance_id == target_instance_id {
        bail!("target instance id must differ from source instance id")
    }

    let source_dir = instance_dir(data_dir, source_instance_id);
    if !source_dir.is_dir() {
        bail!(
            "source instance {source_instance_id} was not found at {}",
            source_dir.display()
        );
    }

    let target_dir = instance_dir(data_dir, target_instance_id);
    if target_dir.exists() {
        bail!(
            "target instance {target_instance_id} already exists at {}",
            target_dir.display()
        );
    }

    let _source_lock = InstanceActionLock::acquire(&source_dir, source_instance_id)?;
    let source_record = read_instance(&source_dir)?;
    if !source_record.container_config.game_launcher
        && !crate::container::is_launcher_container(
            &source_record.profile_slug,
            source_instance_id,
            source_record.container_config.store_preset.as_deref(),
        )
    {
        crate::edition::enforce_capability_flag(
            data_dir,
            crate::edition::CapabilityKey::CustomAppInstall,
        )?;
    }
    if source_record.status != "installed" {
        bail!(
            "source instance {source_instance_id} must be installed before clone/copy (current status {})",
            source_record.status
        );
    }
    validate_instance_id_for_profile(&source_record.profile_slug, target_instance_id)?;

    if let Some(parent) = target_dir.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }

    // Only the process that created the destination can roll back its copy.
    fs::create_dir(&target_dir)
        .with_context(|| format!("failed to create {}", target_dir.display()))?;
    let clone_result = (|| -> Result<AppCloneResult> {
        let _target_lock = InstanceActionLock::acquire(&target_dir, target_instance_id)?;

        crate::runtime::copy_dir(&source_dir, &target_dir).with_context(|| {
            format!(
                "failed to clone/copy instance {} to {}",
                source_dir.display(),
                target_dir.display()
            )
        })?;

        let mut target_record = read_instance(&target_dir)?;
        rewrite_cloned_instance_record(
            &mut target_record,
            &source_dir,
            &target_dir,
            target_instance_id,
        );
        write_instance(&target_dir, &target_record)?;
        rewrite_cloned_sidecars(&source_dir, &target_dir)?;

        Ok(AppCloneResult {
            source_instance_id: source_instance_id.to_string(),
            source_instance_dir: source_dir.to_string_lossy().to_string(),
            target_instance_id: target_instance_id.to_string(),
            target_instance_dir: target_dir.to_string_lossy().to_string(),
            status: "cloned".to_string(),
        })
    })();

    if clone_result.is_err() {
        let _ = remove_dir_if_exists(&target_dir);
    }

    let result = clone_result?;
    write_json(&json!({ "clone": result }))
}

fn read_app_show_sidecars(
    instance_dir: &Path,
    record: &InstanceRecord,
) -> Result<(
    Option<onboarding::OnboardingRecord>,
    Option<registration::RegistrationStore>,
    Option<onboarding::VerificationRecord>,
)> {
    onboarding::read_show_sidecars(instance_dir, is_onboarding_managed_instance(record))
}

fn is_onboarding_managed_instance(record: &InstanceRecord) -> bool {
    record.profile_slug == "raw-onboarding" || record.profile_id == "generated.raw-onboarding"
}

fn rewrite_cloned_instance_record(
    record: &mut InstanceRecord,
    source_dir: &Path,
    target_dir: &Path,
    target_instance_id: &str,
) {
    let now = now_string();
    record.instance_id = target_instance_id.to_string();
    record.created_at = now.clone();
    record.updated_at = now;
    record.profile_package_dir = target_dir.join("profile").to_string_lossy().to_string();
    record.installer_path =
        remap_cloned_installer_path(record.installer_path.as_deref(), source_dir, target_dir);
    record.last_error = None;
}

fn rewrite_cloned_sidecars(source_dir: &Path, target_dir: &Path) -> Result<()> {
    let Some(mut onboarding_record) = onboarding::read_onboarding(target_dir)? else {
        return Ok(());
    };

    rewrite_onboarding_asset_path(&mut onboarding_record.primary_asset, source_dir, target_dir);
    for asset in &mut onboarding_record.secondary_assets {
        rewrite_onboarding_asset_path(asset, source_dir, target_dir);
    }
    onboarding_record.shared_folder_path = rewrite_instance_rooted_path(
        &onboarding_record.shared_folder_path,
        source_dir,
        target_dir,
    );
    for mount in &mut onboarding_record.approved_mounts {
        mount.host_path = rewrite_instance_rooted_path(&mount.host_path, source_dir, target_dir);
    }
    onboarding_record.active_session_id = None;
    onboarding_record.last_completed_session_id = None;

    if let Some(plan_snapshot) = &mut onboarding_record.plan_snapshot {
        rewrite_onboarding_asset_path(&mut plan_snapshot.primary_asset, source_dir, target_dir);
        for asset in &mut plan_snapshot.secondary_assets {
            rewrite_onboarding_asset_path(asset, source_dir, target_dir);
        }
        for asset in &mut plan_snapshot.shared_folder_seed_items {
            rewrite_onboarding_asset_path(asset, source_dir, target_dir);
        }
        for mount in &mut plan_snapshot.approved_mounts {
            mount.host_path =
                rewrite_instance_rooted_path(&mount.host_path, source_dir, target_dir);
        }
    }

    onboarding::write_onboarding(target_dir, &onboarding_record)
}

fn rewrite_onboarding_asset_path(
    asset: &mut onboarding::OnboardingAsset,
    source_dir: &Path,
    target_dir: &Path,
) {
    asset.stored_path = rewrite_instance_rooted_path(&asset.stored_path, source_dir, target_dir);
}

fn remap_cloned_installer_path(
    installer_path: Option<&str>,
    source_dir: &Path,
    target_dir: &Path,
) -> Option<String> {
    let installer_path = installer_path?;
    let rewritten = rewrite_instance_rooted_path(installer_path, source_dir, target_dir);
    if rewritten != installer_path {
        return Some(rewritten);
    }

    let file_name = Path::new(installer_path).file_name()?;
    let copied_installer = target_dir.join("installers").join(file_name);
    if copied_installer.is_file() {
        return Some(copied_installer.to_string_lossy().to_string());
    }
    Some(installer_path.to_string())
}

fn rewrite_instance_rooted_path(path: &str, source_dir: &Path, target_dir: &Path) -> String {
    let Ok(relative) = Path::new(path).strip_prefix(source_dir) else {
        return path.to_string();
    };
    target_dir.join(relative).to_string_lossy().to_string()
}

pub fn cmd_run(data_dir: &Path, instance_id: &str) -> Result<()> {
    let inst_dir = instance_dir(data_dir, instance_id);
    if inst_dir.join("instance.json").is_file() {
        let record = read_instance(&inst_dir)?;
        if !record.container_config.game_launcher
            && !crate::container::is_launcher_container(
                &record.profile_slug,
                &record.instance_id,
                record.container_config.store_preset.as_deref(),
            )
        {
            crate::edition::enforce_capability_flag(
                data_dir,
                crate::edition::CapabilityKey::CustomAppInstall,
            )?;
        }
    }
    run_instance_action(data_dir, instance_id, "launch")
}

pub fn cmd_verify(data_dir: &Path, instance_id: &str) -> Result<()> {
    run_instance_action(data_dir, instance_id, "verify")
}

pub fn cmd_onboarding_dispatch_install(
    data_dir: &Path,
    instance_id: &str,
    retry: bool,
) -> Result<()> {
    let instance_dir = instance_dir(data_dir, instance_id);
    let _lock = InstanceActionLock::acquire(&instance_dir, instance_id)?;
    let mut record = read_instance(&instance_dir)?;
    if !is_onboarding_managed_instance(&record) {
        bail!(
            "onboarding dispatch-install requires an onboarding-managed instance, got {}",
            record.profile_slug
        );
    }

    let mut onboarding = onboarding::read_onboarding(&instance_dir)?.ok_or_else(|| {
        anyhow::anyhow!("onboarding init must run before onboarding dispatch-install")
    })?;
    if retry {
        // An install whose cleanup could not be verified may be retried too:
        // starting the installer retires that owner record only once the prefix
        // is quiet (`metal_instance_control::prepare`) and refuses otherwise,
        // so nothing runs beside a leftover process.
        anyhow::ensure!(
            onboarding.plan_snapshot.is_some(),
            "the existing install must have a saved plan before retrying"
        );
        if matches!(
            onboarding.state,
            onboarding::DetailedOnboardingState::Failed
                | onboarding::DetailedOnboardingState::Cancelled
        ) {
            onboarding::transition_to(
                &mut onboarding,
                onboarding::DetailedOnboardingState::PlanReady,
                now_string(),
            )?;
        }
    }
    if onboarding.state != onboarding::DetailedOnboardingState::PlanReady {
        bail!(
            "onboarding dispatch-install requires state plan_ready, got {}",
            onboarding::state_name(onboarding.state)
        );
    }

    let now = now_string();
    onboarding::transition_to(
        &mut onboarding,
        onboarding::DetailedOnboardingState::InstallDispatchPending,
        now.clone(),
    )?;
    write_onboarding(&instance_dir, &onboarding)?;

    let running_state = match onboarding.mode {
        onboarding::InstallMode::Automatic => {
            onboarding::DetailedOnboardingState::InstallRunningAutomatic
        }
        onboarding::InstallMode::SemiAutomatic => {
            onboarding::DetailedOnboardingState::InstallRunningSemiAutomatic
        }
    };
    onboarding::transition_to(&mut onboarding, running_state, now_string())?;
    write_onboarding(&instance_dir, &onboarding)?;
    if retry {
        record.status = "installing".to_string();
        record.last_error = None;
        record.updated_at = now_string();
        write_instance(&instance_dir, &record)?;
    }

    if let Err(error) = run_instance_action_locked(data_dir, &instance_dir, instance_id, "install")
    {
        if error.downcast_ref::<script::ScriptCancelled>().is_some() {
            let mut state = onboarding::read_onboarding(&instance_dir)?
                .context("missing onboarding after cancellation")?;
            onboarding::transition_to(
                &mut state,
                onboarding::DetailedOnboardingState::Cancelled,
                now_string(),
            )?;
            write_onboarding(&instance_dir, &state)?;
            return Err(error);
        }
        finalize_onboarding_install_failure(
            &instance_dir,
            &LocalStubBackend::default().name,
            onboarding::OnboardingFailureCategory::InstallFailed,
            &error.to_string(),
        )?;
        return Err(error);
    }

    if let Err(error) =
        finalize_onboarding_install_success(&instance_dir, &LocalStubBackend::default().name)
    {
        finalize_onboarding_install_failure(
            &instance_dir,
            &LocalStubBackend::default().name,
            onboarding::OnboardingFailureCategory::DiscoveryFailed,
            &error.to_string(),
        )?;
        return Err(error);
    }

    Ok(())
}

pub fn cmd_onboarding_finish_install(data_dir: &Path, instance_id: &str) -> Result<()> {
    validate_instance_id_shape(instance_id)?;
    let directory = instance_dir(data_dir, instance_id);
    let record = read_instance(&directory)?;
    let onboarding =
        onboarding::read_onboarding(&directory)?.context("installer_finish_not_ready")?;
    anyhow::ensure!(
        record.profile_slug == "raw-onboarding"
            && matches!(
                onboarding.state,
                onboarding::DetailedOnboardingState::InstallRunningAutomatic
                    | onboarding::DetailedOnboardingState::InstallRunningSemiAutomatic
            ),
        "installer_finish_not_ready"
    );
    use crate::container::metal_instance_control;
    if let Err(live_error) = metal_instance_control::request_install_finish(&directory) {
        let Ok(_action) = InstanceActionLock::acquire(&directory, instance_id) else {
            return Err(live_error);
        };
        let prefix = crate::container::engine_prefix_dir(&directory, &record);
        let _owner = metal_instance_control::finished_install_guard(&directory, &prefix)?;
        let current =
            onboarding::read_onboarding(&directory)?.context("installer_finish_not_ready")?;
        anyhow::ensure!(
            current.state == onboarding.state,
            "installer_finish_not_ready"
        );
        finalize_onboarding_install_success(&directory, crate::container::ENGINE_HOST_METAL_V1)?;
    }
    write_json(&json!({ "ok": true, "accepted": true }))
}

/// Records the start of an install that runs without `dispatch-install` (the
/// shell's quick launch of a portable folder, which has nothing to install):
/// the PlanReady -> InstallDispatchPending -> InstallRunning* transitions of
/// `cmd_onboarding_dispatch_install`. Without it the app stays at `plan_ready`,
/// and `register` / `record-verification` need `waiting_for_registration`. Call
/// `cmd_onboarding_mark_install_result` after the install step.
pub fn cmd_onboarding_mark_install_running(data_dir: &Path, instance_id: &str) -> Result<()> {
    let instance_dir = instance_dir(data_dir, instance_id);
    let _lock = InstanceActionLock::acquire(&instance_dir, instance_id)?;
    let mut onboarding = onboarding::read_onboarding(&instance_dir)?.ok_or_else(|| {
        anyhow::anyhow!("onboarding init must run before marking install running")
    })?;
    if onboarding.state != onboarding::DetailedOnboardingState::PlanReady {
        bail!(
            "mark-install-running requires state plan_ready, got {}",
            onboarding::state_name(onboarding.state)
        );
    }
    let now = now_string();
    onboarding::transition_to(
        &mut onboarding,
        onboarding::DetailedOnboardingState::InstallDispatchPending,
        now,
    )?;
    write_onboarding(&instance_dir, &onboarding)?;

    let running_state = match onboarding.mode {
        onboarding::InstallMode::Automatic => {
            onboarding::DetailedOnboardingState::InstallRunningAutomatic
        }
        onboarding::InstallMode::SemiAutomatic => {
            onboarding::DetailedOnboardingState::InstallRunningSemiAutomatic
        }
    };
    onboarding::transition_to(&mut onboarding, running_state, now_string())?;
    write_onboarding(&instance_dir, &onboarding)?;
    write_json(&serde_json::json!({
        "instance_id": instance_id,
        "state": onboarding::state_name(running_state),
    }))
}

/// Records the result of an install that ran outside `dispatch-install`; see
/// `cmd_onboarding_mark_install_running`.
pub fn cmd_onboarding_mark_install_result(
    data_dir: &Path,
    instance_id: &str,
    ok: bool,
    message: &str,
) -> Result<()> {
    let instance_dir = instance_dir(data_dir, instance_id);
    let _lock = InstanceActionLock::acquire(&instance_dir, instance_id)?;
    if ok {
        finalize_onboarding_install_success(&instance_dir, crate::container::ENGINE_HOST_METAL_V1)?;
    } else {
        finalize_onboarding_install_failure(
            &instance_dir,
            crate::container::ENGINE_HOST_METAL_V1,
            onboarding::OnboardingFailureCategory::InstallFailed,
            message,
        )?;
    }
    let onboarding = onboarding::read_onboarding(&instance_dir)?
        .ok_or_else(|| anyhow::anyhow!("onboarding sidecar missing after mark-install-result"))?;
    write_json(&serde_json::json!({
        "instance_id": instance_id,
        "state": onboarding::state_name(onboarding.state),
    }))
}

pub fn cmd_repair(data_dir: &Path, instance_id: &str) -> Result<()> {
    run_instance_action(data_dir, instance_id, "repair")
}

pub fn cmd_cleanup(data_dir: &Path, instance_id: &str) -> Result<()> {
    run_instance_action(data_dir, instance_id, "cleanup")
}

pub fn cmd_reinstall(
    data_dir: &Path,
    instance_id: &str,
    profiles_dir: Option<&Path>,
    mode: ReinstallMode,
    explicit_user_confirmed: bool,
) -> Result<()> {
    validate_purge_boundaries(data_dir, instance_id, None)?;
    let instance_dir = instance_dir(data_dir, instance_id);
    let _lock = InstanceActionLock::acquire(&instance_dir, instance_id)?;
    let record = read_instance(&instance_dir)?;
    anyhow::ensure!(record.instance_id == instance_id, "instance id mismatch");
    if mode == ReinstallMode::CleanEverything {
        guard_destructive_cleanup_allowed(
            &record,
            "reinstall --mode clean-everything",
            explicit_user_confirmed,
        )?;
    }
    let replacement = profiles_dir
        .map(|profiles| catalog::find_profile(profiles, &record.profile_slug))
        .transpose()?;
    reinstall_locked(data_dir, record, replacement, mode, None)
}

fn reinstall_locked(
    data_dir: &Path,
    mut record: InstanceRecord,
    replacement: Option<profile::ProfilePackage>,
    mode: ReinstallMode,
    installer: Option<&Path>,
) -> Result<()> {
    let instance_id = &record.instance_id;
    let instance_dir = instance_dir(data_dir, instance_id);
    let prefix = checked_action_prefix(&instance_dir, &record)?;
    let refresh = replacement.is_some();
    let package = if let Some(package) = replacement {
        package
    } else {
        let locked = if record.profile_package_dir.trim().is_empty() {
            instance_dir.join("profile")
        } else {
            PathBuf::from(&record.profile_package_dir)
        };
        anyhow::ensure!(
            locked.join("profile.yaml").is_file(),
            "cannot reinstall instance {instance_id}: locked profile snapshot missing at {} and no --profiles-dir provided",
            locked.display()
        );
        profile::load_and_validate_scoped(&locked, profile::ValidationScope::InstalledSnapshot)?
    };
    let profile = &package.profile;
    let source = Path::new(&package.dir);
    anyhow::ensure!(
        profile.slug == record.profile_slug,
        "instance profile mismatch"
    );
    anyhow::ensure!(
        profile::runs(profile, source, "install").is_some_and(|runs| runs.path().is_file()),
        "missing install script"
    );
    let mut ctx = script::ScriptContext {
        instance_id: instance_id.to_string(),
        instance_dir: instance_dir.clone(),
        installer_path: installer
            .map(Path::to_owned)
            .or_else(|| record.installer_path.as_ref().map(PathBuf::from)),
        verification: None,
    };
    if let Some(path) = &ctx.installer_path {
        anyhow::ensure!(path.is_file(), "missing installer {}", path.display());
    }
    let clean = mode != ReinstallMode::KeepData;
    let mut session = Some(session_guard(&instance_dir, clean)?);
    maybe_auto_prepare_host_metal_runtime(
        data_dir,
        &instance_dir,
        &record,
        profile,
        source,
        "install",
    )?;

    // An uninstall hook can delete a game library. Install in place for keep-data,
    // and set the old prefix aside for a clean install until every write succeeds.
    let mut previous = Replacements::default();
    let result = (|| {
        if let Some(input) = installer {
            let installers = instance_dir.join("installers");
            validate_real_directory_chain(&installers)?;
            fs::create_dir_all(&installers)?;
            let dest = installers.join(input.file_name().context("installer has no filename")?);
            if !dest.try_exists()? || input.canonicalize()? != dest.canonicalize()? {
                previous.stage(&dest)?;
                fs::copy(input, &dest)?;
            }
            record.installer_path = Some(dest.to_string_lossy().into_owned());
            ctx.installer_path = Some(dest);
        }
        if clean {
            previous.fresh_prefix(&prefix, &record)?;
        }
        if mode == ReinstallMode::CleanEverything {
            for dir in ["cache", "tmp", "logs"] {
                previous.fresh_directory(&instance_dir.join(dir))?;
            }
        }
        // The installer takes the session lock itself. Keep the action lock.
        drop(session.take());
        script::run_action("install", source, profile, &ctx)?;
        if refresh {
            let snapshot = instance_dir.join("profile");
            let lock = instance_dir.join("profile.lock.yaml");
            previous.stage(&snapshot)?;
            previous.stage(&lock)?;
            copy_dir(source, &snapshot)?;
            fs::copy(source.join("profile.yaml"), lock)?;
            record.profile_package_dir = snapshot.to_string_lossy().into_owned();
        }
        record.profile_id = profile.id.clone();
        record.display_name = profile.display_name.clone();
        record.support_level_at_install = profile.support_level.clone();
        record.status = "installed".to_string();
        record.last_error = None;
        record.updated_at = now_string();
        write_instance(&instance_dir, &record)
    })();
    if result.is_err() && session.is_none() && !previous.0.is_empty() {
        // Never swap a prefix out from under an installer that has not exited.
        session = Some(session_guard(&instance_dir, clean).with_context(|| {
            format!(
                "cannot roll back while busy, previous files retained in {:?}",
                previous.0
            )
        })?);
    }
    let result = previous.finish(result);
    drop(session);
    result
}

fn checked_action_prefix(dir: &Path, record: &InstanceRecord) -> Result<PathBuf> {
    use crate::container::{self, prefix_move};
    let prefix = container::engine_prefix_dir(dir, record);
    anyhow::ensure!(
        (prefix == dir.join(container::ARM64_FEX_PREFIX_DIR_NAME)
            || prefix_move::is_managed_location(&prefix))
            && !prefix.is_symlink()
            && !prefix.join("drive_c").is_symlink(),
        "refusing to replace an unmanaged or linked Windows environment"
    );
    container::resolve_container_prefix_dir(dir, record)
}

// Keep each original on its own volume. A leftover staging directory from an
// interrupted operation blocks a second replacement instead of being reused.
#[derive(Default)]
struct Replacements(Vec<(PathBuf, PathBuf)>);

impl Replacements {
    /// Undoes the replacement of a single file by a process that ended before
    /// it finished, as when the user quits a stuck installer. A folder can hold
    /// a game or saves in both copies and stays for the user to look at.
    fn recover_file(path: &Path, stage: &Path) -> Result<()> {
        if !fs::symlink_metadata(stage).is_ok_and(|m| m.is_dir()) {
            return Ok(());
        }
        let original = stage.join("original");
        if fs::symlink_metadata(&original).is_ok_and(|m| m.is_file()) {
            fs::rename(&original, path)?;
        }
        // Only an empty folder goes. What else is in it refuses the next step.
        let _ = fs::remove_dir(stage);
        Ok(())
    }

    fn stage(&mut self, path: &Path) -> Result<()> {
        let name = path
            .file_name()
            .context("missing replacement name")?
            .to_string_lossy();
        let stage = path.with_file_name(format!(".{name}.exevery-previous"));
        Self::recover_file(path, &stage)?;
        fs::create_dir(&stage).with_context(|| format!("cannot stage {}", path.display()))?;
        if let Err(e) = fs::rename(path, stage.join("original"))
            && e.kind() != std::io::ErrorKind::NotFound
        {
            let _ = fs::remove_dir(&stage);
            return Err(e.into());
        }
        self.0.push((path.to_owned(), stage));
        Ok(())
    }

    fn fresh_directory(&mut self, path: &Path) -> Result<()> {
        self.stage(path)?;
        fs::create_dir(path)?;
        Ok(())
    }

    fn fresh_prefix(&mut self, prefix: &Path, record: &InstanceRecord) -> Result<()> {
        self.fresh_directory(prefix)?;
        if crate::container::prefix_move::is_managed_location(prefix) {
            crate::container::prefix_move::stamp_owner(prefix, record)?;
        }
        Ok(())
    }

    fn finish(self, result: Result<()>) -> Result<()> {
        for (path, stage) in self.0.into_iter().rev() {
            if result.is_err() {
                if let Err(e) = fs::rename(&path, stage.join("failed"))
                    && e.kind() != std::io::ErrorKind::NotFound
                {
                    return Err(e)
                        .with_context(|| format!("original retained at {}", stage.display()));
                }
                if let Err(e) = fs::rename(stage.join("original"), &path)
                    && e.kind() != std::io::ErrorKind::NotFound
                {
                    return Err(e)
                        .with_context(|| format!("original retained at {}", stage.display()));
                }
            }
            fs::remove_dir_all(&stage)
                .with_context(|| format!("cannot clean up {}", stage.display()))?;
        }
        result
    }
}

pub fn cmd_reset(data_dir: &Path, instance_id: &str, target: ResetTarget) -> Result<()> {
    validate_purge_boundaries(data_dir, instance_id, None)?;
    let instance_dir = instance_dir(data_dir, instance_id);
    let _lock = InstanceActionLock::acquire(&instance_dir, instance_id)?;
    let record = read_instance(&instance_dir)?;
    anyhow::ensure!(record.instance_id == instance_id, "instance id mismatch");
    let prefix = checked_action_prefix(&instance_dir, &record)?;
    let _session = session_guard(&instance_dir, matches!(target, ResetTarget::Prefix))?;
    event::emit(&event::Event::ActionStarted {
        action: "reset",
        instance_id,
    })?;
    let mut previous = Replacements::default();
    let result = match target {
        ResetTarget::Prefix => previous.fresh_prefix(&prefix, &record),
        ResetTarget::Settings => previous
            .stage(&instance_dir.join("profile.lock.yaml"))
            .and_then(|_| previous.stage(&instance_dir.join("profile"))),
        ResetTarget::RuntimeCache => previous.fresh_directory(&instance_dir.join("cache")),
        ResetTarget::Logs => previous.fresh_directory(&instance_dir.join("logs")),
    };
    previous.finish(result)?;
    event::emit(&event::Event::ActionFinished {
        action: "reset",
        status: "success",
        exit_code: 0,
    })?;
    Ok(())
}

fn run_instance_action(data_dir: &Path, instance_id: &str, action: &str) -> Result<()> {
    let instance_dir = instance_dir(data_dir, instance_id);
    let _lock = InstanceActionLock::acquire(&instance_dir, instance_id)?;
    run_instance_action_locked(data_dir, &instance_dir, instance_id, action)
}

pub(crate) fn uses_host_metal_runtime(record: &InstanceRecord, profile: &profile::Profile) -> bool {
    let locked_vm_image = profile
        .runtime_lock
        .get("vm_image")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    // Snapshots of apps from older versions may pin the earlier runtime id.
    locked_vm_image == crate::host_metal_policy::ARM64_FEX_RUNTIME_ID
        || locked_vm_image == crate::host_metal_policy::FORMER_RUNTIME_ID
        || record.backend == crate::container::ENGINE_HOST_METAL_V1
        || crate::container::is_store_game_container(
            &record.profile_slug,
            &record.instance_id,
            record.container_config.store_preset.as_deref(),
        )
}

pub(crate) fn uses_host_metal_installer(
    record: &InstanceRecord,
    profile: &profile::Profile,
) -> bool {
    uses_host_metal_runtime(record, profile)
        // Preserve ownership before onboarding commits the selected backend;
        // this does not select host runtime preparation for local verification.
        || (record.backend == "pending"
            && record.container_config.engine_backend == crate::container::ENGINE_HOST_METAL_V1)
}

fn maybe_auto_prepare_host_metal_runtime(
    data_dir: &Path,
    instance_dir: &Path,
    record: &InstanceRecord,
    profile: &profile::Profile,
    profile_dir: &Path,
    action: &str,
) -> Result<()> {
    let is_host_metal = uses_host_metal_runtime(record, profile);
    if !is_host_metal || !matches!(action, "install" | "launch" | "verify" | "repair") {
        return Ok(());
    }
    let prefix_dir = crate::container::resolve_container_prefix_dir(instance_dir, record)?;
    // A caller that supplies its own Wine, or the stub, needs no runtime.
    let harness_without_runtime = std::env::var("EXEVERY_ALLOW_STUB_RUNTIME").as_deref() == Ok("1")
        || std::env::var_os("EXEVERY_WINE_CMD").is_some()
        || std::env::var_os("EXEVERY_WINE_BIN").is_some();
    if harness_without_runtime {
        return Ok(());
    }
    if std::env::var("EXEVERY_SKIP_AUTO_RUNTIME_PREPARE").as_deref() == Ok("1") {
        crate::runtime::select_arm64_fex_runtime(data_dir)?;
    } else {
        crate::runtime::ensure_arm64_fex_runtime_prepared(data_dir, &[profile_dir, data_dir])?;
    }
    crate::host_metal_policy::record_prefix_runtime_for(
        &crate::host_metal_policy::ARM64_FEX,
        &prefix_dir,
    )
    .map(|_| ())
}

fn run_instance_action_locked(
    data_dir: &Path,
    instance_dir: &Path,
    instance_id: &str,
    action: &str,
) -> Result<()> {
    let mut record = read_instance(instance_dir)?;
    let verification_context = if action == "verify" {
        onboarding::resolve_verification_execution_context(instance_dir)?
    } else {
        None
    };

    let profile_dir = PathBuf::from(&record.profile_package_dir);
    let package = profile::load_and_validate_scoped(
        &profile_dir,
        profile::ValidationScope::InstalledSnapshot,
    )?;
    let ctx = script::ScriptContext {
        instance_id: instance_id.to_string(),
        instance_dir: instance_dir.to_path_buf(),
        installer_path: record.installer_path.as_ref().map(PathBuf::from),
        verification: verification_context.clone(),
    };
    if let Err(error) = maybe_auto_prepare_host_metal_runtime(
        data_dir,
        instance_dir,
        &record,
        &package.profile,
        &profile_dir,
        action,
    )
    .and_then(|()| script::run_action(action, &profile_dir, &package.profile, &ctx))
    {
        let last_error = last_error_from_anyhow(action, &error);
        if verification_context.is_some()
            && onboarding::verification_failure_has_terminal_verdict(&error)
        {
            onboarding::persist_verification_result(
                instance_dir,
                &mut record,
                onboarding::VerificationVerdict::Failed,
                &error.to_string(),
                Some(last_error),
            )?;
        } else if verification_context.is_some() {
            record.updated_at = now_string();
            record.last_error = Some(last_error);
            write_instance(instance_dir, &record)?;
        } else {
            record.status = if error.downcast_ref::<script::ScriptCancelled>().is_some() {
                "cancelled"
            } else if error
                .downcast_ref::<script::ScriptCleanupUnresolved>()
                .is_some()
            {
                "install_cleanup_unresolved"
            } else {
                failure_status_for_action(action)
            }
            .to_string();
            record.updated_at = now_string();
            record.last_error = Some(last_error);
            write_instance(instance_dir, &record)?;
        }
        return Err(error);
    }

    if verification_context.is_some() {
        onboarding::persist_verification_result(
            instance_dir,
            &mut record,
            onboarding::VerificationVerdict::Passed,
            "Verify action passed for the current canonical registration.",
            None,
        )?;
        return Ok(());
    }

    record = read_instance(instance_dir)?;
    if !(action == "install" && is_onboarding_managed_instance(&record)) {
        record.status = "installed".to_string();
    }
    record.updated_at = now_string();
    record.last_error = None;
    write_instance(instance_dir, &record)?;
    Ok(())
}

fn finalize_onboarding_install_success(instance_dir: &Path, backend: &str) -> Result<()> {
    let mut onboarding = onboarding::read_onboarding(instance_dir)?
        .ok_or_else(|| anyhow::anyhow!("onboarding sidecar is missing after install dispatch"))?;
    let completion_source = onboarding
        .plan_snapshot
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("install dispatch requires an onboarding plan snapshot"))?
        .completion_mechanism;
    onboarding.completion_source = Some(completion_source);
    if onboarding.mode == onboarding::InstallMode::SemiAutomatic {
        onboarding::transition_to(
            &mut onboarding,
            onboarding::DetailedOnboardingState::WaitingForUserCompletion,
            now_string(),
        )?;
    }
    onboarding::transition_to(
        &mut onboarding,
        onboarding::DetailedOnboardingState::DiscoveryRunning,
        now_string(),
    )?;
    let next_state = if registration::read_registrations(instance_dir)?.is_some() {
        onboarding::DetailedOnboardingState::VerificationRunning
    } else {
        onboarding::DetailedOnboardingState::WaitingForRegistration
    };
    onboarding::transition_to(&mut onboarding, next_state, now_string())?;
    write_onboarding(instance_dir, &onboarding)?;

    let mut record = read_instance(instance_dir)?;
    record.status = onboarding::coarse_instance_status_for(
        onboarding.state,
        onboarding.last_failure_reason.as_ref(),
    )
    .as_instance_status()
    .to_string();
    record.updated_at = now_string();
    record.last_error = None;
    if !(record.backend == crate::container::ENGINE_HOST_METAL_V1 && backend == "local-stub") {
        record.backend = backend.to_string();
    }
    write_instance(instance_dir, &record)
}

fn finalize_onboarding_install_failure(
    instance_dir: &Path,
    backend: &str,
    category: onboarding::OnboardingFailureCategory,
    message: &str,
) -> Result<()> {
    let Some(mut onboarding) = onboarding::read_onboarding(instance_dir)? else {
        return Ok(());
    };
    onboarding.last_failure_reason = Some(onboarding::OnboardingFailureReason {
        category,
        message: message.to_string(),
        code: None,
    });
    if onboarding.state != onboarding::DetailedOnboardingState::Failed {
        onboarding::transition_to(
            &mut onboarding,
            onboarding::DetailedOnboardingState::Failed,
            now_string(),
        )?;
    }
    write_onboarding(instance_dir, &onboarding)?;

    let mut record = read_instance(instance_dir)?;
    if record.status != "install_cleanup_unresolved" {
        record.status = onboarding::coarse_instance_status_for(
            onboarding.state,
            onboarding.last_failure_reason.as_ref(),
        )
        .as_instance_status()
        .to_string();
    }
    record.updated_at = now_string();
    // A failed install names the stub backend whatever ran it. Recorded over a
    // host-owned app, it would make a retry run the installer outside the
    // runner that owns, stops and cleans up its session.
    if !(backend == "local-stub" && install_is_host_owned(&record)) {
        record.backend = backend.to_string();
    }
    write_instance(instance_dir, &record)
}

/// Whether this app's installer runs under the host-metal runner by what its
/// record says: committed to host-metal, or still pending on that engine.
fn install_is_host_owned(record: &InstanceRecord) -> bool {
    record.backend == crate::container::ENGINE_HOST_METAL_V1
        || (record.backend == "pending"
            && record.container_config.engine_backend == crate::container::ENGINE_HOST_METAL_V1)
}

// Check the actual prefix even when the profile is missing. Do not create
// folders on an unplugged drive just to inspect it.
pub(crate) fn idle_session_guard(
    dir: &Path,
) -> Result<crate::container::metal_instance_control::SessionLock> {
    session_guard(dir, false)
}

fn session_guard(
    dir: &Path,
    retire_finished: bool,
) -> Result<crate::container::metal_instance_control::SessionLock> {
    use crate::container::{self, metal_instance_control as control};
    anyhow::ensure!(
        !dir.join(".exevery-running-session").try_exists()?,
        "instance is busy"
    );
    let local = dir.join(container::ARM64_FEX_PREFIX_DIR_NAME);
    let prefix = read_instance(dir)
        .map(|record| container::engine_prefix_dir(dir, &record))
        .unwrap_or_else(|_| local.clone());
    if prefix.try_exists()? {
        return control::snapshot_guard(dir, &prefix, retire_finished);
    }
    anyhow::ensure!(
        control::last_session_ended(dir)?,
        "cannot verify that the Windows environment is stopped"
    );
    if prefix != local && local.try_exists()? {
        return control::snapshot_guard(dir, &local, retire_finished);
    }
    let guard = control::try_session_read_lock(dir)?.context("instance is busy")?;
    anyhow::ensure!(control::last_session_ended(dir)?, "instance is busy");
    Ok(guard)
}

/// Compare a destructive operation with the installation shown to the user.
/// Call only while holding its action lock, before opening or moving any data.
pub(crate) fn check_reviewed_instance(dir: &Path, id: &str, review: Option<&str>) -> Result<()> {
    check_reviewed_action(dir, id, review, false)
}

fn check_reviewed_action(dir: &Path, id: &str, review: Option<&str>, removing: bool) -> Result<()> {
    if let Some(raw) = review {
        let guard: crate::container::LifecycleGuard = serde_json::from_str(raw)?;
        let record = read_instance(dir)?;
        guard.check(dir, &record, id, None)?;
        anyhow::ensure!(
            record.status != "installing"
                && (removing || record.status != "waiting_for_registration"),
            "Installation still in progress"
        );
    }
    Ok(())
}

pub fn cmd_uninstall(
    data_dir: &Path,
    instance_id: &str,
    mode: UninstallMode,
    explicit_user_confirmed: bool,
    runtime_share_dir: Option<&Path>,
    review: Option<&str>,
    expect_unrecorded: bool,
) -> Result<()> {
    let instance_dir = instance_dir(data_dir, instance_id);
    let share = if mode == UninstallMode::RemoveEverything {
        runtime_share_dir
    } else {
        None
    };
    validate_purge_boundaries(data_dir, instance_id, share)?;
    // Confirmation authorizes deletion, never taking a live installer’s lock.
    let _lock = InstanceActionLock::acquire(&instance_dir, instance_id)?;
    // A folder left by an interrupted install may have become a real app since review.
    if expect_unrecorded {
        anyhow::ensure!(
            !instance_dir.join("instance.json").try_exists()?,
            "registration_changed: installation record appeared"
        );
    }
    check_reviewed_action(&instance_dir, instance_id, review, true)?;
    let _session = idle_session_guard(&instance_dir)?;
    // An authoring rule added after the install must not keep the user from
    // removing the app.
    let loaded = read_instance(&instance_dir).and_then(|record| {
        let package = profile::load_and_validate_scoped(
            Path::new(&record.profile_package_dir),
            profile::ValidationScope::InstalledSnapshot,
        )?;
        Ok((record, package))
    });
    let (record, package) = match loaded {
        Ok(loaded) => loaded,
        // An install that died before writing its record or profile snapshot
        // leaves a folder nothing can read. With nothing to run its scripts
        // from, the user's explicit "delete everything" removes the folder
        // outright.
        Err(error) if mode == UninstallMode::RemoveEverything && explicit_user_confirmed => {
            return purge_instance_folder(data_dir, instance_id, runtime_share_dir)
                .with_context(|| format!("instance record unreadable ({error:#})"));
        }
        Err(error) => return Err(error),
    };
    anyhow::ensure!(record.instance_id == instance_id, "instance id mismatch");
    anyhow::ensure!(
        record.status != "waiting_for_registration" || explicit_user_confirmed,
        "Registration pending. Confirm removal or finish setup."
    );
    if mode == UninstallMode::RemoveEntry {
        // The uninstall hook removes files in the Windows environment.
        fs::remove_file(instance_dir.join("instance.json"))?;
        return Ok(());
    }
    if mode == UninstallMode::RemovePrefix {
        let prefix = checked_action_prefix(&instance_dir, &record)?;
        anyhow::ensure!(
            prefix == instance_dir.join(crate::container::ARM64_FEX_PREFIX_DIR_NAME),
            "refusing to uninstall a moved Windows environment"
        );
    }
    let profile_dir = PathBuf::from(&record.profile_package_dir);
    if mode == UninstallMode::RemoveEverything {
        guard_destructive_cleanup_allowed(
            &record,
            "uninstall --mode remove-everything",
            explicit_user_confirmed,
        )?;
        // Uninstall scripts run against the effective C: drive. A moved
        // library belongs to the user and must survive removing this entry.
        let prefix = crate::container::engine_prefix_dir(&instance_dir, &record);
        if prefix != instance_dir.join(crate::container::ARM64_FEX_PREFIX_DIR_NAME)
            || prefix.is_symlink()
            || prefix.join("drive_c").is_symlink()
        {
            return purge_instance_folder(data_dir, instance_id, runtime_share_dir);
        }
        if let Some(share_dir) = runtime_share_dir {
            fs::create_dir_all(share_dir).with_context(|| {
                format!(
                    "failed to create runtime share dir {} for destructive uninstall cleanup",
                    share_dir.display()
                )
            })?;
            validate_share_dir(data_dir, share_dir)?;
        }
    }
    let ctx = script::ScriptContext {
        instance_id: instance_id.to_string(),
        instance_dir: instance_dir.clone(),
        installer_path: record.installer_path.as_ref().map(PathBuf::from),
        verification: None,
    };

    // Before the script: uninstall.sh removes the prefix, and with it the drive links that
    // say which of the user's folders the wrapper was staged into.
    crate::container::remove_staged_cnc_ddraw_from_drive_targets(&instance_dir);
    script::run_action("uninstall", &profile_dir, &package.profile, &ctx)?;

    match mode {
        UninstallMode::RemoveEntry => unreachable!(),
        UninstallMode::RemovePrefix => {
            // Only discard an empty placeholder, never an old app's prefix.
            let _ = fs::remove_dir(instance_dir.join("prefix"));
            remove_dir_if_exists(&instance_dir.join(crate::container::ARM64_FEX_PREFIX_DIR_NAME))?;
            let mut record = record;
            record.status = "uninstalled".to_string();
            record.updated_at = now_string();
            write_instance(&instance_dir, &record)?;
        }
        UninstallMode::RemoveEverything => {
            if profile::runs(&package.profile, &profile_dir, "cleanup").is_some() {
                script::run_action("cleanup", &profile_dir, &package.profile, &ctx)?;
            }
            remove_dir_if_exists(&instance_dir)?;
            if let Some(share_dir) = runtime_share_dir {
                remove_dir_if_exists(&share_dir.join("instances").join(instance_id))?;
            }
        }
    }
    Ok(())
}

/// Remove only the local instance and its staged share copy. Even when no
/// record is readable the id must name one real folder under `instances/`.
fn purge_instance_folder(
    data_dir: &Path,
    instance_id: &str,
    runtime_share_dir: Option<&Path>,
) -> Result<()> {
    validate_purge_boundaries(data_dir, instance_id, runtime_share_dir)?;
    let is_single_component = !instance_id.is_empty()
        && instance_id != "."
        && instance_id != ".."
        && !instance_id.contains('/')
        && !instance_id.contains('\\');
    anyhow::ensure!(
        is_single_component,
        "refusing to purge instance id {instance_id:?}: not a single folder name"
    );
    let instances_root = data_dir.join("instances");
    let target = instances_root.join(instance_id);
    let meta = fs::symlink_metadata(&target).with_context(|| {
        format!(
            "instance {instance_id} not found under {}",
            instances_root.display()
        )
    })?;
    anyhow::ensure!(
        meta.is_dir(),
        "refusing to purge {}: not a real folder",
        target.display()
    );
    // The same started/finished pair a script-backed uninstall prints; the
    // shell bridge rejects a lifecycle response that has no finished event.
    event::emit(&event::Event::ActionStarted {
        action: "uninstall",
        instance_id,
    })?;
    remove_dir_if_exists(&target)?;
    if let Some(share_dir) = runtime_share_dir {
        let staged = share_dir.join("instances").join(instance_id);
        if fs::symlink_metadata(&staged).is_ok_and(|m| m.is_dir()) {
            remove_dir_if_exists(&staged)?;
        }
    }
    event::emit(&event::Event::ActionFinished {
        action: "uninstall",
        status: "success",
        exit_code: 0,
    })
}

// Validate both trees before acquiring a lock or removing either side. An
// unreadable record/profile does not grant weaker deletion authority.
fn validate_purge_boundaries(
    data_dir: &Path,
    instance_id: &str,
    runtime_share_dir: Option<&Path>,
) -> Result<()> {
    anyhow::ensure!(
        !instance_id.is_empty()
            && instance_id != "."
            && instance_id != ".."
            && !instance_id.contains('/')
            && !instance_id.contains('\\'),
        "refusing destructive cleanup: instance id is not one folder name"
    );
    anyhow::ensure!(
        !data_dir
            .components()
            .any(|c| c == std::path::Component::ParentDir)
            && !runtime_share_dir
                .is_some_and(|p| p.components().any(|c| c == std::path::Component::ParentDir)),
        "refusing destructive cleanup through parent traversal"
    );
    validate_real_directory_chain(&data_dir.join("instances").join(instance_id))?;
    if let Some(share_dir) = runtime_share_dir {
        validate_real_directory_chain(share_dir)?;
        // A missing share is allowed, but canonicalize its existing ancestor
        // as well so overlap cannot hide behind a missing final component.
        let mut existing = share_dir;
        while !existing.try_exists()? {
            existing = existing
                .parent()
                .context("runtime share has no existing ancestor")?;
        }
        let resolved_share = existing
            .canonicalize()?
            .join(share_dir.strip_prefix(existing)?);
        let resolved_data = data_dir.canonicalize()?;
        anyhow::ensure!(
            !resolved_share.starts_with(&resolved_data)
                && !resolved_data.starts_with(&resolved_share),
            "runtime share dir must not be the app data dir or overlap it"
        );
        validate_real_directory_chain(&share_dir.join("instances").join(instance_id))?;
    }
    Ok(())
}

fn validate_real_directory_chain(path: &Path) -> Result<()> {
    for ancestor in path.ancestors() {
        if ancestor.as_os_str().is_empty() {
            continue;
        }
        // macOS system aliases are fixed roots, not application-controlled
        // ancestors. All components below them still undergo lstat checks.
        #[cfg(target_os = "macos")]
        if ancestor == Path::new("/tmp") || ancestor == Path::new("/var") {
            let expected = if ancestor == Path::new("/tmp") {
                Path::new("/private/tmp")
            } else {
                Path::new("/private/var")
            };
            anyhow::ensure!(ancestor.canonicalize()? == expected, "system alias changed");
            continue;
        }
        match fs::symlink_metadata(ancestor) {
            Ok(meta) => anyhow::ensure!(
                meta.is_dir() && !meta.file_type().is_symlink(),
                "refusing destructive cleanup through non-directory or symlink {}",
                ancestor.display()
            ),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("failed to inspect {}", ancestor.display()));
            }
        }
    }
    Ok(())
}

pub struct InstanceActionLock {
    path: PathBuf,
}

/// The file inside `action.lock` naming the process that holds it, as
/// `<pid> <process start, seconds since the epoch>`. A process killed while
/// holding the lock never runs `Drop`, so the next acquire takes over a lock
/// whose holder is gone.
const ACTION_LOCK_OWNER: &str = "owner";

impl InstanceActionLock {
    pub fn acquire(instance_dir: &Path, instance_id: &str) -> Result<Self> {
        let path = instance_dir.join("action.lock");
        let result = match Self::create(&path) {
            Err(e)
                if e.kind() == std::io::ErrorKind::AlreadyExists
                    && Self::take_over_if_stale(&path) =>
            {
                Self::create(&path)
            }
            result => result,
        };
        result.map_err(|error| {
            let message = match error.kind() {
                std::io::ErrorKind::AlreadyExists => format!(
                    "instance {instance_id} is busy; action lock exists at {}",
                    path.display()
                ),
                std::io::ErrorKind::StorageFull => format!(
                    "insufficient_disk_space: Not enough free disk space at {} to start an action for instance {instance_id}",
                    instance_dir.display()
                ),
                _ => format!(
                    "could not create the action lock for instance {instance_id} at {}",
                    path.display()
                ),
            };
            anyhow::Error::from(error).context(message)
        })
    }

    fn create(path: &Path) -> std::io::Result<Self> {
        fs::create_dir(path)?;
        let lock = Self {
            path: path.to_path_buf(),
        };
        // Best effort: a lock without an owner is still a lock, only one that
        // can be taken over no sooner than the next boot.
        let _ = fs::write(path.join(ACTION_LOCK_OWNER), current_process_identity());
        Ok(lock)
    }

    /// Moves a stale lock out of the way. The directory is renamed to a name of
    /// its own first, so of two processes that both judge it stale only one
    /// moves it, and the owner is read again after the move: if what moved is
    /// not the lock judged stale (it was just replaced), it is put back.
    fn take_over_if_stale(path: &Path) -> bool {
        let Some(seen) = stale_action_lock_owner(path) else {
            return false;
        };
        let tomb = path.with_file_name(format!(
            "action.lock.stale-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        if fs::rename(path, &tomb).is_err() {
            return false;
        }
        let moved = fs::read_to_string(tomb.join(ACTION_LOCK_OWNER)).ok();
        if moved != seen {
            let _ = fs::rename(&tomb, path);
            return false;
        }
        let _ = fs::remove_file(tomb.join(ACTION_LOCK_OWNER));
        let _ = fs::remove_dir(&tomb);
        true
    }
}

impl Drop for InstanceActionLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.path.join(ACTION_LOCK_OWNER));
        let _ = fs::remove_dir(&self.path);
    }
}

/// Whether a process holds this environment's action lock. Takes no lock.
pub(crate) fn action_in_progress(instance_dir: &Path) -> bool {
    let path = instance_dir.join("action.lock");
    fs::symlink_metadata(&path).is_ok() && stale_action_lock_owner(&path).is_none()
}

/// Whether anything is being installed, opened or changed in any environment.
/// Unknown counts as yes.
pub(crate) fn any_action_in_progress(data_dir: &Path) -> bool {
    match fs::read_dir(data_dir.join("instances")) {
        Ok(entries) => entries
            .into_iter()
            .any(|entry| entry.map_or(true, |entry| action_in_progress(&entry.path()))),
        Err(error) => error.kind() != std::io::ErrorKind::NotFound,
    }
}

/// `<pid> <start>` for this process, the format of [`ACTION_LOCK_OWNER`].
fn current_process_identity() -> String {
    let pid = std::process::id();
    format!("{pid} {}\n", process_start_secs(pid).unwrap_or(0))
}

/// When a process started, in seconds since the epoch, or `None` when there is
/// no such process (or it cannot be asked).
#[cfg(target_os = "macos")]
pub(crate) fn process_start_secs(pid: u32) -> Option<u64> {
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
    let n = unsafe {
        libc::proc_pidinfo(
            pid as libc::c_int,
            libc::PROC_PIDTBSDINFO,
            0,
            (&mut info as *mut libc::proc_bsdinfo).cast(),
            size,
        )
    };
    (n == size).then_some(info.pbi_start_tvsec)
}
#[cfg(not(target_os = "macos"))]
pub(crate) fn process_start_secs(pid: u32) -> Option<u64> {
    // Liveness only: a start time of 0 matches any live process.
    (unsafe { libc::kill(pid as libc::pid_t, 0) } == 0
        || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM))
    .then_some(0)
}

/// The owner text of an `action.lock` whose holder is gone, or `None` while it
/// may still be held. With an owner file: gone when no process has that pid, or
/// the pid now belongs to a process that started at another time. Without one
/// (written by an older version, or not yet written): only a lock made before
/// this boot is stale, as no process outlives a restart.
fn stale_action_lock_owner(path: &Path) -> Option<Option<String>> {
    match fs::read_to_string(path.join(ACTION_LOCK_OWNER)) {
        Ok(text) => {
            let mut parts = text.split_whitespace();
            let pid: u32 = parts.next()?.parse().ok()?;
            let start: u64 = parts.next()?.parse().ok()?;
            match process_start_secs(pid) {
                None => Some(Some(text)),
                Some(now) if start != 0 && now != 0 && now != start => Some(Some(text)),
                Some(_) => None,
            }
        }
        Err(_) => {
            let born = fs::metadata(path).ok()?.created().ok()?;
            let booted = crate::container::metal_instance_control::boot_time()?;
            (born < booted).then_some(None)
        }
    }
}

pub(crate) fn create_instance_dirs(instance_dir: &Path) -> Result<()> {
    for dir in [
        "prefix",
        "logs",
        "cache",
        "shared",
        "tmp",
        "installers",
        "backups",
        "assets/raw",
        "assets/unpacked",
        "assets/imported-presets",
    ] {
        fs::create_dir_all(instance_dir.join(dir))
            .with_context(|| format!("failed to create {}", instance_dir.join(dir).display()))?;
    }
    Ok(())
}

pub fn instance_dir(data_dir: &Path, instance_id: &str) -> PathBuf {
    data_dir.join("instances").join(instance_id)
}

pub(crate) fn onboarding_path(instance_dir: &Path) -> PathBuf {
    instance_dir.join("onboarding.json")
}

pub fn registrations_path(instance_dir: &Path) -> PathBuf {
    instance_dir.join("registrations.json")
}

pub(crate) fn verification_path(instance_dir: &Path) -> PathBuf {
    instance_dir.join("verification.json")
}

pub(crate) fn assets_dir(instance_dir: &Path) -> PathBuf {
    instance_dir.join("assets")
}

pub(crate) fn assets_raw_dir(instance_dir: &Path) -> PathBuf {
    assets_dir(instance_dir).join("raw")
}

pub(crate) fn assets_unpacked_dir(instance_dir: &Path) -> PathBuf {
    assets_dir(instance_dir).join("unpacked")
}

pub(crate) fn assets_imported_presets_dir(instance_dir: &Path) -> PathBuf {
    assets_dir(instance_dir).join("imported-presets")
}

pub(crate) fn instance_paths_json(instance_dir: &Path) -> serde_json::Value {
    let path = |relative: &str| instance_dir.join(relative).to_string_lossy().to_string();
    json!({
        "instance_dir": instance_dir.to_string_lossy().to_string(),
        "profile_lock": path("profile.lock.yaml"),
        "profile": path("profile"),
        "prefix": path("prefix"),
        "logs": path("logs"),
        "cache": path("cache"),
        "shared": path("shared"),
        "tmp": path("tmp"),
        "installers": path("installers"),
        "backups": path("backups"),
        "onboarding": onboarding_path(instance_dir).to_string_lossy().to_string(),
        "registrations": registrations_path(instance_dir).to_string_lossy().to_string(),
        "verification": verification_path(instance_dir).to_string_lossy().to_string(),
        "assets": assets_dir(instance_dir).to_string_lossy().to_string(),
        "assets_raw": assets_raw_dir(instance_dir).to_string_lossy().to_string(),
        "assets_unpacked": assets_unpacked_dir(instance_dir).to_string_lossy().to_string(),
        "assets_imported_presets": assets_imported_presets_dir(instance_dir).to_string_lossy().to_string(),
        "profile_lock_exists": instance_dir.join("profile.lock.yaml").is_file(),
        "prefix_exists": instance_dir.join("prefix").is_dir()
            || instance_dir.join(crate::container::ARM64_FEX_PREFIX_DIR_NAME).is_dir(),
        "logs_exists": instance_dir.join("logs").is_dir(),
        "onboarding_exists": onboarding_path(instance_dir).is_file(),
        "registrations_exists": registrations_path(instance_dir).is_file(),
        "verification_exists": verification_path(instance_dir).is_file(),
    })
}

fn guard_destructive_cleanup_allowed(
    record: &InstanceRecord,
    operation: &str,
    explicit_user_confirmed: bool,
) -> Result<()> {
    if explicit_user_confirmed {
        return Ok(());
    }
    if record.support_level_at_install == "partial" {
        bail!(
            "refusing automatic destructive {} for sensitive partial profile {} (instance {}, status {}); preserve installed prefix/user data unless the user explicitly confirms the delete/uninstall action",
            operation,
            record.profile_slug,
            record.instance_id,
            record.status
        );
    }
    Ok(())
}

fn validate_share_dir(data_dir: &Path, share_dir: &Path) -> Result<()> {
    let data_dir = data_dir
        .canonicalize()
        .with_context(|| format!("failed to resolve data dir {}", data_dir.display()))?;
    let share_dir = share_dir.canonicalize().with_context(|| {
        format!(
            "failed to resolve runtime share dir {}",
            share_dir.display()
        )
    })?;
    if share_dir == data_dir || share_dir.starts_with(&data_dir) || data_dir.starts_with(&share_dir)
    {
        bail!(
            "runtime share dir must not be the app data dir or overlap it: data={} share={}",
            data_dir.display(),
            share_dir.display()
        );
    }
    Ok(())
}

// Older installations recorded the whole workflow as installing. Only a completed
// dispatch with no registration may be treated as waiting for a program.
pub(crate) fn reconcile_registration_status(dir: &Path, record: &mut InstanceRecord) {
    if !matches!(
        record.status.as_str(),
        "installing" | "waiting_for_registration"
    ) {
        return;
    }
    let waiting = is_onboarding_managed_instance(record)
        && matches!(registrations_path(dir).try_exists(), Ok(false))
        && matches!(
            onboarding::read_onboarding(dir),
            Ok(Some(state)) if state.state == onboarding::DetailedOnboardingState::WaitingForRegistration
        );
    record.status = if waiting {
        onboarding::CoarseOnboardingStatus::WaitingForRegistration
    } else {
        onboarding::CoarseOnboardingStatus::Installing
    }
    .as_instance_status()
    .to_string();
}

pub fn read_instance(instance_dir: &Path) -> Result<InstanceRecord> {
    let mut record: InstanceRecord = read_required_json_file(&instance_dir.join("instance.json"))?;
    reconcile_registration_status(instance_dir, &mut record);
    if record.container_config.store_preset.is_none()
        && crate::launcher_catalog::is_profile(&record.profile_slug)
    {
        // Old launcher records may already carry privacy and display settings.
        record.container_config.store_preset =
            crate::container::ContainerConfig::for_profile_slug(&record.profile_slug).store_preset;
    }
    Ok(record)
}

pub(crate) fn write_instance(instance_dir: &Path, record: &InstanceRecord) -> Result<()> {
    let path = instance_dir.join("instance.json");
    let mut updated = serde_json::to_value(record)?;
    if let Some(previous) = read_optional_json_file::<serde_json::Value>(&path)? {
        // Keep extensions, but do not resurrect a known optional field that
        // this edit explicitly cleared.
        let typed: InstanceRecord = serde_json::from_value(previous.clone())?;
        let known = serde_json::to_value(typed)?;
        if let (Some(src), Some(dst)) = (previous.as_object(), updated.as_object_mut()) {
            for (key, value) in src {
                if known.get(key).is_none() {
                    dst.entry(key).or_insert_with(|| value.clone());
                }
            }
        }
    }
    write_json_file_atomic(&path, &updated)
}

pub(crate) fn read_optional_json_file<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    if !path.is_file() {
        return Ok(None);
    }
    let text =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    let value = serde_json::from_str(&text)
        .with_context(|| format!("failed to parse {}", path.display()))?;
    Ok(Some(value))
}

pub(crate) fn read_required_json_file<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let text =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("failed to parse {}", path.display()))
}

pub(crate) fn write_json_file_atomic<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    crate::json_file::PendingFile::prepare(path, &serde_json::to_vec_pretty(value)?)?.publish()
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from).with_context(|| format!("failed to read {}", from.display()))? {
        let entry = entry?;
        let src = entry.path();
        let dest = to.join(entry.file_name());
        let file_type = fs::symlink_metadata(&src)
            .with_context(|| format!("failed to stat {}", src.display()))?
            .file_type();
        if file_type.is_symlink() {
            copy_symlink(&src, &dest)?;
        } else if file_type.is_dir() {
            copy_dir(&src, &dest)?;
        } else if file_type.is_file() {
            fs::copy(&src, &dest).with_context(|| {
                format!("failed to copy {} to {}", src.display(), dest.display())
            })?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn copy_symlink(from: &Path, to: &Path) -> Result<()> {
    use std::os::unix::fs::symlink;
    let target = fs::read_link(from)
        .with_context(|| format!("failed to read symlink {}", from.display()))?;
    remove_file_if_exists(to)?;
    symlink(&target, to).with_context(|| {
        format!(
            "failed to copy symlink {} -> {} to {}",
            from.display(),
            target.display(),
            to.display()
        )
    })
}

#[cfg(not(unix))]
fn copy_symlink(from: &Path, to: &Path) -> Result<()> {
    fs::copy(from, to)
        .with_context(|| format!("failed to copy {} to {}", from.display(), to.display()))?;
    Ok(())
}

fn remove_dir_if_exists(path: &Path) -> Result<()> {
    if path.exists() {
        fs::remove_dir_all(path).with_context(|| format!("failed to remove {}", path.display()))?;
    }
    Ok(())
}

fn remove_file_if_exists(path: &Path) -> Result<()> {
    if path.exists() {
        fs::remove_file(path).with_context(|| format!("failed to remove {}", path.display()))?;
    }
    Ok(())
}

pub(crate) fn now_string() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!("unix:{seconds}")
}

fn failure_status_for_action(action: &str) -> &'static str {
    match action {
        "install" => "install_failed",
        "launch" => "launch_failed",
        "verify" => "verify_failed",
        "repair" => "repair_failed",
        "uninstall" => "uninstall_failed",
        "cleanup" => "cleanup_failed",
        _ => "action_failed",
    }
}

fn last_error_from_anyhow(action: &str, error: &anyhow::Error) -> InstanceLastError {
    let exit_code = error
        .downcast_ref::<script::ScriptRunError>()
        .map(|error| error.exit_code)
        .unwrap_or(
            if error.downcast_ref::<script::ScriptCancelled>().is_some() {
                130
            } else {
                1
            },
        );
    InstanceLastError {
        action: action.to_string(),
        exit_code,
        category: if error.downcast_ref::<script::ScriptCancelled>().is_some() {
            "cancelled"
        } else if error
            .downcast_ref::<script::ScriptCleanupUnresolved>()
            .is_some()
        {
            "cleanup_unresolved"
        } else {
            error_category(exit_code)
        }
        .to_string(),
        message: error.to_string(),
        updated_at: now_string(),
    }
}

fn error_category(exit_code: i32) -> &'static str {
    match exit_code {
        10 => "missing_installer",
        11 => "unsupported_installer_filename",
        12 => "checksum_mismatch",
        20 => "runtime_missing",
        21 => "runtime_failed_to_start",
        30 => "install_failed",
        31 => "executable_not_found_after_install",
        script::INSTALLER_CRASH_EXIT_CODE => "installer_crashed",
        40 => "launch_failed",
        50 => "verification_failed",
        60 => "repair_failed",
        70 => "uninstall_failed",
        80 => "user_cancellation",
        90 => "unsupported_environment",
        _ => "script_failed",
    }
}

pub(crate) fn write_json(value: &serde_json::Value) -> Result<()> {
    serde_json::to_writer(std::io::stdout(), value)?;
    println!();
    Ok(())
}
