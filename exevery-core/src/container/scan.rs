use super::launcher_library as library;
use super::*;

/// The settings UI and renderer must exclude the same programs as the core.
pub(super) static LAUNCHER_HELPER_EXECUTABLES: std::sync::LazyLock<Vec<&'static str>> =
    std::sync::LazyLock::new(|| {
        serde_json::from_str(include_str!(
            "../../../apps/web-ui/src/app/launcherHelpers.json"
        ))
        .expect("valid bundled launcher helper names")
    });

pub(super) fn user_handler(prefix: &Path, scheme: &str, relative: &str) -> Option<String> {
    let users = prefix.join("drive_c/users");
    // Check an installed candidate before parsing the whole user hive.
    for entry in fs::read_dir(users).ok()?.flatten() {
        let exe = entry.path().join(relative);
        if !exe.is_file() || !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let owner = super::session::uri_handler_in_hive(&prefix.join("user.reg"), scheme)?
            .replace('\\', "/");
        let candidate = format!(
            "C:/users/{}/{relative}",
            entry.file_name().to_string_lossy()
        );
        if owner.eq_ignore_ascii_case(&candidate)
            && exe
                .canonicalize()
                .ok()?
                .starts_with(entry.path().canonicalize().ok()?)
        {
            return Some(candidate);
        }
    }
    None
}

pub fn active_launcher_path(prefix: &Path) -> String {
    library::resolve(prefix, "resolve_client", ())
}

/// Executables of the games this prefix has, from the records the launchers
/// keep. A game a launcher starts has the launcher as its launch target, so its
/// own .exe is otherwise unknown and would miss Game Mode, mouse look and
/// dxmt.conf.
///
/// - Every registration (Steam and Epic games record their game's .exe).
/// - Battle.net's `product.db` install folders, whose games are registered as
///   `Battle.net.exe --exec`: the .exe files inside them, a few levels deep.
pub(super) fn launcher_recorded_game_executables(prefix_dir: &Path) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut from_folders = 0;
    let mut seen = HashSet::new();
    if let Some(inst_dir) = infer_instance_dir_from_prefix(prefix_dir) {
        if let Ok(Some(store)) = read_registrations(&inst_dir) {
            for reg in &store.registrations {
                if let Some(name) = extract_exe_basename(&reg.path) {
                    push_game_executable(name, &mut found);
                }
                if let Some(folder) = reg
                    .launch_override
                    .as_ref()
                    .and_then(|o| o.install_dir.as_deref())
                    && let Some(dir) = map_win_path_in_prefix(prefix_dir, folder)
                    && seen.insert(dir.clone())
                {
                    push_folder_game_executables(dir, &mut from_folders, &mut found);
                }
            }
        }
    }
    let drive_c = prefix_dir.join("drive_c");
    if let Ok(bytes) = fs::read(drive_c.join(library::call::<String>("product_path", ()))) {
        for install in parse_product_records(&bytes) {
            let uid = install.uid.to_ascii_lowercase();
            if !library::call::<bool>("battle_product", (uid, &*install.product_code)) {
                continue;
            }
            let Some(dir) = map_win_path_in_prefix(prefix_dir, &install.install_path) else {
                continue;
            };
            if seen.insert(dir.clone()) {
                push_folder_game_executables(dir, &mut from_folders, &mut found);
            }
        }
    }
    found
}

fn push_game_executable(name: String, found: &mut Vec<String>) {
    if !is_launcher_or_system_exe(&name)
        && !found
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(&name))
    {
        found.push(name);
    }
}

/// Adds the game programs in an install folder, a few levels deep. `seen`
/// counts every program looked at, over all folders.
pub(super) fn push_folder_game_executables(
    dir: PathBuf,
    seen: &mut usize,
    found: &mut Vec<String>,
) {
    const MAX_DEPTH: usize = 3;
    const MAX_FROM_FOLDERS: usize = 64;
    let mut stack = vec![(dir, 0usize)];
    while let Some((current, depth)) = stack.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if depth < MAX_DEPTH {
                    stack.push((path, depth + 1));
                }
            } else if *seen < MAX_FROM_FOLDERS
                && let Some(name) = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    // macOS's own companion files on exFAT, one per real file.
                    .filter(|n| !n.starts_with("._"))
                    .and_then(extract_exe_basename)
            {
                push_game_executable(name, found);
                *seen += 1;
            }
        }
    }
}

pub(super) fn is_launcher_or_system_exe(basename: &str) -> bool {
    let lower = basename.trim().to_ascii_lowercase();
    LAUNCHER_HELPER_EXECUTABLES
        .iter()
        .any(|&item| item == lower)
}

pub(super) fn extract_exe_basename(win_or_unix_path: &str) -> Option<String> {
    let trimmed = win_or_unix_path.trim().trim_matches('"');
    let filename = trimmed.rsplit(['/', '\\']).next()?.trim();
    if filename.len() > 4 && filename.to_ascii_lowercase().ends_with(".exe") {
        Some(filename.to_string())
    } else {
        None
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredContainerGame {
    pub id: String,
    pub label: String,
    pub path: String,
    pub store: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub store_app_id: Option<String>,
    /// Public Steam manifest build. Never infer it from a file path or label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steam_build_id: Option<u32>,
    /// Catalog identity, distinct from the Epic AppName used for launching.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub epic_catalog_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub launch_uri: Option<String>,
    /// Arguments for `path`, e.g. Battle.net's `--exec=launch <code>`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// See [`GameLaunchOverride::install_dir`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallLink {
    pub scheme: String,
    pub id_prefix: String,
    pub client: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContainerScanResult {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install_link: Option<InstallLink>,
    /// Guest files whose appearance or replacement signals installation progress.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub watch_files: Vec<String>,
    pub instance_id: String,
    pub prefix_dir: String,
    pub discovered: Vec<DiscoveredContainerGame>,
    pub total_registrations: usize,
    /// What Windows' uninstall records list and nothing registered starts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub installed_programs: Vec<super::installed::InstalledProgram>,
    /// Games this scan registered that their launcher no longer lists. They
    /// stay registered until the user removes them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gone: Vec<GoneGame>,
    /// Whether the user lets this environment's recipe read other drives. None
    /// when the recipe does not ask.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drive_access: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GoneGame {
    pub id: String,
    pub label: String,
}

impl GoneGame {
    fn of(reg: &ExecutableRegistration) -> Self {
        Self {
            id: reg.id.clone(),
            label: reg.label.clone(),
        }
    }
}

/// Only accept an installed file inside the mapped drive, excluding Wine’s host root.
pub(super) fn installed_file(roots: &[(String, PathBuf)], path: &str) -> Option<PathBuf> {
    installed_path(roots, path).filter(|found| found.is_file())
}

/// The same for a file or a folder, such as a game's install folder.
pub(super) fn installed_path(roots: &[(String, PathBuf)], path: &str) -> Option<PathBuf> {
    let path = path.replace('\\', "/");
    let (drive, relative) = path.split_once(":/")?;
    if drive.len() != 1
        || !drive.as_bytes()[0].is_ascii_alphabetic()
        || drive.eq_ignore_ascii_case("z")
        || relative
            .split('/')
            .any(|part| matches!(part, "" | "." | "..") || part.contains(':'))
    {
        return None;
    }
    let (_, root) = roots
        .iter()
        .find(|(d, _)| d.eq_ignore_ascii_case(&format!("{drive}:")))?;
    let candidate = root.join(relative);
    candidate
        .canonicalize()
        .ok()?
        .starts_with(root.canonicalize().ok()?)
        .then_some(candidate)
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(super) struct ProductInstall {
    uid: String,
    product_code: String,
    install_path: String,
}

pub(super) fn parse_product_records(bytes: &[u8]) -> Vec<ProductInstall> {
    library::products(bytes)
}

pub(super) fn installed_client_in(drive_c: &Path) -> Option<String> {
    library::call::<Vec<String>>("client_paths", ())
        .into_iter()
        .find(|rel| drive_c.join(rel).is_file())
        .map(|rel| format!("C:/{rel}"))
}

/// A Steam game the scan registered (`steam-<appid>`), not the Steam client.
pub(crate) fn is_numbered_game(reg: &ExecutableRegistration) -> bool {
    reg.source == RegistrationSource::AutoDiscovered
        && !reg.is_user_choice()
        && library::call::<bool>("is_numbered", &*reg.id)
}

/// Read existing registration paths without rescanning or repairing a launcher.
pub(crate) fn registered_game_storage_dirs(
    instance_dir: &Path,
    prefix: &Path,
    record: &InstanceRecord,
) -> Vec<PathBuf> {
    let Ok(Some(store)) = read_registrations(instance_dir) else {
        return Vec::new();
    };
    store
        .registrations
        .iter()
        .filter_map(|registration| {
            let install = registration
                .launch_override
                .as_ref()
                .and_then(|entry| entry.install_dir.clone())
                .or_else(|| {
                    if !is_numbered_game(registration) {
                        return None;
                    }
                    let path = registration.path.replace('\\', "/");
                    library::call("install_folder", path)
                })?;
            let normalized = install.replace('\\', "/");
            let (drive, relative) = normalized.split_once(":/")?;
            let relative = Path::new(relative);
            if relative.as_os_str().is_empty()
                || !relative
                    .components()
                    .all(|component| matches!(component, std::path::Component::Normal(_)))
            {
                return None;
            }
            if drive.eq_ignore_ascii_case("C") {
                return Some(prefix.join("drive_c").join(relative));
            }
            let drive = validate_drive_letter(drive).ok()?;
            let mounted = prefix
                .join("dosdevices")
                .join(format!("{}:", drive.to_ascii_lowercase()));
            let root = record
                .container_config
                .drive_mounts
                .iter()
                .find(|entry| validate_drive_letter(&entry.letter).ok().as_ref() == Some(&drive))
                .map(|entry| PathBuf::from(&entry.host_path))
                .unwrap_or(mounted);
            Some(root.join(relative))
        })
        .collect()
}

/// The environment's drives as the scan sees them: C:, the mounts the record
/// names and the drive links in `dosdevices`, each letter once.
pub(super) fn scan_roots(prefix_dir: &Path, record: &InstanceRecord) -> Vec<(String, PathBuf)> {
    let drive_c = prefix_dir.join("drive_c");
    let mut roots: Vec<(String, PathBuf)> = vec![("C:".to_string(), drive_c.clone())];
    let mut seen_letters: HashSet<String> = HashSet::from(["C".to_string()]);
    for mount in &record.container_config.drive_mounts {
        if let Ok(letter) = validate_drive_letter(&mount.letter) {
            let p = PathBuf::from(&mount.host_path);
            if p.is_dir() && seen_letters.insert(letter.clone()) {
                roots.push((format!("{letter}:"), p));
            }
        }
    }
    let dosdevices_dir = prefix_dir.join("dosdevices");
    if let Ok(entries) = fs::read_dir(&dosdevices_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.len() == 2 && name.ends_with(':') {
                if let Ok(letter) = validate_drive_letter(&name) {
                    if !seen_letters.contains(&letter) {
                        if let Ok(target) = fs::read_link(entry.path()) {
                            if target.is_dir() && seen_letters.insert(letter.clone()) {
                                roots.push((format!("{letter}:"), target));
                            }
                        }
                    }
                }
            }
        }
    }
    roots
}

/// Finds the installed games of the environment's launchers and merges them into
/// `registrations.json`.
pub fn scan_container_games(
    instance_dir: &Path,
    record: &InstanceRecord,
) -> Result<ContainerScanResult> {
    let prefix_dir = resolve_container_prefix_dir(instance_dir, record)?;
    if let Some(data_dir) = infer_data_dir_from_prefix(&prefix_dir) {
        let _ = list_external_drives_status(&data_dir);
    }
    let mut roots = scan_roots(&prefix_dir, record);
    // <data-dir>/instances/<id>: user launcher rules live in the data folder.
    let rules = super::launcher_rules::load(instance_dir.parent().and_then(Path::parent));

    let existing_store = read_registrations(instance_dir)?;
    let mut registrations = existing_store
        .as_ref()
        .map(|s| s.registrations.clone())
        .unwrap_or_default();

    let primary = existing_store
        .as_ref()
        .and_then(|s| s.primary_registration().ok());
    let custom = primary.filter(|_| record.container_config.game_launcher);
    let preset = record.container_config.store_preset.as_deref();
    let saved = if record.container_config.game_launcher || preset.is_some() {
        super::library_scan::load(instance_dir, record)?
    } else {
        None
    };
    let (source, drives, drive_access) = match saved {
        // Without a registered launcher only the answer about drives counts.
        Some(saved) => (
            record
                .container_config
                .game_launcher
                .then_some(saved.source),
            saved.drives,
            saved.drive_access,
        ),
        // The launcher's own script reads C: until the user allows more.
        None => (
            None,
            false,
            custom
                .and_then(|c| c.path.rsplit(['/', '\\']).next())
                .and_then(|p| super::library_scan::launcher_of(&p.to_ascii_lowercase()))
                .or(preset)
                .map(|_| false),
        ),
    };
    if !drives && source.is_some() {
        roots.retain(|(letter, _)| letter == "C:");
    }
    anyhow::ensure!(
        source.is_none() || custom.is_some(),
        "Register the launcher before scanning"
    );
    // Do not import other stores' folders from a shared drive into a launcher
    // that maintains its own catalog. An unreadable catalog is not an uninstall.
    let library::Inventory {
        prefix,
        mut games,
        install_link,
        watch_files,
        mut icons,
        mut artwork,
        listed,
        exclude,
    } = library::discover(
        &prefix_dir,
        &roots,
        custom,
        &registrations,
        &rules,
        source.as_deref(),
        record.container_config.store_preset.as_deref(),
        drives,
    )?;
    // A disconnected drive, like one without read permission, cannot confirm an uninstall.
    let unavailable = |path: &str| {
        path.get(..2).is_some_and(|drive| {
            drive.ends_with(':')
                && !drive.eq_ignore_ascii_case("C:")
                && (drive_access == Some(false)
                    || !roots.iter().any(|(d, _)| d.eq_ignore_ascii_case(drive)))
        })
    };
    // A game opened through its launcher may have only its folder on that drive.
    let unread = |reg: &ExecutableRegistration| {
        unavailable(&reg.path)
            || reg
                .launch_override
                .as_ref()
                .and_then(|o| o.install_dir.as_deref())
                .is_some_and(unavailable)
    };
    let mut gone: Vec<GoneGame> = Vec::new();
    if let (Some(client), Some(id_prefix)) = (custom, prefix.as_deref()) {
        // The launcher's own records decide: a game they no longer list is
        // offered for removal, never removed by the scan (its drive may be
        // unplugged, or the launcher may list it again).
        gone.extend(
            registrations
                .iter()
                .filter(|reg| {
                    reg.source == RegistrationSource::AutoDiscovered
                        && !reg.is_user_choice()
                        && reg.id.starts_with(id_prefix)
                        && reg.id != client.id
                        && !games.iter().any(|g| g.id == reg.id)
                        // A drive that may not be read says nothing about its games.
                        && !unread(reg)
                })
                .map(GoneGame::of),
        );
        games.retain(|game| {
            !registrations.iter().any(|reg| {
                reg.source != RegistrationSource::AutoDiscovered
                    && (reg.id == game.id
                        || (reg.path.replace('\\', "/").eq_ignore_ascii_case(&game.path)
                                && reg.args == game.args
                                // A game that opens the launcher shares its path.
                                && !game.path.eq_ignore_ascii_case(&client.path)
                                && (game.launch_uri.is_none()
                                    || reg
                                        .launch_override
                                        .as_ref()
                                        .and_then(|o| o.launch_uri.as_ref())
                                        == game.launch_uri.as_ref())))
            })
        });
    }
    // A launcher may be manually registered. Only its automatic artwork
    // belongs to the scanner. The user's appearance is stored separately.
    if let Some(client) = custom
        && let Some(art) = artwork.remove(&client.id)
        && let Some(row) = registrations.iter_mut().find(|r| r.id == client.id)
    {
        row.launch_override
            .get_or_insert_with(Default::default)
            .artwork = art;
    }
    let discovered = games;

    // A launcher's environment has at least the launcher itself.
    let active_client_path = if source.is_none() {
        active_launcher_path(&prefix_dir)
    } else {
        String::new()
    };
    if registrations.is_empty() {
        if let Some(preset) = record.container_config.store_preset.as_deref() {
            let library::Preset {
                id,
                label,
                path,
                args: default_args,
            } = library::preset(preset, &active_client_path, false).unwrap_or_else(|| {
                library::Preset {
                    id: "main".into(),
                    label: record.display_name.clone(),
                    path: "C:/windows/explorer.exe".into(),
                    args: Vec::new(),
                }
            });
            registrations.push(ExecutableRegistration {
                id,
                label,
                path,
                args: default_args,
                source: RegistrationSource::PresetHint,
                confidence: RegistrationConfidence::High,
                launch_override: None,
                icon_path: None,
            });
        }
    } else if source.is_none() {
        for reg in &mut registrations {
            if reg.is_user_choice() {
                continue;
            }
            if library::call::<bool>("is_client", (&*reg.id, reg.path.to_ascii_lowercase())) {
                reg.path = active_client_path.clone();
                reg.args = library::call(
                    "direct_arguments",
                    (&*reg.id, &*reg.path, std::mem::take(&mut reg.args), false),
                );
            }
        }
    }

    if let Some(pattern) = exclude {
        registrations.retain(|r| {
            r.source != RegistrationSource::AutoDiscovered
                || r.is_user_choice()
                || !pattern.is_match(&r.id)
        });
    }
    for (prefix, active) in listed {
        for reg in &registrations {
            if reg.source == RegistrationSource::AutoDiscovered
                && !reg.is_user_choice()
                && reg.id.starts_with(&prefix)
                && !active.contains(&reg.id)
                && !unread(reg)
                && !gone.iter().any(|g| g.id == reg.id)
            {
                gone.push(GoneGame::of(reg));
            }
        }
    }

    let rule_stores: HashSet<&str> = rules.iter().map(|r| r.store()).collect();
    let link_stores: HashSet<&str> = rules
        .iter()
        .filter(|r| r.opens_by_link())
        .map(|r| r.store())
        .collect();
    for game in &discovered {
        let policy = library::registration(
            &game.store,
            rule_stores.contains(game.store.as_str()),
            link_stores.contains(game.store.as_str()),
        );
        // Keep the existing id (and shortcuts) for a previous folder-based
        // STOVE registration when SGUP identifies the very same executable.
        let existing = registrations
            .iter()
            .position(|r| r.id == game.id)
            .or_else(|| {
                let old = policy.legacy_prefix.as_deref()?;
                let current = policy.current_prefix.as_deref()?;
                registrations.iter().position(|r| {
                    r.source == RegistrationSource::AutoDiscovered
                        && r.id.starts_with(old)
                        && !r.id.starts_with(current)
                        && r.path.replace('\\', "/").eq_ignore_ascii_case(&game.path)
                })
            });
        if let Some(index) = existing {
            let existing = &mut registrations[index];
            if existing.is_user_choice() {
                continue;
            }
            let (action, replace_args, replace_uri): (String, Option<bool>, Option<bool>) =
                library::call(
                    "merge",
                    (
                        &*game.store,
                        rule_stores.contains(game.store.as_str()),
                        link_stores.contains(game.store.as_str()),
                        existing.source != RegistrationSource::AutoDiscovered,
                        !existing.path.eq_ignore_ascii_case(&game.path),
                        !game.args.is_empty(),
                        existing
                            .launch_override
                            .as_ref()
                            .and_then(|o| o.launch_uri.as_deref()),
                    ),
                );
            if action == "skip" {
                continue;
            }
            if replace_args == Some(true) {
                existing.args = game.args.clone();
            }
            existing.label = game.label.clone();
            existing.path = game.path.clone();
            let ovr = existing
                .launch_override
                .get_or_insert_with(GameLaunchOverride::default);
            if replace_uri == Some(true) {
                ovr.launch_uri = game.launch_uri.clone();
            }
            if let Some(icon) = icons.remove(&game.id) {
                existing.icon_path = Some(icon);
            }
            if policy.prefer_link {
                ovr.prefer_direct_exe.get_or_insert(false);
            }
            if ovr.store_app_id.is_none() {
                ovr.store_app_id = game.store_app_id.clone();
            }
            ovr.artwork = artwork.remove(&game.id).unwrap_or_default();
            ovr.steam_build_id = game.steam_build_id;
            ovr.epic_catalog_id = game.epic_catalog_id.clone();
            if game.install_dir.is_some() {
                ovr.install_dir = game.install_dir.clone();
            }
        } else {
            registrations.push(ExecutableRegistration {
                id: game.id.clone(),
                label: game.label.clone(),
                path: game.path.clone(),
                args: game.args.clone(),
                source: RegistrationSource::AutoDiscovered,
                confidence: RegistrationConfidence::High,
                launch_override: Some(GameLaunchOverride {
                    artwork: artwork.remove(&game.id).unwrap_or_default(),
                    graphics_backend: None,
                    launch_uri: game.launch_uri.clone(),
                    store_app_id: game.store_app_id.clone(),
                    steam_build_id: game.steam_build_id,
                    epic_catalog_id: game.epic_catalog_id.clone(),
                    env_overrides: BTreeMap::new(),
                    prefer_direct_exe: policy.prefer_link.then_some(false),
                    install_dir: game.install_dir.clone(),
                    graphics_memory: None,
                }),
                icon_path: icons.remove(&game.id),
            });
        }
    }

    for reg in &mut registrations {
        if !reg.is_user_choice()
            && !library::call::<bool>("protected", &*reg.id)
            && !reg.path.ends_with("/primary-installer.exe")
            && is_excluded_installer_or_utility_exe_path(&reg.path)
        {
            if let Some(healed_path) =
                heal_excluded_installer_path_for_instance(instance_dir, &reg.path)
            {
                reg.path = healed_path;
            }
        }
    }

    let installed_programs = super::installed::programs(&prefix_dir, &roots, &registrations);
    let total_registrations = registrations.len();
    if !registrations.is_empty() {
        let primary_id = existing_store
            .as_ref()
            .map(|s| s.primary_registration_id.clone())
            .filter(|id| registrations.iter().any(|r| &r.id == id))
            .unwrap_or_else(|| registrations[0].id.clone());
        let updated_store = RegistrationStore {
            original: existing_store.as_ref().and_then(|s| s.original.clone()),
            primary_registration_id: primary_id,
            registrations,
        };
        if existing_store.as_ref() != Some(&updated_store) {
            write_registrations(instance_dir, &updated_store)?;
        }
    }

    Ok(ContainerScanResult {
        install_link,
        watch_files,
        instance_id: record.instance_id.clone(),
        prefix_dir: prefix_dir.to_string_lossy().to_string(),
        discovered,
        total_registrations,
        installed_programs,
        gone,
        drive_access,
    })
}
