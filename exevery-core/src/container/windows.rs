//! A running app's windows and tray icons, and acting on them.
//!
//! The runtime's window helper (`lib/exevery/aarch64-windows/exevery-wm.exe`)
//! runs inside the app's own Wine session, handed over by
//! `exevery-metal-runner --window-helper` as a URI is by `--forward-uri`. It
//! sees every top-level window there, including a main window a program hid
//! when it went to its tray icon, and the tray icons explorer recorded.
//! Nothing here starts a session: an app that is not running has no windows.

use super::*;

/// What one helper run answered.
enum HelperRun {
    Done(Vec<u8>, Option<String>),
    NotFound,
    NotRunning,
    /// The runtime does not have the helper.
    Unsupported,
    Failed,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WindowGuard {
    session_revision: String,
    pid: u32,
    exe: String,
    class: String,
}

impl WindowGuard {
    fn matches(&self, hwnd: &str, listing: &serde_json::Value, revision: Option<&str>) -> bool {
        if self.pid == 0
            || self.session_revision.is_empty()
            || revision != Some(&self.session_revision)
        {
            return false;
        }
        let Some(windows) = listing["windows"].as_array() else {
            return false;
        };
        let mut matches = windows.iter().filter(|w| w["hwnd"].as_str() == Some(hwnd));
        let Some(window) = matches.next() else {
            return false;
        };
        matches.next().is_none()
            && window["pid"].as_u64() == Some(u64::from(self.pid))
            && window["exe"].as_str() == Some(&self.exe)
            && window["class"].as_str() == Some(&self.class)
    }
}

fn run_window_helper(
    data_dir: &Path,
    instance_id: &str,
    helper_args: &[String],
    reviewed: Option<(&str, &WindowGuard)>,
    task_session: Option<&str>,
    runner_override: Option<&Path>,
    runtime_dir_override: Option<&Path>,
) -> Result<HelperRun> {
    crate::instance::validate_instance_id_shape(instance_id)?;
    let inst_dir = instance_dir(data_dir, instance_id);
    let record = crate::instance::read_instance(&inst_dir)?;
    let prefix = resolve_container_prefix_dir(&inst_dir, &record)?;
    if !is_host_metal_prefix_running(&prefix) {
        return Ok(HelperRun::NotRunning);
    }
    // Finding an activated bundle can involve disk I/O. Do this outside the
    // session lock so shutdown does not have to wait for runtime discovery.
    let runtime = runtime_dir_override
        .map(Path::to_path_buf)
        .or_else(|| crate::runtime::resolve_ready_host_metal_runtime_dir(data_dir));
    let runner = resolve_metal_runner_binary(runner_override);
    // The running check alone is racy: a stop between the check and
    // connecting can cause Wine to start a replacement server.
    let Some(_session) = metal_instance_control::try_session_read_lock(&inst_dir)? else {
        return Ok(HelperRun::NotRunning);
    };
    if !is_host_metal_prefix_running(&prefix) {
        return Ok(HelperRun::NotRunning);
    }
    let revision = super::session::session_revision(&inst_dir)?;
    if task_session.is_some() && task_session != revision.as_deref() {
        return Ok(HelperRun::NotFound);
    }
    let run = |args: &[String]| {
        let mut cmd = Command::new(&runner);
        cmd.arg("--window-helper")
            .args(args)
            .env("WINEPREFIX", &prefix)
            // A client must use the running server's sync mode to join it.
            .envs(sync_mode_env(record.container_config.sync_mode))
            .envs([crate::edition::closed_modules_env(
                data_dir,
                &prefix,
                Some(&record.container_config),
            )])
            .stdin(Stdio::null());
        if let Some(rt) = &runtime {
            cmd.env("EXEVERY_METAL_RUNTIME_DIR", rt);
        }
        cmd.output()
            .with_context(|| format!("failed to run {runner} --window-helper"))
    };
    // Keep the same session lock for both calls. HWNDs can be recycled by
    // other processes even when the environment is still running.
    if let Some((hwnd, guard)) = reviewed {
        let fresh = run(&["list".to_string()])?;
        if !fresh.status.success()
            || !helper_json(&fresh.stdout)
                .is_some_and(|listing| guard.matches(hwnd, &listing, revision.as_deref()))
        {
            return Ok(HelperRun::NotFound);
        }
    }
    let output = run(helper_args)?;
    Ok(match output.status.code() {
        Some(0) => HelperRun::Done(output.stdout, revision),
        Some(2) if output.stderr.is_empty() => HelperRun::NotFound,
        Some(3) => HelperRun::NotRunning,
        Some(4) => HelperRun::Unsupported,
        _ => HelperRun::Failed,
    })
}

/// The helper's JSON line from its output.
fn helper_json(stdout: &[u8]) -> Option<serde_json::Value> {
    String::from_utf8_lossy(stdout)
        .lines()
        .rev()
        .find(|l| l.trim_start().starts_with('{'))
        .and_then(|l| serde_json::from_str(l).ok())
}

pub fn cmd_container_windows(
    data_dir: &Path,
    instance_id: &str,
    runner_override: Option<&Path>,
    runtime_dir_override: Option<&Path>,
) -> Result<()> {
    let run = run_window_helper(
        data_dir,
        instance_id,
        &["list".to_string()],
        None,
        None,
        runner_override,
        runtime_dir_override,
    )?;
    let session_revision = match &run {
        HelperRun::Done(_, revision) => revision.clone(),
        _ => None,
    };
    let (status, listing) = match run {
        HelperRun::Done(stdout, _) => match helper_json(&stdout) {
            Some(listing) => ("running", listing),
            None => ("failed", json!({})),
        },
        HelperRun::NotRunning | HelperRun::NotFound => ("not_running", json!({})),
        HelperRun::Unsupported => ("unsupported", json!({})),
        HelperRun::Failed => ("failed", json!({})),
    };
    write_json(&json!({
        "ok": status == "running" || status == "not_running",
        "status": status,
        "instance_id": instance_id,
        "session_revision": session_revision,
        "can_recover": listing.get("can_recover").and_then(|v| v.as_bool()).unwrap_or(false),
        "windows": without_hidden_twins(listing.get("windows").cloned().unwrap_or_else(|| json!([]))),
        "tray": listing.get("tray").cloned().unwrap_or_else(|| json!([])),
    }))
}

/// The listing without a hidden window whose process also shows a window of
/// the same title: a wrapper such as cnc-ddraw draws into a window of its own
/// and hides the game's, which the list would otherwise show twice.
fn without_hidden_twins(windows: serde_json::Value) -> serde_json::Value {
    let Some(list) = windows.as_array() else {
        return windows;
    };
    let shown: Vec<(u64, &str)> = list
        .iter()
        .filter(|w| w["visible"].as_bool() == Some(true))
        .map(|w| {
            (
                w["pid"].as_u64().unwrap_or(0),
                w["title"].as_str().unwrap_or(""),
            )
        })
        .collect();
    serde_json::Value::Array(
        list.iter()
            .filter(|w| {
                w["visible"].as_bool() == Some(true)
                    || !shown.contains(&(
                        w["pid"].as_u64().unwrap_or(0),
                        w["title"].as_str().unwrap_or(""),
                    ))
            })
            .cloned()
            .collect(),
    )
}

/// The helper arguments for a target and action, or why they are refused.
/// A target is `window:<hwnd>` or `tray:<owner>:<id>`, with the window
/// handles in hexadecimal as `container windows` reports them.
pub(crate) fn window_action_args(target: &str, action: &str) -> Result<Vec<String>> {
    let is_hex =
        |s: &str| !s.is_empty() && s.len() <= 16 && s.chars().all(|c| c.is_ascii_hexdigit());
    if let Some(hwnd) = target.strip_prefix("window:") {
        anyhow::ensure!(is_hex(hwnd), "invalid window handle {hwnd:?}");
        anyhow::ensure!(
            matches!(
                action,
                "focus"
                    | "recover"
                    | "minimize"
                    | "maximize"
                    | "restore"
                    | "show"
                    | "close"
                    | "zoom-100"
                    | "zoom-150"
                    | "zoom-200"
            ),
            "unsupported window action {action:?}"
        );
        return Ok(vec![
            "act".into(),
            "window".into(),
            hwnd.into(),
            action.into(),
        ]);
    }
    if let Some(rest) = target.strip_prefix("tray:") {
        let (owner, id) = rest.split_once(':').ok_or_else(|| {
            anyhow::anyhow!("invalid tray target {target:?}; expected tray:<owner>:<id>")
        })?;
        anyhow::ensure!(is_hex(owner), "invalid tray owner {owner:?}");
        let id: u32 = id
            .parse()
            .map_err(|_| anyhow::anyhow!("invalid tray icon id {id:?}"))?;
        anyhow::ensure!(
            matches!(action, "left" | "right" | "double"),
            "unsupported tray click {action:?}; expected left, right or double"
        );
        return Ok(vec![
            "act".into(),
            "tray".into(),
            owner.into(),
            id.to_string(),
            action.into(),
        ]);
    }
    bail!("invalid target {target:?}; expected window:<hwnd> or tray:<owner>:<id>")
}

pub fn cmd_container_window_act(
    data_dir: &Path,
    instance_id: &str,
    target: &str,
    action: &str,
    window_guard: Option<&str>,
    runner_override: Option<&Path>,
    runtime_dir_override: Option<&Path>,
) -> Result<()> {
    let args = window_action_args(target, action)?;
    let guard: Option<WindowGuard> = window_guard.map(serde_json::from_str).transpose()?;
    let reviewed = match (target.strip_prefix("window:"), guard.as_ref()) {
        (Some(hwnd), Some(guard)) => Some((hwnd, guard)),
        (None, None) => None,
        _ => bail!("A window action requires its listed owner and session"),
    };
    let status = match run_window_helper(
        data_dir,
        instance_id,
        &args,
        reviewed,
        None,
        runner_override,
        runtime_dir_override,
    )? {
        HelperRun::Done(_, _) => "done",
        HelperRun::NotFound => "not_found",
        HelperRun::NotRunning => "not_running",
        HelperRun::Unsupported => "unsupported",
        HelperRun::Failed => "failed",
    };
    write_json(&json!({
        "ok": status == "done",
        "status": status,
        "instance_id": instance_id,
        "target": target,
        "action": action,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskOperation {
    session_revision: String,
    action: String,
    pid: u32,
    name: String,
    started: String,
}

pub fn cmd_container_tasks(
    data_dir: &Path,
    instance_id: &str,
    operation: Option<&str>,
    runner_override: Option<&Path>,
    runtime_dir_override: Option<&Path>,
) -> Result<()> {
    let op = operation
        .map(serde_json::from_str::<TaskOperation>)
        .transpose()?;
    let (args, session) = if let Some(task) = op {
        anyhow::ensure!(
            matches!(task.action.as_str(), "end-task" | "stop-service")
                && task.pid != 0
                && task.started.len() == 16
                && u64::from_str_radix(&task.started, 16).is_ok_and(|time| time > 0)
                && !task.name.is_empty()
                && task.name.len() <= 1024
                && !task.name.contains(['/', '\\', '"'])
                && !task.name.chars().any(char::is_control)
                && task.session_revision.len() == 64
                && task.session_revision.bytes().all(|c| c.is_ascii_hexdigit()),
            "invalid Windows task"
        );
        (
            vec![task.action, task.pid.to_string(), task.started, task.name],
            Some(task.session_revision),
        )
    } else {
        (vec!["tasks".to_owned()], None)
    };
    let result = run_window_helper(
        data_dir,
        instance_id,
        &args,
        None,
        session.as_deref(),
        runner_override,
        runtime_dir_override,
    )?;
    let status = match result {
        HelperRun::Done(_, _) if session.is_some() => "done",
        HelperRun::Done(stdout, revision) => {
            if let Some(body) = helper_json(&stdout)
                && body["processes"].is_array()
                && body["services"].is_array()
            {
                return write_json(&json!({
                    "ok": true, "status": "running", "instance_id": instance_id,
                    "session_revision": revision, "processes": body["processes"],
                    "services": body["services"], "services_available": body["services_available"],
                }));
            }
            "failed"
        }
        HelperRun::NotRunning => "not_running",
        HelperRun::Unsupported => "unsupported",
        HelperRun::NotFound => "not_found",
        HelperRun::Failed => "failed",
    };
    write_json(&json!({"ok": status == "done", "status": status, "instance_id": instance_id}))
}
