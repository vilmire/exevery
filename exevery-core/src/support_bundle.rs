//! `exevery-core support-bundle`: one zip a player can attach to a support
//! request for one app.
//!
//! What goes in, newest first while the zip stays under 25 MB (the newest log
//! always): the instance's own logs (`logs/**`, which hold the metal runner's
//! and wineserver's output), the launchers' own logs inside the prefix
//! (Battle.net client / agent / setup, Steam, Epic), the app's own logs
//! (`~/Library/Logs`, in a folder named after it), macOS crash reports of
//! Exevery's and Wine's processes from the last 14 days, `profile.lock.yaml`,
//! the runtime record, a settings summary, `diagnose_compatibility_launch` for
//! the newest launch log, and OS / chip / app / runtime versions. Every text is
//! redacted ([`crate::redaction`]), cut to its last 5 MB, and runs of repeated
//! Wine lines are collapsed.
//!
//! What never goes in: registry hives, crash dumps (`.dmp` hold a program's
//! memory), entitlement / license files, files in the player's Documents,
//! Desktop, Pictures, Music, Videos or Downloads, process lists, and the
//! runner's control tokens.
//!
//! The layout follows Recall's Save Logs (`LogBundle.swift`, Apache-2.0,
//! Copyright 2026 Joshua Asher Nelson; THIRD_PARTY_NOTICES.md section 6):
//! `Summary.txt` for people, `index.json` and `README.md` for engineers and AI
//! assistants.

use crate::container;
use crate::host_metal_policy;
use crate::instance;
use crate::redaction::{
    RedactionCategory, RedactionCounts, RedactionIdentity, Redactor, collapse_repeated_lines,
};
use crate::runtime::is_excluded_diagnostic_path;
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

/// GitHub's attachment limit, which Recall's bundle keeps to as well.
pub const ZIP_LIMIT_BYTES: u64 = 25_000_000;
/// Each file contributes at most its last 5 MiB.
pub const FILE_TAIL_BYTES: u64 = 5 * 1024 * 1024;
/// Room kept for the generated files (summary, index, diagnosis, settings).
const GENERATED_RESERVE_BYTES: u64 = 1_500_000;
const MAX_COLLECTED_FILES: usize = 400;
const MAX_RUNNER_RECORDS: usize = 10;

const TEXT_EXTENSIONS: &[&str] = &[
    "log", "txt", "json", "jsonl", "out", "err", "yaml", "yml", "xml", "csv", "ini", "cfg",
    // macOS crash reports: JSON text.
    "ips",
];

/// macOS crash reports worth attaching: Exevery's own processes and Wine's.
/// Other apps' reports are never read.
const CRASH_REPORT_PREFIXES: &[&str] = &[
    "Exevery",
    "ExeveryMacShell",
    "exevery-",
    "wine",
    "wineserver",
];
/// Older reports say little about the problem at hand.
const CRASH_REPORT_MAX_AGE_SECS: u64 = 14 * 24 * 3600;

/// The app's own logs and recent macOS crash reports of Exevery's and Wine's
/// processes, as bundle candidates.
fn collect_app_logs_and_crash_reports(
    home: &Path,
    now: SystemTime,
    candidates: &mut Vec<Candidate>,
    left_out: &mut LeftOut,
) {
    let entries = |dir: &Path| -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect();
        v.sort();
        v
    };
    for file in entries(&home.join("Library/Logs").join(crate::edition::app_name())) {
        if let Some(name) = file.file_name().and_then(|n| n.to_str()) {
            consider_file(
                &file,
                format!("app-logs/{name}"),
                "app_log",
                candidates,
                left_out,
            );
        }
    }
    for file in entries(&home.join("Library/Logs/DiagnosticReports")) {
        let Some(name) = file.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !CRASH_REPORT_PREFIXES.iter().any(|p| name.starts_with(p))
            && !crate::container::LAUNCHER_POLICY
                .crash_reports
                .iter()
                .any(|p| name.starts_with(p))
        {
            continue;
        }
        let recent = fs::metadata(&file)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age.as_secs() <= CRASH_REPORT_MAX_AGE_SECS);
        if recent {
            consider_file(
                &file,
                format!("crash-reports/{name}"),
                "crash_report",
                candidates,
                left_out,
            );
        }
    }
}

#[derive(Debug, Clone)]
pub struct SupportBundleOptions {
    pub data_dir: PathBuf,
    pub instance_id: String,
    pub out: Option<PathBuf>,
    pub app_version: Option<String>,
    /// Total archive budget. Defaults to [`ZIP_LIMIT_BYTES`].
    pub zip_limit_bytes: u64,
    /// Per-file tail budget. Defaults to [`FILE_TAIL_BYTES`].
    pub file_tail_bytes: u64,
    /// Whose `~/Library/Logs` to read the app's logs and crash reports from;
    /// the CLI passes `$HOME`. None leaves them out.
    pub user_home: Option<PathBuf>,
}

impl SupportBundleOptions {
    pub fn new(data_dir: PathBuf, instance_id: String) -> Self {
        SupportBundleOptions {
            data_dir,
            instance_id,
            out: None,
            app_version: None,
            zip_limit_bytes: ZIP_LIMIT_BYTES,
            file_tail_bytes: FILE_TAIL_BYTES,
            user_home: None,
        }
    }
}

#[derive(Debug, Clone)]
struct Candidate {
    source: PathBuf,
    bundle_path: String,
    kind: &'static str,
    modified: SystemTime,
    size: u64,
}

#[derive(Debug, Default)]
struct LeftOut {
    over_limit: Vec<Value>,
    binary_files: Vec<Value>,
    crash_dumps: usize,
    excluded: usize,
    unreadable: usize,
    beyond_file_count: usize,
}

fn unix_secs(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn iso(t: SystemTime) -> String {
    crate::event::format_utc_iso8601(unix_secs(t))
}

/// `20261121-093005`, for file names.
fn compact_stamp(t: SystemTime) -> String {
    iso(t)
        .trim_end_matches('Z')
        .replace(['-', ':'], "")
        .replace('T', "-")
}

fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| is_real_dir(p))
        .collect();
    out.sort();
    out
}

/// Expands a launcher log pattern under `root`, never following symlinks.
fn expand_pattern(root: &Path, pattern: &str) -> Vec<PathBuf> {
    let mut current = vec![root.to_path_buf()];
    for segment in pattern.split('/') {
        let mut next = Vec::new();
        for base in &current {
            if segment == "*" {
                next.extend(subdirs(base));
            } else {
                let candidate = base.join(segment);
                if is_real_dir(&candidate) {
                    next.push(candidate);
                }
            }
        }
        current = next;
    }
    current
}

fn extension_lower(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default()
}

/// Sorts `path` into a candidate, or into what was left out.
fn consider_file(
    path: &Path,
    bundle_path: String,
    kind: &'static str,
    candidates: &mut Vec<Candidate>,
    left_out: &mut LeftOut,
) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        left_out.unreadable += 1;
        return;
    };
    if !meta.is_file() {
        return;
    }
    let ext = extension_lower(path);
    if ext == "dmp" || ext == "mdmp" {
        left_out.crash_dumps += 1;
        return;
    }
    if is_excluded_diagnostic_path(path) {
        left_out.excluded += 1;
        return;
    }
    if !TEXT_EXTENSIONS.contains(&ext.as_str()) {
        left_out
            .binary_files
            .push(json!({"path": bundle_path, "bytes": meta.len()}));
        return;
    }
    candidates.push(Candidate {
        source: path.to_path_buf(),
        bundle_path,
        kind,
        modified: meta.modified().unwrap_or(UNIX_EPOCH),
        size: meta.len(),
    });
}

fn walk_logs(
    dir: &Path,
    rel: &str,
    depth: usize,
    candidates: &mut Vec<Candidate>,
    left_out: &mut LeftOut,
) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        let Some(name) = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_string)
        else {
            continue;
        };
        let child_rel = format!("{rel}/{name}");
        if is_real_dir(&path) {
            walk_logs(&path, &child_rel, depth + 1, candidates, left_out);
        } else {
            consider_file(&path, child_rel, "instance_log", candidates, left_out);
        }
    }
}

/// The bundle path for a file under `drive_c`, with the Windows user's folder
/// name (the Mac's user name, in the host-metal runtime) replaced.
fn drive_c_bundle_path(drive_c: &Path, file: &Path) -> String {
    let rel = file.strip_prefix(drive_c).unwrap_or(file);
    let mut parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    if parts
        .first()
        .is_some_and(|p| p.eq_ignore_ascii_case("users"))
        && parts.len() > 1
    {
        parts[1] = "user".to_string();
    }
    format!("launchers/prefix/{}", parts.join("/"))
}

/// Remove numeric launcher account folder names wherever they appear.
fn known_account_ids(drive_c: &Path) -> Vec<String> {
    let mut ids = Vec::new();
    for user in subdirs(&drive_c.join("users")) {
        for folder in &crate::container::LAUNCHER_POLICY.account_folders {
            for dir in subdirs(&user.join(folder)) {
                if let Some(name) = dir.file_name().and_then(|n| n.to_str()) {
                    if name.len() >= 5 && name.chars().all(|c| c.is_ascii_digit()) {
                        ids.push(name.to_string());
                    }
                }
            }
        }
    }
    ids.sort();
    ids.dedup();
    ids
}

/// The last `limit` bytes of a file as text, starting at a whole line.
fn read_tail(path: &Path, limit: u64) -> Result<(String, u64, bool)> {
    let mut file = fs::File::open(path).with_context(|| format!("open {}", path.display()))?;
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let truncated = len > limit;
    if truncated {
        file.seek(SeekFrom::Start(len - limit))?;
    }
    let mut buf = Vec::new();
    file.take(limit).read_to_end(&mut buf)?;
    let mut text = String::from_utf8_lossy(&buf).into_owned();
    if truncated {
        if let Some(nl) = text.find('\n') {
            text = text[nl + 1..].to_string();
        }
        text.insert_str(
            0,
            &format!("[exevery:truncated kept the last {limit} of {len} bytes]\n"),
        );
    }
    Ok((text, len, truncated))
}

fn command_output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!text.is_empty()).then_some(text)
}

fn system_versions(app_version: Option<&str>) -> Value {
    let (os_version, os_build) = if cfg!(target_os = "macos") {
        (
            command_output("/usr/bin/sw_vers", &["-productVersion"]),
            command_output("/usr/bin/sw_vers", &["-buildVersion"]),
        )
    } else {
        (None, None)
    };
    let chip = command_output("/usr/sbin/sysctl", &["-n", "machdep.cpu.brand_string"]);
    let memory_gib = command_output("/usr/sbin/sysctl", &["-n", "hw.memsize"])
        .and_then(|s| s.parse::<u64>().ok())
        .map(|b| b >> 30);
    json!({
        "os": std::env::consts::OS,
        "os_version": os_version,
        "os_build": os_build,
        "arch": std::env::consts::ARCH,
        "chip": chip,
        "memory_gib": memory_gib,
        "app_version": app_version.unwrap_or("unknown"),
        "exevery_core_version": env!("CARGO_PKG_VERSION"),
        "host_metal_runtime_id": host_metal_policy::ARM64_FEX_RUNTIME_ID,
        "host_metal_runtime_revision": host_metal_policy::ARM64_FEX_REVISION,
    })
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

/// The runner's control state without its tokens: which records exist, when,
/// and the first word of each request / result ("stop", "clean").
fn runner_state(inst_dir: &Path) -> Value {
    let mut dirs: Vec<(SystemTime, PathBuf)> = fs::read_dir(inst_dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            is_real_dir(p)
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(".metal-owned-"))
        })
        .map(|p| {
            let t = fs::metadata(&p)
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH);
            (t, p)
        })
        .collect();
    dirs.sort_by(|a, b| b.0.cmp(&a.0));
    let records: Vec<Value> = dirs
        .iter()
        .take(MAX_RUNNER_RECORDS)
        .map(|(t, p)| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let label = if name == ".metal-owned-control" {
                "control".to_string()
            } else if name.starts_with(".metal-owned-completed-") {
                "completed".to_string()
            } else {
                "other".to_string()
            };
            let mut files: Vec<String> = fs::read_dir(p)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| e.file_name().to_str().map(str::to_string))
                .collect();
            files.sort();
            let first_word = |f: &str| {
                fs::read_to_string(p.join(f))
                    .ok()
                    .and_then(|s| s.split_whitespace().next().map(str::to_string))
            };
            json!({
                "record": label,
                "modified": iso(*t),
                "files": files,
                "request": first_word("request"),
                "result": first_word("result"),
            })
        })
        .collect();
    json!({ "records": records, "records_total": dirs.len() })
}

fn settings_summary(record: &Value, inst_dir: &Path) -> Value {
    let field = |k: &str| record.get(k).cloned().unwrap_or(Value::Null);
    let registrations = read_json(&inst_dir.join("registrations.json"))
        .and_then(|v| v.get("registrations").cloned())
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .map(|r| {
            json!({
                "id": r.get("id"),
                "label": r.get("label"),
                "path": r.get("path"),
                "args": r.get("args"),
                "source": r.get("source"),
            })
        })
        .collect::<Vec<_>>();
    json!({
        "instance_id": field("instance_id"),
        "display_name": field("display_name"),
        "profile_id": field("profile_id"),
        "status": field("status"),
        "backend": field("backend"),
        "support_level_at_install": field("support_level_at_install"),
        "created_at": field("created_at"),
        "updated_at": field("updated_at"),
        "engine_backend": record.pointer("/container_config/engine_backend").cloned().unwrap_or(Value::Null),
        "prefix_path_override": field("prefix_path_override"),
        "container_config": field("container_config"),
        "registrations": registrations,
    })
}

fn runtime_record(prefix_dir: &Path) -> Value {
    let mut backups: Vec<String> = fs::read_dir(prefix_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|n| n.starts_with(".exevery-pre-") && n.ends_with("-backup"))
        .collect();
    backups.sort();
    json!({
        "runtime_id": host_metal_policy::ARM64_FEX_RUNTIME_ID,
        "product_revision": host_metal_policy::ARM64_FEX_REVISION,
        "prefix_present": prefix_dir.is_dir(),
        "prefix_record": read_json(&prefix_dir.join(host_metal_policy::PREFIX_RUNTIME_RECORD)),
        "provisioned_dependencies": read_json(&prefix_dir.join(".exevery-provisioned-deps.json")),
        "migration_backups": backups,
    })
}

fn summary_text(
    created: SystemTime,
    instance_id: &str,
    settings: &Value,
    runtime: &Value,
    system: &Value,
    diagnosis: &Value,
    files: &[Value],
    removed: &RedactionCounts,
    left_out: &LeftOut,
    truncated: usize,
    repeated: usize,
) -> String {
    let s = |v: &Value, k: &str| {
        v.get(k)
            .and_then(|x| x.as_str())
            .unwrap_or("unknown")
            .to_string()
    };
    let mut out = String::new();
    out.push_str("Support report\n==============\n\n");
    out.push_str(&format!("Created: {}\n", iso(created)));
    out.push_str(&format!(
        "App: {} ({instance_id})\n",
        settings
            .get("display_name")
            .and_then(|v| v.as_str())
            .unwrap_or(instance_id)
    ));
    let prefix_rev = runtime
        .pointer("/prefix_record/revision")
        .and_then(|v| v.as_str())
        .unwrap_or("not recorded");
    out.push_str(&format!(
        "Engine: {} · runtime {} (this app's prefix: {prefix_rev})\n",
        settings
            .get("engine_backend")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown"),
        s(runtime, "product_revision"),
    ));
    out.push_str(&format!(
        "Mac: macOS {} ({}) · {} · {} GB memory\n",
        s(system, "os_version"),
        s(system, "os_build"),
        s(system, "chip"),
        system
            .get("memory_gib")
            .and_then(|v| v.as_u64())
            .map(|v| v.to_string())
            .unwrap_or_else(|| "?".into()),
    ));
    out.push_str(&format!(
        "{} {} · exevery-core {}\n\n",
        crate::edition::app_name(),
        s(system, "app_version"),
        s(system, "exevery_core_version")
    ));

    out.push_str("What the newest launch log shows\n--------------------------------\n");
    if let Some(err) = diagnosis.get("error").and_then(|v| v.as_str()) {
        out.push_str(&format!("No launch log could be analysed: {err}\n\n"));
    } else {
        out.push_str(&format!(
            "Log: {} ({} lines read)\n",
            diagnosis
                .get("analyzed_log_path")
                .and_then(|v| v.as_str())
                .and_then(|p| p.rsplit('/').next())
                .unwrap_or("unknown"),
            diagnosis
                .get("total_lines_scanned")
                .and_then(|v| v.as_u64())
                .unwrap_or(0)
        ));
        let exceptions = diagnosis
            .get("exceptions")
            .and_then(|v| v.as_array())
            .map_or(0, Vec::len);
        let codes: Vec<String> = diagnosis
            .get("exception_code_counts")
            .and_then(|v| v.as_object())
            .map(|m| m.iter().map(|(k, v)| format!("{k} ×{v}")).collect())
            .unwrap_or_default();
        out.push_str(&format!("Exceptions: {exceptions}"));
        if !codes.is_empty() {
            out.push_str(&format!(" ({})", codes.join(", ")));
        }
        out.push('\n');
        let missing: Vec<String> = diagnosis
            .get("missing_imports_or_dlls")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|m| m.get("dll").and_then(|d| d.as_str()).map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let mut missing_unique = missing;
        missing_unique.sort();
        missing_unique.dedup();
        if !missing_unique.is_empty() {
            out.push_str(&format!(
                "Missing DLLs or imports: {}\n",
                missing_unique
                    .iter()
                    .take(8)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        out.push('\n');
    }

    out.push_str("In this report\n--------------\n");
    out.push_str(&format!("{} log files, newest first", files.len()));
    if let Some(first) = files.first() {
        out.push_str(&format!(
            "; the newest is {} ({})",
            first.get("path").and_then(|v| v.as_str()).unwrap_or(""),
            first.get("modified").and_then(|v| v.as_str()).unwrap_or("")
        ));
    }
    out.push_str(".\n");
    if truncated > 0 {
        out.push_str(&format!(
            "{truncated} long logs were cut to their last 5 MB.\n"
        ));
    }
    if repeated > 0 {
        out.push_str(&format!(
            "{repeated} repeated Wine lines were folded into counts.\n"
        ));
    }
    out.push('\n');

    out.push_str("Removed before saving\n---------------------\n");
    if removed.total() == 0 {
        out.push_str("Nothing personal was found.\n");
    } else {
        for (category, n) in removed.iter() {
            out.push_str(&format!("- {}: {n}\n", category.title()));
        }
    }
    out.push('\n');

    out.push_str("Left out\n--------\n");
    if !left_out.over_limit.is_empty() {
        out.push_str(&format!(
            "- Older logs that did not fit in the 25 MB limit: {}\n",
            left_out.over_limit.len()
        ));
    }
    if left_out.crash_dumps > 0 {
        out.push_str(&format!(
            "- Crash dumps: {} (they hold a program's memory)\n",
            left_out.crash_dumps
        ));
    }
    if !left_out.binary_files.is_empty() {
        out.push_str(&format!(
            "- Files that are not text (images and the like): {}\n",
            left_out.binary_files.len()
        ));
    }
    out.push_str(
        "- Never collected: registry hives, crash dumps, license and entitlement files, \
         your documents, desktop, pictures, music, videos and downloads, process lists, \
         and the runner's control tokens.\n",
    );
    out
}

const README: &str = r#"# Support report

This folder is what `exevery-core support-bundle` collected for one app
(a host-metal instance). Personal details were removed before anything was
written; see `index.json` → `removed` for how many of each kind.

| Path | What it is |
|---|---|
| `Summary.txt` | A short account for people: versions, what the newest launch log shows, what was removed and left out. |
| `index.json` | For engineers and AI assistants: every file with its source, size, whether it was cut or had repeated lines folded, and the redaction counts. |
| `diagnosis.json` | `diagnose_compatibility_launch` for the newest launch log (exceptions, missing DLLs). |
| `system.json` | macOS version and build, chip, memory, app, exevery-core and runtime versions. |
| `instance/settings.json` | The app's settings (graphics, sync, Windows version, ...) and registered programs. |
| `instance/runtime.json` | Which host-metal runtime revision the prefix belongs to, provisioned dependencies, past migrations. |
| `instance/runner-state.json` | The metal runner's recent control records (no tokens). |
| `instance/profile.lock.yaml` | The profile snapshot taken at install. |
| `logs/` | The instance's own logs: `metal-launch-<program>.log` holds the runner's and wineserver's output, `install.log` the install. |
| `launchers/prefix/` | Launchers' own logs from inside the Windows prefix. |

Reading the logs:

- Files are newest first in `index.json`; the newest always fits.
- A log longer than 5 MB keeps its end, marked `[exevery:truncated ...]`.
- `[exevery:repeated count=N last="<prefix>"]` stands for N more copies of the
  line above it, differing only in Wine's time / process / thread prefix.
- Placeholders: `/Users/<redacted>/`, `\Users\<redacted>\` (paths), `[user]`,
  `[name]`, `[computer]`, `[email]`, `[ip-address]` (the player's own; server
  addresses are kept), `[hardware-address]`, `[windows-user-id]`,
  `[account-id]`, `[battletag]`, `[removed]` (sign-in codes) and `<REDACTED>`
  (license keys, tokens, passwords).

Never included: registry hives, crash dumps, license and entitlement files,
the player's documents, desktop, pictures, music, videos and downloads,
process lists.
"#;

/// Roughly what `bytes` take in the zip: zstd's fastest level, which packs
/// logs about as well as the zip's deflate, with a margin on top.
fn packed_estimate(bytes: &[u8]) -> u64 {
    let packed = zstd::bulk::compress(bytes, 1)
        .map(|v| v.len() as u64)
        .unwrap_or(bytes.len() as u64);
    packed + packed / 3 + 512
}

fn write_text(root: &Path, rel: &str, text: &str) -> Result<()> {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    fs::write(&path, text.as_bytes()).with_context(|| format!("write {}", path.display()))
}

fn zip_folder(staging: &Path, folder_name: &str, destination: &Path) -> Result<()> {
    let status = if cfg!(target_os = "macos") {
        Command::new("/usr/bin/ditto")
            .args(["-c", "-k", "--keepParent"])
            .arg(staging.join(folder_name))
            .arg(destination)
            .status()
    } else {
        Command::new("zip")
            .current_dir(staging)
            .args(["-r", "-q", "-X"])
            .arg(destination)
            .arg(folder_name)
            .status()
    }
    .context("failed to run the zip tool")?;
    if !status.success() {
        bail!("zipping the support bundle failed ({status})");
    }
    Ok(())
}

fn redact_json(redactor: &Redactor, value: &Value, counts: &mut RedactionCounts) -> String {
    let text = serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".into());
    redactor.clean(&text, counts)
}

/// Builds the bundle. `identity` is whose details to remove; `None` means this
/// Mac's.
pub fn create_support_bundle(
    opts: &SupportBundleOptions,
    identity: Option<RedactionIdentity>,
) -> Result<Value> {
    instance::validate_instance_id_shape(&opts.instance_id)?;
    let inst_dir = instance::instance_dir(&opts.data_dir, &opts.instance_id);
    let record_path = inst_dir.join("instance.json");
    if !record_path.is_file() {
        bail!(
            "instance '{}' not found under {}",
            opts.instance_id,
            opts.data_dir.display()
        );
    }
    let record = read_json(&record_path).unwrap_or(Value::Null);
    // As `container::resolve_container_prefix_dir` resolves it, without
    // creating anything.
    let prefix_dir = match record
        .get("prefix_path_override")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => {
            let base = PathBuf::from(raw.trim_end_matches('/'));
            let name = base
                .file_name()
                .map(|n| {
                    format!(
                        "{}-{}",
                        n.to_string_lossy(),
                        crate::container::HOST_ENGINE_ARM64_FEX
                    )
                })
                .unwrap_or_else(|| crate::container::ARM64_FEX_PREFIX_DIR_NAME.to_string());
            base.with_file_name(name)
        }
        None => inst_dir.join(crate::container::ARM64_FEX_PREFIX_DIR_NAME),
    };
    let drive_c = prefix_dir.join("drive_c");

    let mut identity = identity.unwrap_or_else(RedactionIdentity::this_host);
    identity.account_ids.extend(known_account_ids(&drive_c));
    let redactor = Redactor::new(&identity);

    let created = SystemTime::now();
    let out_path = match &opts.out {
        Some(p) => p.clone(),
        None => opts.data_dir.join("support-bundles").join(format!(
            "{}-support-{}.zip",
            opts.instance_id,
            compact_stamp(created)
        )),
    };
    if extension_lower(&out_path) != "zip" {
        bail!("--out must name a .zip file");
    }
    let out_parent = out_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    fs::create_dir_all(&out_parent).with_context(|| format!("create {}", out_parent.display()))?;
    let folder_name = out_path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("support-report")
        .to_string();

    let staging = std::env::temp_dir().join(format!(
        "exevery-support-{}-{}",
        std::process::id(),
        created
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let root = staging.join(&folder_name);
    // The zip is what must stay under the limit, so files are packed against an
    // estimate of their compressed size; if the real zip still comes out over
    // (an unusual mix of text), the budget shrinks in proportion and it is
    // built again.
    let mut budget = opts
        .zip_limit_bytes
        .saturating_sub(GENERATED_RESERVE_BYTES.min(opts.zip_limit_bytes / 2));
    let mut result = Err(anyhow::anyhow!("support bundle was not built"));
    for _attempt in 0..3 {
        let _ = fs::remove_dir_all(&root);
        if let Err(e) =
            fs::create_dir_all(&root).with_context(|| format!("create {}", root.display()))
        {
            result = Err(e);
            break;
        }
        let built = build_into(
            &root,
            opts,
            &inst_dir,
            &record,
            &prefix_dir,
            &drive_c,
            &redactor,
            created,
            budget,
        )
        .and_then(|summary| {
            let partial = out_parent.join(format!(".{folder_name}.zip.partial"));
            let _ = fs::remove_file(&partial);
            zip_folder(&staging, &folder_name, &partial)?;
            let zip_bytes = fs::metadata(&partial).map(|m| m.len()).unwrap_or(0);
            Ok((summary, partial, zip_bytes))
        });
        match built {
            Ok((summary, partial, zip_bytes))
                if zip_bytes > opts.zip_limit_bytes && summary["files"].as_u64() > Some(1) =>
            {
                let _ = fs::remove_file(&partial);
                let scaled =
                    (budget as f64 * opts.zip_limit_bytes as f64 / zip_bytes as f64 * 0.9) as u64;
                budget = scaled.min(budget.saturating_sub(1));
                result = Err(anyhow::anyhow!(
                    "the support bundle came out at {zip_bytes} bytes, over the {} byte limit",
                    opts.zip_limit_bytes
                ));
            }
            Ok((mut summary, partial, zip_bytes)) => {
                result = fs::rename(&partial, &out_path)
                    .with_context(|| format!("move the zip to {}", out_path.display()))
                    .map(|_| {
                        summary["zip_path"] = json!(out_path.to_string_lossy());
                        summary["zip_bytes"] = json!(zip_bytes);
                        summary["within_limit"] = json!(zip_bytes <= opts.zip_limit_bytes);
                        summary
                    });
                break;
            }
            Err(e) => {
                result = Err(e);
                break;
            }
        }
    }
    let _ = fs::remove_dir_all(&staging);
    result
}

#[allow(clippy::too_many_arguments)]
fn build_into(
    root: &Path,
    opts: &SupportBundleOptions,
    inst_dir: &Path,
    record: &Value,
    prefix_dir: &Path,
    drive_c: &Path,
    redactor: &Redactor,
    created: SystemTime,
    budget: u64,
) -> Result<Value> {
    let mut total = RedactionCounts::default();
    let mut left_out = LeftOut::default();

    // Collect, newest first.
    let mut candidates = Vec::new();
    walk_logs(
        &inst_dir.join("logs"),
        "logs",
        0,
        &mut candidates,
        &mut left_out,
    );
    for legacy in ["metal-launch.log", "launch.log"] {
        let p = inst_dir.join(legacy);
        if p.is_file() {
            consider_file(
                &p,
                format!("logs/{legacy}"),
                "instance_log",
                &mut candidates,
                &mut left_out,
            );
        }
    }
    for pattern in &crate::container::LAUNCHER_POLICY.log_folders {
        for dir in expand_pattern(drive_c, pattern) {
            let mut files: Vec<PathBuf> = fs::read_dir(&dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .collect();
            files.sort();
            for file in files {
                let bundle_path = drive_c_bundle_path(drive_c, &file);
                consider_file(
                    &file,
                    bundle_path,
                    "launcher_log",
                    &mut candidates,
                    &mut left_out,
                );
            }
        }
    }
    if let Some(home) = opts.user_home.as_deref() {
        collect_app_logs_and_crash_reports(home, created, &mut candidates, &mut left_out);
    }
    candidates.sort_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| a.bundle_path.cmp(&b.bundle_path))
    });
    if candidates.len() > MAX_COLLECTED_FILES {
        left_out.beyond_file_count = candidates.len() - MAX_COLLECTED_FILES;
        candidates.truncate(MAX_COLLECTED_FILES);
    }

    let mut used = 0u64;
    let mut full = false;
    let mut files: Vec<Value> = Vec::new();
    let mut truncated_count = 0usize;
    let mut repeated_total = 0usize;
    for c in &candidates {
        if full {
            left_out.over_limit.push(json!({
                "path": redactor.clean(&c.bundle_path, &mut RedactionCounts::default()),
                "bytes": c.size,
                "modified": iso(c.modified),
            }));
            continue;
        }
        let Ok((text, original_bytes, truncated)) = read_tail(&c.source, opts.file_tail_bytes)
        else {
            left_out.unreadable += 1;
            continue;
        };
        let mut counts = RedactionCounts::default();
        let cleaned = redactor.clean(&text, &mut counts);
        let ext = extension_lower(&c.source);
        let (cleaned, repeated) = if ext == "json" || ext == "jsonl" {
            (cleaned, 0)
        } else {
            collapse_repeated_lines(&cleaned)
        };
        let bytes = cleaned.len() as u64;
        let packed = packed_estimate(cleaned.as_bytes());
        if !files.is_empty() && used + packed > budget {
            full = true;
            left_out.over_limit.push(json!({
                "path": redactor.clean(&c.bundle_path, &mut RedactionCounts::default()),
                "bytes": c.size,
                "modified": iso(c.modified),
            }));
            continue;
        }
        let bundle_path = redactor.clean(&c.bundle_path, &mut RedactionCounts::default());
        write_text(root, &bundle_path, &cleaned)?;
        used += packed;
        total.merge(&counts);
        truncated_count += usize::from(truncated);
        repeated_total += repeated;
        files.push(json!({
            "path": bundle_path,
            "kind": c.kind,
            "modified": iso(c.modified),
            "original_bytes": original_bytes,
            "bytes": bytes,
            "lines": cleaned.lines().count(),
            "truncated": truncated,
            "repeated_lines_collapsed": repeated,
            "removed": counts.to_json(),
        }));
    }

    // Generated files.
    let mut generated: Vec<&str> = Vec::new();
    let settings = settings_summary(record, inst_dir);
    write_text(
        root,
        "instance/settings.json",
        &redact_json(redactor, &settings, &mut total),
    )?;
    generated.push("instance/settings.json");
    let runtime = runtime_record(prefix_dir);
    write_text(
        root,
        "instance/runtime.json",
        &redact_json(redactor, &runtime, &mut total),
    )?;
    generated.push("instance/runtime.json");
    write_text(
        root,
        "instance/runner-state.json",
        &redact_json(redactor, &runner_state(inst_dir), &mut total),
    )?;
    generated.push("instance/runner-state.json");
    let lock = inst_dir.join("profile.lock.yaml");
    if lock.is_file() {
        let (text, _, _) = read_tail(&lock, FILE_TAIL_BYTES)?;
        write_text(
            root,
            "instance/profile.lock.yaml",
            &redactor.clean(&text, &mut total),
        )?;
        generated.push("instance/profile.lock.yaml");
    }
    let diagnosis = match container::diagnose_compatibility_launch(
        inst_dir,
        &opts.instance_id,
        None,
        container::DEFAULT_DIAGNOSE_MAX_LINES,
    ) {
        Ok(d) => serde_json::to_value(d).unwrap_or(Value::Null),
        Err(e) => json!({ "error": e.to_string() }),
    };
    let diagnosis_text = redact_json(redactor, &diagnosis, &mut total);
    write_text(root, "diagnosis.json", &diagnosis_text)?;
    generated.push("diagnosis.json");
    let diagnosis_clean: Value = serde_json::from_str(&diagnosis_text).unwrap_or(diagnosis);
    let system = system_versions(opts.app_version.as_deref());
    write_text(
        root,
        "system.json",
        &redact_json(redactor, &system, &mut total),
    )?;
    generated.push("system.json");
    write_text(root, "README.md", README)?;
    generated.push("README.md");

    let settings_clean: Value = serde_json::from_str(&redact_json(
        redactor,
        &settings,
        &mut RedactionCounts::default(),
    ))
    .unwrap_or(Value::Null);
    let summary = summary_text(
        created,
        &opts.instance_id,
        &settings_clean,
        &runtime,
        &system,
        &diagnosis_clean,
        &files,
        &total,
        &left_out,
        truncated_count,
        repeated_total,
    );
    // Built only from cleaned values; cleaning it again would also take its
    // own "passwords: 3" line for a secret.
    write_text(root, "Summary.txt", &summary)?;
    generated.push("Summary.txt");

    let removed_titles: serde_json::Map<String, Value> = RedactionCategory::ALL
        .iter()
        .map(|c| (c.id().to_string(), json!(c.title())))
        .collect();
    let index = json!({
        "schema": 1,
        "created_at": iso(created),
        "instance_id": opts.instance_id,
        "guide": "README.md",
        "summary": "Summary.txt",
        "system": system,
        "generated": generated,
        "files": files,
        "removed": total.to_json(),
        "removed_categories": removed_titles,
        "truncated_files": truncated_count,
        "repeated_lines_collapsed": repeated_total,
        "left_out": {
            "over_limit": left_out.over_limit,
            "binary_files": left_out.binary_files,
            "crash_dumps": left_out.crash_dumps,
            "excluded_personal_or_secret": left_out.excluded,
            "unreadable": left_out.unreadable,
            "beyond_file_count": left_out.beyond_file_count,
            "never_collected": [
                "registry hives (*.reg)",
                "crash dumps (*.dmp)",
                "entitlement and license files",
                "user documents, desktop, pictures, music, videos and downloads",
                "process lists",
                "metal runner control tokens"
            ],
        },
        "limits": {
            "zip_bytes": opts.zip_limit_bytes,
            "file_tail_bytes": opts.file_tail_bytes,
        },
    });
    write_text(
        root,
        "index.json",
        &serde_json::to_string_pretty(&index).unwrap_or_else(|_| "{}".into()),
    )?;

    Ok(json!({
        "ok": true,
        "status": "created",
        "instance_id": opts.instance_id,
        "files": files.len(),
        "newest_log": files.first().and_then(|f| f.get("path")).cloned(),
        "truncated_files": truncated_count,
        "over_limit_files": left_out.over_limit.len(),
        "crash_dumps_left_out": left_out.crash_dumps,
        "removed": total.to_json(),
        "removed_total": total.total(),
    }))
}

pub fn cmd_support_bundle(opts: SupportBundleOptions) -> Result<()> {
    let result = create_support_bundle(&opts, None)?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
