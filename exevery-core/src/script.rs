use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    error::Error as StdError,
    fmt,
    fs::{self, File},
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::Command,
};

use crate::{event, onboarding, profile};

pub(crate) const INSTALLER_CRASH_EXIT_CODE: i32 = 32;

#[derive(Debug, Clone)]
pub struct ScriptContext {
    pub instance_id: String,
    pub instance_dir: PathBuf,
    pub installer_path: Option<PathBuf>,
    pub verification: Option<onboarding::VerificationExecutionContext>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptRunResult {
    pub exit_code: i32,
    pub status: String,
}

#[derive(Debug, Clone)]
pub struct ScriptRunError {
    pub action: String,
    pub exit_code: i32,
}

impl fmt::Display for ScriptRunError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.action == "install" && self.exit_code == INSTALLER_CRASH_EXIT_CODE {
            return formatter.write_str(
                "A Windows process crashed while the installer was running. See logs/install.log.",
            );
        }
        write!(
            formatter,
            "{} script failed with exit code {}",
            self.action, self.exit_code
        )
    }
}

impl StdError for ScriptRunError {}

#[derive(Debug)]
pub struct ScriptCancelled;
impl fmt::Display for ScriptCancelled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("install cancelled; owner ACK and prefix cleanup verified")
    }
}
impl StdError for ScriptCancelled {}
#[derive(Debug)]
pub struct ScriptCleanupUnresolved(pub serde_json::Value);
impl fmt::Display for ScriptCleanupUnresolved {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "install cleanup unresolved: {}", self.0)
    }
}
impl StdError for ScriptCleanupUnresolved {}

pub fn run_action(
    action: &str,
    profile_dir: &Path,
    profile: &profile::Profile,
    ctx: &ScriptContext,
) -> Result<ScriptRunResult> {
    run_action_with_events(action, profile_dir, profile, ctx, true, true, false)
        .map(|result| result.result)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptCapturedRun {
    pub result: ScriptRunResult,
    pub stdout: String,
    pub stderr: String,
    pub log_path: String,
}

/// A profile validated locally runs in scratch directories instead of a managed
/// instance. Host-metal profiles still need the instance record and the
/// installer's owner.
pub fn run_local_validation_action(
    action: &str,
    profile_dir: &Path,
    profile: &profile::Profile,
    ctx: &ScriptContext,
) -> Result<ScriptCapturedRun> {
    run_action_with_events(action, profile_dir, profile, ctx, false, false, true)
}

fn run_action_with_events(
    action: &str,
    profile_dir: &Path,
    profile: &profile::Profile,
    ctx: &ScriptContext,
    emit_events: bool,
    fail_on_error: bool,
    local_validation: bool,
) -> Result<ScriptCapturedRun> {
    let Some(runs) = profile::runs(profile, profile_dir, action) else {
        bail!("profile {} has no {action} script", profile.slug);
    };
    let script_path = runs.path();
    if !script_path.is_file() {
        bail!("missing {action} script {}", script_path.display());
    }

    fs::create_dir_all(ctx.instance_dir.join("logs"))?;
    let log_relative = format!("logs/{action}.log");
    let log_path = ctx.instance_dir.join(&log_relative);
    let mut log = File::options()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&log_path)
        .with_context(|| format!("failed to create log {}", log_path.display()))?;

    if emit_events {
        event::emit(&event::Event::ActionStarted {
            action,
            instance_id: &ctx.instance_id,
        })?;
    }

    // What owns the session follows the selected backend, not the host OS or a
    // runtime that happens to be cached.
    let managed = !local_validation
        || profile
            .runtime_lock
            .get("vm_image")
            .and_then(|v| v.as_str())
            .is_some_and(|id| {
                id == crate::host_metal_policy::ARM64_FEX_RUNTIME_ID
                    || id == crate::host_metal_policy::FORMER_RUNTIME_ID
            });
    let record = if managed || ctx.instance_dir.join("instance.json").try_exists()? {
        Some(crate::instance::read_instance(&ctx.instance_dir)?)
    } else {
        None
    };
    let (host_runtime, host_installer) = if cfg!(target_os = "macos")
        && managed
        && let Some(record) = &record
    {
        (
            crate::instance::uses_host_metal_runtime(record, profile),
            crate::instance::uses_host_metal_installer(record, profile),
        )
    } else {
        (false, false)
    };
    let owned_install = host_installer
        && action == "install"
        && std::env::var("EXEVERY_ALLOW_STUB_RUNTIME").as_deref() != Ok("1");
    let host_metal = host_runtime || owned_install;
    let env_vars = script_env(ctx, host_metal, action, record.as_ref())?;
    if host_metal
        && matches!(action, "install" | "launch" | "verify" | "repair")
        && std::env::var("EXEVERY_ALLOW_STUB_RUNTIME").as_deref() != Ok("1")
        && let Some(rt_raw) = env_vars.get("EXEVERY_METAL_RUNTIME_DIR")
        && let Some(prefix_raw) = env_vars.get("EXEVERY_PREFIX_DIR")
    {
        let rt_path = Path::new(rt_raw);
        let prefix_dir = Path::new(prefix_raw);
        crate::runtime::validate_arm64_fex_runtime_dir(rt_path)?;
        crate::host_metal_policy::record_prefix_runtime_for(
            &crate::host_metal_policy::ARM64_FEX,
            prefix_dir,
        )?;
    } else if host_metal
        && matches!(action, "install" | "launch" | "verify" | "repair")
        && std::env::var("EXEVERY_ALLOW_STUB_RUNTIME").as_deref() != Ok("1")
        && env_vars.get("EXEVERY_HOST_ENGINE").map(String::as_str)
            == Some(crate::container::HOST_ENGINE_ARM64_FEX)
    {
        // Never run an app's scripts without its runtime.
        bail!(
            "{}",
            crate::host_metal_policy::ARM64_FEX
                .unavailable_message("not found in any runtime cache")
        );
    }

    let closed_modules = |prefix: &Path| {
        crate::edition::closed_modules_env(
            ctx.instance_dir
                .parent()
                .and_then(Path::parent)
                .unwrap_or(&ctx.instance_dir),
            prefix,
            record.as_ref().map(|record| &record.container_config),
        )
    };
    let workflow = owned_install && profile.slug == "raw-onboarding";
    let output = if owned_install {
        let prefix = Path::new(
            env_vars
                .get("EXEVERY_PREFIX_DIR")
                .context("install prefix")?,
        );
        // A new app's prefix starts from the .NET base when there is one.
        let seeded_prefix = match ctx.instance_dir.parent().and_then(Path::parent) {
            Some(data_dir) => match crate::dotnet::seed_prefix(data_dir, prefix) {
                Ok(seeded) => seeded,
                Err(error) => {
                    writeln!(log, "EXEVERY_DOTNET_SEED_FAILED {error:#}")?;
                    false
                }
            },
            None => false,
        };
        fs::create_dir_all(prefix)?;
        // An installer run into an app that already has a prefix can be
        // undone from this snapshot. It never fails the install.
        let _ = crate::snapshot::auto_snapshot_before_install(&ctx.instance_dir);
        let mut command = Command::new(crate::container::resolve_metal_runner_binary(None));
        match &runs {
            _ if workflow => {
                command
                    .arg("--owned-install-command")
                    .arg(std::env::current_exe()?)
                    .args(["profile", "run-workflow"]);
                if matches!(runs, profile::Runs::Recipe(_)) {
                    command.arg("--launcher");
                }
            }
            profile::Runs::Script(path) => {
                command
                    .arg("--owned-install-script")
                    .arg(path.canonicalize()?);
            }
            profile::Runs::Recipe(path) => {
                command
                    .arg("--owned-install-command")
                    .args(recipe_command(action, path, profile)?);
            }
        }
        // What a launch of this app would have, then what only a script knows.
        let mut installer_env = match (&record, env_vars.get("EXEVERY_METAL_RUNTIME_DIR")) {
            (Some(record), Some(runtime)) => crate::container::prepare_install_environment(
                prefix,
                &record.container_config,
                Some(Path::new(runtime)),
            )?,
            // No record or no runtime yet: the session still gets both.
            _ => crate::container::processor_env(record.as_ref().map(|r| &r.container_config))
                .into_iter()
                .map(|(name, value)| (name.to_string(), value))
                .collect(),
        };
        // Scripts read this one as a POSIX name, which is in `env_vars` or inherited.
        installer_env.remove("EXEVERY_WINDOWS_LOCALE");
        installer_env.extend(env_vars.clone());
        command.current_dir(profile_dir).envs(&installer_env).env(
            "EXEVERY_DOTNET_SEEDED_PREFIX",
            if seeded_prefix { "1" } else { "0" },
        );
        // The runner starts this install's wineserver from this environment,
        // before the script's own clients run. Both need the same sync mode: a
        // client that asks for msync fails on a server started without it.
        let sync_mode = record
            .as_ref()
            .map(|record| record.container_config.sync_mode)
            .unwrap_or_default();
        command.envs(crate::container::sync_mode_env(sync_mode));
        command.envs([closed_modules(prefix)]);
        let (status, cancelled) = crate::container::metal_instance_control::run_install_plan(
            &mut command,
            &ctx.instance_dir,
            prefix,
            &log,
            workflow,
        )
        .map_err(|error| {
            let mut diagnostic = crate::container::metal_instance_control::stop_diagnostic(&error);
            if diagnostic["reason"] == "server_start_failed"
                && fs::read_to_string(&log_path).is_ok_and(|log| {
                    log.lines().any(|line| {
                        line.starts_with("wineserver: mkdir /tmp/.wine-")
                            && line.ends_with(": No space left on device")
                    })
                })
            {
                diagnostic["reason"] = serde_json::json!("macos_startup_disk_full");
                diagnostic["os_error"] = serde_json::json!(libc::ENOSPC);
            }
            ScriptCleanupUnresolved(diagnostic)
        })?;
        if cancelled {
            writeln!(log, "EXEVERY_INSTALL_CANCELLED cleanup_resolved=1")?;
            if emit_events {
                event::emit(&event::Event::ActionFinished {
                    action,
                    status: "cancelled",
                    exit_code: 130,
                })?;
            }
            return Err(ScriptCancelled.into());
        }
        std::process::Output {
            status,
            stdout: fs::read(&log_path)?,
            stderr: Vec::new(),
        }
    } else {
        let words = match &runs {
            profile::Runs::Script(path) => vec!["sh".into(), path.clone().into_os_string()],
            profile::Runs::Recipe(path) => recipe_command(action, path, profile)?,
        };
        Command::new(&words[0])
            .args(&words[1..])
            .current_dir(profile_dir)
            .envs([closed_modules(Path::new(&env_vars["EXEVERY_PREFIX_DIR"]))])
            .envs(env_vars)
            .output()
            .with_context(|| format!("failed to run {action} script {}", script_path.display()))?
    };

    if !owned_install {
        log.write_all(&output.stdout)?;
        log.write_all(&output.stderr)?;
    }

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    if emit_events {
        for line in stdout.lines() {
            event::emit(&event::Event::Log {
                stream: "stdout",
                message: line,
            })?;
        }
        for line in stderr.lines() {
            event::emit(&event::Event::Log {
                stream: "stderr",
                message: line,
            })?;
        }

        event::emit(&event::Event::Artifact {
            kind: "log",
            path: &log_relative,
        })?;
    }

    // A crash signal can explain a failed workflow. It must never overturn
    // a completed one, since the installer may have handled a child failure.
    let exit_code = if workflow && !output.status.success() && custom_installer_crashed(&stdout) {
        INSTALLER_CRASH_EXIT_CODE
    } else {
        output.status.code().unwrap_or(1)
    };
    let status = if exit_code == 0 { "success" } else { "failure" };
    if emit_events {
        event::emit(&event::Event::ActionFinished {
            action,
            status,
            exit_code,
        })?;
    }

    let captured = ScriptCapturedRun {
        result: ScriptRunResult {
            exit_code,
            status: status.to_string(),
        },
        stdout,
        stderr,
        log_path: log_relative,
    };
    if exit_code == 0 || !fail_on_error {
        Ok(captured)
    } else {
        Err(ScriptRunError {
            action: action.to_string(),
            exit_code,
        }
        .into())
    }
}

/// This program again, for one action of a recipe: an installation runs under the
/// runner, which owns every process of it.
fn recipe_command(
    action: &str,
    recipe: &Path,
    profile: &profile::Profile,
) -> Result<Vec<std::ffi::OsString>> {
    Ok(vec![
        std::env::current_exe()?.into(),
        "profile".into(),
        "run-recipe".into(),
        action.into(),
        recipe.canonicalize()?.into(),
        "--slug".into(),
        profile.slug.clone().into(),
    ])
}

fn custom_installer_crashed(log: &str) -> bool {
    // The bootstrap can emit unrelated errors. Only the part after wineboot
    // completed is the installer's own.
    let installer_log = log
        .split_once("EXEVERY_INSTALL stage=bootstrap result=completed\n")
        .map_or(log, |(_, installer_log)| installer_log);
    crate::crash_signals::detect_crash_signals(installer_log).crashed()
}

fn script_env(
    ctx: &ScriptContext,
    host_metal: bool,
    action: &str,
    record: Option<&crate::instance::InstanceRecord>,
) -> Result<BTreeMap<String, String>> {
    let mut env = BTreeMap::new();
    if let Ok(runtime) = std::env::var("EXEVERY_METAL_RUNTIME_DIR") {
        env.insert("EXEVERY_METAL_RUNTIME_DIR".into(), runtime);
    }
    env.insert("EXEVERY_INSTANCE_ID".into(), ctx.instance_id.clone());
    env.insert(
        "EXEVERY_INSTANCE_DIR".into(),
        ctx.instance_dir.to_string_lossy().to_string(),
    );
    // Only a scratch validation without an installed app uses the stub prefix.
    let arm64_fex = record.is_some();
    let resolved_prefix = match record {
        Some(record) => {
            anyhow::ensure!(
                record.instance_id == ctx.instance_id,
                "instance id mismatch"
            );
            crate::container::resolve_container_prefix_dir(&ctx.instance_dir, record)?
        }
        None => ctx.instance_dir.join("prefix"),
    };
    if host_metal
        && matches!(action, "install" | "repair")
        && !std::env::var("EXEVERY_WINDOWS_LOCALE").is_ok_and(|locale| !locale.trim().is_empty())
        && let Some(record) = &record
    {
        // A Finder-launched shell can lack LANG. Use the same locale as the
        // container so installers that accept a language can start directly.
        let locale = crate::container::resolve_container_windows_locale(
            &resolved_prefix,
            &record.container_config,
            &[],
        );
        env.insert("EXEVERY_WINDOWS_LOCALE".into(), locale.posix_lang.into());
    }
    if arm64_fex {
        // An inherited EXEVERY_METAL_RUNTIME_DIR is not trusted; this app runs
        // on the ARM64 engine's own verified bundle, or on none.
        env.remove("EXEVERY_METAL_RUNTIME_DIR");
        env.insert(
            "EXEVERY_HOST_ENGINE".into(),
            crate::container::HOST_ENGINE_ARM64_FEX.into(),
        );
        if host_metal && std::env::var("EXEVERY_ALLOW_STUB_RUNTIME").as_deref() != Ok("1") {
            if let Some(data_dir) = ctx.instance_dir.parent().and_then(|p| p.parent()) {
                if let Ok(dir) = crate::runtime::select_arm64_fex_runtime(data_dir) {
                    env.insert(
                        "EXEVERY_METAL_RUNTIME_DIR".into(),
                        dir.to_string_lossy().to_string(),
                    );
                    env.insert(
                        "EXEVERY_HOST_WINE_BIN".into(),
                        dir.join("wine/bin/wine").to_string_lossy().to_string(),
                    );
                }
            }
        }
    }
    env.insert(
        "EXEVERY_PREFIX_DIR".into(),
        resolved_prefix.to_string_lossy().to_string(),
    );
    for (name, dir) in [
        ("EXEVERY_LOGS_DIR", "logs"),
        ("EXEVERY_CACHE_DIR", "cache"),
        ("EXEVERY_SHARED_DIR", "shared"),
        ("EXEVERY_TMP_DIR", "tmp"),
        ("EXEVERY_INSTALLERS_DIR", "installers"),
        ("EXEVERY_BACKUPS_DIR", "backups"),
    ] {
        env.insert(
            name.to_string(),
            ctx.instance_dir.join(dir).to_string_lossy().to_string(),
        );
    }
    if let Some(installer_path) = &ctx.installer_path {
        env.insert(
            "EXEVERY_INSTALLER_PATH".into(),
            installer_path.to_string_lossy().to_string(),
        );
    }
    if let Some(verification) = &ctx.verification {
        env.insert(
            "EXEVERY_VERIFICATION_REGISTRATION_ID".into(),
            verification.registration_id.clone(),
        );
        env.insert(
            "EXEVERY_VERIFICATION_TARGET_PATH".into(),
            verification.registration_path.clone(),
        );
    }
    Ok(env)
}
