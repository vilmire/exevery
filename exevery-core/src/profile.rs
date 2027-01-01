use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub schema_version: u32,
    pub id: String,
    pub slug: String,
    pub display_name: String,
    pub vendor: String,
    pub category: String,
    pub support_level: String,
    pub risk_level: String,
    pub summary: String,
    #[serde(default)]
    pub locale: serde_yaml::Value,
    #[serde(default)]
    pub search: Search,
    #[serde(default)]
    pub app: serde_yaml::Value,
    #[serde(default)]
    pub runtime_lock: serde_yaml::Value,
    #[serde(default)]
    pub runtime_variants: Vec<RuntimeVariant>,
    #[serde(default)]
    pub runtime_policy: RuntimePolicy,
    #[serde(default)]
    pub dependencies: ProfileDependencies,
    /// Scripts, one per action.
    #[serde(default)]
    pub scripts: Scripts,
    /// In place of scripts: a file of rules (`install_recipe.rs`) that covers
    /// every action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipe: Option<String>,
    #[serde(default)]
    pub verification: Verification,
    #[serde(default)]
    pub known_issues: serde_yaml::Value,
    #[serde(default)]
    pub catalog: CatalogMetadata,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Search {
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Scripts {
    #[serde(default)]
    pub detect: Option<String>,
    #[serde(default)]
    pub install: Option<String>,
    #[serde(default)]
    pub launch: Option<String>,
    #[serde(default)]
    pub verify: Option<String>,
    #[serde(default)]
    pub repair: Option<String>,
    #[serde(default)]
    pub uninstall: Option<String>,
    #[serde(default)]
    pub cleanup: Option<String>,
}

impl Scripts {
    fn is_empty(&self) -> bool {
        [
            &self.detect,
            &self.install,
            &self.launch,
            &self.verify,
            &self.repair,
            &self.uninstall,
            &self.cleanup,
        ]
        .iter()
        .all(|script| script.is_none())
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct ProfileDependencies {
    #[serde(default)]
    pub windows: Vec<ProfileDependency>,
    #[serde(default)]
    pub fonts: Vec<ProfileDependency>,
    #[serde(default)]
    pub redistributables: Vec<ProfileDependency>,
    #[serde(default)]
    pub registry: Vec<ProfileDependency>,
    #[serde(default)]
    pub security_modules: Vec<ProfileDependency>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct ProfileDependency {
    pub id: String,
    pub scope: String,
    pub source: String,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub packages: Vec<String>,
    #[serde(default)]
    pub install_to: Vec<String>,
    #[serde(default)]
    pub required_for: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Verification {
    #[serde(default)]
    pub checks: Vec<String>,
    #[serde(default)]
    pub checklist: Vec<VerificationChecklistItem>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct VerificationChecklistItem {
    pub id: String,
    pub label: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub required_for: Option<String>,
    #[serde(default)]
    pub evidence: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct RuntimeVariant {
    pub id: String,
    pub label: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support_level: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk_level: Option<String>,
    #[serde(default)]
    pub runtime_lock: serde_yaml::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimePolicy {
    #[serde(default = "default_runtime_policy_mode")]
    pub mode: String,
    #[serde(default = "default_runtime_policy_group")]
    pub group: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub isolation_reason: Option<String>,
}

impl Default for RuntimePolicy {
    fn default() -> Self {
        Self {
            mode: default_runtime_policy_mode(),
            group: default_runtime_policy_group(),
            isolation_reason: None,
        }
    }
}

fn default_runtime_policy_mode() -> String {
    "isolated".to_string()
}

fn default_runtime_policy_group() -> String {
    "general".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogMetadata {
    #[serde(default = "default_trust_level")]
    pub trust_level: String,
    #[serde(default)]
    pub reports: CatalogReportSummary,
}

impl Default for CatalogMetadata {
    fn default() -> Self {
        Self {
            trust_level: default_trust_level(),
            reports: CatalogReportSummary::default(),
        }
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct CatalogReportSummary {
    #[serde(default)]
    pub open: u32,
    #[serde(default)]
    pub total: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProfilePackage {
    pub dir: String,
    pub profile: Profile,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProfileSummary {
    pub slug: String,
    pub id: String,
    pub display_name: String,
    pub vendor: String,
    pub category: String,
    pub support_level: String,
    pub risk_level: String,
    pub summary: String,
    pub homepage: Option<String>,
    pub installer_source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installer_download: Option<serde_json::Value>,
    pub trust_level: String,
    pub reports: CatalogReportSummary,
    pub aliases: Vec<String>,
    pub tags: Vec<String>,
    pub runtime_policy: RuntimePolicy,
}

pub fn cmd_schema() -> Result<()> {
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../../profiles/schema.json"))?;
    write_json(&schema)
}

pub fn cmd_validate(profile_dir: &Path) -> Result<()> {
    match load_profile(profile_dir).and_then(|package| {
        validate_package(profile_dir, &package.profile)?;
        Ok(package)
    }) {
        Ok(package) => {
            write_json(&json!({ "valid": true, "profile": package.profile }))?;
            Ok(())
        }
        Err(err) => {
            write_json(&json!({ "valid": false, "errors": [err.to_string()] }))?;
            std::process::exit(1);
        }
    }
}

pub fn load_profile(profile_dir: &Path) -> Result<ProfilePackage> {
    let profile_path = profile_dir.join("profile.yaml");
    let text = fs::read_to_string(&profile_path)
        .with_context(|| format!("failed to read {}", profile_path.display()))?;
    let profile: Profile = serde_yaml::from_str(&text)
        .with_context(|| format!("failed to parse {}", profile_path.display()))?;
    Ok(ProfilePackage {
        dir: profile_dir.to_string_lossy().to_string(),
        profile,
    })
}

/// What a profile is being validated for.
///
/// The claims a profile makes about itself (a checklist item `passed`, an
/// earned `support_level`) are rules for whoever writes the profile, and belong
/// to `profile validate`. They must not gate running an installed app: an
/// instance keeps a snapshot of its profile from install time, and a rule added
/// later must not make that snapshot invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidationScope {
    /// A profile package in the repo. Every rule, including its claims.
    Authoring,
    /// A snapshot taken at install time. Structure and runtime contract only.
    InstalledSnapshot,
}

pub fn load_and_validate(profile_dir: &Path) -> Result<ProfilePackage> {
    load_and_validate_scoped(profile_dir, ValidationScope::Authoring)
}

/// Load a profile and validate it for the given scope.
pub fn load_and_validate_scoped(
    profile_dir: &Path,
    scope: ValidationScope,
) -> Result<ProfilePackage> {
    let package = load_profile(profile_dir)?;
    validate_package_scoped(profile_dir, &package.profile, scope)?;
    Ok(package)
}

pub fn validate_package(profile_dir: &Path, profile: &Profile) -> Result<()> {
    validate_package_scoped(profile_dir, profile, ValidationScope::Authoring)
}

pub fn validate_package_scoped(
    profile_dir: &Path,
    profile: &Profile,
    scope: ValidationScope,
) -> Result<()> {
    if profile.schema_version != 1 {
        bail!("schema_version must be 1");
    }
    require_nonempty("id", &profile.id)?;
    require_nonempty("slug", &profile.slug)?;
    require_nonempty("display_name", &profile.display_name)?;
    require_nonempty("vendor", &profile.vendor)?;
    require_nonempty("category", &profile.category)?;
    require_nonempty("support_level", &profile.support_level)?;
    require_nonempty("risk_level", &profile.risk_level)?;
    require_nonempty("summary", &profile.summary)?;
    require_allowed(
        "support_level",
        &profile.support_level,
        &[
            "unknown",
            "installable",
            "launchable",
            "usable_basic",
            "verified",
            "partial",
            "blocked",
            "deprecated",
        ],
    )?;
    require_allowed(
        "risk_level",
        &profile.risk_level,
        &["low", "medium", "high", "experimental", "blocked"],
    )?;
    require_allowed(
        "catalog.trust_level",
        &profile.catalog.trust_level,
        &["curated", "community", "local", "experimental"],
    )?;
    let installer_source = installer_source(profile);
    if installer_source != "unknown" {
        require_allowed(
            "app.installer.source",
            &installer_source,
            &[
                "official_url",
                "user_supplied",
                "manual_steps",
                "unsupported",
            ],
        )?;
    }

    if profile.support_level == "verified" {
        if profile.recipe.is_none() && profile.scripts.verify.is_none() {
            bail!("verified profiles require scripts.verify");
        }
        if verification_checks(profile).is_empty() {
            bail!("verified profiles require verification.checks");
        }
        require_runtime_lock_fields("runtime_lock", &profile.runtime_lock)?;
    }

    validate_dependencies(profile)?;
    validate_verification_checklist(profile, scope)?;
    if scope == ValidationScope::Authoring {
        validate_runtime_lock_matches_pinned_manifest(profile_dir, profile)?;
    }
    validate_runtime_variants(profile)?;
    validate_runtime_policy(profile)?;

    if let Some(recipe) = profile.recipe.as_deref() {
        if !profile.scripts.is_empty() {
            bail!("a profile has a recipe or scripts, not both");
        }
        require_script(profile_dir, "recipe", recipe)?;
        crate::install_recipe::Recipe::load(&profile_dir.join(recipe))?;
        return Ok(());
    }
    let required = [
        ("scripts.install", &profile.scripts.install),
        ("scripts.launch", &profile.scripts.launch),
        ("scripts.uninstall", &profile.scripts.uninstall),
    ];
    for (field, value) in required {
        let script = value
            .as_deref()
            .ok_or_else(|| anyhow!("{field} is required"))?;
        require_script(profile_dir, field, script)?;
    }
    for (field, value) in [
        ("scripts.detect", &profile.scripts.detect),
        ("scripts.verify", &profile.scripts.verify),
        ("scripts.repair", &profile.scripts.repair),
        ("scripts.cleanup", &profile.scripts.cleanup),
    ] {
        if let Some(script) = value.as_deref() {
            require_script(profile_dir, field, script)?;
        }
    }
    Ok(())
}

pub fn summary(profile: &Profile) -> ProfileSummary {
    ProfileSummary {
        slug: profile.slug.clone(),
        id: profile.id.clone(),
        display_name: profile.display_name.clone(),
        vendor: profile.vendor.clone(),
        category: profile.category.clone(),
        support_level: profile.support_level.clone(),
        risk_level: profile.risk_level.clone(),
        summary: profile.summary.clone(),
        homepage: homepage(profile),
        installer_source: installer_source(profile),
        installer_download: None,
        trust_level: profile.catalog.trust_level.clone(),
        reports: profile.catalog.reports.clone(),
        aliases: profile.search.aliases.clone(),
        tags: profile.search.tags.clone(),
        runtime_policy: profile.runtime_policy.clone(),
    }
}

pub fn matches_query(profile: &Profile, query: &str) -> bool {
    let query = query.to_lowercase();
    let mut fields = vec![
        profile.slug.as_str(),
        profile.id.as_str(),
        profile.display_name.as_str(),
        profile.vendor.as_str(),
        profile.category.as_str(),
        profile.support_level.as_str(),
        profile.risk_level.as_str(),
        profile.summary.as_str(),
    ];
    for item in &profile.search.aliases {
        fields.push(item.as_str());
    }
    for item in &profile.search.tags {
        fields.push(item.as_str());
    }
    fields
        .into_iter()
        .any(|field| field.to_lowercase().contains(&query))
}

/// What answers an action of a profile.
pub enum Runs {
    Script(PathBuf),
    Recipe(PathBuf),
}

impl Runs {
    pub fn path(&self) -> &Path {
        match self {
            Self::Script(path) | Self::Recipe(path) => path,
        }
    }
}

pub fn runs(profile: &Profile, profile_dir: &Path, action: &str) -> Option<Runs> {
    match profile.recipe.as_deref() {
        Some(recipe) => crate::install_recipe::has_action(action)
            .then(|| Runs::Recipe(profile_dir.join(recipe))),
        None => script_path(profile, action).map(|path| Runs::Script(profile_dir.join(path))),
    }
}

fn script_path<'a>(profile: &'a Profile, action: &str) -> Option<&'a str> {
    match action {
        "install" => profile.scripts.install.as_deref(),
        "launch" => profile.scripts.launch.as_deref(),
        "verify" => profile.scripts.verify.as_deref(),
        "repair" => profile.scripts.repair.as_deref(),
        "uninstall" => profile.scripts.uninstall.as_deref(),
        "cleanup" => profile.scripts.cleanup.as_deref(),
        "detect" => profile.scripts.detect.as_deref(),
        _ => None,
    }
}

fn validate_dependencies(profile: &Profile) -> Result<()> {
    for (group, items) in [
        ("windows", profile.dependencies.windows.as_slice()),
        ("fonts", profile.dependencies.fonts.as_slice()),
        (
            "redistributables",
            profile.dependencies.redistributables.as_slice(),
        ),
        ("registry", profile.dependencies.registry.as_slice()),
        (
            "security_modules",
            profile.dependencies.security_modules.as_slice(),
        ),
    ] {
        for (index, dep) in items.iter().enumerate() {
            let prefix = format!("dependencies.{group}[{index}]");
            require_nonempty(&format!("{prefix}.id"), &dep.id)?;
            require_allowed(
                &format!("{prefix}.scope"),
                &dep.scope,
                &["profile", "instance", "runtime", "session"],
            )?;
            require_allowed(
                &format!("{prefix}.source"),
                &dep.source,
                &[
                    "redistributable",
                    "system_package",
                    "user_supplied",
                    "official_url",
                    "script",
                    "manual_steps",
                    "bundled",
                    "unknown",
                ],
            )?;
            for action in &dep.required_for {
                require_allowed(
                    &format!("{prefix}.required_for"),
                    action,
                    &[
                        "install",
                        "launch",
                        "verify",
                        "repair",
                        "uninstall",
                        "cleanup",
                    ],
                )?;
            }
        }
    }
    Ok(())
}

fn validate_verification_checklist(profile: &Profile, scope: ValidationScope) -> Result<()> {
    for (index, item) in profile.verification.checklist.iter().enumerate() {
        let prefix = format!("verification.checklist[{index}]");
        require_nonempty(&format!("{prefix}.id"), &item.id)?;
        require_nonempty(&format!("{prefix}.label"), &item.label)?;
        require_allowed(
            &format!("{prefix}.status"),
            &item.status,
            &[
                "untested",
                "planned",
                "passed",
                "failed",
                "blocked",
                "not_applicable",
            ],
        )?;

        // "passed" is a claim that has to be checkable by someone who was not
        // there.
        if scope == ValidationScope::Authoring
            && item.status == "passed"
            && item.evidence.iter().all(|e| e.trim().is_empty())
        {
            bail!(
                "{prefix}.status is \"passed\" but {prefix}.evidence is empty — \
                 a passed check must cite evidence someone else can inspect \
                 (use \"untested\" until it can)"
            );
        }

        // Evidence under an ephemeral directory is gone when someone wants to
        // check it.
        for (evidence_index, entry) in item.evidence.iter().enumerate() {
            let trimmed = entry.trim();
            if trimmed.starts_with("/tmp/") || trimmed.starts_with("/var/folders/") {
                bail!(
                    "{prefix}.evidence[{evidence_index}] points into an ephemeral \
                     directory ({trimmed}) — store durable evidence instead"
                );
            }
        }
    }
    if scope == ValidationScope::Authoring {
        validate_support_level_is_backed_by_checklist(profile)?;
    }
    Ok(())
}

/// A profile's `runtime_lock` must describe the manifest it pins. The two are
/// compared again when an app is opened, so a mismatch here would have every
/// install of the profile refused with `runtime_lock_migration_required`.
///
/// Authoring scope only, and silent when the manifest cannot be found: an
/// installed snapshot is validated away from the repository.
fn validate_runtime_lock_matches_pinned_manifest(
    profile_dir: &Path,
    profile: &Profile,
) -> Result<()> {
    check_runtime_lock_against_manifest(profile_dir, "runtime_lock", &profile.runtime_lock)?;
    // Variants carry their own lock, compared the same way when one is
    // selected.
    for (index, variant) in profile.runtime_variants.iter().enumerate() {
        check_runtime_lock_against_manifest(
            profile_dir,
            &format!("runtime_variants[{index}].runtime_lock"),
            &variant.runtime_lock,
        )?;
    }
    Ok(())
}

fn check_runtime_lock_against_manifest(
    profile_dir: &Path,
    field_prefix: &str,
    runtime_lock: &serde_yaml::Value,
) -> Result<()> {
    let Some(vm_image) = runtime_lock
        .get("vm_image")
        .and_then(|value| value.as_str())
    else {
        return Ok(());
    };
    // From `profiles/<slug>/` to the repository root.
    let Some(repo_root) = profile_dir.parent().and_then(Path::parent) else {
        return Ok(());
    };
    let manifest_dir = repo_root.join("runtimes").join(vm_image);
    let Ok(entries) = std::fs::read_dir(&manifest_dir) else {
        return Ok(());
    };
    let mut manifest_path = None;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if name.starts_with("runtime-manifest") && name.ends_with(".json") {
            manifest_path = Some(path);
            break;
        }
    }
    let Some(manifest_path) = manifest_path else {
        return Ok(());
    };
    let Ok(text) = std::fs::read_to_string(&manifest_path) else {
        return Ok(());
    };
    let Ok(manifest) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Ok(());
    };

    let expect = |pointer: &str| -> Option<String> {
        manifest
            .pointer(pointer)
            .and_then(|v| v.as_str())
            .map(str::to_string)
    };
    let locked = |path: &[&str]| -> Option<String> {
        let mut node = runtime_lock.get(path[0])?;
        for key in &path[1..] {
            node = node.get(key)?;
        }
        node.as_str().map(str::to_string)
    };

    for (suffix, lock_path, manifest_pointer) in [
        (
            "translation.engine",
            &["translation", "engine"][..],
            "/translation/engine",
        ),
        (
            "translation.version",
            &["translation", "version"][..],
            "/translation/version",
        ),
        ("wine", &["wine"][..], "/wine/command"),
    ] {
        let label = format!("{field_prefix}.{suffix}");
        let (Some(actual), Some(expected)) = (locked(lock_path), expect(manifest_pointer)) else {
            continue;
        };
        if actual != expected {
            bail!(
                "{label} is \"{actual}\" but the manifest it pins ({vm_image}) says \
                 \"{expected}\" — the lock is compared against the manifest when an app \
                 opens, so a mismatch refuses every launch with \
                 runtime_lock_migration_required"
            );
        }
    }
    Ok(())
}

/// Capability ladder, weakest first. A profile claiming a rung claims every
/// rung below it too, so each one's checklist gates must hold.
///
/// `unknown`, `partial`, `blocked` and `deprecated` are not rungs: they bind
/// only the gates that name them.
const SUPPORT_LEVEL_LADDER: &[&str] = &["installable", "launchable", "usable_basic", "verified"];

fn support_level_rank(level: &str) -> Option<usize> {
    SUPPORT_LEVEL_LADDER.iter().position(|rung| *rung == level)
}

/// The checklist says what was verified and `support_level` what works for the
/// user, so the two have to agree.
fn validate_support_level_is_backed_by_checklist(profile: &Profile) -> Result<()> {
    let claimed = profile.support_level.trim();
    for (index, item) in profile.verification.checklist.iter().enumerate() {
        let Some(gated_level) = item.required_for.as_deref().map(str::trim) else {
            continue;
        };
        // A gate binds when the claimed level is the gated one, or sits above
        // it on the ladder (claiming `verified` also claims `launchable`).
        let binds = gated_level == claimed
            || match (support_level_rank(gated_level), support_level_rank(claimed)) {
                (Some(gate), Some(claim)) => claim >= gate,
                _ => false,
            };
        if !binds {
            continue;
        }
        if item.status != "passed" && item.status != "not_applicable" {
            bail!(
                "support_level is \"{claimed}\" but verification.checklist[{index}] \
                 (id \"{}\", required_for \"{gated_level}\") is \"{}\" — a profile may \
                 not advertise a capability its own checklist has not established \
                 (lower support_level, or verify the check and cite evidence)",
                item.id,
                item.status
            );
        }
    }
    Ok(())
}

fn validate_runtime_variants(profile: &Profile) -> Result<()> {
    for (index, variant) in profile.runtime_variants.iter().enumerate() {
        let prefix = format!("runtime_variants[{index}]");
        require_nonempty(&format!("{prefix}.id"), &variant.id)?;
        require_nonempty(&format!("{prefix}.label"), &variant.label)?;
        require_allowed(
            &format!("{prefix}.status"),
            &variant.status,
            &[
                "preferred",
                "supported",
                "experimental",
                "blocked",
                "deprecated",
            ],
        )?;
        if let Some(support_level) = variant.support_level.as_deref() {
            require_allowed(
                &format!("{prefix}.support_level"),
                support_level,
                &[
                    "unknown",
                    "installable",
                    "launchable",
                    "usable_basic",
                    "verified",
                    "partial",
                    "blocked",
                    "deprecated",
                ],
            )?;
        }
        if let Some(risk_level) = variant.risk_level.as_deref() {
            require_allowed(
                &format!("{prefix}.risk_level"),
                risk_level,
                &["low", "medium", "high", "experimental", "blocked"],
            )?;
        }
        require_runtime_lock_fields(&format!("{prefix}.runtime_lock"), &variant.runtime_lock)?;
    }
    Ok(())
}

fn validate_runtime_policy(profile: &Profile) -> Result<()> {
    require_allowed(
        "runtime_policy.mode",
        &profile.runtime_policy.mode,
        &["shared", "dedicated", "isolated"],
    )?;
    require_allowed(
        "runtime_policy.group",
        &profile.runtime_policy.group,
        &["general", "finance", "experimental", "custom"],
    )
}

fn require_runtime_lock_fields(prefix: &str, runtime_lock: &serde_yaml::Value) -> Result<()> {
    require_yaml_string(&format!("{prefix}.vm_image"), runtime_lock.get("vm_image"))?;
    require_yaml_string(&format!("{prefix}.wine"), runtime_lock.get("wine"))?;
    require_yaml_string(
        &format!("{prefix}.translation.engine"),
        runtime_lock
            .get("translation")
            .and_then(|value| value.get("engine")),
    )?;
    require_yaml_string(
        &format!("{prefix}.translation.version"),
        runtime_lock
            .get("translation")
            .and_then(|value| value.get("version")),
    )?;
    require_yaml_string(
        &format!("{prefix}.prefix_arch"),
        runtime_lock.get("prefix_arch"),
    )
}

fn require_nonempty(field: &str, value: &str) -> Result<()> {
    if value.trim().is_empty() {
        bail!("{field} is required");
    }
    Ok(())
}

fn require_yaml_string(field: &str, value: Option<&serde_yaml::Value>) -> Result<()> {
    match value.and_then(|value| value.as_str()) {
        Some(value) if !value.trim().is_empty() => Ok(()),
        _ => bail!("verified profiles require {field}"),
    }
}

fn require_allowed(field: &str, value: &str, allowed: &[&str]) -> Result<()> {
    if !allowed.contains(&value) {
        bail!("{field} must be one of: {}", allowed.join(", "));
    }
    Ok(())
}

fn default_trust_level() -> String {
    "local".to_string()
}

fn homepage(profile: &Profile) -> Option<String> {
    profile
        .app
        .get("homepage")
        .and_then(|value| value.as_str())
        .filter(|value| !value.trim().is_empty())
        .map(ToString::to_string)
}

fn installer_source(profile: &Profile) -> String {
    profile
        .app
        .get("installer")
        .and_then(|value| value.get("source"))
        .and_then(|value| value.as_str())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or("unknown")
        .to_string()
}

fn verification_checks(profile: &Profile) -> Vec<String> {
    profile.verification.checks.clone()
}

fn require_script(profile_dir: &Path, field: &str, script: &str) -> Result<()> {
    let script_path = profile_dir.join(script);
    if !script_path.is_file() {
        bail!("{field} points to missing file {}", script_path.display());
    }
    Ok(())
}

fn write_json(value: &serde_json::Value) -> Result<()> {
    serde_json::to_writer(std::io::stdout(), value)?;
    println!();
    Ok(())
}
