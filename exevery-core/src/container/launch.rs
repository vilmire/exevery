use super::*;
use std::io::Write as _;

/// How `launch-metal` starts a registration: through its store or by its `.exe`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum StoreLaunchRoute {
    /// Launch through a client using the public game identifier.
    Client(String),
    /// `wine start <uri>`.
    Uri(String),
    /// The registration's own executable.
    Direct,
}

pub(super) fn store_launch_route(
    reg: &ExecutableRegistration,
    client_on_disk: bool,
    direct_exe_exists: bool,
) -> StoreLaunchRoute {
    let Some(ovr) = reg.launch_override.as_ref() else {
        return StoreLaunchRoute::Direct;
    };
    let uri = ovr
        .launch_uri
        .as_deref()
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .map(str::to_string);
    let client_id = client_on_disk.then(|| client_game_id(reg)).flatten();
    let route: String = super::launcher_library::call(
        "route",
        (
            &*reg.id,
            uri.as_deref().unwrap_or_default().to_ascii_lowercase(),
            ovr.prefer_direct_exe,
            direct_exe_exists,
            client_id.is_some(),
        ),
    );
    match route.as_str() {
        "client" => StoreLaunchRoute::Client(client_id.expect("selected client")),
        "uri" => uri.map_or(StoreLaunchRoute::Direct, StoreLaunchRoute::Uri),
        _ => StoreLaunchRoute::Direct,
    }
}

fn registration_uri(reg: &ExecutableRegistration) -> String {
    reg.launch_override
        .as_ref()
        .and_then(|o| o.launch_uri.as_deref())
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
}

pub(crate) fn client_game_id(reg: &ExecutableRegistration) -> Option<String> {
    super::launcher_library::call(
        "game_id",
        (
            &*reg.id,
            registration_uri(reg),
            reg.launch_override
                .as_ref()
                .and_then(|o| o.store_app_id.as_deref()),
        ),
    )
}

pub(super) fn client_game_args(reg: &ExecutableRegistration) -> Vec<String> {
    super::launcher_library::call("client_arguments", reg.args.clone())
}

pub(crate) fn uses_client(reg: &ExecutableRegistration) -> bool {
    super::launcher_library::call("uses_client", (&*reg.id, registration_uri(reg)))
}

fn apply_game_ids(reg: &ExecutableRegistration, env: &mut BTreeMap<String, String>) {
    let Some(ovr) = &reg.launch_override else {
        return;
    };
    let Some(id) = ovr
        .store_app_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
    else {
        return;
    };
    let defaults: BTreeMap<String, String> =
        super::launcher_library::call("game_environment", (&*reg.id, registration_uri(reg), id));
    for (key, value) in defaults {
        // Explicit per-game settings still take precedence.
        if !ovr.env_overrides.contains_key(&key) {
            env.insert(key, value);
        }
    }
}

pub fn resolve_host_metal_executable_path(
    data_dir: &Path,
    inst_dir: &Path,
    prefix_dir: &Path,
    raw_path: &str,
) -> Option<PathBuf> {
    let effective_raw = if super::launcher_library::call::<bool>(
        "is_client",
        ("", raw_path.trim().to_ascii_lowercase()),
    ) {
        active_launcher_path(prefix_dir)
    } else {
        raw_path.trim().to_string()
    };
    let normalized = effective_raw.replace('\\', "/");
    if let Some(rel) = normalized
        .strip_prefix("C:/")
        .or_else(|| normalized.strip_prefix("c:/"))
    {
        let p = windows_drive_host_path(&prefix_dir.join("drive_c"), rel);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(rel) = normalized
        .strip_prefix("D:/")
        .or_else(|| normalized.strip_prefix("d:/"))
    {
        let shared_dir = inst_dir.join("shared/primary-asset");
        let _ = ensure_embedded_pe_exe_aliases(&shared_dir);
        if let Some(found) = find_file_case_or_nfc_insensitive(&shared_dir, rel) {
            return Some(found);
        }
        let via_d = prefix_dir.join("dosdevices/d:").join(rel);
        if via_d.is_file() {
            return Some(via_d);
        }
        if let Some(recipe) = read_compatibility_recipe(inst_dir) {
            if let Some(wdir_raw) = recipe
                .working_dir
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let wdir = PathBuf::from(wdir_raw);
                if wdir.is_dir() {
                    let cand = wdir.join(rel);
                    if cand.is_file() {
                        link_dosdevices_d_to_game_dir(prefix_dir, &wdir);
                        return Some(cand);
                    }
                    if let Some(found) = find_file_case_or_nfc_insensitive(&wdir, rel) {
                        link_dosdevices_d_to_game_dir(prefix_dir, &wdir);
                        return Some(found);
                    }
                }
            }
        }
        if let Some(suffix) = super::launcher_library::call::<Option<String>>("relative_game", rel)
        {
            let after_common = suffix.as_str();
            for common_dir in library_game_dirs(prefix_dir) {
                let cand = common_dir.join(after_common);
                if cand.is_file() {
                    if let Some(lib_root) = common_dir.parent().and_then(|p| p.parent()) {
                        link_dosdevices_d_to_game_dir(prefix_dir, lib_root);
                    }
                    return Some(cand);
                }
                if let Some(found) = find_file_case_or_nfc_insensitive(&common_dir, after_common) {
                    if let Some(lib_root) = common_dir.parent().and_then(|p| p.parent()) {
                        link_dosdevices_d_to_game_dir(prefix_dir, lib_root);
                    }
                    return Some(found);
                }
            }
        }
    }
    if let Some(after_mnt) = normalized.strip_prefix(STORED_INSTANCES_ROOT) {
        if let Some((_inst_id, rel_inside)) = after_mnt.split_once('/') {
            let candidate_inst = inst_dir.join(rel_inside);
            if let Some(parent) = candidate_inst.parent() {
                let _ = ensure_embedded_pe_exe_aliases(parent);
            }
            if candidate_inst.is_file() {
                return Some(candidate_inst);
            }
            if let (Some(parent), Some(fname)) = (
                candidate_inst.parent(),
                candidate_inst.file_name().and_then(|n| n.to_str()),
            ) {
                if let Some(found) = find_file_case_or_nfc_insensitive(parent, fname) {
                    return Some(found);
                }
            }
        }
        let candidate_data = data_dir.join("instances").join(after_mnt);
        if candidate_data.is_file() {
            return Some(candidate_data);
        }
    }
    if let Some(mapped) = map_win_path_in_prefix(prefix_dir, &effective_raw) {
        if mapped.is_file() {
            return Some(mapped);
        }
    }
    let direct = PathBuf::from(raw_path.trim());
    if direct.is_file() {
        return Some(direct);
    }
    None
}

pub(super) fn resolve_existing_or_sibling_runner_path(raw_path: &str) -> String {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() || Path::new(trimmed).is_file() {
        return trimmed.to_string();
    }
    let build_segments = [
        "/.build/release/",
        "/.build/arm64-apple-macosx/release/",
        "/.build/debug/",
        "/.build/arm64-apple-macosx/debug/",
    ];
    for seg in build_segments {
        if trimmed.contains(seg) {
            for replacement in build_segments {
                if replacement != seg {
                    let candidate = trimmed.replacen(seg, replacement, 1);
                    if Path::new(&candidate).is_file() {
                        return candidate;
                    }
                }
            }
        }
    }
    trimmed.to_string()
}

pub(crate) fn resolve_metal_runner_binary(runner_override: Option<&Path>) -> String {
    if let Some(p) = runner_override {
        return resolve_existing_or_sibling_runner_path(&p.to_string_lossy());
    }
    if let Ok(env_bin) = std::env::var("EXEVERY_METAL_RUNNER_BIN") {
        if !env_bin.trim().is_empty() {
            return resolve_existing_or_sibling_runner_path(&env_bin);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            let mut candidates = vec![exe_dir.join("exevery-metal-runner")];
            if let Some(repo_root) = exe_dir.parent().and_then(|p| p.parent()) {
                candidates.push(repo_root.join("target/release/exevery-metal-runner"));
                candidates.push(repo_root.join("target/debug/exevery-metal-runner"));
                let runner_dir = repo_root.join("apps").join("exevery-metal-runner");
                for rel in [
                    ".build/release/exevery-metal-runner",
                    ".build/arm64-apple-macosx/release/exevery-metal-runner",
                    ".build/debug/exevery-metal-runner",
                    ".build/arm64-apple-macosx/debug/exevery-metal-runner",
                ] {
                    candidates.push(runner_dir.join(rel));
                }
            }
            if let Some(newest) = select_newest_existing_binary(&candidates) {
                return newest.to_string_lossy().to_string();
            }
        }
    }
    "exevery-metal-runner".to_string()
}

pub(super) fn select_newest_existing_binary(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates
        .iter()
        .filter(|c| c.is_file())
        .max_by_key(|c| {
            fs::metadata(c)
                .and_then(|m| m.modified())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
        })
        .cloned()
}

/// The runtime `launch-metal` runs on: `--runtime-dir` when it is a verified
/// bundle of `line`, else the line's verified bundle, downloaded and activated
/// when missing. Any other `--runtime-dir` is ignored. Dry runs, and stub or
/// skip-prepare modes, carry on without a runtime.
///
/// A new prefix is recorded as belonging to the line; a prefix of another
/// engine is refused, never rewritten.
pub(super) fn select_launch_runtime_for_line(
    line: &crate::host_metal_policy::RuntimeLine,
    data_dir: &Path,
    prefix_dir: &Path,
    runtime_dir_override: Option<&Path>,
    dry_run: bool,
) -> Result<Option<PathBuf>> {
    let harness_without_runtime = std::env::var("EXEVERY_ALLOW_STUB_RUNTIME").as_deref() == Ok("1")
        || std::env::var("EXEVERY_SKIP_AUTO_RUNTIME_PREPARE").as_deref() == Ok("1");
    let named = match runtime_dir_override {
        Some(dir) => match crate::runtime::validate_arm64_fex_runtime_dir(dir) {
            Ok(()) => Some(dir),
            // Whoever tries a runtime of their own must not get results of the installed one.
            Err(why) if crate::host_metal_policy::dev_unverified_runtime_allowed() => {
                return Err(why.context(format!("{} cannot be used", dir.display())));
            }
            // The app may name a folder that an update has just replaced.
            Err(why) => {
                eprintln!(
                    "note: {} is not used, but the installed runtime: {why:#}",
                    dir.display()
                );
                None
            }
        },
        None => None,
    };
    let dir = match named {
        Some(d) => d.to_path_buf(),
        None => match crate::runtime::select_arm64_fex_runtime(data_dir) {
            Ok(d) => d,
            Err(_) if dry_run || harness_without_runtime => return Ok(None),
            Err(_) => crate::runtime::ensure_arm64_fex_runtime_prepared(data_dir, &[data_dir])?,
        },
    };
    if !dry_run {
        crate::host_metal_policy::record_prefix_runtime_for(line, prefix_dir)?;
    }
    Ok(Some(dir))
}

fn installed_client(prefix: &Path, reg: &ExecutableRegistration) -> Option<String> {
    super::launcher_library::resolve(
        prefix,
        "installed_client",
        (&*reg.id, registration_uri(reg)),
    )
}

fn client_command(client: String, id: String, reg: &ExecutableRegistration) -> Vec<String> {
    let mut args: Vec<String> = super::launcher_library::call("client_command", (client, id));
    args.extend(client_game_args(reg));
    args
}

// A bare launch URI cannot carry the game's arguments. Hand the same
// argument vector to the installed client as on a fresh launch.
fn session_command(
    reg: &ExecutableRegistration,
    prefix: &Path,
) -> Result<(&'static str, Vec<String>)> {
    if uses_client(reg) && !client_game_args(reg).is_empty() {
        let client = installed_client(prefix, reg)
            .context("An installed launcher is needed to pass launch arguments")?;
        let id = client_game_id(reg).context("Missing launcher game ID")?;
        return Ok(("--forward-exec", client_command(client, id, reg)));
    }
    Ok(live_session_hand_off(reg))
}

/// A registered program as `start` should be given it inside a running
/// session: the store's launch URI when the registration goes through its
/// launcher, otherwise the program (a host path through Wine's `Z:`) and its
/// arguments.
pub(super) fn live_session_hand_off(reg: &ExecutableRegistration) -> (&'static str, Vec<String>) {
    if let Some(uri) = reg
        .launch_override
        .as_ref()
        .filter(|o| o.prefer_direct_exe != Some(true))
        .and_then(|o| o.launch_uri.as_deref())
        .map(str::trim)
        .filter(|u| !u.is_empty())
    {
        return ("--forward-uri", vec![uri.to_string()]);
    }
    let path = reg.path.trim();
    let guest = if path.starts_with('/') {
        format!("Z:{}", path.replace('/', "\\"))
    } else {
        path.to_string()
    };
    let mut args = vec![guest];
    args.extend(super::launcher_library::call::<Vec<String>>(
        "forward_arguments",
        (path, reg.args.clone()),
    ));
    ("--forward-exec", args)
}

fn forward_in_session(
    inst_dir: &Path,
    record: &InstanceRecord,
    prefix_dir: &Path,
    runtime_dir: Option<&Path>,
    runner_override: Option<&Path>,
    mode: &str,
    args: &[String],
) -> Result<std::process::Output> {
    let runner = resolve_metal_runner_binary(runner_override);
    let mut cmd = Command::new(&runner);
    cmd.arg(mode)
        .args(args)
        .env("WINEPREFIX", prefix_dir)
        // A client must use the running server's sync mode to join it.
        .envs(sync_mode_env(record.container_config.sync_mode))
        .envs([crate::edition::closed_modules_env(
            inst_dir.parent().and_then(Path::parent).unwrap_or(inst_dir),
            prefix_dir,
            Some(&record.container_config),
        )])
        .stdin(Stdio::null());
    if let Some(rt) = runtime_dir {
        cmd.env("EXEVERY_METAL_RUNTIME_DIR", rt);
    }
    super::launcher_library::bind_runner(&mut cmd);
    cmd.output()
        .with_context(|| format!("failed to run {runner} {mode}"))
}

/// Opens `registration_id` inside the instance's running session through the
/// runner (`--forward-exec` / `--forward-uri`). The runner never starts a
/// server: with no session running (a stale owner record) this fails and the
/// caller reports the original refusal.
pub fn forward_registration_to_live_session(
    inst_dir: &Path,
    record: &InstanceRecord,
    prefix_dir: &Path,
    registration_id: &str,
    runtime_dir: Option<&Path>,
    runner_override: Option<&Path>,
    reviewed: Option<&LifecycleGuard>,
    documents: &[String],
    program_args: &[String],
) -> Result<()> {
    let _scope = super::launcher_library::enter(inst_dir, record)?;
    let store = if let Some(guard) = reviewed {
        guard.check(inst_dir, record, &record.instance_id, Some(registration_id))?
    } else {
        read_registrations(inst_dir)?
    }
    .context("the instance has no registered programs")?;
    let reg = store
        .registrations
        .iter()
        .find(|r| r.id == registration_id)
        .with_context(|| format!("registration {registration_id} not found"))?;
    let mut reg = reg.clone();
    let adjustment = if std::env::var("EXEVERY_ALLOW_STUB_RUNTIME").as_deref() == Ok("1") {
        None
    } else {
        let data = inst_dir.parent().and_then(Path::parent).unwrap_or(inst_dir);
        crate::edition::prepare_program(data, inst_dir, record, &store, &mut reg, true)?
    };
    if !documents.is_empty()
        && reg.path.starts_with(STORED_INSTANCES_ROOT)
        && reviewed.is_some()
        && reg
            .launch_override
            .as_ref()
            .and_then(|o| o.launch_uri.as_ref())
            .is_none()
    {
        let data = inst_dir
            .parent()
            .and_then(Path::parent)
            .context("Missing library")?;
        let file = resolve_host_metal_executable_path(data, inst_dir, prefix_dir, &reg.path)
            .context("Missing registered executable")?;
        reg.path = file.to_str().context("Invalid executable path")?.to_owned();
    }
    reg.args.extend_from_slice(program_args);
    let (mut mode, mut args) = session_command(&reg, prefix_dir)?;
    anyhow::ensure!(
        program_args.is_empty() || mode == "--forward-exec",
        "A launcher link cannot receive program arguments"
    );
    if !documents.is_empty() {
        anyhow::ensure!(
            mode == "--forward-exec" && !uses_client(&reg),
            "A launcher cannot receive documents"
        );
        args.extend_from_slice(documents);
    }
    // A link whose handler only the user's classes name: Wine's `start`
    // cannot find it, so run that handler with the link instead.
    if mode == "--forward-uri" {
        if let Some(command) = args
            .first()
            .and_then(|uri| super::session::user_only_uri_handler(prefix_dir, uri))
        {
            mode = "--forward-exec";
            args = command;
        }
    }
    let output = forward_in_session(
        inst_dir,
        record,
        prefix_dir,
        runtime_dir,
        runner_override,
        mode,
        &args,
    )?;
    if output.status.success()
        && let Some(adjustment) = adjustment
    {
        adjustment.accepted();
    }
    match output.status.code() {
        Some(0) => write_json(&json!({
            "ok": true,
            "mode": "forwarded_to_running_session",
            "message": format!("{} opened in the running {}", reg.label, record.instance_id),
            "instance_id": record.instance_id,
            "registration_id": reg.id,
        })),
        Some(3) => bail!("no session is running to take {}", reg.label),
        _ => bail!(
            "handing {} to the running session failed: {}",
            reg.label,
            // The runner reports a refusal on stderr and the status `start`
            // returned on stdout; either says why.
            String::from_utf8_lossy(&[output.stderr.as_slice(), output.stdout.as_slice()].concat())
                .lines()
                .filter(|l| l.starts_with("EXEVERY_FORWARD"))
                .collect::<Vec<_>>()
                .join("; ")
        ),
    }
}

// A legacy recipe belongs to its own executable. Its arguments and working
// directory must not follow a user who selected a different program.
pub fn launch_recipe_for_registration(
    inst_dir: &Path,
    instance_id: &str,
    registration: &mut ExecutableRegistration,
) -> Option<CompatibilityRecipe> {
    let recipe = read_compatibility_recipe(inst_dir)?;
    if let Some(target) = recipe
        .target_exe
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let path = if target.as_bytes().get(1) == Some(&b':')
            || Path::new(target).is_absolute()
            || !inst_dir.join("shared/primary-asset").is_dir()
        {
            target.to_string()
        } else {
            let relative = target.trim_start_matches(['/', '\\']);
            format!("{STORED_INSTANCES_ROOT}{instance_id}/shared/primary-asset/{relative}")
        };
        if registration.is_user_choice() {
            let selected = registration.path.replace('\\', "/");
            let candidate = path.replace('\\', "/");
            if selected != candidate
                && !(selected.as_bytes().get(1) == Some(&b':')
                    && selected.eq_ignore_ascii_case(&candidate))
            {
                return None;
            }
        } else {
            registration.path = path;
        }
    }
    if !recipe.launch_args.is_empty()
        && (!registration.is_user_choice() || registration.args.is_empty())
    {
        registration.args = recipe.launch_args.clone();
    }
    Some(recipe)
}

// Document paths are per invocation. Never put them in a registration, profile
// or recipe, or hand them to a storefront's URI handler.
fn document_arguments(documents: &[PathBuf]) -> Result<Vec<String>> {
    anyhow::ensure!(documents.len() <= 32, "Too many documents");
    documents
        .iter()
        .map(|path| {
            let name = path.to_str().context("Invalid document path")?;
            anyhow::ensure!(
                path.is_absolute()
                    && !name.contains(['\\', ':', '"'])
                    && !name.chars().any(char::is_control)
                    && std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file()),
                "Expected a local document"
            );
            Ok(format!("Z:{}", name.replace('/', "\\")))
        })
        .collect()
}

pub fn cmd_container_launch_with_documents(
    data_dir: &Path,
    instance_id: &str,
    registration_id: Option<&str>,
    utility_override: Option<&str>,
    runner_override: Option<&Path>,
    runtime_dir_override: Option<&Path>,
    dry_run: bool,
    utility_args: &[String],
    lifecycle_guard: Option<&str>,
    documents: &[PathBuf],
    program_args: &[String],
    game_mode: Option<bool>,
) -> Result<()> {
    if !matches!(
        Path::new(instance_id).components().next(),
        Some(std::path::Component::Normal(_))
    ) || Path::new(instance_id).components().count() != 1
    {
        bail!("UNRESOLVED invalid instance ID")
    }
    let inst_dir = instance_dir(data_dir, instance_id);
    let existed_before = inst_dir.join("instance.json").is_file();
    let reviewed = lifecycle_guard
        .map(serde_json::from_str::<LifecycleGuard>)
        .transpose()?;
    anyhow::ensure!(
        (documents.is_empty() && program_args.is_empty())
            || (reviewed.is_some() && registration_id.is_some() && utility_override.is_none()),
        "Opening documents requires a reviewed executable"
    );
    anyhow::ensure!(
        program_args.len() <= 64
            && program_args.iter().all(|arg| !arg.trim().is_empty()
                && arg.len() <= 2048
                && !arg.chars().any(char::is_control)),
        "Invalid program arguments"
    );
    let documents = document_arguments(documents)?;
    if reviewed.is_some() {
        anyhow::ensure!(
            existed_before && utility_override.is_none(),
            "The selected app changed. Reopen its settings."
        );
    }
    if !existed_before {
        let slug = instance_id.split('.').next().unwrap_or(instance_id);
        create_container_with_runtime(data_dir, instance_id, slug, runtime_dir_override)?;
    }
    // Installation keeps this lock through its final persisted state. A clean
    // cancellation receipt must not permit a replacement launch to race the
    // old producer's final state write. Stop intentionally does not take it.
    let _action_lock = crate::instance::InstanceActionLock::acquire(&inst_dir, instance_id)?;
    let mut record = read_instance(&inst_dir)?;
    let _scope = super::launcher_library::enter(&inst_dir, &record)?;
    if let Some(guard) = &reviewed {
        let store = guard.check(&inst_dir, &record, instance_id, registration_id)?;
        if !program_args.is_empty() {
            let store = store.as_ref().context("Missing reviewed program")?;
            let app = store
                .registrations
                .iter()
                .find(|reg| Some(reg.id.as_str()) == registration_id)
                .context("Missing registered program")?;
            anyhow::ensure!(
                !(store.primary_registration_id == app.id
                    && (record.container_config.game_launcher
                        || is_launcher_container(
                            &record.profile_slug,
                            &record.instance_id,
                            record.container_config.store_preset.as_deref()
                        )))
                    && (uses_client(app)
                        || app
                            .launch_override
                            .as_ref()
                            .and_then(|o| o.launch_uri.as_deref())
                            .unwrap_or_default()
                            .is_empty()),
                "Program arguments require a direct executable or a client that accepts arguments"
            );
        }
        if !documents.is_empty() {
            let store = store.context("Opening documents requires a reviewed registration")?;
            let app = store
                .registrations
                .iter()
                .find(|reg| Some(reg.id.as_str()) == registration_id)
                .context("Missing registered program")?;
            anyhow::ensure!(
                app.path.to_ascii_lowercase().ends_with(".exe")
                    && !super::launcher_library::call::<bool>(
                        "store_game",
                        (&*app.id, registration_uri(app))
                    )
                    && app.launch_override.as_ref().is_none_or(|o| {
                        o.launch_uri.as_deref().unwrap_or_default().is_empty()
                            && o.store_app_id.as_deref().unwrap_or_default().is_empty()
                            && o.epic_catalog_id.as_deref().unwrap_or_default().is_empty()
                    })
                    && !(store.primary_registration_id == app.id
                        && (record.container_config.game_launcher
                            || is_launcher_container(
                                &record.profile_slug,
                                &record.instance_id,
                                record.container_config.store_preset.as_deref()
                            ))),
                "A launcher cannot receive documents"
            );
        }
    }
    super::drives::check_launch_drives(&inst_dir, registration_id, utility_override.is_some())?;
    auto_heal_single_file_portable_instance(&inst_dir, &mut record);
    // With what the user changed in a game since.
    if let Ok(prefix_dir) = resolve_container_prefix_dir(&inst_dir, &record) {
        super::commands::import_stats_overlay_conf(&prefix_dir, &mut record);
        if let Err(err) =
            super::launch_env::refresh_stats_overlay_conf(&prefix_dir, &record.container_config)
        {
            eprintln!("the overlay's settings file stays as it was: {err:#}");
        }
    }

    anyhow::ensure!(
        utility_args.is_empty() || utility_override.is_some_and(|value| value.starts_with("exe:")),
        "utility arguments require a selected Windows executable or installer"
    );
    let is_custom_utility = utility_override
        .map(str::trim)
        .is_some_and(|u| u.starts_with("exe:") || u.starts_with("url:"));
    let is_launcher = record.container_config.game_launcher
        || is_launcher_container(
            &record.profile_slug,
            &record.instance_id,
            record.container_config.store_preset.as_deref(),
        );
    if !is_launcher || is_custom_utility {
        crate::edition::enforce_capability_flag(
            data_dir,
            crate::edition::CapabilityKey::CustomAppInstall,
        )?;
    }

    crate::edition::check_launch(data_dir, instance_id)?;

    let running_ids = running_container_session_ids(data_dir, Some(instance_id));
    let running_count = u32::try_from(running_ids.len()).unwrap_or(u32::MAX);
    crate::edition::enforce_capability_limit(
        data_dir,
        crate::edition::CapabilityKey::ConcurrentSessionLimit,
        running_count,
    )
    .map_err(|err| err.context(running_instances_marker(&running_ids)))?;
    if running_count >= 1 {
        crate::edition::enforce_capability_flag(
            data_dir,
            crate::edition::CapabilityKey::GameModeMultiInstance,
        )?;
    }

    // Performance presets (Metal HUD, sync mode) an edition withholds are left
    // out of this launch rather than refusing it; the saved settings stay.
    let pro_settings_skipped = if uses_performance_presets(&record.container_config) {
        match crate::edition::enforce_capability_flag(
            data_dir,
            crate::edition::CapabilityKey::GameModePerformancePresets,
        ) {
            Ok(_) => Vec::new(),
            Err(err)
                if err
                    .downcast_ref::<crate::edition::CapabilityGateError>()
                    .is_some() =>
            {
                without_performance_presets(&mut record.container_config)
            }
            Err(err) => return Err(err),
        }
    } else {
        Vec::new()
    };
    let mut pro_settings_skipped = pro_settings_skipped;
    pro_settings_skipped.extend(crate::edition::leave_out(
        data_dir,
        &mut record.container_config,
    )?);
    // So is a custom controller mapping set through the environment
    // (`map_controllers` is not one).
    if leave_out_controller_mapping_env(data_dir, &mut record.container_config.custom_env)? {
        pro_settings_skipped.push("controller_mapping");
    }
    enforce_custom_env_capabilities(data_dir, &record.container_config.custom_env)?;

    let prefix_dir = resolve_container_prefix_dir(&inst_dir, &record)?;

    // Runtime selection, and the prefix's runtime association, are settled
    // before anything touches the prefix (see `host_metal_policy`).
    // A missing record does not mean the folder was empty. A failed launch
    // must leave the environment available for retry or explicit removal.
    let resolved_rt_buf = select_launch_runtime_for_line(
        &crate::host_metal_policy::ARM64_FEX,
        data_dir,
        &prefix_dir,
        runtime_dir_override,
        dry_run,
    )?;

    // Task Manager belongs to the running session. Never compete with its
    // owner for a second launch or restart it if shutdown wins the race.
    if !dry_run && utility_override == Some("taskmgr") && is_host_metal_prefix_running(&prefix_dir)
    {
        let _session = metal_instance_control::try_session_read_lock(&inst_dir)?
            .context("Windows session is closing")?;
        anyhow::ensure!(
            is_host_metal_prefix_running(&prefix_dir)
                && super::session::session_revision(&inst_dir)?.is_some(),
            "Windows session ended"
        );
        let result = forward_in_session(
            &inst_dir,
            &record,
            &prefix_dir,
            resolved_rt_buf.as_deref(),
            runner_override,
            "--forward-exec",
            &[r"C:\windows\system32\taskmgr.exe".to_owned()],
        )?;
        anyhow::ensure!(
            result.status.success(),
            "Windows Task Manager could not open in the running session"
        );
        return write_json(&json!({
            "ok": true, "mode": "forwarded_to_running_session",
            "instance_id": instance_id, "utility": "taskmgr"
        }));
    }

    // "Run Installer (.exe)" in an existing app: snapshot the prefix first so
    // the install can be undone. Never fails the launch; a skip is reported.
    if !dry_run && existed_before && is_custom_utility {
        let _ = crate::snapshot::auto_snapshot_before_install(&inst_dir);
    }

    let control = if dry_run {
        None
    } else {
        match metal_instance_control::prepare(&inst_dir, &prefix_dir) {
            Ok(control) => Some(control),
            // The instance is already running (a launcher, say) and one of its
            // registered programs was asked for: hand it to that session, as
            // opening a second program does on Windows, instead of refusing.
            Err(err)
                if utility_override.is_none()
                    && registration_id.is_some()
                    && format!("{err:#}").contains("existing live/stale owner") =>
            {
                return forward_registration_to_live_session(
                    &inst_dir,
                    &record,
                    &prefix_dir,
                    registration_id.unwrap_or_default(),
                    resolved_rt_buf.as_deref(),
                    runner_override,
                    reviewed.as_ref(),
                    &documents,
                    program_args,
                )
                .map_err(|forward_err| err.context(format!("{forward_err:#}")));
            }
            Err(err) => return Err(err),
        }
    };
    // Until the runner is spawned, a failed launch retires the record it just
    // published rather than leaving one no owner will ever resolve.
    let unspawned = control.as_ref().map(|(_, token, _)| {
        metal_instance_control::UnspawnedLaunch::new(&inst_dir, &prefix_dir, token)
    });
    let store = if let Some(guard) = &reviewed {
        guard.check(&inst_dir, &record, instance_id, registration_id)?
    } else {
        read_registrations(&inst_dir)?
    };

    let active_client_path = active_launcher_path(&prefix_dir);
    let mut selected_reg = if let Some(util) =
        utility_override.map(str::trim).filter(|s| !s.is_empty())
    {
        if let Some(raw_uri) = util.strip_prefix("url:") {
            // A link opened the way Windows opens one (`start <link>`): the
            // handler its scheme names in the registry gets it. Starts the
            // session of an app whose link handler is not a launcher that
            // must be up first (`container open-uri` reports which).
            let uri = raw_uri.trim();
            super::session::uri_scheme(uri).ok_or_else(|| anyhow::anyhow!("not a URI: {uri}"))?;
            ExecutableRegistration {
                id: "open-uri".to_string(),
                label: uri.to_string(),
                path: "C:/windows/command/start.exe".to_string(),
                args: vec![uri.to_string()],
                source: RegistrationSource::UserSelected,
                confidence: RegistrationConfidence::UserConfirmed,
                launch_override: None,
                icon_path: None,
            }
        } else if let Some(raw_exe) = util.strip_prefix("exe:") {
            let exe_path = raw_exe.trim();
            let is_msi = exe_path.to_ascii_lowercase().ends_with(".msi");
            let (path, mut args) = if is_msi {
                (
                    "msiexec.exe".to_string(),
                    vec!["/i".to_string(), exe_path.to_string()],
                )
            } else {
                (exe_path.to_string(), Vec::new())
            };
            args.extend_from_slice(utility_args);
            ExecutableRegistration {
                id: "custom-installer".to_string(),
                label: exe_path.to_string(),
                path,
                args,
                source: RegistrationSource::UserSelected,
                confidence: RegistrationConfidence::UserConfirmed,
                launch_override: None,
                icon_path: None,
            }
        } else {
            ExecutableRegistration {
                id: format!("utility-{util}"),
                label: util.to_string(),
                path: util.to_string(),
                args: Vec::new(),
                source: RegistrationSource::UserSelected,
                confidence: RegistrationConfidence::UserConfirmed,
                launch_override: None,
                icon_path: None,
            }
        }
    } else if let Some(store_ref) = &store {
        if let Some(req_id) = registration_id {
            store_ref
                .registrations
                .iter()
                .find(|r| r.id == req_id)
                .ok_or_else(|| anyhow::anyhow!("registration {req_id} not found in {instance_id}"))?
                .clone()
        } else {
            store_ref.primary_registration()?.clone()
        }
    } else {
        let preset = record
            .container_config
            .store_preset
            .as_deref()
            .and_then(|id| super::launcher_library::preset(id, &active_client_path, true))
            .unwrap_or_else(|| {
                let (id, label, path, args) =
                    recover_missing_registration_for_host_metal(&inst_dir, &record).unwrap_or((
                        "main",
                        record.display_name.as_str(),
                        "C:/windows/explorer.exe".to_string(),
                        Vec::new(),
                    ));
                super::launcher_library::Preset {
                    id: id.into(),
                    label: label.into(),
                    path,
                    args,
                }
            });
        ExecutableRegistration {
            id: preset.id,
            label: preset.label,
            path: preset.path,
            args: preset.args,
            source: RegistrationSource::ProfileHint,
            confidence: RegistrationConfidence::High,
            launch_override: None,
            icon_path: None,
        }
    };
    // A program the user added to a launcher's environment is an ordinary one.
    // Adding asks as well; an edition's answer may have changed since.
    if utility_override.is_none()
        && is_user_added_program(store.as_ref(), &selected_reg)
        && is_launcher
    {
        crate::edition::enforce_capability_flag(
            data_dir,
            crate::edition::CapabilityKey::CustomAppInstall,
        )?;
    }

    let effective_runtime_dir = resolved_rt_buf.as_deref();

    // DLLs are added only while no Wine session uses the prefix. The locks held
    // here keep a new one from starting.
    let at_rest = !dry_run && metal_instance_control::prefix_quiet(&prefix_dir).is_ok();
    if at_rest {
        let _ = self_heal_container_from_launch_logs(
            &inst_dir,
            &prefix_dir,
            &record.container_config,
            effective_runtime_dir,
            crate::redist::enabled(data_dir),
        );
    }

    let active_recipe = if utility_override.is_none() {
        launch_recipe_for_registration(&inst_dir, &record.instance_id, &mut selected_reg)
    } else {
        None
    };

    let mut target_executables: Vec<String> = vec![selected_reg.path.clone()];
    if let Some(store_ref) = &store {
        for reg in &store_ref.registrations {
            target_executables.push(reg.path.clone());
        }
    }

    if let Some(ovr) = selected_reg.launch_override.as_mut() {
        if leave_out_controller_mapping_env(data_dir, &mut ovr.env_overrides)?
            && !pro_settings_skipped.contains(&"controller_mapping")
        {
            pro_settings_skipped.push("controller_mapping");
        }
    }
    if let Some(ref ovr) = selected_reg.launch_override {
        if let Some(gfx) = ovr.graphics_backend {
            if gfx != GraphicsBackend::Auto {
                crate::edition::enforce_capability_flag(
                    data_dir,
                    crate::edition::CapabilityKey::GameModeRendererSelection,
                )?;
            }
        }
        enforce_custom_env_capabilities(data_dir, &ovr.env_overrides)?;
    }

    // Link D: to the portable game folder before Wine first starts in the
    // prefix: mountmgr would otherwise give D: to a mounted disk image. Never
    // for a store container or an empty folder, where D: may be the user's own
    // drive with the launcher's library.
    let primary_asset_dir = inst_dir.join("shared/primary-asset");
    let is_store_container = is_store_game_container(
        &record.profile_slug,
        &record.instance_id,
        record.container_config.store_preset.as_deref(),
    );
    if !is_store_container
        && primary_asset_dir.is_dir()
        && find_primary_exe_in_dir(&primary_asset_dir).is_some()
    {
        let _ = ensure_embedded_pe_exe_aliases(&primary_asset_dir);
        link_dosdevices_d_to_game_dir(&prefix_dir, &primary_asset_dir);
    } else {
        for cand_exe in &target_executables {
            let norm = cand_exe.replace('\\', "/");
            if norm.starts_with("D:/") || norm.starts_with("d:/") {
                let _ =
                    resolve_host_metal_executable_path(data_dir, &inst_dir, &prefix_dir, cand_exe);
            }
        }
    }

    let runtime_failures = if dry_run {
        Vec::new()
    } else if !at_rest {
        vec!["the app's last Windows session has not ended yet".to_string()]
    } else {
        provision_windows_runtimes(
            data_dir,
            &prefix_dir,
            &record.container_config,
            effective_runtime_dir,
            &target_executables,
        )
    };
    for failure in &runtime_failures {
        eprintln!("note: Windows runtime file not added: {failure}");
    }
    if !dry_run
        && let Err(error) = super::share_folder::sync_shared_folder(data_dir, &prefix_dir, &record)
    {
        eprintln!("note: shared folder unavailable: {error:#}");
    }
    // Runner owns all Wine setup spawns and prefix repair.
    super::controller::write_conf(&super::controller::ControllerTarget {
        data_dir,
        inst_dir: &inst_dir,
        prefix_dir: &prefix_dir,
        config: &record.container_config,
    })?;
    let mut env_map = prepare_launch_environment(
        &prefix_dir,
        &record.container_config,
        selected_reg.launch_override.as_ref(),
        effective_runtime_dir,
        &target_executables,
    )?;
    if let Some(enabled) = game_mode {
        env_map.insert(
            "EXEVERY_GAME_MODE".into(),
            if enabled { "1" } else { "0" }.into(),
        );
    }
    // Keep adjustment settings out of every persistent config and the shared
    // compatdb. The next owner has its own directory and its normal rules.
    let adjustment = if !dry_run
        && utility_override.is_none()
        && std::env::var("EXEVERY_ALLOW_STUB_RUNTIME").as_deref() != Ok("1")
        && let Some(store) = store.as_ref()
    {
        crate::edition::prepare_program(
            data_dir,
            &inst_dir,
            &record,
            store,
            &mut selected_reg,
            false,
        )?
    } else {
        None
    };
    // Keep extra arguments out of the saved registration and any pending adjustment.
    selected_reg.args.extend_from_slice(program_args);
    if let Some(adjustment) = &adjustment
        && let Some((session, _, _)) = &control
    {
        adjustment.set_rules(
            session,
            &prefix_dir,
            &selected_reg,
            effective_runtime_dir,
            &mut env_map,
        )?;
    }
    apply_game_ids(&selected_reg, &mut env_map);
    for (name, value) in crate::edition::launch_environment(data_dir) {
        env_map
            .entry(name.to_string())
            .or_insert_with(|| value.to_string());
    }
    super::launch_env::finish_launch_environment(
        data_dir,
        &prefix_dir,
        &record.container_config,
        &mut env_map,
    );

    // Resolve the route before passing arguments to the selected program.
    let resolved_selected_exe =
        resolve_host_metal_executable_path(data_dir, &inst_dir, &prefix_dir, &selected_reg.path);
    let direct_exe_exists = resolved_selected_exe.is_some();

    let installed_client = installed_client(&prefix_dir, &selected_reg);
    let mut resolved_working_dir: Option<PathBuf> = None;
    let mut wine_args: Vec<String> = Vec::new();
    let route = store_launch_route(&selected_reg, installed_client.is_some(), direct_exe_exists);
    let mut launcher_link = None;
    if utility_override.is_none()
        && record.container_config.game_launcher
        && record.profile_slug == "raw-onboarding"
        && let Some(main) = store.as_ref().and_then(|s| s.primary_registration().ok())
        && let Some(launcher) =
            crate::install_recipe::Recipe::installed_launcher(&inst_dir, &main.path)?
    {
        if let StoreLaunchRoute::Uri(uri) = &route
            && let Some(arg) = launcher.link_arg(uri)
            && resolve_host_metal_executable_path(data_dir, &inst_dir, &prefix_dir, &main.path)
                .is_some()
        {
            launcher_link = Some((main, arg));
        }
        if launcher_link.is_some() || selected_reg.id == main.id {
            env_map.extend(launcher.environment().iter().cloned());
        }
    }
    anyhow::ensure!(
        program_args.is_empty() || !matches!(route, StoreLaunchRoute::Uri(_)),
        "A launcher link cannot receive program arguments"
    );
    anyhow::ensure!(
        documents.is_empty() || route == StoreLaunchRoute::Direct,
        "A launcher cannot receive documents"
    );
    if let Some((main, arg)) = launcher_link {
        wine_args.push(main.path.clone());
        wine_args.extend(main.args.iter().cloned());
        wine_args.push(arg);
    } else if let StoreLaunchRoute::Client(app_id) = &route {
        wine_args = client_command(
            installed_client.context("Missing launcher client")?,
            app_id.clone(),
            &selected_reg,
        );
    } else if let StoreLaunchRoute::Uri(uri) = &route {
        if uses_client(&selected_reg) && !client_game_args(&selected_reg).is_empty() {
            bail!("An installed launcher is needed to pass launch arguments")
        }
        let available = resolve_host_metal_executable_path(
            data_dir,
            &inst_dir,
            &prefix_dir,
            &active_client_path,
        )
        .is_some_and(|p| p.is_file());
        wine_args = super::launcher_library::call(
            "uri_command",
            (uri.as_str(), &*active_client_path, available),
        );
    } else {
        let mut target_path: String = super::launcher_library::resolve(
            &prefix_dir,
            "direct_target",
            (&*selected_reg.id, &*selected_reg.path, &*active_client_path),
        );
        if let Some(host_exe) =
            resolve_host_metal_executable_path(data_dir, &inst_dir, &prefix_dir, &target_path)
        {
            if let Some(parent) = host_exe.parent() {
                resolved_working_dir = Some(parent.to_path_buf());
            }
            // A 32-bit DirectDraw game gets cnc-ddraw, which carries the app's
            // classic-game settings (window mode among them).
            if let Err(err) = stage_arm64_pe32_ddraw_if_needed(
                data_dir,
                &prefix_dir,
                &host_exe,
                &record.container_config,
                &mut env_map,
            ) {
                eprintln!("EXEVERY_CLASSIC_DDRAW_STAGE_FAILED {err:#}");
            }
            if target_path.trim().starts_with(STORED_INSTANCES_ROOT) {
                target_path = host_exe.to_string_lossy().to_string();
            }
        }
        let cross =
            super::launch_env::arm64_fex_bundle_has_cross_process_swapchains(effective_runtime_dir);
        let args: Vec<String> = super::launcher_library::call(
            "direct_arguments",
            (
                &*selected_reg.id,
                &*target_path,
                selected_reg.args.clone(),
                cross,
            ),
        );
        wine_args.push(target_path);
        wine_args.extend(args);
    }

    wine_args.extend(documents);
    if let Some(ref recipe) = active_recipe {
        if let Some(ref wdir_raw) = recipe
            .working_dir
            .as_ref()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
        {
            let clean_rel = wdir_raw.trim_start_matches(['/', '\\']);
            let direct = Path::new(wdir_raw);
            let norm_wdir = wdir_raw.replace('\\', "/");
            if direct.is_absolute() && direct.is_dir() {
                let cur_is_subdir_of_direct = resolved_working_dir
                    .as_ref()
                    .is_some_and(|cur| cur != direct && cur.starts_with(direct) && cur.is_dir());
                if cur_is_subdir_of_direct {
                    link_dosdevices_d_to_game_dir(&prefix_dir, direct);
                    env_map.insert(
                        "EXEVERY_DOSDEVICES_D_TARGET".to_string(),
                        direct.to_string_lossy().to_string(),
                    );
                } else {
                    resolved_working_dir = Some(direct.to_path_buf());
                }
            } else if inst_dir
                .join("shared/primary-asset")
                .join(clean_rel)
                .is_dir()
            {
                resolved_working_dir = Some(inst_dir.join("shared/primary-asset").join(clean_rel));
            } else if inst_dir.join(clean_rel).is_dir() {
                resolved_working_dir = Some(inst_dir.join(clean_rel));
            } else if let Some(rest) = norm_wdir
                .strip_prefix("C:/")
                .or_else(|| norm_wdir.strip_prefix("c:/"))
            {
                let cand = prefix_dir.join("drive_c").join(rest);
                if cand.is_dir() {
                    resolved_working_dir = Some(cand);
                }
            }
        }
    }

    if !env_map.contains_key("EXEVERY_DOSDEVICES_D_TARGET") {
        let uses_d_drive = wine_args.first().is_some_and(|a| {
            let n = a.replace('\\', "/");
            n.starts_with("D:/") || n.starts_with("d:/")
        }) || {
            let n = selected_reg.path.replace('\\', "/");
            n.starts_with("D:/") || n.starts_with("d:/")
        };
        if uses_d_drive {
            let link_d = prefix_dir.join("dosdevices/d:");
            if let Ok(target) = fs::read_link(&link_d) {
                if target.is_dir() {
                    env_map.insert(
                        "EXEVERY_DOSDEVICES_D_TARGET".to_string(),
                        target.to_string_lossy().to_string(),
                    );
                }
            }
        }
    }

    let runner_bin = resolve_metal_runner_binary(runner_override);

    if dry_run || std::env::var("EXEVERY_ALLOW_STUB_RUNTIME").as_deref() == Ok("1") {
        return write_json(&json!({
            "ok": true,
            "mode": "dry_run",
            "message": format!("3D Metal dry-run ready for {} ({})", instance_id, selected_reg.id),
            "instance_id": instance_id,
            "registration_id": selected_reg.id,
            "runner": runner_bin,
            "wine_args": wine_args,
            "working_dir": resolved_working_dir.as_ref().map(|p| p.to_string_lossy().to_string()),
            "prefix_dir": prefix_dir.to_string_lossy(),
            "env": env_map,
        }));
    }

    let logs_dir = inst_dir.join("logs");
    fs::create_dir_all(&logs_dir)?;
    prune_oversized_container_logs(&logs_dir, 16 * 1024 * 1024);
    let log_path = logs_dir.join(format!("metal-launch-{}.log", selected_reg.id));
    // A new file, not a truncated one: its creation time is when this launch
    // began, which `container last-exit` measures the session from.
    let _ = fs::remove_file(&log_path);
    let mut log_file = fs::File::create(&log_path)
        .with_context(|| format!("failed to create {}", log_path.display()))?;
    for failure in &runtime_failures {
        let _ = writeln!(log_file, "note: Windows runtime file not added: {failure}");
    }
    let log_err = log_file.try_clone()?;

    let mut cmd = Command::new(&runner_bin);
    if let Some(ref wdir) = resolved_working_dir {
        if wdir.is_dir() {
            cmd.current_dir(wdir);
        }
    } else if let Some(first_arg) = wine_args.first() {
        let normalized = first_arg.replace('\\', "/");
        if let Some(rel) = normalized
            .strip_prefix("C:/")
            .or_else(|| normalized.strip_prefix("c:/"))
        {
            let host_exe = prefix_dir.join("drive_c").join(rel);
            if let Some(parent) = host_exe.parent() {
                if parent.is_dir() {
                    cmd.current_dir(parent);
                }
            }
        }
    }
    // Wine may reparent workers when a bootstrap program exits. The tag
    // correlates their windows with this invocation, never authorizes input.
    let window_run = format!(
        "{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    cmd.args(&wine_args)
        .envs(&env_map)
        .env("EXEVERY_WINDOW_RUN", window_run)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log_file))
        .stderr(Stdio::from(log_err));
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }

    let (control_path, control_token, _launch_lock) =
        control.context("UNRESOLVED launch control")?;
    // Re-bound after the lock so it drops first: retiring happens under the lock.
    let unspawned = unspawned;
    cmd.env("EXEVERY_OWNED_CONTROL_DIR", &control_path)
        .env("EXEVERY_OWNED_CONTROL_TOKEN", &control_token)
        .env("EXEVERY_OWNED_INSTANCE_PATH", inst_dir.canonicalize()?);
    super::launcher_library::bind_runner(&mut cmd);
    let mut child = cmd.spawn().with_context(|| {
        format!("failed to spawn macOS 3D Metal runner {runner_bin} for container {instance_id}")
    })?;
    if let Some(unspawned) = unspawned {
        unspawned.spawned();
    }

    if let Err(readiness_error) = metal_instance_control::ready(&inst_dir, &prefix_dir, &mut child)
    {
        // Keep the child, whose only waiter this is, until it is cancelled and
        // reaped: a failed handshake does not transfer ownership.
        let cleanup = metal_instance_control::cancel_failed_launch(
            &mut child,
            &inst_dir,
            &prefix_dir,
            &control_token,
        );
        return Err(readiness_error.context(cleanup));
    }
    if let Some(adjustment) = adjustment {
        adjustment.accepted();
    }
    write_json(&json!({
        "ok": true,
        "mode": "spawned",
        "message": format!("3D Metal container {} launched (pid {})", instance_id, child.id()),
        "pid": child.id(),
        "instance_id": instance_id,
        "registration_id": selected_reg.id,
        "runner": runner_bin,
        "wine_args": wine_args,
        "log_path": log_path.to_string_lossy(),
        "prefix_dir": prefix_dir.to_string_lossy(),
        "graphics_backend": env_map.get("EXEVERY_GRAPHICS_BACKEND"),
        "pro_settings_skipped": pro_settings_skipped,
    }))
}

/// `[running_instances:a,b]`, attached to a refusal over the session limit so
/// the UI can offer to quit what is in the way. Instance ids are slugs with
/// dots, so they need no escaping inside the marker.
pub(super) fn running_instances_marker(ids: &[String]) -> String {
    format!("[running_instances:{}]", ids.join(","))
}

/// Whether a container's settings use any performance preset an edition may
/// withhold.
pub(super) fn uses_performance_presets(cfg: &ContainerConfig) -> bool {
    cfg.metal_hud_enabled || cfg.sync_mode != SyncMode::Msync
}

/// Leaves a custom controller mapping set through the environment
/// (`game_mode_controller_mapping`) out of `env_map` for one launch when the
/// edition withholds it, and says whether it did. `env_map` is the launch's
/// own copy: the saved settings are not touched.
pub(super) fn leave_out_controller_mapping_env(
    data_dir: &Path,
    env_map: &mut BTreeMap<String, String>,
) -> Result<bool> {
    if !has_controller_mapping_env(env_map) {
        return Ok(false);
    }
    match crate::edition::enforce_capability_flag(
        data_dir,
        crate::edition::CapabilityKey::GameModeControllerMapping,
    ) {
        Ok(_) => Ok(false),
        Err(err)
            if err
                .downcast_ref::<crate::edition::CapabilityGateError>()
                .is_some() =>
        {
            without_controller_mapping_env(env_map);
            Ok(true)
        }
        Err(err) => Err(err),
    }
}

/// Resets the performance presets to their defaults for one launch, naming
/// each one that was on.
pub(super) fn without_performance_presets(cfg: &mut ContainerConfig) -> Vec<&'static str> {
    let mut skipped = Vec::new();
    if cfg.metal_hud_enabled {
        cfg.metal_hud_enabled = false;
        skipped.push("metal_hud");
    }
    if cfg.sync_mode != SyncMode::Msync {
        cfg.sync_mode = SyncMode::Msync;
        skipped.push("sync_mode");
    }
    skipped
}

pub(super) fn prune_oversized_container_logs(logs_dir: &Path, max_bytes: u64) {
    let Ok(entries) = fs::read_dir(logs_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("log") {
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() && meta.len() > max_bytes {
                if let Ok(file) = fs::OpenOptions::new().write(true).open(&path) {
                    let _ = file.set_len(0);
                }
            }
        }
    }
}

/// A program shortcut the user added to an environment (`container
/// add-program`), as opposed to its launcher or a game found in its library.
fn is_user_added_program(
    store: Option<&crate::registration::RegistrationStore>,
    selected: &ExecutableRegistration,
) -> bool {
    selected.source == RegistrationSource::UserSelected
        && store.is_some_and(|store| store.primary_registration_id != selected.id)
}
