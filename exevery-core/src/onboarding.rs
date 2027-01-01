use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::HashSet,
    fs,
    io::{Read, Seek, SeekFrom},
    path::Path,
};
use unicode_normalization::UnicodeNormalization;

/// Normalizes a user-supplied string to NFC. macOS can hand over file names
/// decomposed (NFD), such as ᄒ + ᅪ + ᆫ for "환", while Wine expects NFC, so what
/// ends up in a path, a shell argument or a record is normalized on the way in.
fn nfc(value: &str) -> String {
    value.nfc().collect()
}

use crate::instance::{
    InstanceActionLock, InstanceLastError, InstanceRecord, create_instance_dirs, instance_dir,
    instance_paths_json, now_string, onboarding_path, read_instance, read_optional_json_file,
    validate_instance_id_shape, verification_path, write_instance, write_json,
    write_json_file_atomic,
};
use crate::profile::{
    self, CatalogMetadata, Profile, ProfileDependencies, RuntimePolicy, Scripts, Search,
    Verification,
};
use crate::registration::{
    ExecutableRegistration, RegistrationConfidence, RegistrationSource, RegistrationStore,
    read_registrations, write_registrations,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DetailedOnboardingState {
    AssetIngested,
    PresetResolved,
    PlanReady,
    InstallDispatchPending,
    InstallRunningAutomatic,
    InstallRunningSemiAutomatic,
    WaitingForUserCompletion,
    DiscoveryRunning,
    WaitingForRegistration,
    VerificationRunning,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CoarseOnboardingStatus {
    Installing,
    WaitingForRegistration,
    Installed,
    InstallFailed,
    VerificationFailed,
}

impl CoarseOnboardingStatus {
    pub(crate) fn as_instance_status(self) -> &'static str {
        match self {
            Self::Installing => "installing",
            Self::WaitingForRegistration => "waiting_for_registration",
            Self::Installed => "installed",
            Self::InstallFailed => "install_failed",
            Self::VerificationFailed => "verification_failed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum InstallMode {
    Automatic,
    SemiAutomatic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CompletionSource {
    ScriptVerified,
    UserConfirmed,
    ObservedExit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PresetSource {
    None,
    CuratedProfile,
    BuiltinPreset,
    ImportedPreset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AssetKind {
    Exe,
    Msi,
    Zip,
    Folder,
    Preset,
    SharedFolderSeed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AssetRole {
    PrimaryInstallSource,
    SecondaryPayload,
    PresetInput,
    SharedFolderSeed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum GeneratedPackageSourceType {
    Profile,
    BuiltinPreset,
    ImportedPreset,
    RawOnboarding,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ExecutableDiscoveryStrategy {
    PostInstallScan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum VerificationStrategy {
    RegistrationRequired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum VerificationVerdict {
    Passed,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum OnboardingFailureCategory {
    PlanningFailed,
    DispatchFailed,
    InstallFailed,
    DiscoveryFailed,
    RegistrationFailed,
    VerificationFailed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct OnboardingAsset {
    pub(crate) asset_id: String,
    pub(crate) kind: AssetKind,
    pub(crate) role: AssetRole,
    pub(crate) display_name: String,
    pub(crate) stored_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) entrypoint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) source_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct MountApproval {
    pub(crate) host_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) guest_path: Option<String>,
    #[serde(default)]
    pub(crate) read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RuntimePolicySummary {
    pub(crate) mode: String,
    pub(crate) group: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct GeneratedStoragePolicySummary {
    pub(crate) shared_folder: bool,
    #[serde(default)]
    pub(crate) additional_mounts: Vec<MountApproval>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct GeneratedDiscoveryPolicySummary {
    pub(crate) mode: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct GeneratedVerificationPolicySummary {
    pub(crate) mode: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct GeneratedScriptSummary {
    pub(crate) kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct GeneratedTrustSummary {
    pub(crate) label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) support_level: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct GeneratedLockedPackageSummary {
    pub(crate) package_identity: String,
    pub(crate) source_type: GeneratedPackageSourceType,
    pub(crate) runtime_policy: RuntimePolicySummary,
    pub(crate) storage_policy: GeneratedStoragePolicySummary,
    pub(crate) discovery_policy: GeneratedDiscoveryPolicySummary,
    pub(crate) verification_policy: GeneratedVerificationPolicySummary,
    pub(crate) script_summary: GeneratedScriptSummary,
    pub(crate) trust_summary: GeneratedTrustSummary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct OnboardingPlanSnapshot {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) installation_flow: Option<crate::installation_flow::Flow>,
    pub(crate) install_mode: InstallMode,
    pub(crate) primary_asset: OnboardingAsset,
    #[serde(default)]
    pub(crate) secondary_assets: Vec<OnboardingAsset>,
    pub(crate) preset_source: PresetSource,
    #[serde(default)]
    pub(crate) shared_folder_seed_items: Vec<OnboardingAsset>,
    pub(crate) runtime_policy: RuntimePolicySummary,
    #[serde(default)]
    pub(crate) approved_mounts: Vec<MountApproval>,
    #[serde(default)]
    pub(crate) installer_arguments: Vec<String>,
    pub(crate) completion_mechanism: CompletionSource,
    pub(crate) executable_discovery_strategy: ExecutableDiscoveryStrategy,
    pub(crate) verification_strategy: VerificationStrategy,
    pub(crate) generated_package_summary: GeneratedLockedPackageSummary,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) launch_command: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct OnboardingFailureReason {
    pub(crate) category: OnboardingFailureCategory,
    pub(crate) message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) code: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct VerificationRecord {
    pub(crate) registration_id: String,
    pub(crate) verdict: VerificationVerdict,
    pub(crate) summary: String,
    pub(crate) verified_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct OnboardingRecord {
    pub(crate) state: DetailedOnboardingState,
    pub(crate) mode: InstallMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) completion_source: Option<CompletionSource>,
    pub(crate) preset_source: PresetSource,
    pub(crate) primary_asset: OnboardingAsset,
    #[serde(default)]
    pub(crate) secondary_assets: Vec<OnboardingAsset>,
    pub(crate) shared_folder_path: String,
    #[serde(default)]
    pub(crate) approved_mounts: Vec<MountApproval>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) active_session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) last_completed_session_id: Option<String>,
    pub(crate) last_transition_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) last_failure_reason: Option<OnboardingFailureReason>,
    #[serde(default)]
    pub(crate) retry_count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) plan_snapshot: Option<OnboardingPlanSnapshot>,
}

pub(crate) struct RegisterCommandInput {
    pub(crate) registration_id: Option<String>,
    pub(crate) label: Option<String>,
    pub(crate) path: Option<String>,
    pub(crate) registration_arguments: Vec<String>,
    pub(crate) source: Option<RegistrationSource>,
    pub(crate) confidence: Option<RegistrationConfidence>,
    pub(crate) primary_registration_id: Option<String>,
    pub(crate) stdin_json: bool,
}

impl VerificationRecord {
    pub(crate) fn validate(&self) -> Result<()> {
        ensure_non_empty("verification.registration_id", &self.registration_id)?;
        ensure_non_empty("verification.summary", &self.summary)?;
        ensure_non_empty("verification.verified_at", &self.verified_at)?;
        Ok(())
    }
}

impl OnboardingRecord {
    pub(crate) fn validate(&self) -> Result<()> {
        validate_asset(
            &self.primary_asset,
            AssetRole::PrimaryInstallSource,
            "primary_asset",
        )?;
        validate_secondary_assets(&self.secondary_assets, &self.primary_asset.asset_id)?;
        ensure_non_empty("shared_folder_path", &self.shared_folder_path)?;
        ensure_non_empty("last_transition_at", &self.last_transition_at)?;
        validate_mounts(&self.approved_mounts, "approved_mounts")?;

        match self.state {
            DetailedOnboardingState::InstallRunningAutomatic
                if self.mode != InstallMode::Automatic =>
            {
                bail!("install_running_automatic requires mode=automatic")
            }
            DetailedOnboardingState::InstallRunningSemiAutomatic
            | DetailedOnboardingState::WaitingForUserCompletion
                if self.mode != InstallMode::SemiAutomatic =>
            {
                bail!("semi-automatic onboarding states require mode=semi_automatic")
            }
            _ => {}
        }

        if requires_completion_source(self.state) && self.completion_source.is_none() {
            bail!(
                "state {} requires completion_source",
                state_name(self.state)
            );
        }
        if self.state == DetailedOnboardingState::Failed && self.last_failure_reason.is_none() {
            bail!("failed onboarding records require last_failure_reason")
        }
        if self.state != DetailedOnboardingState::Failed && self.last_failure_reason.is_some() {
            bail!("last_failure_reason is only valid while state=failed")
        }
        if plan_snapshot_required(self.state) && self.plan_snapshot.is_none() {
            bail!("state {} requires plan_snapshot", state_name(self.state));
        }
        if let Some(snapshot) = &self.plan_snapshot {
            snapshot.validate()?;
            if snapshot.install_mode != self.mode {
                bail!("plan_snapshot.install_mode must match mode")
            }
            if snapshot.preset_source != self.preset_source {
                bail!("plan_snapshot.preset_source must match preset_source")
            }
            if snapshot.primary_asset.asset_id != self.primary_asset.asset_id {
                bail!("plan_snapshot.primary_asset must match primary_asset")
            }
        }
        Ok(())
    }
}

impl OnboardingPlanSnapshot {
    fn validate(&self) -> Result<()> {
        validate_asset(
            &self.primary_asset,
            AssetRole::PrimaryInstallSource,
            "plan_snapshot.primary_asset",
        )?;
        validate_secondary_assets(&self.secondary_assets, &self.primary_asset.asset_id)?;
        validate_seed_assets(&self.shared_folder_seed_items, &self.primary_asset.asset_id)?;
        validate_runtime_policy(&self.runtime_policy, "plan_snapshot.runtime_policy")?;
        validate_mounts(&self.approved_mounts, "plan_snapshot.approved_mounts")?;
        for (index, argument) in self.installer_arguments.iter().enumerate() {
            ensure_non_empty(
                &format!("plan_snapshot.installer_arguments[{index}]"),
                argument,
            )?;
        }
        self.generated_package_summary.validate()?;
        Ok(())
    }
}

impl GeneratedLockedPackageSummary {
    fn validate(&self) -> Result<()> {
        ensure_non_empty(
            "generated_package_summary.package_identity",
            &self.package_identity,
        )?;
        validate_runtime_policy(
            &self.runtime_policy,
            "generated_package_summary.runtime_policy",
        )?;
        validate_mounts(
            &self.storage_policy.additional_mounts,
            "generated_package_summary.storage_policy.additional_mounts",
        )?;
        ensure_non_empty(
            "generated_package_summary.discovery_policy.mode",
            &self.discovery_policy.mode,
        )?;
        ensure_non_empty(
            "generated_package_summary.verification_policy.mode",
            &self.verification_policy.mode,
        )?;
        ensure_non_empty(
            "generated_package_summary.script_summary.kind",
            &self.script_summary.kind,
        )?;
        ensure_non_empty(
            "generated_package_summary.trust_summary.label",
            &self.trust_summary.label,
        )?;
        Ok(())
    }
}

pub(crate) fn validate_transition(
    from: DetailedOnboardingState,
    to: DetailedOnboardingState,
) -> Result<()> {
    if from == to {
        bail!(
            "illegal onboarding transition: {} -> {}",
            state_name(from),
            state_name(to)
        );
    }

    let install_cancel = to == DetailedOnboardingState::Cancelled
        && matches!(
            from,
            DetailedOnboardingState::InstallDispatchPending
                | DetailedOnboardingState::InstallRunningAutomatic
                | DetailedOnboardingState::InstallRunningSemiAutomatic
        );
    if install_cancel {
        return Ok(());
    }
    let allowed = match from {
        DetailedOnboardingState::AssetIngested => {
            matches!(to, DetailedOnboardingState::PresetResolved)
        }
        DetailedOnboardingState::PresetResolved => {
            matches!(to, DetailedOnboardingState::PlanReady)
        }
        DetailedOnboardingState::PlanReady => {
            matches!(to, DetailedOnboardingState::InstallDispatchPending)
        }
        DetailedOnboardingState::InstallDispatchPending => matches!(
            to,
            DetailedOnboardingState::InstallRunningAutomatic
                | DetailedOnboardingState::InstallRunningSemiAutomatic
                | DetailedOnboardingState::Failed
        ),
        DetailedOnboardingState::InstallRunningAutomatic => matches!(
            to,
            DetailedOnboardingState::DiscoveryRunning
                | DetailedOnboardingState::VerificationRunning
                | DetailedOnboardingState::Failed
        ),
        DetailedOnboardingState::InstallRunningSemiAutomatic => matches!(
            to,
            DetailedOnboardingState::WaitingForUserCompletion
                | DetailedOnboardingState::DiscoveryRunning
                | DetailedOnboardingState::Failed
        ),
        DetailedOnboardingState::WaitingForUserCompletion => matches!(
            to,
            DetailedOnboardingState::DiscoveryRunning | DetailedOnboardingState::Failed
        ),
        DetailedOnboardingState::DiscoveryRunning => matches!(
            to,
            DetailedOnboardingState::WaitingForRegistration
                | DetailedOnboardingState::VerificationRunning
                | DetailedOnboardingState::Failed
        ),
        DetailedOnboardingState::WaitingForRegistration => matches!(
            to,
            DetailedOnboardingState::VerificationRunning
                | DetailedOnboardingState::Cancelled
                | DetailedOnboardingState::Failed
        ),
        DetailedOnboardingState::VerificationRunning => matches!(
            to,
            DetailedOnboardingState::Completed | DetailedOnboardingState::Failed
        ),
        DetailedOnboardingState::Completed => false,
        DetailedOnboardingState::Failed => matches!(
            to,
            DetailedOnboardingState::AssetIngested
                | DetailedOnboardingState::PlanReady
                | DetailedOnboardingState::DiscoveryRunning
                | DetailedOnboardingState::WaitingForRegistration
                | DetailedOnboardingState::VerificationRunning
        ),
        DetailedOnboardingState::Cancelled => matches!(
            to,
            DetailedOnboardingState::AssetIngested | DetailedOnboardingState::PlanReady
        ),
    };

    if !allowed {
        bail!(
            "illegal onboarding transition: {} -> {}",
            state_name(from),
            state_name(to)
        );
    }
    Ok(())
}

pub(crate) fn transition_to(
    record: &mut OnboardingRecord,
    next_state: DetailedOnboardingState,
    last_transition_at: impl Into<String>,
) -> Result<()> {
    validate_transition(record.state, next_state)?;
    record.state = next_state;
    record.last_transition_at = last_transition_at.into();
    if next_state != DetailedOnboardingState::Failed {
        record.last_failure_reason = None;
    }
    record.validate()
}

pub(crate) fn coarse_instance_status_for(
    state: DetailedOnboardingState,
    last_failure_reason: Option<&OnboardingFailureReason>,
) -> CoarseOnboardingStatus {
    match state {
        DetailedOnboardingState::Completed => CoarseOnboardingStatus::Installed,
        DetailedOnboardingState::WaitingForRegistration => {
            CoarseOnboardingStatus::WaitingForRegistration
        }
        DetailedOnboardingState::Failed => {
            match last_failure_reason.map(|reason| reason.category) {
                Some(OnboardingFailureCategory::VerificationFailed) => {
                    CoarseOnboardingStatus::VerificationFailed
                }
                _ => CoarseOnboardingStatus::InstallFailed,
            }
        }
        DetailedOnboardingState::Cancelled => CoarseOnboardingStatus::InstallFailed,
        _ => CoarseOnboardingStatus::Installing,
    }
}

pub(crate) fn read_onboarding(instance_dir: &Path) -> Result<Option<OnboardingRecord>> {
    let Some(record) = read_optional_json_file::<OnboardingRecord>(&onboarding_path(instance_dir))?
    else {
        return Ok(None);
    };
    record.validate()?;
    Ok(Some(record))
}

pub(crate) fn write_onboarding(instance_dir: &Path, record: &OnboardingRecord) -> Result<()> {
    record.validate()?;
    write_json_file_atomic(&onboarding_path(instance_dir), record)
}

pub(crate) fn read_verification(instance_dir: &Path) -> Result<Option<VerificationRecord>> {
    let Some(record) =
        read_optional_json_file::<VerificationRecord>(&verification_path(instance_dir))?
    else {
        return Ok(None);
    };
    record.validate()?;
    Ok(Some(record))
}

pub(crate) fn write_verification(instance_dir: &Path, record: &VerificationRecord) -> Result<()> {
    record.validate()?;
    write_json_file_atomic(&verification_path(instance_dir), record)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VerificationExecutionContext {
    pub(crate) registration_id: String,
    pub(crate) registration_path: String,
}

pub(crate) fn resolve_verification_execution_context(
    instance_dir: &Path,
) -> Result<Option<VerificationExecutionContext>> {
    let Some(onboarding) = read_onboarding(instance_dir)? else {
        return Ok(None);
    };
    if onboarding.state != DetailedOnboardingState::VerificationRunning {
        bail!(
            "onboarding-managed app verify requires onboarding state verification_running, got {}",
            state_name(onboarding.state)
        );
    }
    let registrations = read_registrations(instance_dir)?.ok_or_else(|| {
        anyhow::anyhow!("onboarding-managed app verify requires registrations sidecar")
    })?;
    let registration = registrations.primary_registration()?.clone();
    Ok(Some(VerificationExecutionContext {
        registration_id: registration.id,
        registration_path: registration.path,
    }))
}

pub(crate) fn verification_failure_has_terminal_verdict(error: &anyhow::Error) -> bool {
    if error
        .downcast_ref::<crate::script::ScriptRunError>()
        .is_some_and(|error| error.exit_code == 50)
    {
        return true;
    }
    let text = error.to_string();
    text.contains("EXEVERY_PROFILE_ERROR code=50")
}

pub(crate) fn persist_verification_result(
    instance_dir: &Path,
    instance: &mut InstanceRecord,
    verdict: VerificationVerdict,
    summary: &str,
    failure_last_error: Option<InstanceLastError>,
) -> Result<(OnboardingRecord, RegistrationStore, VerificationRecord)> {
    let Some(mut onboarding) = read_onboarding(instance_dir)? else {
        bail!("onboarding init must run before onboarding record-verification");
    };
    if !matches!(
        onboarding.state,
        DetailedOnboardingState::VerificationRunning | DetailedOnboardingState::Completed
    ) {
        bail!(
            "onboarding record-verification requires state verification_running, got {}",
            state_name(onboarding.state)
        );
    }
    let registrations = read_registrations(instance_dir)?.ok_or_else(|| {
        anyhow::anyhow!("onboarding record-verification requires registrations sidecar")
    })?;
    let registration = registrations.primary_registration()?.clone();

    if verdict == VerificationVerdict::Passed {
        validate_registered_launch_target(instance_dir, instance, &registration.path)?;
    }

    let verification = VerificationRecord {
        registration_id: registration.id,
        verdict,
        summary: summary.to_string(),
        verified_at: now_string(),
    };
    verification.validate()?;
    write_verification(instance_dir, &verification)?;

    match verdict {
        VerificationVerdict::Passed => {
            if onboarding.state != DetailedOnboardingState::Completed {
                transition_to(
                    &mut onboarding,
                    DetailedOnboardingState::Completed,
                    now_string(),
                )?;
            } else {
                onboarding.last_transition_at = now_string();
                onboarding.last_failure_reason = None;
            }
            instance.last_error = None;
        }
        VerificationVerdict::Failed => {
            onboarding.last_failure_reason = Some(OnboardingFailureReason {
                category: OnboardingFailureCategory::VerificationFailed,
                message: summary.to_string(),
                code: None,
            });
            transition_to(
                &mut onboarding,
                DetailedOnboardingState::Failed,
                now_string(),
            )?;
            instance.last_error = failure_last_error;
        }
    }
    write_onboarding(instance_dir, &onboarding)?;

    instance.status =
        coarse_instance_status_for(onboarding.state, onboarding.last_failure_reason.as_ref())
            .as_instance_status()
            .to_string();
    instance.updated_at = now_string();
    write_instance(instance_dir, instance)?;

    Ok((onboarding, registrations, verification))
}

fn validate_verification_sidecars(
    onboarding: &OnboardingRecord,
    registrations: Option<&RegistrationStore>,
    verification: Option<&VerificationRecord>,
) -> Result<()> {
    let verification_failure = matches!(
        onboarding
            .last_failure_reason
            .as_ref()
            .map(|reason| reason.category),
        Some(OnboardingFailureCategory::VerificationFailed)
    );

    if let Some(verification) = verification {
        let registrations = registrations.ok_or_else(|| {
            anyhow::anyhow!("verification sidecar requires registrations sidecar")
        })?;
        if registrations.primary_registration_id != verification.registration_id {
            bail!("verification.registration_id must match registrations.primary_registration_id");
        }
    }

    match onboarding.state {
        DetailedOnboardingState::Completed => {
            let verification = verification.ok_or_else(|| {
                anyhow::anyhow!("completed onboarding requires verification sidecar")
            })?;
            if verification.verdict != VerificationVerdict::Passed {
                bail!("completed onboarding requires verification verdict passed");
            }
        }
        DetailedOnboardingState::Failed if verification_failure => {
            let verification = verification.ok_or_else(|| {
                anyhow::anyhow!(
                    "verification-terminal failed onboarding requires verification sidecar"
                )
            })?;
            if verification.verdict != VerificationVerdict::Failed {
                bail!(
                    "verification-terminal failed onboarding requires verification verdict failed"
                );
            }
        }
        _ => {
            if verification.is_some() {
                bail!(
                    "state {} must not expose verification sidecar before a terminal verification verdict",
                    state_name(onboarding.state)
                );
            }
        }
    }

    Ok(())
}

pub(crate) fn read_show_sidecars(
    instance_dir: &Path,
    require_onboarding_sidecar: bool,
) -> Result<(
    Option<OnboardingRecord>,
    Option<RegistrationStore>,
    Option<VerificationRecord>,
)> {
    let onboarding_sidecar_path = onboarding_path(instance_dir);
    if !onboarding_sidecar_path.is_file() {
        if require_onboarding_sidecar {
            bail!(
                "onboarding sidecar is missing at {}",
                onboarding_sidecar_path.display()
            );
        }
        return Ok((None, None, None));
    }

    let onboarding = read_onboarding(instance_dir)?.ok_or_else(|| {
        anyhow::anyhow!(
            "onboarding sidecar is missing at {}",
            onboarding_sidecar_path.display()
        )
    })?;
    let registrations = read_registrations(instance_dir)?;
    let verification = read_verification(instance_dir)?;
    validate_verification_sidecars(&onboarding, registrations.as_ref(), verification.as_ref())?;
    Ok((Some(onboarding), registrations, verification))
}

pub fn cmd_show(data_dir: &Path, instance_id: &str) -> Result<()> {
    validate_instance_id_shape(instance_id)?;
    let instance_dir = instance_dir(data_dir, instance_id);
    if !instance_dir.is_dir() {
        bail!(
            "onboarding instance {instance_id} does not exist at {}",
            instance_dir.display()
        );
    }
    let instance_path = instance_dir.join("instance.json");
    if !instance_path.is_file() {
        bail!(
            "onboarding instance record is missing at {}",
            instance_path.display()
        );
    }

    let instance = read_instance(&instance_dir)?;
    let (onboarding, registrations, verification) = read_show_sidecars(&instance_dir, true)?;

    write_json(&json!({
        "instance": instance,
        "onboarding": onboarding,
        "registrations": registrations,
        "verification": verification,
        "paths": instance_paths_json(&instance_dir),
    }))
}

pub(crate) fn cmd_init(
    data_dir: &Path,
    instance_id: &str,
    display_name: Option<&str>,
    primary_asset_path: &Path,
    folder_executable: Option<&str>,
    engine_backend: Option<&str>,
    private_known_folders: bool,
    game_launcher: bool,
    prefix_library: Option<&str>,
) -> Result<()> {
    // Refused before anything is created: the ARM64 engine cannot keep Windows'
    // user folders inside the prefix, and
    // `container::resolve_container_prefix_dir` refuses to open such an app.
    if private_known_folders {
        bail!(
            "{}: private Windows user folders are not supported by the ARM64 engine yet, so this app was not created. Add it without private folders.",
            crate::container::PRIVATE_KNOWN_FOLDERS_UNSUPPORTED
        );
    }
    validate_instance_id_shape(instance_id)?;
    if let Some(engine) = engine_backend {
        crate::container::validate_requested_engine_backend(engine)?;
    }
    if private_known_folders {
        crate::known_folders::preflight_new(
            data_dir,
            &instance_dir(data_dir, instance_id),
            primary_asset_path,
        )?;
        anyhow::ensure!(
            engine_backend.is_none_or(|e| e == "host-metal-v1"),
            "private known folders require host-metal-v1"
        );
    }

    if !primary_asset_path.is_file() && !primary_asset_path.is_dir() {
        bail!(
            "primary asset must be an existing file or folder: {}",
            primary_asset_path.display()
        );
    }

    let primary_kind = classify_primary_installer_kind(primary_asset_path)?;
    if primary_kind == AssetKind::Folder && folder_executable.is_none() {
        bail!("folder primary assets require --folder-executable");
    }
    if primary_kind != AssetKind::Folder && folder_executable.is_some() {
        bail!("--folder-executable can only be used with a folder primary asset");
    }
    // Checked before a new instance is claimed, with the validator that
    // explicitly selected portable programs go through.
    if private_known_folders && primary_kind != AssetKind::Folder {
        validate_selected_launch_target(primary_asset_path)?;
    }
    let instance_dir = instance_dir(data_dir, instance_id);
    if instance_dir.exists() {
        bail!(
            "instance {instance_id} already exists at {}",
            instance_dir.display()
        );
    }
    if !game_launcher {
        crate::edition::enforce_capability_flag(
            data_dir,
            crate::edition::CapabilityKey::CustomAppInstall,
        )?;
    }

    let external = prefix_library
        .map(|library| {
            crate::container::prefix_move::NewPrefix::reserve(data_dir, instance_id, library)
        })
        .transpose()?;
    if private_known_folders || external.is_some() {
        // Claim a new instance exclusively. Never adopt or overwrite an old prefix.
        fs::create_dir_all(data_dir.join("instances"))?;
        fs::create_dir(&instance_dir)?;
    }
    create_instance_dirs(&instance_dir)?;
    if private_known_folders {
        crate::known_folders::seal(&instance_dir.join("prefix"))?;
    }
    fs::create_dir_all(instance_dir.join("profile")).with_context(|| {
        format!(
            "failed to create generated profile dir {}",
            instance_dir.join("profile").display()
        )
    })?;
    let _lock = InstanceActionLock::acquire(&instance_dir, instance_id)?;

    let primary_asset = ingest_primary_asset(
        &instance_dir,
        primary_asset_path,
        primary_kind,
        folder_executable,
    )?;
    let now = now_string();
    let mut record = InstanceRecord {
        instance_id: instance_id.to_string(),
        profile_id: "generated.raw-onboarding".to_string(),
        profile_slug: "raw-onboarding".to_string(),
        display_name: resolve_instance_display_name(display_name, primary_asset_path),
        status: CoarseOnboardingStatus::Installing
            .as_instance_status()
            .to_string(),
        support_level_at_install: "none".to_string(),
        created_at: now.clone(),
        updated_at: now.clone(),
        backend: "pending".to_string(),
        profile_package_dir: instance_dir.join("profile").to_string_lossy().to_string(),
        env_id: crate::env::DEFAULT_ENV_ID.to_string(),
        installer_path: Some(
            instance_dir
                .join(&primary_asset.stored_path)
                .to_string_lossy()
                .to_string(),
        ),
        last_error: None,
        share_dir_override: None,
        prefix_path_override: None,
        container_config: crate::container::ContainerConfig::for_profile_slug("raw-onboarding"),
    };
    record.container_config.private_known_folders = private_known_folders;
    record.container_config.game_launcher = game_launcher;
    if let Some(prefix) = external {
        prefix.save(&instance_dir, &mut record)?;
    } else {
        write_instance(&instance_dir, &record)?;
    }

    let onboarding = OnboardingRecord {
        state: DetailedOnboardingState::AssetIngested,
        mode: InstallMode::SemiAutomatic,
        completion_source: None,
        preset_source: PresetSource::None,
        primary_asset,
        secondary_assets: vec![],
        shared_folder_path: "shared".to_string(),
        approved_mounts: vec![],
        active_session_id: None,
        last_completed_session_id: None,
        last_transition_at: now,
        last_failure_reason: None,
        retry_count: 0,
        plan_snapshot: None,
    };
    write_onboarding(&instance_dir, &onboarding)?;

    write_json(&json!({
        "instance": record,
        "onboarding": onboarding,
        "paths": instance_paths_json(&instance_dir),
    }))
}

pub fn cmd_plan(
    data_dir: &Path,
    instance_id: &str,
    mode: Option<InstallMode>,
    installer_arguments: &[String],
    launcher_recipe: Option<&Path>,
    installation_flow: Option<&Path>,
) -> Result<()> {
    validate_instance_id_shape(instance_id)?;
    let instance_dir = instance_dir(data_dir, instance_id);
    if !instance_dir.is_dir() {
        bail!(
            "onboarding instance {instance_id} does not exist at {}",
            instance_dir.display()
        );
    }
    let _lock = InstanceActionLock::acquire(&instance_dir, instance_id)?;
    let mut instance = read_instance(&instance_dir)?;
    let Some(mut onboarding) = read_onboarding(&instance_dir)? else {
        bail!("onboarding init must run before onboarding plan");
    };

    match onboarding.state {
        DetailedOnboardingState::AssetIngested | DetailedOnboardingState::PresetResolved => {}
        other => {
            bail!(
                "onboarding plan requires state asset_ingested or preset_resolved, got {}",
                state_name(other)
            )
        }
    }

    ensure_primary_asset_present(&instance_dir, &onboarding.primary_asset)?;

    if onboarding.state == DetailedOnboardingState::AssetIngested {
        transition_to(
            &mut onboarding,
            DetailedOnboardingState::PresetResolved,
            now_string(),
        )?;
        write_onboarding(&instance_dir, &onboarding)?;
    }

    let chosen_mode = mode.unwrap_or(onboarding.mode);
    onboarding.mode = chosen_mode;
    onboarding.preset_source = PresetSource::None;
    onboarding.completion_source = None;
    let mut plan_snapshot = build_raw_plan_snapshot(
        instance_id,
        chosen_mode,
        onboarding.primary_asset.clone(),
        installer_arguments,
    )?;
    if let Some(path) = installation_flow {
        plan_snapshot.installation_flow = Some(crate::installation_flow::Flow::stage(
            &instance_dir,
            path,
            onboarding.primary_asset.kind == AssetKind::Folder,
        )?);
    }
    let launcher = if let Some(path) = launcher_recipe {
        ensure!(
            instance.container_config.game_launcher
                && onboarding.primary_asset.kind != AssetKind::Folder
                && installer_arguments.is_empty(),
            "launcher recipes require a Windows installer and declare their own arguments"
        );
        ensure!(
            fs::metadata(path)?.len() <= 8192,
            "launcher recipe too long"
        );
        let frozen = crate::install_recipe::launcher_plan(&fs::read_to_string(path)?)?;
        crate::install_recipe::Recipe::parse(&frozen)?
            .check_installer(Path::new(&onboarding.primary_asset.stored_path))?;
        Some(frozen)
    } else {
        None
    };
    materialize_generated_raw_package(
        &instance_dir,
        &instance,
        &plan_snapshot,
        launcher.as_deref(),
    )?;
    onboarding.plan_snapshot = Some(plan_snapshot.clone());
    transition_to(
        &mut onboarding,
        DetailedOnboardingState::PlanReady,
        now_string(),
    )?;
    write_onboarding(&instance_dir, &onboarding)?;

    instance.profile_id = plan_snapshot
        .generated_package_summary
        .package_identity
        .clone();
    instance.status =
        coarse_instance_status_for(onboarding.state, onboarding.last_failure_reason.as_ref())
            .as_instance_status()
            .to_string();
    instance.updated_at = now_string();
    instance.last_error = None;
    write_instance(&instance_dir, &instance)?;

    write_json(&json!({
        "instance": instance,
        "onboarding": onboarding,
        "paths": instance_paths_json(&instance_dir),
    }))
}

// A background action can still be finishing when setup hands over a target.
// Wait only for lock contention, before reading state or writing any sidecars.
fn registration_lock(dir: &Path, id: &str) -> Result<InstanceActionLock> {
    use std::time::{Duration, Instant};
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match InstanceActionLock::acquire(dir, id) {
            Err(error)
                if error
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|e| e.kind() == std::io::ErrorKind::AlreadyExists)
                    && Instant::now() < deadline =>
            {
                std::thread::sleep(Duration::from_millis(100));
            }
            result => return result,
        }
    }
}

pub fn cmd_register(data_dir: &Path, instance_id: &str, input: RegisterCommandInput) -> Result<()> {
    validate_instance_id_shape(instance_id)?;
    let instance_dir = instance_dir(data_dir, instance_id);
    if !instance_dir.is_dir() {
        bail!(
            "onboarding instance {instance_id} does not exist at {}",
            instance_dir.display()
        );
    }

    let _lock = registration_lock(&instance_dir, instance_id)?;
    let mut instance = read_instance(&instance_dir)?;
    let Some(mut onboarding) = read_onboarding(&instance_dir)? else {
        bail!("onboarding init must run before onboarding register");
    };

    let advance_to_verification = match onboarding.state {
        DetailedOnboardingState::PlanReady => false,
        DetailedOnboardingState::WaitingForRegistration => true,
        DetailedOnboardingState::VerificationRunning | DetailedOnboardingState::Completed => false,
        _ => {
            bail!(
                "onboarding register requires state plan_ready or waiting_for_registration, got {}",
                state_name(onboarding.state)
            )
        }
    };

    let existing = read_registrations(&instance_dir)?;
    let original = existing.as_ref().and_then(|s| s.original.clone());
    let mut store = if input.stdin_json {
        ensure_register_flag_mode_is_unused(&input)?;
        read_registration_store_from_stdin()?
    } else {
        build_registration_store_from_flags(existing, input)?
    };

    if advance_to_verification && instance.container_config.game_launcher {
        let source = instance_dir.join("profile/install.luau");
        if source.is_file() {
            let recipe = crate::install_recipe::Recipe::load(&source)?;
            if let Some(main) = store
                .registrations
                .iter_mut()
                .find(|r| r.id == store.primary_registration_id && r.args.is_empty())
            {
                let leaf = main.path.rsplit(['/', '\\']).next().unwrap_or_default();
                if let Some(args) = recipe.registration_args(leaf) {
                    main.args = args.to_vec();
                }
            }
        }
    }
    store.original = original;
    write_registrations(&instance_dir, &store)?;

    if advance_to_verification {
        transition_to(
            &mut onboarding,
            DetailedOnboardingState::VerificationRunning,
            now_string(),
        )?;
        write_onboarding(&instance_dir, &onboarding)?;

        instance.status =
            coarse_instance_status_for(onboarding.state, onboarding.last_failure_reason.as_ref())
                .as_instance_status()
                .to_string();
        instance.updated_at = now_string();
        instance.last_error = None;
        write_instance(&instance_dir, &instance)?;
    }

    write_json(&json!({
        "instance": instance,
        "onboarding": onboarding,
        "registrations": store,
        "paths": instance_paths_json(&instance_dir),
    }))
}

pub fn cmd_record_verification(
    data_dir: &Path,
    instance_id: &str,
    verdict: VerificationVerdict,
    summary: &str,
) -> Result<()> {
    validate_instance_id_shape(instance_id)?;
    let instance_dir = instance_dir(data_dir, instance_id);
    if !instance_dir.is_dir() {
        bail!(
            "onboarding instance {instance_id} does not exist at {}",
            instance_dir.display()
        );
    }

    let _lock = registration_lock(&instance_dir, instance_id)?;
    let mut instance = read_instance(&instance_dir)?;
    let (onboarding, registrations, verification) =
        persist_verification_result(&instance_dir, &mut instance, verdict, summary, None)?;

    write_json(&json!({
        "instance": instance,
        "onboarding": onboarding,
        "registrations": registrations,
        "verification": verification,
        "paths": instance_paths_json(&instance_dir),
    }))
}

fn ensure_register_flag_mode_is_unused(input: &RegisterCommandInput) -> Result<()> {
    if input.registration_id.is_some()
        || input.label.is_some()
        || input.path.is_some()
        || !input.registration_arguments.is_empty()
        || input.source.is_some()
        || input.confidence.is_some()
        || input.primary_registration_id.is_some()
    {
        bail!("onboarding register --stdin-json cannot be combined with registration field flags");
    }
    Ok(())
}

fn read_registration_store_from_stdin() -> Result<RegistrationStore> {
    let mut stdin = std::io::stdin();
    let mut buffer = String::new();
    stdin
        .read_to_string(&mut buffer)
        .context("failed to read registrations JSON from stdin")?;
    if buffer.trim().is_empty() {
        bail!("registrations JSON stdin payload must not be empty");
    }
    let store: RegistrationStore =
        serde_json::from_str(&buffer).context("failed to parse registrations JSON from stdin")?;
    store.validate()?;
    Ok(store)
}

fn build_registration_store_from_flags(
    existing: Option<RegistrationStore>,
    input: RegisterCommandInput,
) -> Result<RegistrationStore> {
    let registration_id = required_register_field(input.registration_id, "registration_id")?;
    let label = required_register_field(input.label, "label")?;
    let path = required_register_field(input.path, "path")?;
    let source = input
        .source
        .ok_or_else(|| anyhow::anyhow!("source is required unless --stdin-json is used"))?;
    let confidence = input
        .confidence
        .ok_or_else(|| anyhow::anyhow!("confidence is required unless --stdin-json is used"))?;

    let registration = ExecutableRegistration {
        id: registration_id.clone(),
        label,
        path,
        args: input.registration_arguments,
        source,
        confidence,
        launch_override: None,
        icon_path: None,
    };
    let primary_registration_id = input
        .primary_registration_id
        .unwrap_or_else(|| registration_id.clone());

    let mut registrations = existing
        .map(|store| store.registrations)
        .unwrap_or_default();
    if let Some(index) = registrations
        .iter()
        .position(|entry| entry.id == registration_id)
    {
        registrations[index] = registration;
    } else {
        registrations.push(registration);
    }

    let store = RegistrationStore {
        original: None,
        primary_registration_id,
        registrations,
    };
    store.validate()?;
    Ok(store)
}

fn required_register_field(value: Option<String>, field_name: &str) -> Result<String> {
    let value = value
        .ok_or_else(|| anyhow::anyhow!("{field_name} is required unless --stdin-json is used"))?;
    if value.trim().is_empty() {
        bail!("{field_name} must not be empty");
    }
    Ok(value)
}

fn classify_primary_installer_kind(path: &Path) -> Result<AssetKind> {
    if path.is_dir() {
        return Ok(AssetKind::Folder);
    }
    let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
        bail!(
            "primary asset path has no valid filename: {}",
            path.display()
        );
    };
    let lower = file_name.to_ascii_lowercase();
    if lower.ends_with(".exe") {
        return Ok(AssetKind::Exe);
    }
    if lower.ends_with(".msi") {
        return Ok(AssetKind::Msi);
    }
    bail!(
        "only an .exe or .msi can be opened as an app, got {}",
        path.display()
    )
}

fn resolve_instance_display_name(display_name: Option<&str>, primary_asset_path: &Path) -> String {
    if let Some(display_name) = display_name {
        let trimmed = display_name.trim();
        if !trimmed.is_empty() {
            return nfc(trimmed);
        }
    }

    let fallback = primary_asset_path
        .file_stem()
        .or_else(|| primary_asset_path.file_name())
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "Raw Onboarding App".to_string());
    nfc(&fallback)
}

fn ingest_primary_asset(
    instance_dir: &Path,
    primary_asset_path: &Path,
    kind: AssetKind,
    folder_executable: Option<&str>,
) -> Result<OnboardingAsset> {
    let file_name = primary_asset_path
        .file_name()
        .ok_or_else(|| anyhow::anyhow!("primary asset path has no filename"))?;
    let (stored_path, entrypoint, source_path, full_path) = if kind == AssetKind::Folder {
        let inferred_exe = match folder_executable {
            Some(explicit) => Some(explicit.to_string()),
            None => crate::container::find_primary_exe_in_dir(primary_asset_path),
        };
        let entrypoint =
            normalize_folder_entrypoint(inferred_exe.as_deref().ok_or_else(|| {
                anyhow::anyhow!("folder primary assets require --folder-executable")
            })?)?;
        // A fixed ASCII name for the copied folder, so generated scripts and
        // Wine commands never carry non-ASCII bytes through shell quoting and
        // path conversion. `display_name` keeps the original name.
        let stored_dir_name = "primary-asset";
        let dest = instance_dir.join("shared").join(stored_dir_name);
        let canonical_source = fs::canonicalize(primary_asset_path)
            .unwrap_or_else(|_| primary_asset_path.to_path_buf());
        let _ = fs::write(
            instance_dir.join("source-folder.txt"),
            canonical_source.to_string_lossy().as_bytes(),
        );
        copy_dir_recursive(primary_asset_path, &dest).with_context(|| {
            format!(
                "failed to copy primary folder asset {} to {}",
                primary_asset_path.display(),
                dest.display()
            )
        })?;
        let _ = crate::container::auto_heal_missing_portable_folder_assets(instance_dir);
        let mut entrypoint = entrypoint;
        let ep_candidate = dest.join(&entrypoint);
        if folder_executable.is_some() {
            // A user-selected invalid target must not silently become setup.exe.
            validate_selected_launch_target(&ep_candidate)?;
        }
        let ep_is_editor_or_stub = !ep_candidate.is_file()
            || fs::metadata(&ep_candidate)
                .map(|m| m.len() == 0)
                .unwrap_or(true)
            || crate::container::is_generic_autorun_stub_exe(&ep_candidate)
            || (crate::container::exe_candidate_penalty_tier(&entrypoint) >= 2
                && crate::container::directory_has_non_penalized_game_exe(&dest));
        if ep_is_editor_or_stub {
            if let Some(best_rel) = crate::container::find_primary_exe_in_dir(&dest) {
                entrypoint = nfc(&best_rel.replace('\\', "/"));
            }
        }
        let ep_candidate = dest.join(&entrypoint);
        if let Some(resolved_exe) = crate::container::ensure_embedded_pe_exe_aliases(&ep_candidate)
        {
            if !ep_candidate.is_file()
                || crate::container::is_generic_autorun_stub_exe(&ep_candidate)
            {
                if let Ok(rel) = resolved_exe.strip_prefix(&dest) {
                    entrypoint = nfc(&rel.to_string_lossy().replace('\\', "/"));
                } else if let Some(fname) = resolved_exe.file_name().and_then(|n| n.to_str()) {
                    entrypoint = nfc(fname);
                }
            }
        }
        let entrypoint_path = dest.join(&entrypoint);
        validate_selected_launch_target(&entrypoint_path)?;
        (
            format!("shared/{stored_dir_name}"),
            Some(entrypoint.clone()),
            Some(canonical_source.to_string_lossy().to_string()),
            Some(entrypoint_path.to_string_lossy().to_string()),
        )
    } else {
        // A fixed ASCII name here too: Wine's path conversion rejects the
        // decomposed (NFD) names macOS can return.
        let ext = primary_asset_path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_else(|| "bin".to_string());
        let stored_file_name = format!("primary-installer.{ext}");
        let dest = instance_dir.join("installers").join(&stored_file_name);
        copy_owned_file(primary_asset_path, &dest).with_context(|| {
            format!(
                "failed to copy primary asset {} to {}",
                primary_asset_path.display(),
                dest.display()
            )
        })?;
        (format!("installers/{stored_file_name}"), None, None, None)
    };

    Ok(OnboardingAsset {
        asset_id: "primary".to_string(),
        kind,
        role: AssetRole::PrimaryInstallSource,
        display_name: nfc(&file_name.to_string_lossy()),
        stored_path,
        entrypoint,
        source_path,
        path: full_path,
    })
}

fn validate_registered_launch_target(
    instance_dir: &Path,
    instance: &InstanceRecord,
    raw: &str,
) -> Result<()> {
    let normalized = raw.replace('\\', "/");
    // The engine's own prefix, as resolved for launch (without creating it).
    let prefix = crate::container::engine_prefix_dir(instance_dir, instance);
    let target = if normalized
        .get(..3)
        .is_some_and(|p| p.eq_ignore_ascii_case("C:/"))
    {
        let drive = prefix.join("drive_c");
        return validate_windows_drive_target(&drive, &normalized[3..]);
    } else if normalized
        .get(..3)
        .is_some_and(|p| p.eq_ignore_ascii_case("D:/"))
    {
        instance_dir
            .join("shared/primary-asset")
            .join(&normalized[3..])
    } else if let Some(rest) = normalized.strip_prefix(crate::container::STORED_INSTANCES_ROOT) {
        let (_, relative) = rest
            .split_once('/')
            .context("invalid registered instance path")?;
        instance_dir.join(relative)
    } else if let Some((letter, rest)) = windows_drive_path(&normalized) {
        // Any other drive (an external drive as E:, a folder connected as a
        // drive) is what the prefix's dosdevices link for it points at: an
        // app installed on an external drive registers as E:/...
        let drive = prefix
            .join("dosdevices")
            .join(format!("{}:", letter.to_ascii_lowercase()));
        return validate_windows_drive_target(&drive, rest);
    } else {
        std::path::PathBuf::from(&normalized)
    };
    validate_selected_launch_target(&target)
}

fn validate_windows_drive_target(drive: &Path, relative: &str) -> Result<()> {
    // Keep the registered Windows path so it still works after an installer
    // retargets its link to a new version.
    validate_selected_launch_target(&crate::container::windows_drive_host_path(drive, relative))
}

/// `X:/rest` as its drive letter and the rest, for a Windows path.
fn windows_drive_path(path: &str) -> Option<(char, &str)> {
    let mut chars = path.chars();
    let letter = chars.next().filter(char::is_ascii_alphabetic)?;
    path.get(1..3).filter(|s| *s == ":/")?;
    Some((letter, &path[3..]))
}

/// A structural check, not a claim that Wine can run this program. Accepts what
/// `container launch-metal` can start.
fn validate_selected_launch_target(path: &Path) -> Result<()> {
    let check = || -> Result<()> {
        let metadata = fs::metadata(path)?;
        anyhow::ensure!(metadata.is_file(), "not a regular file");
        anyhow::ensure!(metadata.len() > 0, "file is empty");
        let mut file = fs::File::open(path)?;
        let len = metadata.len();
        let mut read_at = |offset: u64, size: usize| -> Result<Vec<u8>> {
            anyhow::ensure!(
                offset
                    .checked_add(size as u64)
                    .is_some_and(|end| end <= len),
                "truncated executable header"
            );
            file.seek(SeekFrom::Start(offset))?;
            let mut bytes = vec![0; size];
            file.read_exact(&mut bytes)?;
            Ok(bytes)
        };
        let u16_at = |b: &[u8], i| u16::from_le_bytes([b[i], b[i + 1]]) as u64;
        let u32_at = |b: &[u8], i| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as u64;
        // MSI entrypoints are already supported alongside EXE folder targets.
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("msi"))
        {
            let h = read_at(0, 512)?;
            anyhow::ensure!(
                h[..8] == [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]
                    && h[28..30] == [0xfe, 0xff]
                    && matches!((u16_at(&h, 26), u16_at(&h, 30)), (3, 9) | (4, 12)),
                "invalid MSI compound-file header"
            );
            return Ok(());
        }
        let dos = read_at(0, 28)?;
        anyhow::ensure!(&dos[..2] == b"MZ", "missing MZ executable header");
        let header_len = u16_at(&dos, 8) * 16;
        anyhow::ensure!(
            header_len >= 28 && header_len <= len,
            "invalid DOS header size"
        );
        let reloc_end = u16_at(&dos, 24) + u16_at(&dos, 6) * 4;
        anyhow::ensure!(reloc_end <= header_len, "invalid DOS relocation table");
        let extended = if header_len >= 64 && u16_at(&dos, 24) >= 64 {
            u32_at(&read_at(0, 64)?, 60)
        } else {
            0
        };
        if extended == 0 {
            let pages = u16_at(&dos, 4);
            let tail = u16_at(&dos, 2);
            anyhow::ensure!(pages > 0 && tail < 512, "invalid DOS image size");
            let size = (pages - 1) * 512 + if tail == 0 { 512 } else { tail };
            anyhow::ensure!(size > header_len && size <= len, "truncated DOS image");
            return Ok(());
        }
        anyhow::ensure!(extended >= 64, "invalid extended header offset");
        let signature = read_at(extended, 2)?;
        match signature.as_slice() {
            b"PE" => {
                let h = read_at(extended, 24)?;
                anyhow::ensure!(&h[..4] == b"PE\0\0", "invalid PE signature");
                let sections = u16_at(&h, 6);
                let optional_size = u16_at(&h, 20);
                anyhow::ensure!(
                    sections > 0 && h[22] & 2 != 0,
                    "PE is not an executable image"
                );
                let optional = read_at(extended + 24, optional_size as usize)?;
                anyhow::ensure!(optional.len() >= 2, "missing PE optional header");
                let minimum = match u16_at(&optional, 0) {
                    0x10b => 96,
                    0x20b => 112,
                    _ => anyhow::bail!("invalid PE optional header"),
                };
                anyhow::ensure!(optional.len() >= minimum, "truncated PE optional header");
                let table = read_at(extended + 24 + optional_size, sections as usize * 40)?;
                for section in table.chunks_exact(40) {
                    let size = u32_at(section, 16);
                    let offset = u32_at(section, 20);
                    anyhow::ensure!(
                        size == 0 || offset.checked_add(size).is_some_and(|end| end <= len),
                        "truncated PE section"
                    );
                }
            }
            b"NE" => {
                let h = read_at(extended, 64)?;
                let count = u16_at(&h, 28);
                let table = read_at(extended + u16_at(&h, 34), count as usize * 8)?;
                let shift = u16_at(&h, 50);
                anyhow::ensure!(shift < 32 && count > 0, "invalid NE segment table");
                for segment in table.chunks_exact(8) {
                    let offset = u16_at(segment, 0) << shift;
                    let size = match u16_at(segment, 2) {
                        0 => 65536,
                        n => n,
                    };
                    anyhow::ensure!(
                        offset == 0 || offset.checked_add(size).is_some_and(|end| end <= len),
                        "truncated NE segment"
                    );
                }
            }
            b"LE" | b"LX" => {
                let h = read_at(extended, 176)?;
                anyhow::ensure!(
                    h[2] == 0 && h[3] == 0 && u32_at(&h, 40) > 0,
                    "invalid linear executable header"
                );
                let objects = u32_at(&h, 68);
                anyhow::ensure!(objects > 0, "missing linear executable objects");
                read_at(extended + u32_at(&h, 64), objects as usize * 24)?;
            }
            _ => bail!("unsupported or corrupt executable signature"),
        }
        Ok(())
    };
    check().with_context(|| format!(
        "EXEVERY_INVALID_LAUNCH_TARGET: {}: select a readable, complete Windows executable from your original installation", path.display()))
}

fn ensure_primary_asset_present(instance_dir: &Path, asset: &OnboardingAsset) -> Result<()> {
    if !matches!(
        asset.kind,
        AssetKind::Exe | AssetKind::Msi | AssetKind::Folder
    ) {
        bail!(
            "only an .exe, an .msi or a folder can be an app, got {}",
            asset.stored_path
        );
    }
    if matches!(asset.kind, AssetKind::Exe | AssetKind::Msi)
        && !asset.stored_path.starts_with("installers/")
    {
        bail!(
            "primary asset must be under installers/, got {}",
            asset.stored_path
        );
    }
    if asset.kind == AssetKind::Folder && !asset.stored_path.starts_with("shared/") {
        bail!(
            "folder primary asset must be under shared/, got {}",
            asset.stored_path
        );
    }
    let owned_path = instance_dir.join(&asset.stored_path);
    if asset.kind == AssetKind::Folder {
        if !owned_path.is_dir() {
            bail!(
                "primary folder asset is missing from owned shared storage: {}",
                owned_path.display()
            );
        }
        let entrypoint = asset
            .entrypoint
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("folder primary asset requires entrypoint"))?;
        validate_selected_launch_target(&owned_path.join(entrypoint))?;
        return Ok(());
    }
    if !owned_path.is_file() {
        bail!(
            "primary asset is missing from owned installer storage: {}",
            owned_path.display()
        );
    }
    Ok(())
}

fn build_raw_plan_snapshot(
    instance_id: &str,
    mode: InstallMode,
    primary_asset: OnboardingAsset,
    installer_arguments: &[String],
) -> Result<OnboardingPlanSnapshot> {
    let runtime_policy = RuntimePolicySummary {
        mode: "shared".to_string(),
        group: "general".to_string(),
    };
    let completion_mechanism = match mode {
        InstallMode::Automatic => CompletionSource::ScriptVerified,
        InstallMode::SemiAutomatic => CompletionSource::UserConfirmed,
    };

    let launch_command = if primary_asset.kind == AssetKind::Folder {
        primary_asset.entrypoint.as_ref().map(|ep| {
            format!(
                "D:\\{}",
                ep.trim_start_matches(['/', '\\']).replace('/', "\\")
            )
        })
    } else {
        None
    };

    let snapshot = OnboardingPlanSnapshot {
        installation_flow: None,
        install_mode: mode,
        primary_asset,
        secondary_assets: vec![],
        preset_source: PresetSource::None,
        shared_folder_seed_items: vec![],
        runtime_policy: runtime_policy.clone(),
        approved_mounts: vec![],
        installer_arguments: installer_arguments.to_vec(),
        completion_mechanism,
        executable_discovery_strategy: ExecutableDiscoveryStrategy::PostInstallScan,
        verification_strategy: VerificationStrategy::RegistrationRequired,
        generated_package_summary: GeneratedLockedPackageSummary {
            package_identity: format!("generated.raw-onboarding.{instance_id}"),
            source_type: GeneratedPackageSourceType::RawOnboarding,
            runtime_policy,
            storage_policy: GeneratedStoragePolicySummary {
                shared_folder: true,
                additional_mounts: vec![],
            },
            discovery_policy: GeneratedDiscoveryPolicySummary {
                mode: "scan_with_exclusions".to_string(),
            },
            verification_policy: GeneratedVerificationPolicySummary {
                mode: "registration_then_verify".to_string(),
            },
            script_summary: GeneratedScriptSummary {
                kind: "none".to_string(),
            },
            trust_summary: GeneratedTrustSummary {
                label: "unstructured/local".to_string(),
                support_level: None,
            },
        },
        launch_command,
    };
    snapshot.validate()?;
    Ok(snapshot)
}

fn materialize_generated_raw_package(
    instance_dir: &Path,
    instance: &InstanceRecord,
    plan_snapshot: &OnboardingPlanSnapshot,
    launcher: Option<&str>,
) -> Result<()> {
    let profile_dir = instance_dir.join("profile");
    if profile_dir.exists() {
        fs::remove_dir_all(&profile_dir).with_context(|| {
            format!(
                "failed to clear generated profile dir {}",
                profile_dir.display()
            )
        })?;
    }
    let scripts_dir = profile_dir.join("scripts");
    fs::create_dir_all(&scripts_dir).with_context(|| {
        format!(
            "failed to create generated profile scripts dir {}",
            scripts_dir.display()
        )
    })?;

    let mut profile = build_generated_raw_profile(instance, plan_snapshot)?;
    if let Some(source) = launcher {
        profile.scripts = Scripts::default();
        profile.recipe = Some("install.luau".into());
        fs::write(profile_dir.join("install.luau"), source)?;
    } else {
        for (relative_path, contents) in generated_raw_profile_scripts(plan_snapshot)? {
            let script_path = profile_dir.join(relative_path);
            fs::write(&script_path, contents).with_context(|| {
                format!(
                    "failed to write generated onboarding script {}",
                    script_path.display()
                )
            })?;
        }
    }
    let profile_yaml = serde_yaml::to_string(&profile)
        .context("failed to serialize generated raw onboarding profile")?;
    let generated_profile_path = profile_dir.join("profile.yaml");
    fs::write(&generated_profile_path, &profile_yaml).with_context(|| {
        format!(
            "failed to write generated profile {}",
            generated_profile_path.display()
        )
    })?;
    let profile_lock_path = instance_dir.join("profile.lock.yaml");
    fs::write(&profile_lock_path, &profile_yaml).with_context(|| {
        format!(
            "failed to write generated profile lock {}",
            profile_lock_path.display()
        )
    })?;

    profile::validate_package(&profile_dir, &profile)
        .context("generated raw onboarding profile did not validate")?;
    Ok(())
}

fn build_generated_raw_profile(
    instance: &InstanceRecord,
    plan_snapshot: &OnboardingPlanSnapshot,
) -> Result<Profile> {
    Ok(Profile {
        schema_version: 1,
        id: plan_snapshot
            .generated_package_summary
            .package_identity
            .clone(),
        slug: "raw-onboarding".to_string(),
        display_name: instance.display_name.clone(),
        vendor: "Local User Asset".to_string(),
        category: "onboarding".to_string(),
        support_level: "unknown".to_string(),
        risk_level: "experimental".to_string(),
        locale: serde_yaml::Value::Null,
        summary: format!(
            "Generated raw onboarding package for {}.",
            instance.display_name
        ),
        search: Search::default(),
        app: serde_yaml::from_str(
            r#"
installer:
  source: user_supplied
executable:
  candidates: []
"#,
        )
        .context("failed to build generated onboarding app contract")?,
        runtime_lock: serde_yaml::Value::Null,
        runtime_variants: vec![],
        runtime_policy: RuntimePolicy {
            mode: plan_snapshot.runtime_policy.mode.clone(),
            group: plan_snapshot.runtime_policy.group.clone(),
            isolation_reason: None,
        },
        dependencies: ProfileDependencies::default(),
        recipe: None,
        scripts: Scripts {
            detect: None,
            install: Some("scripts/install.sh".to_string()),
            launch: Some("scripts/launch.sh".to_string()),
            verify: Some("scripts/verify.sh".to_string()),
            repair: None,
            uninstall: Some("scripts/uninstall.sh".to_string()),
            cleanup: Some("scripts/cleanup.sh".to_string()),
        },
        verification: Verification::default(),
        known_issues: serde_yaml::Value::Sequence(vec![]),
        catalog: CatalogMetadata {
            trust_level: "local".to_string(),
            ..CatalogMetadata::default()
        },
    })
}

fn generated_raw_profile_scripts(
    plan_snapshot: &OnboardingPlanSnapshot,
) -> Result<[(&'static str, String); 5]> {
    Ok([
        (
            "scripts/install.sh",
            generated_raw_install_script(plan_snapshot)?,
        ),
        ("scripts/launch.sh", RAW_LAUNCH_SH.to_string()),
        ("scripts/verify.sh", RAW_VERIFY_SH.to_string()),
        ("scripts/uninstall.sh", RAW_NOTHING_SH.to_string()),
        ("scripts/cleanup.sh", RAW_NOTHING_SH.to_string()),
    ])
}

/// The app's programs are opened by `container launch-metal`, which reads their
/// registrations. A profile needs a launch script all the same.
const RAW_LAUNCH_SH: &str = r#"#!/bin/sh
set -eu
if [ "${EXEVERY_ALLOW_STUB_RUNTIME:-0}" = 1 ]; then
  echo "EXEVERY_PROFILE_LAUNCH_OK instance=$EXEVERY_INSTANCE_ID mode=stub"
  exit 0
fi
echo 'EXEVERY_PROFILE_ERROR code=60 message=opened_by_container_launch_metal'
exit 60
"#;

/// Checks that the program chosen for the app is in the prefix.
const RAW_VERIFY_SH: &str = r#"#!/bin/sh
set -eu
registration_id=${EXEVERY_VERIFICATION_REGISTRATION_ID:-}
target_path=${EXEVERY_VERIFICATION_TARGET_PATH:-}
if [ -z "$registration_id" ] || [ -z "$target_path" ]; then
  echo 'EXEVERY_PROFILE_ERROR code=50 message=missing_verification_target'
  exit 50
fi
normalized_path=$(printf '%s' "$target_path" | tr '\\' '/')
case "$normalized_path" in
  [Cc]:/*) relative_path=${normalized_path#?:/} ;;
  [Cc]:*) relative_path=${normalized_path#?:} ;;
  *)
    echo "EXEVERY_PROFILE_ERROR code=50 message=unsupported_registration_path registration_id=$registration_id path=$normalized_path"
    exit 50
    ;;
esac
prefix_target="$EXEVERY_PREFIX_DIR/drive_c/$relative_path"
if [ ! -f "$prefix_target" ]; then
  echo "EXEVERY_PROFILE_ERROR code=50 message=registered_executable_missing registration_id=$registration_id path=$normalized_path prefix_path=$prefix_target"
  exit 50
fi
echo "EXEVERY_PROFILE_VERIFY_OK instance=$EXEVERY_INSTANCE_ID registration_id=$registration_id path=$normalized_path prefix_path=$prefix_target"
"#;

const RAW_NOTHING_SH: &str = "#!/bin/sh\nexit 0\n";

/// The install script. `exevery-metal-runner` runs it, with the prefix booted,
/// its wineserver running and `EXEVERY_WINE_CMD` set to the runtime's `wine`.
fn generated_raw_install_script(plan_snapshot: &OnboardingPlanSnapshot) -> Result<String> {
    let asset = &plan_snapshot.primary_asset;
    let mut args = String::new();
    for arg in &plan_snapshot.installer_arguments {
        args.push(' ');
        args.push_str(&shell_single_quote(arg));
    }
    let require_installer = r#"installer_path=${EXEVERY_INSTALLER_PATH:-}
if [ -z "$installer_path" ] || [ ! -f "$installer_path" ]; then
  echo 'EXEVERY_PROFILE_ERROR code=10 message=missing_installer_path'
  exit 10
fi
"#;
    let (check, install) = match asset.kind {
        AssetKind::Exe => (
            require_installer,
            format!("\"$EXEVERY_WINE_CMD\" \"$installer_path\"{args} || exit_code=$?\n"),
        ),
        // msiexec gets a short C: copy, never the host path: a long path
        // overflows a buffer in msiexec and crashes it.
        AssetKind::Msi => (
            require_installer,
            format!(
                r#"msi="$WINEPREFIX/drive_c/windows/temp/exevery-installer.msi"
if mkdir -p "${{msi%/*}}" && cp "$installer_path" "$msi"; then
  "$EXEVERY_WINE_CMD" msiexec /i 'C:\windows\temp\exevery-installer.msi'{args} || exit_code=$?
else
  exit_code=1
fi
rm -f "$msi"
"#
            ),
        ),
        // A portable folder has nothing to install: it becomes drive D:. The
        // program is not started, as the install would then wait for the user
        // to close it.
        AssetKind::Folder => {
            let entrypoint = asset
                .entrypoint
                .as_deref()
                .ok_or_else(|| anyhow::anyhow!("folder primary asset requires entrypoint"))?;
            (
                "",
                format!(
                    r#"installer_path=bootstrap
folder="$EXEVERY_INSTANCE_DIR"/{folder}
program="$folder"/{program}
if [ -f "$program" ]; then
  ln -sfn "$folder" "$WINEPREFIX/dosdevices/d:" || true
else
  echo "EXEVERY_PROFILE_ERROR code=10 message=missing_folder_entrypoint path=$program"
  exit_code=10
fi
"#,
                    folder = shell_single_quote(&asset.stored_path),
                    program = shell_single_quote(entrypoint),
                ),
            )
        }
        kind => bail!(
            "raw onboarding install only supports exe/msi/folder primary assets, got {kind:?}"
        ),
    };
    Ok(format!(
        r#"#!/bin/sh
set -eu
{check}if [ "${{EXEVERY_ALLOW_STUB_RUNTIME:-0}}" = 1 ]; then
  echo "EXEVERY_PROFILE_INSTALL_OK instance=$EXEVERY_INSTANCE_ID mode=stub"
  exit 0
fi
if [ -z "${{EXEVERY_WINE_CMD:-}}" ]; then
  echo 'EXEVERY_PROFILE_ERROR code=20 message=missing_wine_command'
  exit 20
fi
export LANG="${{EXEVERY_WINDOWS_LOCALE:-${{LANG:-en_US.UTF-8}}}}"
export LC_ALL="$LANG"
export WINEPREFIX="${{WINEPREFIX:-$EXEVERY_PREFIX_DIR}}"
mkdir -p "$WINEPREFIX/drive_c" "$WINEPREFIX/dosdevices"
[ -d "$WINEPREFIX/dosdevices/c:" ] || ln -sfn ../drive_c "$WINEPREFIX/dosdevices/c:"
[ -d "$WINEPREFIX/dosdevices/z:" ] || ln -sfn / "$WINEPREFIX/dosdevices/z:"
exit_code=0
{install}if [ "$exit_code" -ne 0 ]; then
  echo "EXEVERY_PROFILE_ERROR code=30 message=installer_failed exit_code=$exit_code"
  exit 30
fi
echo "EXEVERY_PROFILE_INSTALL_OK instance=$EXEVERY_INSTANCE_ID installer_path=$installer_path mode=wine"
"#
    ))
}

fn normalize_folder_entrypoint(value: &str) -> Result<String> {
    let trimmed = value.trim().replace('\\', "/");
    if trimmed.is_empty() {
        bail!("folder executable must not be empty");
    }
    let path = Path::new(&trimmed);
    if path.is_absolute() || trimmed.split('/').any(|part| part == "..") {
        bail!("folder executable must be a relative path inside the primary folder");
    }
    if !trimmed.to_ascii_lowercase().ends_with(".exe")
        && !trimmed.to_ascii_lowercase().ends_with(".msi")
    {
        bail!("folder executable must point to a .exe or .msi file");
    }
    Ok(nfc(&trimmed))
}

fn copy_dir_recursive(source: &Path, dest: &Path) -> Result<()> {
    // Never delete a previous tree here: it may be the source itself via
    // a parent symlink, or contain links to user-owned files.
    let source_real = fs::canonicalize(source)?;
    let mut ancestor = dest.to_path_buf();
    let mut suffix = Vec::new();
    while fs::symlink_metadata(&ancestor).is_err() {
        suffix.push(
            ancestor
                .file_name()
                .context("destination has no existing ancestor")?
                .to_os_string(),
        );
        ancestor = ancestor
            .parent()
            .context("destination has no parent")?
            .to_path_buf();
    }
    let mut dest_real = fs::canonicalize(&ancestor)?;
    for part in suffix.iter().rev() {
        dest_real.push(part);
    }
    anyhow::ensure!(
        !dest_real.starts_with(&source_real) && !source_real.starts_with(&dest_real),
        "primary folder source and destination overlap; select a separate source folder"
    );
    anyhow::ensure!(
        fs::symlink_metadata(dest).is_err(),
        "primary folder destination already exists; preserve it and choose a new instance"
    );
    fs::create_dir_all(dest)
        .with_context(|| format!("failed to create directory {}", dest.display()))?;
    #[cfg(unix)]
    ensure_user_writable_mode(dest, true);
    for entry in fs::read_dir(source)
        .with_context(|| format!("failed to read directory {}", source.display()))?
    {
        let entry = entry?;
        let source_path = entry.path();
        // Every consumer compares names in NFC; macOS can return them as NFD.
        let raw_name = entry.file_name();
        let normalised = nfc(&raw_name.to_string_lossy());
        let dest_path = dest.join(&normalised);
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            copy_dir_recursive(&source_path, &dest_path)?;
        } else if file_type.is_file() {
            copy_owned_file(&source_path, &dest_path).with_context(|| {
                format!(
                    "failed to copy primary folder file {} to {}",
                    source_path.display(),
                    dest_path.display()
                )
            })?;
            #[cfg(unix)]
            if !fs::symlink_metadata(&dest_path)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false)
            {
                ensure_user_writable_mode(&dest_path, false);
            }
        } else {
            bail!(
                "primary folder contains a link or special file {}; select a regular source tree",
                source_path.display()
            );
        }
    }
    Ok(())
}

// Fresh owned files must not share writable storage with original assets.
fn copy_owned_file(source: &Path, dest: &Path) -> Result<u64> {
    crate::container::copy_exclusive_owned_file(source, dest).map_err(Into::into)
}

#[cfg(unix)]
fn ensure_user_writable_mode(path: &Path, is_dir: bool) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = fs::metadata(path) {
        let mut perms = meta.permissions();
        let mode = perms.mode();
        let required = if is_dir { 0o700 } else { 0o600 };
        if mode & required != required {
            perms.set_mode(mode | required);
            let _ = fs::set_permissions(path, perms);
        }
    }
}

fn shell_single_quote(value: &str) -> String {
    if value.is_empty() {
        return "''".to_string();
    }
    format!("'{}'", value.replace('\'', "'\"'\"'"))
}

fn validate_runtime_policy(policy: &RuntimePolicySummary, field_prefix: &str) -> Result<()> {
    ensure_non_empty(&format!("{field_prefix}.mode"), &policy.mode)?;
    ensure_non_empty(&format!("{field_prefix}.group"), &policy.group)?;
    Ok(())
}

fn validate_mounts(mounts: &[MountApproval], field_name: &str) -> Result<()> {
    for (index, mount) in mounts.iter().enumerate() {
        ensure_non_empty(
            &format!("{field_name}[{index}].host_path"),
            &mount.host_path,
        )?;
        if let Some(guest_path) = &mount.guest_path {
            ensure_non_empty(&format!("{field_name}[{index}].guest_path"), guest_path)?;
        }
    }
    Ok(())
}

fn validate_secondary_assets(assets: &[OnboardingAsset], primary_asset_id: &str) -> Result<()> {
    let mut seen_ids = HashSet::from([primary_asset_id.to_string()]);
    for (index, asset) in assets.iter().enumerate() {
        validate_asset(asset, asset.role, &format!("secondary_assets[{index}]"))?;
        if asset.role == AssetRole::PrimaryInstallSource {
            bail!("secondary asset cannot use primary_install_source role")
        }
        if !seen_ids.insert(asset.asset_id.clone()) {
            bail!(
                "duplicate asset id persisted in onboarding record: {}",
                asset.asset_id
            );
        }
    }
    Ok(())
}

fn validate_seed_assets(seed_assets: &[OnboardingAsset], primary_asset_id: &str) -> Result<()> {
    let mut seen_ids = HashSet::new();
    seen_ids.insert(primary_asset_id.to_string());
    for (index, asset) in seed_assets.iter().enumerate() {
        validate_asset(
            asset,
            AssetRole::SharedFolderSeed,
            &format!("shared_folder_seed_items[{index}]"),
        )?;
        if !seen_ids.insert(asset.asset_id.clone()) {
            bail!(
                "duplicate asset id persisted in shared_folder_seed_items: {}",
                asset.asset_id
            );
        }
    }
    Ok(())
}

fn validate_asset(
    asset: &OnboardingAsset,
    expected_role: AssetRole,
    field_name: &str,
) -> Result<()> {
    ensure_non_empty(&format!("{field_name}.asset_id"), &asset.asset_id)?;
    ensure_non_empty(&format!("{field_name}.display_name"), &asset.display_name)?;
    ensure_non_empty(&format!("{field_name}.stored_path"), &asset.stored_path)?;
    if asset.role != expected_role {
        bail!(
            "{} must use role {:?}, got {:?}",
            field_name,
            expected_role,
            asset.role
        );
    }
    Ok(())
}

fn ensure_non_empty(field_name: &str, value: &str) -> Result<()> {
    if value.trim().is_empty() {
        bail!("{field_name} must not be empty")
    }
    Ok(())
}

fn requires_completion_source(state: DetailedOnboardingState) -> bool {
    matches!(
        state,
        DetailedOnboardingState::DiscoveryRunning
            | DetailedOnboardingState::WaitingForRegistration
            | DetailedOnboardingState::VerificationRunning
            | DetailedOnboardingState::Completed
    )
}

fn plan_snapshot_required(state: DetailedOnboardingState) -> bool {
    !matches!(
        state,
        DetailedOnboardingState::AssetIngested | DetailedOnboardingState::PresetResolved
    )
}

pub(crate) fn state_name(state: DetailedOnboardingState) -> &'static str {
    match state {
        DetailedOnboardingState::AssetIngested => "asset_ingested",
        DetailedOnboardingState::PresetResolved => "preset_resolved",
        DetailedOnboardingState::PlanReady => "plan_ready",
        DetailedOnboardingState::InstallDispatchPending => "install_dispatch_pending",
        DetailedOnboardingState::InstallRunningAutomatic => "install_running_automatic",
        DetailedOnboardingState::InstallRunningSemiAutomatic => "install_running_semi_automatic",
        DetailedOnboardingState::WaitingForUserCompletion => "waiting_for_user_completion",
        DetailedOnboardingState::DiscoveryRunning => "discovery_running",
        DetailedOnboardingState::WaitingForRegistration => "waiting_for_registration",
        DetailedOnboardingState::VerificationRunning => "verification_running",
        DetailedOnboardingState::Completed => "completed",
        DetailedOnboardingState::Failed => "failed",
        DetailedOnboardingState::Cancelled => "cancelled",
    }
}
