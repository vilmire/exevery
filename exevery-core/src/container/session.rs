use super::*;

/// The scheme of a URI, lowercased, if it is a plain URL scheme.
pub(super) fn uri_scheme(uri: &str) -> Option<String> {
    let (scheme, rest) = uri.trim().split_once(':')?;
    let ok = !rest.is_empty()
        && scheme.len() >= 2
        && scheme
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    ok.then(|| scheme.to_ascii_lowercase())
}

/// Whether the prefix's registry names a program to open `scheme:` URIs,
/// the way the app's installer registered it (`HKCR\<scheme>\shell\open\command`).
pub(super) fn prefix_handles_uri_scheme(prefix_dir: &Path, scheme: &str) -> bool {
    let key = format!("[software\\\\classes\\\\{scheme}\\\\shell\\\\open\\\\command]");
    ["system.reg", "user.reg"].iter().any(|hive| {
        fs::read(prefix_dir.join(hive))
            .map(|bytes| {
                String::from_utf8_lossy(&bytes)
                    .to_ascii_lowercase()
                    .contains(&key)
            })
            .unwrap_or(false)
    })
}

/// The program a prefix's registry runs for `scheme:` links, as a lowercase
/// file name (`battle.net.exe`), from the key's default value
/// (`"C:\\...\\Battle.net.exe" --uri="%1"`).
pub(super) fn uri_handler_program(prefix_dir: &Path, scheme: &str) -> Option<String> {
    let program = uri_handler_path(prefix_dir, scheme)?;
    let name = program
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    (!name.is_empty()).then_some(name)
}

/// The Windows path of the program a prefix's registry runs for `scheme:`
/// links (`C:\\Program Files (x86)\\…\\Starter.exe`), as the key's default
/// value names it.
pub(super) fn uri_handler_path(prefix_dir: &Path, scheme: &str) -> Option<String> {
    ["system.reg", "user.reg"]
        .into_iter()
        .find_map(|hive| uri_handler_in_hive(&prefix_dir.join(hive), scheme))
}

pub(super) fn uri_handler_in_hive(hive: &Path, scheme: &str) -> Option<String> {
    let command = uri_handler_command_in_hive(hive, scheme)?;
    let program = match command.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or(""),
        // Unquoted, as some installers write it even with spaces in the
        // path: up to the first ".exe".
        None => match command.to_ascii_lowercase().find(".exe") {
            Some(end) => &command[..end + 4],
            None => command.split_whitespace().next().unwrap_or(""),
        },
    };
    (!program.is_empty()).then(|| program.to_string())
}

/// The whole command line a hive's `<scheme>\shell\open\command` key holds
/// (`"C:\...\Launcher.exe" %1`), unescaped.
fn uri_handler_command_in_hive(hive: &Path, scheme: &str) -> Option<String> {
    let key = format!("[software\\\\classes\\\\{scheme}\\\\shell\\\\open\\\\command]");
    let bytes = fs::read(hive).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let mut in_key = false;
    for line in text.lines() {
        if line.starts_with('[') {
            in_key = line.to_ascii_lowercase().starts_with(&key);
            continue;
        }
        let Some(value) = line
            .strip_prefix("@=\"")
            .or_else(|| line.strip_prefix("@=str(2):\""))
            .filter(|_| in_key)
        else {
            continue;
        };
        // Registry escaping: \" is a quote, \\ a backslash.
        let command = value.replace("\\\"", "\"").replace("\\\\", "\\");
        let command = command.trim_end_matches('"').trim().to_string();
        return (!command.is_empty()).then_some(command);
    }
    None
}

/// The program and arguments that open `uri` when its scheme's handler is
/// registered for the user only (`HKCU\Software\Classes`, the prefix's
/// user.reg) and not machine-wide. Wine's `start` looks a scheme up in
/// HKEY_CLASSES_ROOT, which in Wine is the machine's classes alone, so it
/// finds no handler for such a link and fails (`SE_ERR_NOASSOC`) where Windows
/// would merge the user's classes in. Per-user installs register this way:
/// the current Epic Games launcher does. `None` when the machine hive has the
/// handler (`start` finds it) or no hive does.
pub(super) fn user_only_uri_handler(prefix_dir: &Path, uri: &str) -> Option<Vec<String>> {
    let scheme = uri_scheme(uri)?;
    if uri_handler_command_in_hive(&prefix_dir.join("system.reg"), &scheme).is_some() {
        return None;
    }
    let command = uri_handler_command_in_hive(&prefix_dir.join("user.reg"), &scheme)?;
    let mut words = split_windows_command_line(&command);
    if words.is_empty() {
        return None;
    }
    let mut placed = false;
    for word in words.iter_mut().skip(1) {
        if word.contains("%1") || word.contains("%L") || word.contains("%l") {
            *word = word
                .replace("%1", uri)
                .replace("%L", uri)
                .replace("%l", uri);
            placed = true;
        }
    }
    if !placed {
        words.push(uri.to_string());
    }
    Some(words)
}

/// Splits a command line the way a Windows program's argv sees it, closely
/// enough for registry handler commands: whitespace separates words, double
/// quotes group them and are dropped.
fn split_windows_command_line(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut started = false;
    for c in command.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            c if c.is_whitespace() && !quoted => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            c => {
                word.push(c);
                started = true;
            }
        }
    }
    if started {
        words.push(word);
    }
    words
}

/// Seconds the oldest process running `program` (a Windows file name) has
/// been up, from the Wine command lines `ps` shows (`C:\...\Battle.net.exe …`).
pub(super) fn windows_program_uptime(program: &str) -> Option<u64> {
    let output = Command::new("/bin/ps")
        .args(["-axo", "etime=,command="])
        .output()
        .ok()?;
    let parse_etime = |t: &str| -> Option<u64> {
        let (days, rest) = match t.split_once('-') {
            Some((d, r)) => (d.parse::<u64>().ok()?, r),
            None => (0, t),
        };
        let mut secs = 0u64;
        for part in rest.split(':') {
            secs = secs * 60 + part.parse::<u64>().ok()?;
        }
        Some(days * 86_400 + secs)
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            let line = line.trim_start();
            let (etime, command) = line.split_once(' ')?;
            let command = command.trim_start();
            // Wine shows a Windows process by its Windows path; a host
            // process merely passing that path as an argument (the runner,
            // `start.exe /exec …`) is not it.
            let b = command.as_bytes();
            if !(b.len() > 3
                && b[0].is_ascii_alphabetic()
                && b[1] == b':'
                && matches!(b[2], b'\\' | b'/'))
            {
                return None;
            }
            let lower = command.to_ascii_lowercase();
            let exe_end = lower.find(".exe")? + 4;
            let exe = &lower[..exe_end];
            let name = exe.rsplit(['\\', '/']).next()?;
            // The launcher itself, not one of its CEF helper processes.
            (name == program && !lower.contains(" --type=")).then(|| parse_etime(etime))?
        })
        .max()
}

/// A persistent launcher needs to be up before forwarding a link to it.
/// Otherwise its URI handler can win the single-instance race against launch.
pub(super) const URI_HANDLER_SETTLE_SECS: u64 = 5;

fn uri_handler_ready(prefix_dir: &Path, scheme: &str, prefix_running: bool) -> bool {
    if !prefix_running {
        return false;
    }
    uri_handler_program(prefix_dir, scheme).is_some_and(|program| {
        // A short-lived browser callback handler starts when the URI arrives.
        // Reuse the running environment even if that helper isn't open yet.
        if is_store_launcher_handler(&program) {
            windows_program_uptime(&program).is_some_and(|up| up >= URI_HANDLER_SETTLE_SECS)
        } else {
            true
        }
    })
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub(super) struct UriTarget {
    instance_id: String,
    display_name: String,
    running: bool,
}

/// Environments whose apps registered `scheme`, running ones first.
pub(super) fn uri_targets(data_dir: &Path, scheme: &str) -> Vec<(UriTarget, PathBuf, SyncMode)> {
    let mut targets = Vec::new();
    let Ok(entries) = fs::read_dir(data_dir.join("instances")) else {
        return targets;
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    for inst_dir in dirs {
        let Ok(record) = read_instance(&inst_dir) else {
            continue;
        };
        let Ok(prefix) = resolve_container_prefix_dir(&inst_dir, &record) else {
            continue;
        };
        if !prefix_handles_uri_scheme(&prefix, scheme) {
            continue;
        }
        let running = uri_handler_ready(&prefix, scheme, is_host_metal_prefix_running(&prefix));
        targets.push((
            UriTarget {
                instance_id: record.instance_id.clone(),
                display_name: record.display_name.clone(),
                running,
            },
            prefix,
            record.container_config.sync_mode,
        ));
    }
    targets.sort_by_key(|(t, _, _)| !t.running);
    targets
}

/// The shader caches a launch writes (`write_dxmt_config_and_caches`).
pub(super) fn shader_cache_dirs(prefix_dir: &Path) -> [PathBuf; 2] {
    let cache = prefix_dir.join(".exevery-runtime-links").join("cache");
    [cache.join("shaders"), cache.join("pipelines")]
}

pub(super) fn tree_bytes(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => tree_bytes(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

/// Reports, or with `clear` empties, an app's shader caches. A game rebuilds
/// them as it plays, so clearing costs some stutter the next time; it is for a
/// cache that grew large or went bad. Never while the app runs.
pub fn cmd_container_shader_cache(data_dir: &Path, instance_id: &str, clear: bool) -> Result<()> {
    crate::instance::validate_instance_id_shape(instance_id)?;
    let inst_dir = instance_dir(data_dir, instance_id);
    let record = read_instance(&inst_dir)?;
    let prefix_dir = resolve_container_prefix_dir(&inst_dir, &record)?;
    let dirs = shader_cache_dirs(&prefix_dir);
    let before: u64 = dirs.iter().map(|d| tree_bytes(d)).sum();
    if clear {
        let control = inst_dir.join(".metal-owned-control");
        if control.is_dir() && !control.join("result").is_file() {
            bail!("the app is running; close it before clearing its shader cache");
        }
        for dir in &dirs {
            if dir.is_dir() {
                fs::remove_dir_all(dir)
                    .with_context(|| format!("failed to clear {}", dir.display()))?;
                fs::create_dir_all(dir)?;
            }
        }
    }
    let after: u64 = dirs.iter().map(|d| tree_bytes(d)).sum();
    write_json(&json!({
        "ok": true,
        "instance_id": instance_id,
        "bytes": after,
        "cleared_bytes": before.saturating_sub(after),
    }))
}

/// A session that ends within this long of Wine being ready closed "right
/// after starting".
pub(super) const QUICK_EXIT_SECS: u64 = 20;
/// Only the end of the log is read for crash evidence: launchers' helper
/// processes crash and restart while the app keeps working, and an early,
/// survived crash is no reason to tell the user the app died.
pub(super) const LAST_EXIT_LOG_TAIL_BYTES: u64 = 48 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LastExitVerdict {
    Running,
    StoppedByUser,
    Exited,
    Crashed,
    ExitedQuickly,
    FailedToStart,
}

/// What a launch log says about how the session ended. `wine_ready` comes from
/// the start of the log: the line is written once, so the end of a long log
/// does not have it.
pub fn classify_last_exit(
    log_tail: &str,
    wine_ready: bool,
    running: bool,
    stop_requested: bool,
    duration_secs: u64,
) -> (LastExitVerdict, Vec<String>) {
    if running {
        return (LastExitVerdict::Running, Vec::new());
    }
    if stop_requested {
        return (LastExitVerdict::StoppedByUser, Vec::new());
    }
    let signals = crate::crash_signals::detect_crash_signals(log_tail);
    if signals.crashed() {
        return (LastExitVerdict::Crashed, signals.unhandled_exception_codes);
    }
    if !wine_ready {
        return (LastExitVerdict::FailedToStart, Vec::new());
    }
    if duration_secs < QUICK_EXIT_SECS {
        return (LastExitVerdict::ExitedQuickly, Vec::new());
    }
    (LastExitVerdict::Exited, Vec::new())
}

/// Whether the start of a launch log says that Wine came up.
fn log_reached_wine(log: &Path) -> bool {
    use std::io::Read;
    let mut head = Vec::new();
    fs::File::open(log)
        .and_then(|file| file.take(512 * 1024).read_to_end(&mut head))
        .is_ok()
        && String::from_utf8_lossy(&head).contains("EXEVERY_WINE_READY")
}

/// The memory guard's marker is looked for further back than crash evidence:
/// a launcher goes on logging after one of its games was stopped.
pub(super) const MEMORY_GUARD_LOG_TAIL_BYTES: u64 = 512 * 1024;

/// A process the runner's memory guard stopped (`MemoryGuard.swift`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MemoryGuardStop {
    pub process_name: String,
    pub reason: String,
    pub footprint_mb: u64,
    pub at_unix: u64,
}

/// The newest memory-guard stop a launch log records, if any. Lines without a
/// time, which older versions wrote, are left out: the UI could not tell one
/// from the next.
pub fn last_memory_guard_stop(log_tail: &str) -> Option<MemoryGuardStop> {
    log_tail.lines().rev().find_map(|line| {
        let rest = line
            .split_once("EXEVERY_METAL_MEMORY_GUARD stopped ")
            .map(|(_, rest)| rest)?;
        let process_name = rest
            .split_once("name=\"")
            .and_then(|(_, tail)| tail.split_once('"'))
            .map(|(name, _)| name.to_string())?;
        let field = |key: &str| {
            rest.split_whitespace()
                .find_map(|word| word.strip_prefix(key).and_then(|v| v.strip_prefix('=')))
        };
        Some(MemoryGuardStop {
            process_name,
            reason: field("reason")?.to_string(),
            footprint_mb: field("footprint_mb")?.parse().ok()?,
            at_unix: field("at_unix")?.parse().ok()?,
        })
    })
}

pub(super) fn read_log_tail(path: &Path, max: u64) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = fs::File::open(path) else {
        return String::new();
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = f.seek(SeekFrom::Start(len.saturating_sub(max)));
    let mut buf = Vec::new();
    let _ = f.take(max).read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

/// How the instance's most recent session ended, for the UI to tell the user
/// when an app crashed or closed right after starting.
pub fn cmd_container_last_exit(data_dir: &Path, instance_id: &str) -> Result<()> {
    crate::instance::validate_instance_id_shape(instance_id)?;
    let inst_dir = instance_dir(data_dir, instance_id);
    let newest = fs::read_dir(inst_dir.join("logs"))
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.starts_with("metal-launch-") && n.ends_with(".log")
        })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .max_by_key(|(t, _)| *t);
    let Some((ended, log)) = newest else {
        return write_json(&json!({ "ok": true, "instance_id": instance_id, "verdict": null }));
    };
    let meta = fs::metadata(&log)?;
    let started = meta.created().unwrap_or(ended);
    let duration_secs = ended
        .duration_since(started)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let control = inst_dir.join(".metal-owned-control");
    let running = control.is_dir() && !control.join("result").is_file();
    // A stop the user asked for after this launch began.
    let stop_requested = fs::read_to_string(control.join("request"))
        .map(|r| r.starts_with("stop"))
        .unwrap_or(false)
        && fs::metadata(control.join("request"))
            .and_then(|m| m.modified())
            .is_ok_and(|t| t >= started);
    let tail = read_log_tail(&log, LAST_EXIT_LOG_TAIL_BYTES);
    // "Close Game" in the memory guard's question is the user's stop too.
    let stop_requested = stop_requested || tail.contains("EXEVERY_METAL_MEMORY_GUARD closed ");
    let (verdict, codes) = classify_last_exit(
        &tail,
        log_reached_wine(&log),
        running,
        stop_requested,
        duration_secs,
    );
    let memory_guard = last_memory_guard_stop(&read_log_tail(&log, MEMORY_GUARD_LOG_TAIL_BYTES));
    let registration_id = log
        .file_stem()
        .and_then(|s| s.to_str())
        .and_then(|s| s.strip_prefix("metal-launch-"))
        .map(str::to_string);
    let unix = |t: std::time::SystemTime| {
        t.duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    };
    write_json(&json!({
        "ok": true,
        "instance_id": instance_id,
        "verdict": verdict,
        "registration_id": registration_id,
        "ended_at_unix": unix(ended),
        "duration_secs": duration_secs,
        "exception_codes": codes,
        "memory_guard": memory_guard,
        "log_path": log,
    }))
}

/// Web and system schemes every Windows environment registers for itself
/// (Wine's own http/https/ftp/mailto): never offered as an app's links.
const SYSTEM_URI_SCHEMES: &[&str] = &[
    "http",
    "https",
    "ftp",
    "ftps",
    "mailto",
    "file",
    "news",
    "nntp",
    "snews",
    "telnet",
    "rlogin",
    "tn3270",
    "ldap",
    "ldaps",
    "callto",
    "tel",
    "sms",
    "res",
    "about",
    "javascript",
    "data",
];

/// The `scheme:` links an app's installer registered in a prefix: classes
/// keys with a `URL Protocol` value and a `shell\open\command`, as Windows
/// requires of a link handler. Lowercase, without the system ones.
pub(super) fn prefix_registered_uri_schemes(prefix_dir: &Path) -> Vec<String> {
    let mut found = std::collections::BTreeSet::new();
    for hive in ["system.reg", "user.reg"] {
        let Ok(bytes) = fs::read(prefix_dir.join(hive)) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let mut current: Option<String> = None;
        for line in text.lines() {
            if let Some(key) = line.strip_prefix('[') {
                let key = key.split(']').next().unwrap_or("").to_ascii_lowercase();
                current = key
                    .strip_prefix("software\\\\classes\\\\")
                    .filter(|rest| !rest.contains('\\'))
                    .map(str::to_string);
                continue;
            }
            if let Some(scheme) = &current
                && line.starts_with("\"URL Protocol\"=")
                && uri_scheme(&format!("{scheme}:x")).as_deref() == Some(scheme.as_str())
                && !SYSTEM_URI_SCHEMES.contains(&scheme.as_str())
                && prefix_handles_uri_scheme(prefix_dir, scheme)
            {
                found.insert(scheme.clone());
            }
        }
    }
    found.into_iter().collect()
}

/// Every `scheme:` link the apps of the user's environments registered, with
/// the environments that registered it, for the shell to offer to open them
/// from the browser.
pub fn cmd_container_uri_schemes(data_dir: &Path) -> Result<()> {
    let mut by_scheme: std::collections::BTreeMap<String, Vec<serde_json::Value>> =
        Default::default();
    let mut dirs: Vec<PathBuf> = fs::read_dir(data_dir.join("instances"))
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default();
    dirs.sort();
    for inst_dir in dirs {
        let Ok(record) = read_instance(&inst_dir) else {
            continue;
        };
        let Ok(prefix) = resolve_container_prefix_dir(&inst_dir, &record) else {
            continue;
        };
        for scheme in prefix_registered_uri_schemes(&prefix) {
            by_scheme.entry(scheme.clone()).or_default().push(json!({
                "instance_id": record.instance_id,
                "display_name": record.display_name,
                "handler_program": uri_handler_program(&prefix, &scheme),
                "handler_path": uri_handler_path(&prefix, &scheme),
            }));
        }
    }
    let schemes: Vec<serde_json::Value> = by_scheme
        .into_iter()
        .map(|(scheme, instances)| json!({ "scheme": scheme, "instances": instances }))
        .collect();
    write_json(&json!({ "ok": true, "schemes": schemes }))
}

/// How a link reaches an environment that is not running: `app` starts the
/// app and hands the link over once its launcher is up (a store launcher
/// that stays open, Battle.net: its single-instance check would let the
/// link's own process win a race with the launch); `uri` starts the session
/// by opening the link, as Windows does, when its handler is any other
/// program (a web plugin's starter that opens one link).
fn uri_start_mode(prefix: &Path, scheme: &str) -> &'static str {
    match uri_handler_program(prefix, scheme) {
        Some(handler) if !is_store_launcher_handler(&handler) => "uri",
        _ => "app",
    }
}

/// Launchers that must start the normal way before they take a link (their
/// single-instance check would otherwise let the link's process win).
fn is_store_launcher_handler(program: &str) -> bool {
    super::launcher_library::call("start_first", program)
}

/// Routes a URI macOS gave the app to the Windows program that registered its
/// scheme. Reports `forwarded`, `not_running` (with the environments that
/// could take it, for the shell to start one) or `no_handler`; never starts
/// a Wine session itself.
pub fn cmd_container_open_uri(
    installation: Option<(&str, &str)>,
    data_dir: &Path,
    uri: &str,
    runner_override: Option<&Path>,
    runtime_dir_override: Option<&Path>,
) -> Result<()> {
    let Some(scheme) = uri_scheme(uri) else {
        bail!("not a URI: {uri}");
    };
    let mut targets = uri_targets(data_dir, &scheme);
    if let Some((id, _)) = installation {
        targets.retain(|(target, _, _)| target.instance_id == id);
    }
    let candidates: Vec<&UriTarget> = targets.iter().map(|(t, _, _)| t).collect();
    let Some((target, prefix, sync_mode)) = targets.iter().find(|(t, _, _)| t.running) else {
        let status = if targets.is_empty() {
            "no_handler"
        } else {
            "not_running"
        };
        let start = targets
            .first()
            .map(|(_, prefix, _)| uri_start_mode(prefix, &scheme))
            .unwrap_or("app");
        return write_json(&json!({
            "ok": true,
            "status": status,
            "scheme": scheme,
            "start": start,
            "candidates": candidates,
        }));
    };
    let runtime = select_launch_runtime_for_line(
        &crate::host_metal_policy::ARM64_FEX,
        data_dir,
        prefix,
        runtime_dir_override,
        false,
    )?;
    let record = read_instance(&instance_dir(data_dir, &target.instance_id))?;
    if let Some((_, created)) = installation {
        anyhow::ensure!(record.created_at == created, "Installation changed");
    }
    let runner = resolve_metal_runner_binary(runner_override);
    let mut cmd = Command::new(&runner);
    cmd.arg("--forward-uri")
        .arg(uri.trim())
        .env("WINEPREFIX", prefix)
        // A client must use the running server's sync mode to join it.
        .envs(sync_mode_env(*sync_mode))
        .envs([crate::edition::closed_modules_env(
            data_dir,
            prefix,
            Some(&record.container_config),
        )])
        .stdin(Stdio::null());
    if let Some(rt) = runtime {
        cmd.env("EXEVERY_METAL_RUNTIME_DIR", rt);
    }
    let output = cmd
        .output()
        .with_context(|| format!("failed to run {runner} --forward-uri"))?;
    let status = match output.status.code() {
        Some(0) => "forwarded",
        // The session ended between the check and the hand-off.
        Some(3) => "not_running",
        _ => "failed",
    };
    write_json(&json!({
        "ok": status == "forwarded",
        "status": status,
        "scheme": scheme,
        "instance_id": target.instance_id,
        "candidates": candidates,
        "stderr": String::from_utf8_lossy(&output.stderr).lines().filter(|l| l.starts_with("EXEVERY_FORWARD_URI")).collect::<Vec<_>>(),
    }))
}

#[cfg(unix)]
pub(crate) fn wine_server_dir_for_prefix(prefix_dir: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let meta = fs::metadata(prefix_dir).ok()?;
    let uid = unsafe { libc::geteuid() };
    Some(PathBuf::from(format!(
        "/tmp/.wine-{uid}/server-{:x}-{:x}",
        meta.dev(),
        meta.ino()
    )))
}

#[cfg(unix)]
pub(super) fn wine_server_lock_holder_pid(server_dir: &Path) -> Option<i32> {
    use std::os::unix::io::AsRawFd;
    let lock_path = server_dir.join("lock");
    let file = fs::OpenOptions::new().read(true).open(&lock_path).ok()?;
    let mut fl: libc::flock = unsafe { std::mem::zeroed() };
    fl.l_type = libc::F_WRLCK as i16;
    fl.l_whence = libc::SEEK_SET as i16;
    fl.l_start = 0;
    fl.l_len = 0;
    let rc = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETLK, &mut fl) };
    if rc == 0 && fl.l_type != libc::F_UNLCK as i16 && fl.l_pid > 0 {
        if unsafe { libc::kill(fl.l_pid, 0) } == 0 {
            return Some(fl.l_pid);
        }
    }
    None
}

/// Whether any Windows environment of this user runs, whichever app opened it.
#[cfg(unix)]
pub(crate) fn any_wine_server_running() -> bool {
    let uid = unsafe { libc::geteuid() };
    match fs::read_dir(format!("/tmp/.wine-{uid}")) {
        Ok(servers) => servers
            .flatten()
            .any(|server| wine_server_lock_holder_pid(&server.path()).is_some()),
        Err(error) => error.kind() != std::io::ErrorKind::NotFound,
    }
}

#[cfg(unix)]
pub(super) fn cleanup_stale_wine_server_dir(server_dir: &Path) {
    let sock = server_dir.join("socket");
    let _ = fs::remove_file(&sock);
    if let Ok(entries) = fs::read_dir(server_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with("tmpmap-") {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

#[cfg(unix)]
pub fn is_host_metal_prefix_running(prefix_dir: &Path) -> bool {
    let Some(server_dir) = wine_server_dir_for_prefix(prefix_dir) else {
        return false;
    };
    let sock = server_dir.join("socket");
    if !sock.exists() {
        return false;
    }
    if wine_server_lock_holder_pid(&server_dir).is_some() {
        return true;
    }
    cleanup_stale_wine_server_dir(&server_dir);
    false
}

#[cfg(not(unix))]
pub fn is_host_metal_prefix_running(_prefix_dir: &Path) -> bool {
    false
}

/// The prefix whose owner a stop addresses: the one the app runs in,
/// `<instance>/prefix-arm64-fex` or `<override>-arm64-fex`. Nothing is
/// created: a stop must not make a prefix.
pub(super) fn owned_control_prefix_dir(instance: &Path, record: &InstanceRecord) -> PathBuf {
    engine_prefix_dir(instance, record)
}

/// The app's prefix as [`resolve_container_prefix_dir`] resolves it, without
/// creating anything or refusing private known folders.
pub fn engine_prefix_dir(instance: &Path, record: &InstanceRecord) -> PathBuf {
    let base = record
        .prefix_path_override
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| PathBuf::from(p.trim_end_matches('/')));
    match base {
        None => instance.join(ARM64_FEX_PREFIX_DIR_NAME),
        Some(base) => {
            let name = base
                .file_name()
                .map(|n| format!("{}-{HOST_ENGINE_ARM64_FEX}", n.to_string_lossy()))
                .unwrap_or_else(|| ARM64_FEX_PREFIX_DIR_NAME.to_string());
            base.with_file_name(name)
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LifecycleGuard {
    instance_id: String,
    created_at: String,
    registrations_revision: Option<String>,
    registration_id: Option<String>,
    active_session_revision: Option<String>,
}

impl LifecycleGuard {
    pub(crate) fn check(
        &self,
        dir: &Path,
        rec: &InstanceRecord,
        id: &str,
        registration: Option<&str>,
    ) -> Result<Option<RegistrationStore>> {
        anyhow::ensure!(
            self.instance_id == id
                && rec.instance_id == id
                && self.created_at == rec.created_at
                && !self.created_at.is_empty(),
            "The Windows environment changed. Reopen its settings."
        );
        anyhow::ensure!(
            self.registration_id.as_deref() == registration,
            "The selected app changed. Reopen its settings."
        );
        if let Some(revision) = &self.registrations_revision {
            Ok(Some(crate::registration::reviewed_registrations(
                dir, revision,
            )?))
        } else {
            anyhow::ensure!(
                registration.is_none() && !crate::instance::registrations_path(dir).try_exists()?,
                "The list of apps changed. Reopen the settings."
            );
            Ok(None)
        }
    }

    fn check_stop(&self, dir: &Path, id: &str) -> Result<()> {
        let record = read_instance(dir)?;
        anyhow::ensure!(
            record.status != "installing",
            "The selected app changed. Reopen its settings."
        );
        self.check(dir, &record, id, None)?;
        let revision = session_revision(dir)?;
        anyhow::ensure!(
            revision == self.active_session_revision,
            "The selected app changed. Reopen its settings."
        );
        Ok(())
    }
}

pub(crate) fn session_revision(dir: &Path) -> Result<Option<String>> {
    use sha2::{Digest, Sha256};
    let path = dir.join(".metal-owned-control/binding");
    Ok(if path.try_exists()? {
        anyhow::ensure!(
            fs::symlink_metadata(&path)?.is_file() && fs::metadata(&path)?.len() <= 8192,
            "Invalid session binding"
        );
        Some(format!("{:x}", Sha256::digest(fs::read(path)?)))
    } else {
        None
    })
}

pub fn cmd_container_stop_metal(
    data_dir: &Path,
    instance_id: &str,
    runtime_dir_override: Option<&Path>,
    allow_absent_owner: bool,
    lifecycle_guard: Option<&str>,
) -> Result<()> {
    if !matches!(
        Path::new(instance_id).components().next(),
        Some(std::path::Component::Normal(_))
    ) || Path::new(instance_id).components().count() != 1
    {
        bail!("UNRESOLVED invalid instance ID")
    }
    let instances_root = data_dir.join("instances");
    let mut target_prefixes: Vec<(String, PathBuf)> = Vec::new();
    let mut skipped_installing: Vec<String> = Vec::new();
    let stop_all = instance_id.trim().eq_ignore_ascii_case("all")
        || instance_id.trim().eq_ignore_ascii_case("*");

    let reviewed = lifecycle_guard
        .map(serde_json::from_str::<LifecycleGuard>)
        .transpose()?;
    if let Some(guard) = &reviewed {
        anyhow::ensure!(
            !stop_all && !allow_absent_owner,
            "The selected app changed. Reopen its settings."
        );
        guard.check_stop(&instance_dir(data_dir, instance_id), instance_id)?;
    }
    if stop_all {
        if let Ok(entries) = fs::read_dir(&instances_root) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let id = entry.file_name().to_string_lossy().to_string();
                if let Ok(rec) = read_instance(&path) {
                    // "Stop all" quits running apps, and an install in progress is not
                    // one: stopping its runner would cancel the install and could leave
                    // the environment half set up.
                    if rec.status == "installing" {
                        skipped_installing.push(id);
                        continue;
                    }
                    target_prefixes.push((id, owned_control_prefix_dir(&path, &rec)));
                } else {
                    let fallback = path.join("prefix");
                    if fallback.is_dir() {
                        target_prefixes.push((id, fallback));
                    }
                }
            }
        }
    } else {
        let inst_dir = instance_dir(data_dir, instance_id);
        let pdir = if let Ok(rec) = read_instance(&inst_dir) {
            owned_control_prefix_dir(&inst_dir, &rec)
        } else {
            inst_dir.join("prefix")
        };
        target_prefixes.push((instance_id.to_string(), pdir));
    }

    let _ = runtime_dir_override; // Control always selects the exact live launch, never a runtime-wide server.
    let mut stopped_instances = Vec::new();
    let mut owner_absent_instances = Vec::new();
    let mut unresolved = Vec::new();
    for (target_index, (id, prefix)) in target_prefixes.iter().enumerate() {
        let result = if allow_absent_owner {
            metal_instance_control::stop_for_shutdown(&instance_dir(data_dir, id), prefix)
        } else if let Some(guard) = &reviewed {
            let dir = instance_dir(data_dir, id);
            metal_instance_control::stop_reviewed(&dir, prefix, || guard.check_stop(&dir, id))
                .map(|()| true)
        } else {
            metal_instance_control::stop(&instance_dir(data_dir, id), prefix).map(|()| true)
        };
        match result {
            Ok(false) => owner_absent_instances.push(id.clone()),
            Ok(true) => {
                stopped_instances.push(id.clone());
                crate::edition::stopped(prefix);
                let dir = instance_dir(data_dir, id);
                if let Ok(mut rec) = read_instance(&dir) {
                    if rec.status == "running" || rec.status == "launch_failed" {
                        rec.status = "installed".to_string();
                        write_instance(&dir, &rec)?;
                    }
                }
            }
            Err(error) => {
                let mut diagnostic = metal_instance_control::stop_diagnostic(&error);
                diagnostic["target_index"] = json!(target_index);
                unresolved.push(diagnostic);
            }
        }
    }
    if !unresolved.is_empty() {
        anyhow::bail!(
            "EXEVERY_OWNED_STOP_DIAGNOSTICS {}",
            json!({"cleanup_resolved":false,"failures":unresolved})
        );
    }
    write_json(
        &json!({"ok":true,"cleanup_resolved":owner_absent_instances.is_empty(),"instance_id":instance_id,
        "owner_absent_instances":owner_absent_instances,
        "skipped_installing_instances":skipped_installing,
        "stopped_instances":stopped_instances,"message":if owner_absent_instances.is_empty() {
            "Owned runner cleanup completed"
        } else {
            "Owner control absent; independent process census required"
        }}),
    )
}
