use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::json;
use std::{fs, path::Path};

use crate::{catalog, profile, script};

#[derive(Debug, Clone, Serialize)]
struct LiveValidationActionResult {
    action: String,
    status: String,
    exit_code: i32,
    log_path: String,
}

pub fn cmd_validate_live(
    profiles_dir: &Path,
    slug: &str,
    evidence_dir: &Path,
    instance_id: Option<&str>,
    installer: Option<&Path>,
    dry_run: bool,
) -> Result<()> {
    let package = catalog::find_profile(profiles_dir, slug)?;
    fs::create_dir_all(evidence_dir)
        .with_context(|| format!("failed to create evidence dir {}", evidence_dir.display()))?;
    let instance_id = instance_id
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("{}.validation", package.profile.slug));

    let actions = planned_actions(&package.profile);
    let mut results = Vec::new();
    let mode = if dry_run { "dry_run" } else { "local_script" };

    if !dry_run {
        let instance_dir = evidence_dir.join("instance").join(&instance_id);
        create_validation_instance_dirs(&instance_dir)?;
        let ctx = script::ScriptContext {
            instance_id: instance_id.clone(),
            instance_dir: instance_dir.clone(),
            installer_path: installer.map(|path| path.to_path_buf()),
            verification: None,
        };
        for action in &actions {
            let run = script::run_local_validation_action(
                action,
                Path::new(&package.dir),
                &package.profile,
                &ctx,
            )?;
            results.push(LiveValidationActionResult {
                action: action.clone(),
                status: run.result.status,
                exit_code: run.result.exit_code,
                log_path: instance_dir
                    .join(run.log_path)
                    .to_string_lossy()
                    .to_string(),
            });
        }
    }

    let summary = json!({
        "mode": mode,
        "profile": {
            "slug": package.profile.slug,
            "display_name": package.profile.display_name,
            "support_level": package.profile.support_level,
            "risk_level": package.profile.risk_level,
        },
        "instance_id": instance_id,
        "evidence_dir": evidence_dir.to_string_lossy(),
        "planned_actions": actions,
        "actions": results,
        "dependencies": package.profile.dependencies,
        "verification": package.profile.verification,
        "runtime_lock": package.profile.runtime_lock,
        "runtime_variants": package.profile.runtime_variants,
    });
    let summary_path = evidence_dir.join("summary.json");
    fs::write(
        &summary_path,
        serde_json::to_string_pretty(&summary)? + "\n",
    )
    .with_context(|| format!("failed to write {}", summary_path.display()))?;
    serde_json::to_writer(std::io::stdout(), &summary)?;
    println!();
    Ok(())
}

fn planned_actions(profile: &profile::Profile) -> Vec<String> {
    ["install", "launch", "verify"]
        .into_iter()
        .filter(|action| profile::runs(profile, Path::new(""), action).is_some())
        .map(ToString::to_string)
        .collect()
}

fn create_validation_instance_dirs(instance_dir: &Path) -> Result<()> {
    for dir in [
        "prefix",
        "logs",
        "cache",
        "shared",
        "tmp",
        "installers",
        "backups",
    ] {
        fs::create_dir_all(instance_dir.join(dir)).with_context(|| {
            format!(
                "failed to create validation instance dir {}",
                instance_dir.join(dir).display()
            )
        })?;
    }
    Ok(())
}
