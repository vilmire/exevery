use super::config::adopt_game_key;
use super::*;
use std::io::Read;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub(super) fn update_game_performance(cfg: &mut ContainerConfig, raw: &str) -> Result<()> {
    let Some((name, action)) = raw.rsplit_once('=') else {
        bail!("expected <exe>=<profile setting>")
    };
    if !performance_exe(name) {
        bail!("expected a game executable name")
    };
    let key = name.to_ascii_lowercase();
    let cap = match action {
        "on" | "off" | "reset" | "default" => None,
        _ => Some(
            action
                .parse::<u32>()
                .ok()
                .filter(|n| frame_pace::is_choice(*n))
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "expected a game FPS limit from 0 to 360, or {} for none at all",
                        frame_pace::UNLIMITED
                    )
                })?,
        ),
    };
    adopt_game_key(&mut cfg.game_performance_profiles, &key);
    adopt_game_key(&mut cfg.game_display_limits, &key);
    adopt_game_key(&mut cfg.game_render_scales, &key);
    adopt_game_key(&mut cfg.game_d3d11_frame_latencies, &key);
    if action == "reset" {
        cfg.game_performance_profiles.remove(&key);
        cfg.game_display_limits.remove(&key);
        cfg.game_render_scales.remove(&key);
        cfg.game_d3d11_frame_latencies.remove(&key);
        return Ok(());
    }
    let entry = cfg
        .game_performance_profiles
        .entry(key.clone())
        .or_default();
    entry.executable = name.to_owned();
    if action == "off" {
        if let Some(value) = cfg.game_display_limits.remove(&key) {
            entry.parked_display = Some(value);
        }
        if let Some(value) = cfg.game_render_scales.remove(&key) {
            entry.parked_scale = Some(value);
        }
        if let Some(value) = cfg.game_d3d11_frame_latencies.remove(&key) {
            entry.parked_queue = Some(value);
        }
        entry.enabled = false;
        return Ok(());
    }
    if let Some(value) = entry
        .parked_display
        .take()
        .and_then(|v| normalize_display_resolution_limit(&v))
    {
        cfg.game_display_limits.entry(key.clone()).or_insert(value);
    }
    if let Some(value) = entry
        .parked_scale
        .take()
        .filter(|n| super::config::is_game_render_scale(*n))
    {
        cfg.game_render_scales.entry(key.clone()).or_insert(value);
    }
    if entry.parked_queue.take() == Some(2) {
        cfg.game_d3d11_frame_latencies.entry(key).or_insert(2);
    }
    entry.enabled = true;
    if action != "on" {
        entry.fps = cap;
    }
    Ok(())
}

/// Only the current prefix and program identities are needed to poll a surface.
/// Leave icons, DPI manifests, launch settings and idle-game history untouched.
pub fn cmd_container_surface(data_dir: &Path, instance_id: &str) -> Result<()> {
    let dir = instance_dir(data_dir, instance_id);
    let record = read_instance(&dir)?;
    let prefix = resolve_container_prefix_dir(&dir, &record)?;
    let store = read_registrations(&dir)?;
    let registrations: Vec<_> = store
        .iter()
        .flat_map(|s| &s.registrations)
        .map(|r| {
            let install = r
                .launch_override
                .as_ref()
                .and_then(|o| o.install_dir.as_ref());
            json!({"id":r.id,"path":r.path,"label":r.label,
                    "launch_override":install.map(|dir| json!({"install_dir":dir}))})
        })
        .collect();
    write_json(&json!({
        "ok": true, "instance_id":record.instance_id, "created_at":record.created_at,
        "prefix_dir":prefix, "installing":record.status == "installing",
        "registrations":registrations, "primary":store.map(|s| s.primary_registration_id),
        "display_status":read_display_status(&prefix),
    }))
}

pub fn cmd_container_config_get(data_dir: &Path, instance_id: &str) -> Result<()> {
    let inst_dir = instance_dir(data_dir, instance_id);
    let record = if inst_dir.join("instance.json").is_file() {
        read_instance(&inst_dir)?
    } else {
        let slug = instance_id.split('.').next().unwrap_or(instance_id);
        ensure_container(data_dir, instance_id, slug)?
    };
    let prefix_dir = resolve_container_prefix_dir(&inst_dir, &record)?;
    let mut record = record;
    import_stats_overlay_conf(&prefix_dir, &mut record);
    let registrations = read_registrations(&inst_dir)?;
    let games_declare_dpi = registrations.as_ref().map_or_else(BTreeMap::new, |store| {
        games_declare_dpi(data_dir, &prefix_dir, &store.registrations)
    });
    write_json(&json!({
        "ok": true,
        "instance_id": record.instance_id,
        "display_name": record.display_name,
        "backend": record.backend,
        "prefix_dir": prefix_dir.to_string_lossy(),
        "prefix_path_override": record.prefix_path_override,
        "container_config": shown_container_config(data_dir, &inst_dir, &prefix_dir, &record.container_config)?,
        "display_status": read_display_status(&prefix_dir),
        "games_declare_dpi": games_declare_dpi,
        "registrations": registrations,
    }))
}

/// By exe name, whether each registered game declares its DPI awareness; one
/// whose program cannot be read (its drive is away) is left out.
fn games_declare_dpi(
    data_dir: &Path,
    prefix_dir: &Path,
    registrations: &[crate::registration::ExecutableRegistration],
) -> BTreeMap<String, bool> {
    registrations
        .iter()
        .filter_map(|reg| {
            let exe = super::key_map::game_layout_key(&reg.path)
                .filter(|exe| !super::scan::is_launcher_or_system_exe(exe))?;
            let path = reg.path.trim().replace('\\', "/");
            let path = if let Some(inside) = path.strip_prefix("/mnt/exevery/instances/") {
                data_dir.join("instances").join(inside)
            } else if let (Some(drive), Some(rest)) = (path.get(..2), path.get(3..))
                && drive.ends_with(':')
            {
                let drive = prefix_dir
                    .join("dosdevices")
                    .join(drive.to_ascii_lowercase());
                super::prefix::windows_drive_host_path(&drive, rest)
            } else {
                PathBuf::from(path)
            };
            Some((exe, super::dpi_manifest::declares_dpi_awareness(&path)?))
        })
        .collect()
}

/// Whether the runtime an app would open on has low-latency full screen.
pub(crate) fn low_latency_supported(data_dir: &Path) -> bool {
    crate::runtime::arm64_fex_bundle_dir(data_dir)
        .is_some_and(|dir| super::low_latency::supported(&dir))
}

/// The app's programs whose last run had no use for a scaling choice.
pub(crate) fn picture_scaling_idle_games(
    data_dir: &Path,
    record: &InstanceRecord,
) -> Result<std::collections::BTreeSet<String>> {
    let inst_dir = instance_dir(data_dir, &record.instance_id);
    let prefix_dir = resolve_container_prefix_dir(&inst_dir, record)?;
    Ok(super::picture_scaling::idle_games(
        data_dir,
        &inst_dir,
        &prefix_dir,
    ))
}

/// Whether the runtime an app would open on lets a game choose its scaling.
pub(crate) fn picture_scaling_supported(data_dir: &Path) -> bool {
    crate::runtime::arm64_fex_bundle_dir(data_dir)
        .is_some_and(|dir| super::picture_scaling::supported(&dir))
}

fn processor_choice(field: &str, value: &str, choices: &[&str]) -> Result<String> {
    let choice = value.trim().to_ascii_lowercase();
    if !choices.contains(&choice.as_str()) {
        bail!(
            "unsupported {field} {choice:?}; expected {}",
            choices.join(" or ")
        );
    }
    Ok(choice)
}

fn shown_container_config(
    data_dir: &Path,
    inst_dir: &Path,
    prefix_dir: &Path,
    config: &super::config::ContainerConfig,
) -> Result<serde_json::Value> {
    let mut shown = super::low_latency::shown_config(config, low_latency_supported(data_dir))?;
    // What the interface shows while nothing is chosen.
    shown["cpu_cores_default"] = json!(super::config::DEFAULT_CPU_CORES);
    shown["cpu_clock_default"] = json!(super::config::DEFAULT_CPU_CLOCK);
    if super::launch_env::overlay_choices_supported(data_dir) {
        shown["overlay_choices_supported"] = json!(true);
    }
    if picture_scaling_supported(data_dir) {
        shown["picture_scaling_supported"] = json!(true);
        shown["picture_scaling_idle_games"] = json!(super::picture_scaling::idle_games(
            data_dir, inst_dir, prefix_dir
        ));
    }
    Ok(shown)
}

/// Published by the renderer only while it presents. Prefer the process the
/// user focused most recently when the launcher and game share a prefix.
#[derive(Debug, Deserialize, Serialize)]
struct DisplayStatus {
    #[serde(skip_serializing_if = "Option::is_none")]
    program: Option<String>,
    output_width: u32,
    output_height: u32,
    /// Always there for the apps, which only word it: `picture_steps` fills
    /// it for runtimes that name one step, in the fields after it.
    steps: Option<PictureSteps>,
    #[serde(skip_serializing)]
    render_width: Option<u32>,
    #[serde(skip_serializing)]
    render_height: Option<u32>,
    #[serde(skip_serializing)]
    metalfx_method: DisplayMetalFxMethod,
    #[serde(skip_serializing)]
    scale_width: Option<u32>,
    #[serde(skip_serializing)]
    scale_height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    render_fps: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    display_fps: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    graph_target: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    graph_adaptive: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    p99_tenths_ms: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hitches: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fg_multiplier: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fg_state: Option<FrameGenerationStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    latency_state: Option<LatencyStatus>,
    #[serde(skip_serializing)]
    focused_at: u64,
}

/// The way of a picture: what the game's own upscaler made of what it drew,
/// the picture the game handed over, and the fit to the place it is shown in.
/// Widths and heights, from and to; a step that does nothing is left out, and
/// so is a picture nobody knows the size of.
#[derive(Debug, Default, Deserialize, Serialize)]
struct PictureSteps {
    #[serde(skip_serializing_if = "Option::is_none")]
    picture: Option<[u32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    upscale: Option<[u32; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fit: Option<[u32; 4]>,
}

impl DisplayStatus {
    /// The one place that says what each step did.
    fn picture_steps(&mut self) {
        let known = |w: Option<u32>, h: Option<u32>| Some([w?, h?]);
        let drawn = known(self.render_width, self.render_height);
        let scaled = known(self.scale_width, self.scale_height);
        let mut steps =
            self.steps
                .take()
                .unwrap_or_else(|| match (&self.metalfx_method, drawn, scaled) {
                    (DisplayMetalFxMethod::Temporal, Some([w, h]), Some([sw, sh])) => {
                        PictureSteps {
                            picture: Some([sw, sh]),
                            upscale: Some([w, h, sw, sh]),
                            fit: None,
                        }
                    }
                    _ => PictureSteps {
                        picture: drawn,
                        ..Default::default()
                    },
                });
        // Newer runtimes write 0 for a picture they do not know yet.
        steps.picture = steps.picture.filter(|size| !size.contains(&0));
        let (ow, oh) = (self.output_width, self.output_height);
        steps.fit = steps.fit.or_else(|| {
            let [w, h] = steps.picture?;
            (ow > w || oh > h).then_some([w, h, ow, oh])
        });
        self.steps = Some(steps);
    }

    fn sensible_steps(&self) -> bool {
        self.steps.as_ref().is_none_or(|steps| {
            let scaled = steps.upscale.iter().chain(&steps.fit).flatten();
            steps.picture.iter().flatten().all(|size| *size <= 32768)
                && scaled.into_iter().all(|size| (1..=32768).contains(size))
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum DisplayMetalFxMethod {
    Off,
    Spatial,
    Temporal,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum FrameGenerationStatus {
    Off,
    Starting,
    Running,
    Paused,
    Idle,
    Reduced,
    Failed,
    TooSlow,
    /// The game makes frames of its own; ours pause.
    Game,
    Unavailable,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum LatencyStatus {
    Active,
    Covered,
    Display,
    Slow,
    Waiting,
    Off,
    Inactive,
    Capture,
    Window,
    Failed,
}

fn read_display_status(prefix_dir: &Path) -> Option<DisplayStatus> {
    let directory = super::launch_env::stats_overlay_conf_path(prefix_dir);
    let now = SystemTime::now();
    let now_unix = now.duration_since(UNIX_EPOCH).ok()?.as_secs();
    fs::read_dir(directory.parent()?)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let file_name = entry.file_name();
            let pid = file_name
                .to_str()?
                .strip_prefix("display-status-")?
                .strip_suffix(".json")?
                .parse::<i32>()
                .ok()?;
            let meta = entry.metadata().ok()?;
            let modified = meta.modified().ok()?;
            if pid <= 0
                || !entry.file_type().ok()?.is_file()
                || meta.len() > 1024
                || now.duration_since(modified).ok()? > Duration::from_secs(5)
            {
                return None;
            }
            #[cfg(unix)]
            if unsafe { libc::kill(pid, 0) } != 0 {
                return None;
            }
            let mut bytes = Vec::new();
            fs::File::open(entry.path())
                .ok()?
                .take(1025)
                .read_to_end(&mut bytes)
                .ok()?;
            let mut status: DisplayStatus = serde_json::from_slice(&bytes).ok()?;
            let sensible = |size| (1..=32768).contains(&size);
            if !sensible(status.output_width)
                || !sensible(status.output_height)
                || [
                    status.render_width,
                    status.render_height,
                    status.scale_width,
                    status.scale_height,
                ]
                .into_iter()
                .flatten()
                .any(|size| !sensible(size))
                || !status.sensible_steps()
                || status.graph_target.is_some_and(|n| !(1..=360).contains(&n))
                || status.hitches.is_some_and(|n| n > 256)
                || status.fg_multiplier.is_some_and(|n| n > 4)
                || status.render_fps.is_some_and(|n| n > 512)
                || status.display_fps.is_some_and(|n| n > 512)
                || status.focused_at > now_unix
            {
                return None;
            }
            status.picture_steps();
            let area = status.output_width * status.output_height;
            Some(((status.focused_at, area, modified), status))
        })
        .max_by_key(|(key, _)| *key)
        .map(|(_, status)| status)
}

/// The app's record with what the user changed in a game since.
pub fn import_stats_overlay_conf(prefix_dir: &Path, record: &mut InstanceRecord) {
    if let Ok(text) = fs::read_to_string(super::launch_env::stats_overlay_conf_path(prefix_dir)) {
        super::launch_env::take_overlay_choices(prefix_dir, &mut record.container_config, &text);
    }
}

#[derive(Debug, Clone, Default)]
pub struct ContainerConfigUpdate {
    pub engine_backend: Option<String>,
    pub host_engine: Option<String>,
    pub graphics_backend: Option<String>,
    pub game_mode_enabled: Option<bool>,
    pub metal_hud_enabled: Option<bool>,
    pub retina_mode: Option<bool>,
    pub high_dpi: Option<bool>,
    pub game_launcher: Option<bool>,
    /// Seconds from 10 to 3600, 0 to leave the launcher open.
    pub close_launcher_after: Option<u32>,
    /// A Mac browser's bundle id, or "default".
    pub link_browser: Option<String>,
    pub mac_option_is_alt: Option<bool>,
    pub mac_command_is_ctrl: Option<bool>,
    /// "option" / "alt" / "ctrl" / "win" ("option" for the Option keys only),
    /// or "default" to follow the on/off setting again.
    pub mac_left_option_key: Option<String>,
    pub mac_right_option_key: Option<String>,
    pub mac_left_command_key: Option<String>,
    pub mac_right_command_key: Option<String>,
    /// `<name>=<value>`: settings of a program built on this core.
    pub settings: Vec<String>,
    /// `<exe>=<percent>` sets a game's render resolution
    /// ([`super::config::GAME_RENDER_SCALES`]); `<exe>=100` puts it back to
    /// the display's.
    pub game_render_scale: Option<String>,
    /// `<exe>=<native|WIDTHxHEIGHT|default>`: the display that game sees;
    /// `default` follows the environment's `display_resolution_limit`.
    pub game_display_limit: Option<String>,
    pub display_guard: Option<String>,
    pub expected_program_name: Option<String>,
    pub game_d3d11_frame_latency: Option<String>,
    /// `on|off|default`; `default` takes the choice back.
    pub low_latency_fullscreen: Option<String>,
    /// `<exe>=<on|off|default>`; `default` follows `low_latency_fullscreen`.
    pub game_low_latency_fullscreen: Option<String>,
    /// `<exe>=<smooth|sharp|integer|default>`; `default` takes the choice back.
    pub game_picture_scaling: Option<String>,
    pub game_performance: Option<String>,
    pub display_resolution_limit: Option<String>,
    pub display_modes: Option<String>,
    pub metalfx_upscaling: Option<bool>,
    pub metalfx_temporal: Option<bool>,
    pub metalfx_sharpening: Option<String>,
    pub metalfx_scale: Option<String>,
    pub mouselook_enabled: Option<bool>,
    pub mouselook_always: Option<bool>,
    pub korean_account_support: Option<bool>,
    pub proxy_auto_detect: Option<bool>,
    pub app_vcruntime: Option<bool>,
    /// `actual` or `same`.
    pub cpu_cores: Option<String>,
    /// `actual` or `counter`.
    pub cpu_clock: Option<String>,
    pub cjk_font_replacements: Option<bool>,
    pub map_controllers: Option<bool>,
    pub launcher_controller_mouse: Option<bool>,
    /// How PlayStation and Nintendo controllers appear: `xbox` or `native`.
    pub controller_identity: Option<String>,
    pub sync_mode: Option<String>,
    pub wow64fex_enabled: Option<bool>,
    pub fex_tso_mode: Option<String>,
    pub avx_enabled: Option<bool>,
    pub windows_version: Option<String>,
    pub prefix_path_override: Option<String>,
    pub custom_env_json: Option<String>,
    pub classic_aspect_ratio: Option<String>,
    pub classic_window_mode: Option<String>,
    pub max_frame_rate: Option<u32>,
    pub frame_generation: Option<u32>,
    pub stats_overlay: Option<String>,
    pub stats_overlay_shortcut: Option<String>,
    pub stats_overlay_position: Option<String>,
    pub stats_overlay_size: Option<String>,
    pub stats_overlay_background: Option<u8>,
    pub stats_overlay_mac_readings: Option<u16>,
    /// Comma-separated rows, e.g. `fps,graph,load`; empty turns all off.
    pub stats_overlay_items: Option<String>,
    pub stats_overlay_item_changes: Option<String>,
    pub stats_overlay_allow_empty: bool,
    pub ddraw_wrapper: Option<String>,
    pub classic_screen_filter: Option<String>,
    pub shader_memory_limit: Option<String>,
    pub graphics_memory: Option<String>,
}

/// The stored form of a Shader memory setting: "all", "first", or a whole
/// number of MiB from 1 to 9999999 with no leading zero. `None` for anything
/// else, which a launch would read as "all".
pub(super) fn normalize_shader_memory_limit(raw: &str) -> Option<String> {
    let v = raw.trim().to_ascii_lowercase();
    let is_mib = !v.is_empty()
        && v.len() <= 7
        && !v.starts_with('0')
        && v.bytes().all(|b| b.is_ascii_digit());
    (v == "all" || v == "first" || is_mib).then_some(v)
}

pub fn list_containers(data_dir: &Path) -> Result<Vec<InstanceRecord>> {
    let instances_root = data_dir.join("instances");
    let mut instances = Vec::new();
    if instances_root.is_dir() {
        for entry in fs::read_dir(&instances_root)
            .with_context(|| format!("failed to read {}", instances_root.display()))?
        {
            let Ok(entry) = entry else {
                continue;
            };
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            if path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("quick-run."))
            {
                continue;
            }
            let record_path = path.join("instance.json");
            if record_path.is_file() {
                if let Ok(raw) = fs::read_to_string(&record_path) {
                    if let Ok(mut record) = serde_json::from_str::<InstanceRecord>(&raw) {
                        crate::instance::reconcile_registration_status(&path, &mut record);
                        // With what the user changed in a game since. Only reads.
                        let prefix = super::session::engine_prefix_dir(&path, &record);
                        import_stats_overlay_conf(&prefix, &mut record);
                        instances.push(record);
                    }
                }
            }
        }
    }
    instances.sort_by(|a, b| a.instance_id.cmp(&b.instance_id));
    Ok(instances)
}

pub fn is_store_game_identifier(raw: &str) -> bool {
    super::launcher_library::call("store_identifier", raw.trim().to_ascii_lowercase())
}

/// Whether `raw` names a game launcher. One without a name of its own here,
/// from the launcher catalog or a user's rule, is known by its container's
/// `game_launcher`.
pub fn is_launcher_identifier(raw: &str) -> bool {
    is_store_game_identifier(raw)
}

/// Whether a container runs without asking `custom_app_install`: it holds a
/// launcher ([`is_launcher_identifier`]) by profile, store preset or
/// instance-id prefix. Callers with a record ask its `game_launcher` too.
pub fn is_launcher_container(
    profile_slug: &str,
    instance_id: &str,
    store_preset: Option<&str>,
) -> bool {
    if is_launcher_identifier(profile_slug) {
        return true;
    }
    if store_preset.is_some_and(is_launcher_identifier) {
        return true;
    }
    let prefix = instance_id.split('.').next().unwrap_or(instance_id);
    is_launcher_identifier(prefix)
}

pub fn is_store_game_container(
    profile_slug: &str,
    instance_id: &str,
    store_preset: Option<&str>,
) -> bool {
    if is_store_game_identifier(profile_slug) {
        return true;
    }
    if let Some(preset) = store_preset {
        if is_store_game_identifier(preset) {
            return true;
        }
    }
    let prefix = instance_id.split('.').next().unwrap_or(instance_id);
    is_store_game_identifier(prefix)
}

/// Reserve the folder exclusively. Even a failed install without a record
/// may already have programs or saves in it.
pub fn cmd_create_environment(data_dir: &Path, instance_id: &str, name: &str) -> Result<()> {
    crate::instance::validate_instance_id_shape(instance_id)?;
    anyhow::ensure!(
        instance_id
            .strip_prefix("windows-environment.")
            .is_some_and(|s| !s.is_empty()),
        "invalid Windows environment id"
    );
    let name = name.trim();
    anyhow::ensure!(
        !name.is_empty() && name.chars().count() <= 80 && !name.chars().any(char::is_control),
        "invalid environment name"
    );
    crate::edition::enforce_capability_flag(
        data_dir,
        crate::edition::CapabilityKey::CustomAppInstall,
    )?;
    let dir = instance_dir(data_dir, instance_id);
    fs::create_dir_all(data_dir.join("instances"))?;
    fs::create_dir(&dir).with_context(|| format!("cannot reserve environment {instance_id}"))?;
    let _lock = crate::instance::InstanceActionLock::acquire(&dir, instance_id)?;
    let mut record = create_container(data_dir, instance_id, "windows-environment")?;
    // The first installer or utility initializes Wine using the usual boot path.
    fs::create_dir_all(dir.join(ARM64_FEX_PREFIX_DIR_NAME).join("drive_c"))?;
    record.display_name = name.to_string();
    write_instance(&dir, &record)?;
    write_json(&json!({"ok": true, "instance_id": instance_id}))
}

pub fn create_container(
    data_dir: &Path,
    instance_id: &str,
    profile_slug: &str,
) -> Result<InstanceRecord> {
    create_container_with_runtime(data_dir, instance_id, profile_slug, None)
}

pub(super) fn create_container_with_runtime(
    data_dir: &Path,
    instance_id: &str,
    profile_slug: &str,
    runtime_dir_override: Option<&Path>,
) -> Result<InstanceRecord> {
    let inst_dir = instance_dir(data_dir, instance_id);
    if inst_dir.join("instance.json").is_file() {
        bail!(
            "container {instance_id} already exists at {}",
            inst_dir.display()
        );
    }
    let container_config = ContainerConfig::for_profile_slug(profile_slug);
    if !is_launcher_container(
        profile_slug,
        instance_id,
        container_config.store_preset.as_deref(),
    ) {
        crate::edition::enforce_capability_flag(
            data_dir,
            crate::edition::CapabilityKey::CustomAppInstall,
        )?;
    }
    // A new container's prefix belongs to the ARM64 engine, and an explicit
    // runtime dir must be a verified bundle of it.
    if let Some(ovr) = runtime_dir_override {
        crate::runtime::validate_arm64_fex_runtime_dir(ovr)?;
    }
    let prefix_dir = inst_dir.join(ARM64_FEX_PREFIX_DIR_NAME);
    fs::create_dir_all(&prefix_dir)
        .with_context(|| format!("failed to create container dir {}", inst_dir.display()))?;
    crate::host_metal_policy::record_prefix_runtime_for(
        &crate::host_metal_policy::ARM64_FEX,
        &prefix_dir,
    )?;
    ensure_cleartype_font_smoothing_in_prefix_regs(&prefix_dir);

    let now = now_string();
    let backend = ENGINE_HOST_METAL_V1.to_string();
    let record = InstanceRecord {
        instance_id: instance_id.to_string(),
        profile_id: format!("container.{profile_slug}"),
        profile_slug: profile_slug.to_string(),
        display_name: instance_id.to_string(),
        status: "installed".to_string(),
        support_level_at_install: "supported".to_string(),
        created_at: now.clone(),
        updated_at: now,
        backend,
        profile_package_dir: inst_dir.join("profile").to_string_lossy().to_string(),
        env_id: "default".to_string(),
        installer_path: None,
        last_error: None,
        share_dir_override: None,
        prefix_path_override: None,
        container_config,
    };
    write_instance(&inst_dir, &record)?;
    Ok(record)
}

/// Opens the container `instance_id`, or creates it when it does not exist.
pub fn ensure_container(
    data_dir: &Path,
    instance_id: &str,
    profile_slug: &str,
) -> Result<InstanceRecord> {
    let inst_dir = instance_dir(data_dir, instance_id);
    if inst_dir.join("instance.json").is_file() {
        return read_instance(&inst_dir);
    }
    create_container(data_dir, instance_id, profile_slug)
}

/// The instances that hold a running session, sorted. A refusal over the
/// session limit names them, so the user can see what to quit: the one in the
/// way may have no window of its own.
pub fn running_container_session_ids(
    data_dir: &Path,
    exclude_instance_id: Option<&str>,
) -> Vec<String> {
    let instances_root = data_dir.join("instances");
    let Ok(entries) = fs::read_dir(&instances_root) else {
        return Vec::new();
    };
    let mut running = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let id = entry.file_name().to_string_lossy().to_string();
        if exclude_instance_id == Some(id.as_str()) {
            continue;
        }
        let marker_active = path.join(".exevery-running-session").is_file();
        let prefix_dir = if let Ok(rec) = read_instance(&path) {
            resolve_container_prefix_dir(&path, &rec).unwrap_or_else(|_| path.join("prefix"))
        } else {
            path.join("prefix")
        };
        if marker_active || is_host_metal_prefix_running(&prefix_dir) {
            running.push(id);
        }
    }
    running.sort();
    running
}

/// An environment value that turns its setting on: empty, `0` and `false`
/// leave it off, so they are never gated.
fn is_active_env_value(value: &str) -> bool {
    let v = value.trim();
    !(v.is_empty() || v == "0" || v.eq_ignore_ascii_case("false"))
}

/// The environment keys behind `game_mode_controller_mapping` (a custom
/// controller mapping). `map_controllers` is a config field, not one of these.
fn is_controller_mapping_env_key(key_upper: &str) -> bool {
    matches!(
        key_upper,
        "EXEVERY_CONTROLLER_MAPPING" | "EXEVERY_CONTROLLER_DEADZONE" | "SDL_GAMECONTROLLERCONFIG"
    )
}

/// Whether `env_map` holds a custom controller mapping that is on.
pub(super) fn has_controller_mapping_env(env_map: &BTreeMap<String, String>) -> bool {
    env_map
        .iter()
        .any(|(k, v)| is_controller_mapping_env_entry(k, v))
}

/// Leaves a custom controller mapping out of `env_map` for one launch.
pub(super) fn without_controller_mapping_env(env_map: &mut BTreeMap<String, String>) {
    env_map.retain(|k, v| !is_controller_mapping_env_entry(k, v));
}

fn is_controller_mapping_env_entry(key: &str, value: &str) -> bool {
    is_controller_mapping_env_key(&key.trim().to_ascii_uppercase()) && is_active_env_value(value)
}

pub(super) fn enforce_custom_env_capabilities(
    data_dir: &Path,
    env_map: &BTreeMap<String, String>,
) -> Result<()> {
    for (k, v) in env_map {
        let key_upper = k.trim().to_ascii_uppercase();
        if !is_active_env_value(v) {
            continue;
        }
        if is_controller_mapping_env_key(&key_upper) {
            crate::edition::enforce_capability_flag(
                data_dir,
                crate::edition::CapabilityKey::GameModeControllerMapping,
            )?;
        }
        if matches!(
            key_upper.as_str(),
            "EXEVERY_RENDERER_OVERRIDE" | "CNC_DDRAW_RENDERER" | "DXMT_CONFIG"
        ) {
            crate::edition::enforce_capability_flag(
                data_dir,
                crate::edition::CapabilityKey::GameModeRendererSelection,
            )?;
        }
        if matches!(
            key_upper.as_str(),
            "EXEVERY_PERFORMANCE_PRESET" | "MTL_HUD_ENABLED" | "WINEESYNC" | "WINEFSYNC"
        ) {
            crate::edition::enforce_capability_flag(
                data_dir,
                crate::edition::CapabilityKey::GameModePerformancePresets,
            )?;
        }
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DisplayGuard {
    created_at: Option<String>,
    registration_id: Option<String>,
    registration_count: Option<usize>,
    registrations_revision: Option<String>,
    expected: Option<serde_json::Value>,
    expected_fields: Option<BTreeMap<String, serde_json::Value>>,
    #[serde(default)]
    inherit_temporal: bool,
}

impl ContainerConfigUpdate {
    fn programs(&self) -> impl Iterator<Item = &str> {
        [
            &self.game_display_limit,
            &self.game_render_scale,
            &self.game_d3d11_frame_latency,
            &self.game_low_latency_fullscreen,
            &self.game_picture_scaling,
            &self.game_performance,
        ]
        .into_iter()
        .filter_map(|v| v.as_deref()?.rsplit_once('=').map(|(name, _)| name))
        .chain(self.expected_program_name.as_deref())
    }

    // Keep the registration lock until publication. A scan can introduce
    // another executable with the same name while a sheet is open.
    fn lock_programs(&self, dir: &Path, guard: Option<&DisplayGuard>) -> Result<Option<fs::File>> {
        let owner = guard.and_then(|g| g.registration_id.as_deref());
        let count = guard.and_then(|g| g.registration_count);
        if self.programs().next().is_none() && count.is_none() {
            anyhow::ensure!(owner.is_none(), "Missing program");
            return Ok(None);
        }
        let lock = crate::json_file::lock(&crate::instance::registrations_path(dir))?;
        let store = if let Some(revision) = guard.and_then(|g| g.registrations_revision.as_deref())
        {
            Some(crate::registration::reviewed_registrations(dir, revision)?)
        } else {
            read_registrations(dir)?
        };
        if let Some(count) = count {
            anyhow::ensure!(
                store.as_ref().map_or(0, |s| s.registrations.len()) == count,
                "The list of apps changed. Reopen the settings."
            );
        }
        for program in self.programs() {
            let key = key_map::game_layout_key(program).context("Invalid program")?;
            let folded = key.to_lowercase();
            let mut matches = store.iter().flat_map(|s| &s.registrations).filter(|reg| {
                key_map::game_layout_key(&reg.path)
                    .is_some_and(|name| name.to_lowercase() == folded)
            });
            let first = matches.next();
            anyhow::ensure!(
                matches.next().is_none(),
                "Several apps share this executable name."
            );
            if let Some(id) = owner {
                anyhow::ensure!(
                    first
                        .is_some_and(|r| r.id == id
                            && key_map::game_layout_key(&r.path).as_ref() == Some(&key)),
                    "The selected app changed. Reopen its settings."
                );
            }
        }
        Ok(Some(lock))
    }

    // Compare only the control being edited, including in-game changes.
    fn display_value(&self, cfg: &ContainerConfig) -> Result<serde_json::Value> {
        if self.metalfx_upscaling.is_some() {
            return Ok(json!([
                cfg.metalfx_upscaling,
                cfg.metalfx_temporal_enabled()
            ]));
        }
        if self.metalfx_scale.is_some() {
            return Ok(json!(cfg.metalfx_scale));
        }
        if self.metalfx_sharpening.is_some() {
            return Ok(json!(cfg.metalfx_sharpening));
        }
        macro_rules! compare_field {
            ($($field:ident),+ $(,)?) => {
                $(if self.$field.is_some() {
                    return Ok(json!(cfg.$field));
                })+
            };
        }
        compare_field!(
            game_mode_enabled,
            retina_mode,
            close_launcher_after,
            shader_memory_limit,
            display_resolution_limit,
            display_modes,
            high_dpi,
            max_frame_rate,
            frame_generation,
            metal_hud_enabled,
            stats_overlay,
            stats_overlay_shortcut,
            stats_overlay_position,
            stats_overlay_size,
            stats_overlay_background,
            classic_aspect_ratio,
            classic_window_mode,
            classic_screen_filter,
            ddraw_wrapper,
        );
        if self.low_latency_fullscreen.is_some() {
            return Ok(cfg
                .low_latency_fullscreen
                .map_or(json!("default"), |on| json!(on)));
        }
        if self.mouselook_enabled.is_some() || self.mouselook_always.is_some() {
            return Ok(json!([cfg.mouselook_enabled, cfg.mouselook_always]));
        }
        // A single row may be undone after a different row changed in game.
        if let Some(edit) = self.stats_overlay_item_changes.as_deref() {
            let (key, _) = edit.split_once('=').context("Missing overlay row")?;
            anyhow::ensure!(!edit.contains(','), "Expected one overlay row");
            if let Some(index) = super::config::MAC_READINGS.iter().position(|&k| k == key) {
                return Ok(json!(cfg.stats_overlay_mac_readings & (1 << index) != 0));
            }
            return Ok(json!(cfg.stats_overlay_items.iter().any(|row| row == key)));
        }
        let key = self
            .programs()
            .next()
            .and_then(key_map::game_layout_key)
            .context("Missing display option")?;
        let old = key.to_lowercase();
        macro_rules! selected {
            ($field:ident) => {
                cfg.$field
                    .get(&key)
                    .or_else(|| cfg.$field.get(&old))
                    .map(|v| json!(v))
                    .unwrap_or_else(|| json!("default"))
            };
        }
        Ok(if self.game_display_limit.is_some() {
            selected!(game_display_limits)
        } else if self.game_render_scale.is_some() {
            selected!(game_render_scales)
        } else if self.game_low_latency_fullscreen.is_some() {
            selected!(low_latency_fullscreen_games)
        } else if self.game_picture_scaling.is_some() {
            selected!(picture_scaling_games)
        } else if self.game_d3d11_frame_latency.is_some() {
            json!(
                cfg.game_d3d11_frame_latencies
                    .get(&key)
                    .or_else(|| cfg.game_d3d11_frame_latencies.get(&old))
                    .copied()
                    .unwrap_or(1)
            )
        } else {
            bail!("Missing display option")
        })
    }
}

pub fn cmd_container_config_set(
    data_dir: &Path,
    instance_id: &str,
    update: ContainerConfigUpdate,
) -> Result<()> {
    let guard = update
        .display_guard
        .as_deref()
        .map(serde_json::from_str::<DisplayGuard>)
        .transpose()?;
    let inst_dir = instance_dir(data_dir, instance_id);
    if !inst_dir.join("instance.json").is_file() {
        anyhow::ensure!(guard.is_none(), "The Windows environment was removed.");
        let slug = instance_id.split('.').next().unwrap_or(instance_id);
        ensure_container(data_dir, instance_id, slug)?;
    }
    let _action = crate::instance::InstanceActionLock::acquire(&inst_dir, instance_id)?;
    let mut record = read_instance(&inst_dir)?;
    let _programs = update.lock_programs(&inst_dir, guard.as_ref())?;
    let left = match update.prefix_path_override.clone() {
        Some(path) => {
            let left = resolve_container_prefix_dir(&inst_dir, &record).ok();
            let path = path.trim();
            record.prefix_path_override = (!path.is_empty()).then(|| path.to_string());
            left
        }
        None => None,
    };
    // Lock existing settings before importing them. Delay creating a new
    // prefix until all the requested settings have passed validation.
    let prefix_dir = resolve_container_prefix_dir(&inst_dir, &record)?;
    let overlay = super::launch_env::stats_overlay_conf_path(&prefix_dir);
    // What the user last set is in the prefix the app leaves. A file already in
    // the one it moves to is older and is replaced.
    let left = left.filter(|dir| *dir != prefix_dir);
    let moved = left.is_some();
    if let Some(dir) = left {
        import_stats_overlay_conf(&dir, &mut record);
    }
    let overlay_lock = if !moved && overlay.try_exists()? {
        let lock = super::launch_env::lock_overlay(&prefix_dir)?;
        let text = fs::read_to_string(&overlay)?;
        super::launch_env::take_overlay_choices(&prefix_dir, &mut record.container_config, &text);
        Some(lock)
    } else {
        None
    };
    if let Some(guard) = guard {
        anyhow::ensure!(
            guard
                .created_at
                .is_none_or(|created| created == record.created_at),
            "The Windows environment changed. Reopen its settings."
        );
        if let Some(before) = guard.expected_fields {
            let cfg = &record.container_config;
            let current = serde_json::to_value(cfg)?;
            for (field, expected) in before {
                let actual = match field.as_str() {
                    "metalfx" => json!(cfg.metalfx_upscaling),
                    "metalfx_temporal" => json!(cfg.metalfx_temporal_enabled()),
                    "metal_hud" => json!(cfg.metal_hud_enabled),
                    "game_mode" => json!(cfg.game_mode_enabled),
                    "stats_overlay_items" => json!(cfg.stats_overlay_items),
                    "stats_overlay_mac_readings" => json!(cfg.stats_overlay_mac_readings),
                    "frame_generation"
                    | "shader_memory_limit"
                    | "retina_mode"
                    | "close_launcher_after"
                    | "high_dpi"
                    | "metalfx_scale"
                    | "metalfx_sharpening"
                    | "classic_aspect_ratio"
                    | "classic_window_mode"
                    | "classic_screen_filter"
                    | "ddraw_wrapper"
                    | "stats_overlay"
                    | "stats_overlay_position"
                    | "stats_overlay_size"
                    | "stats_overlay_background"
                    | "mouselook_enabled"
                    | "mouselook_always" => current[&field].clone(),
                    _ => bail!("Unknown display field"),
                };
                anyhow::ensure!(
                    !actual.is_null() && actual == expected,
                    "The display setting changed. Reopen the settings."
                );
            }
        }
        if let Some(value) = guard.expected {
            anyhow::ensure!(
                value == update.display_value(&record.container_config)?,
                "The display setting changed. Reopen the settings."
            );
        }
        if guard.inherit_temporal {
            anyhow::ensure!(
                update.metalfx_upscaling.is_some() && update.metalfx_temporal.is_none(),
                "Invalid MetalFX method"
            );
            record.container_config.metalfx_temporal = None;
        }
    }
    // Compare reviewed layouts before applying any modifier changes.
    for setting in &update.settings {
        let Some((name, value)) = setting.split_once('=') else {
            bail!("a setting is <name>=<value>, not {setting:?}");
        };
        crate::edition::change_setting(data_dir, &mut record.container_config, name, value)?;
    }
    if let Some(engine) = update.engine_backend {
        validate_requested_engine_backend(&engine)?;
        let trimmed = engine.trim();
        record.container_config.engine_backend = trimmed.to_string();
        record.backend = trimmed.to_string();
    }
    // `arm64-fex`, the only engine, is accepted and changes nothing.
    if let Some(engine) = update.host_engine {
        validate_requested_host_engine(&engine)?;
    }
    if let Some(gfx) = update.graphics_backend {
        let parsed_gfx = GraphicsBackend::parse(&gfx)?;
        if parsed_gfx != GraphicsBackend::Auto {
            crate::edition::enforce_capability_flag(
                data_dir,
                crate::edition::CapabilityKey::GameModeRendererSelection,
            )?;
        }
        record.container_config.graphics_backend = parsed_gfx;
    }
    if let Some(gm) = update.game_mode_enabled {
        record.container_config.game_mode_enabled = gm;
    }
    if let Some(hud) = update.metal_hud_enabled {
        if hud {
            crate::edition::enforce_capability_flag(
                data_dir,
                crate::edition::CapabilityKey::GameModePerformancePresets,
            )?;
        }
        record.container_config.metal_hud_enabled = hud;
    }
    if let Some(retina) = update.retina_mode {
        record.container_config.retina_mode = retina;
    }
    if let Some(on) = update.high_dpi {
        record.container_config.high_dpi = on;
    }
    if let Some(on) = update.mac_option_is_alt {
        record.container_config.mac_option_is_alt = on;
    }
    if let Some(on) = update.mac_command_is_ctrl {
        record.container_config.mac_command_is_ctrl = on;
    }
    for (value, slot, allowed, name) in [
        (
            &update.mac_left_option_key,
            &mut record.container_config.mac_left_option_key,
            &super::config::MAC_OPTION_KEY_CHOICES[..],
            "left Option",
        ),
        (
            &update.mac_right_option_key,
            &mut record.container_config.mac_right_option_key,
            &super::config::MAC_OPTION_KEY_CHOICES[..],
            "right Option",
        ),
        (
            &update.mac_left_command_key,
            &mut record.container_config.mac_left_command_key,
            &super::config::MAC_COMMAND_KEY_CHOICES[..],
            "left Command",
        ),
        (
            &update.mac_right_command_key,
            &mut record.container_config.mac_right_command_key,
            &super::config::MAC_COMMAND_KEY_CHOICES[..],
            "right Command",
        ),
    ] {
        let Some(v) = value.as_deref().map(|v| v.trim().to_ascii_lowercase()) else {
            continue;
        };
        if v == "default" {
            *slot = None;
        } else if allowed.contains(&v.as_str()) {
            *slot = Some(v);
        } else {
            bail!(
                "the {name} key is {} or default, not {v:?}",
                allowed.join(", ")
            );
        }
    }
    if let Some(seconds) = update.close_launcher_after {
        if seconds != 0 && !(10..=3600).contains(&seconds) {
            bail!(
                "close_launcher_after is 0 (leave the launcher open) or 10 to 3600 seconds, not {seconds}"
            );
        }
        record.container_config.close_launcher_after = seconds;
    }
    if let Some(browser) = update.link_browser {
        let browser = browser.trim();
        record.container_config.link_browser = if browser == "default" {
            None
        } else if super::registry::is_bundle_id(browser) {
            Some(browser.to_string())
        } else {
            bail!("link_browser is a Mac app's bundle id or default, not {browser:?}");
        };
    }
    if let Some(game_launcher) = update.game_launcher {
        record.container_config.game_launcher = game_launcher;
    }
    if let Some(mfx) = update.metalfx_upscaling {
        record.container_config.metalfx_upscaling = mfx;
    }
    if let Some(temporal) = update.metalfx_temporal {
        record.container_config.metalfx_temporal = Some(temporal);
    }
    if let Some(sharp) = update.metalfx_sharpening {
        let v = sharp.trim().to_ascii_lowercase();
        if !matches!(v.as_str(), "off" | "low" | "high") {
            bail!("unsupported metalfx_sharpening {v:?}; expected off, low, or high");
        }
        if v == "high" {
            crate::edition::enforce_capability_flag(
                data_dir,
                crate::edition::CapabilityKey::GameModePerformancePresets,
            )?;
        }
        record.container_config.metalfx_sharpening = v;
    }
    if let Some(scale) = update.metalfx_scale {
        let v = scale.trim().to_string();
        if !super::config::METALFX_SCALES.contains(&v.as_str()) {
            bail!(
                "unsupported metalfx_scale {v:?}; expected one of {}",
                super::config::METALFX_SCALES.join(", ")
            );
        }
        record.container_config.metalfx_scale = v;
    }
    if let Some(value) = update.display_modes {
        let modes: Vec<_> = value.split_terminator(',').map(str::to_owned).collect();
        anyhow::ensure!(!value.ends_with(','), "Missing display mode");
        record.container_config.display_modes = super::config::display_modes(&modes, true)?;
    }
    if let Some(limit) = update.display_resolution_limit {
        record.container_config.display_resolution_limit =
            super::config::normalize_display_resolution_limit(&limit).ok_or_else(|| {
                anyhow::anyhow!(
                    "unsupported display_resolution_limit {limit:?}; expected native, WIDTHxHEIGHT (640–8192 wide, 480–4320 high) or a share of the display (10%–99%)"
                )
            })?;
    }
    if let Some(ml) = update.mouselook_enabled {
        record.container_config.mouselook_enabled = ml;
    }
    if let Some(always) = update.mouselook_always {
        record.container_config.mouselook_always = always;
    }
    if let Some(kr) = update.korean_account_support {
        record.container_config.korean_account_support = kr;
    }
    if let Some(proxy) = update.proxy_auto_detect {
        record.container_config.proxy_auto_detect = proxy;
    }
    if let Some(app_vcruntime) = update.app_vcruntime {
        record.container_config.app_vcruntime = Some(app_vcruntime);
    }
    if let Some(value) = update.cpu_cores {
        record.container_config.cpu_cores = Some(processor_choice(
            "cpu_cores",
            &value,
            &super::config::CPU_CORES_CHOICES,
        )?);
    }
    if let Some(value) = update.cpu_clock {
        record.container_config.cpu_clock = Some(processor_choice(
            "cpu_clock",
            &value,
            &super::config::CPU_CLOCK_CHOICES,
        )?);
    }
    if let Some(cjk) = update.cjk_font_replacements {
        record.container_config.cjk_font_replacements = cjk;
    }
    if let Some(map) = update.map_controllers {
        record.container_config.map_controllers = map;
    }
    if let Some(mouse) = update.launcher_controller_mouse {
        record.container_config.launcher_controller_mouse = mouse;
    }
    if let Some(identity) = update.controller_identity.as_deref() {
        record.container_config.controller_identity =
            super::controller::ControllerIdentity::parse(identity)?;
    }
    if let Some(sync) = update.sync_mode {
        let parsed_sync = SyncMode::parse(&sync)?;
        if parsed_sync != SyncMode::Msync {
            crate::edition::enforce_capability_flag(
                data_dir,
                crate::edition::CapabilityKey::GameModePerformancePresets,
            )?;
        }
        record.container_config.sync_mode = parsed_sync;
    }
    if let Some(fex_en) = update.wow64fex_enabled {
        record.container_config.wow64fex.enabled = fex_en;
    }
    if let Some(tso) = update.fex_tso_mode {
        let parsed_tso = FexTsoMode::parse(&tso)?;
        if parsed_tso != FexTsoMode::Relaxed {
            crate::edition::enforce_capability_flag(
                data_dir,
                crate::edition::CapabilityKey::GameModePerformancePresets,
            )?;
        }
        record.container_config.wow64fex.tso_mode = parsed_tso;
    }
    if let Some(avx) = update.avx_enabled {
        record.container_config.wow64fex.avx_enabled = avx;
    }
    if let Some(win_ver) = update.windows_version {
        let v = win_ver.trim().to_ascii_lowercase();
        if !matches!(v.as_str(), "win10" | "win11" | "win7" | "winxp") {
            bail!("unsupported windows_version {v:?}; expected win10, win11, win7, or winxp");
        }
        record.container_config.windows_version = v;
    }
    if let Some(env_json) = update.custom_env_json {
        let trimmed = env_json.trim();
        if trimmed.is_empty() {
            record.container_config.custom_env.clear();
        } else {
            let parsed: BTreeMap<String, String> = serde_json::from_str(trimmed)
                .with_context(|| "failed to parse custom_env JSON object")?;
            enforce_custom_env_capabilities(data_dir, &parsed)?;
            record.container_config.custom_env = parsed;
        }
    }
    if let Some(aspect) = update.classic_aspect_ratio {
        let v = aspect.trim().to_ascii_lowercase();
        if !matches!(v.as_str(), "4:3" | "stretch" | "integer") {
            bail!("unsupported classic_aspect_ratio {v:?}; expected 4:3, stretch, or integer");
        }
        record.container_config.classic_aspect_ratio = v;
    }
    if let Some(wmode) = update.classic_window_mode {
        let v = wmode.trim().to_ascii_lowercase();
        if !matches!(
            v.as_str(),
            "windowed" | "fullscreen_window" | "fullscreen" | "windowed_2x" | "windowed_1x"
        ) {
            bail!(
                "unsupported classic_window_mode {v:?}; expected windowed, fullscreen_window, fullscreen, windowed_2x, or windowed_1x"
            );
        }
        record.container_config.classic_window_mode = v;
    }
    if let Some(choice) = update.ddraw_wrapper {
        let v = choice.trim().to_ascii_lowercase();
        if !matches!(v.as_str(), "auto" | "on" | "off") {
            bail!("unsupported ddraw_wrapper {v:?}; expected auto, on, or off");
        }
        record.container_config.ddraw_wrapper = v;
    }
    if let Some(filter) = update.classic_screen_filter {
        let v = filter.trim().to_ascii_lowercase();
        if !matches!(v.as_str(), "sharp" | "smooth" | "fsr" | "xbr" | "crt") {
            bail!(
                "unsupported classic_screen_filter {v:?}; expected sharp, smooth, fsr, xbr, or crt"
            );
        }
        record.container_config.classic_screen_filter = v;
    }
    if let Some(limit) = update.shader_memory_limit {
        let Some(v) = normalize_shader_memory_limit(&limit) else {
            bail!(
                "unsupported shader_memory_limit {:?}; expected all, first, or a whole number of MiB from 1 to 9999999",
                limit.trim()
            );
        };
        record.container_config.shader_memory_limit = v;
    }
    if let Some(choice) = update.graphics_memory {
        record.container_config.graphics_memory = GraphicsMemory::parse(&choice)?;
    }
    if let Some(fps) = update.max_frame_rate {
        record.container_config.max_frame_rate = if frame_pace::is_choice(fps) { fps } else { 360 };
    }
    if let Some(multiplier) = update.frame_generation {
        if multiplier > 4 {
            bail!(
                "frame generation is 0 (off), 1 (auto: fill the display), 2, 3 or 4, not {multiplier}"
            );
        }
        record.container_config.frame_generation = multiplier;
    }
    if let Some(state) = update.stats_overlay.as_deref().map(str::trim) {
        if !matches!(state, "hidden" | "summary" | "full") {
            bail!("the stats overlay is hidden, summary or full, not {state:?}");
        }
        record.container_config.stats_overlay = state.to_string();
    }
    if let Some(raw) = update.game_performance.as_deref() {
        update_game_performance(&mut record.container_config, raw)?;
    }
    if let Some(raw) = update.game_d3d11_frame_latency.as_deref() {
        let Some((game, depth)) = raw.rsplit_once('=') else {
            bail!("a game's D3D11 frame queue depth is <exe>=<1|2>, not {raw:?}");
        };
        let Some(exe) = super::key_map::game_layout_key(game) else {
            bail!("{game:?} does not name a program (an .exe)");
        };
        let depths = &mut record.container_config.game_d3d11_frame_latencies;
        adopt_game_key(depths, &exe);
        match depth.trim() {
            "1" => {
                depths.remove(&exe);
            }
            "2" => {
                depths.insert(exe, 2);
            }
            _ => bail!("D3D11 frame queue depth must be 1 or 2"),
        }
    }
    let low_latency_choice = |raw: &str| match raw.trim() {
        "default" => Ok(None),
        "on" => Ok(Some(true)),
        "off" => Ok(Some(false)),
        other => bail!("low-latency full screen is on, off or default, not {other:?}"),
    };
    if let Some(raw) = update.low_latency_fullscreen.as_deref() {
        record.container_config.low_latency_fullscreen = low_latency_choice(raw)?;
    }
    if let Some(raw) = update.game_low_latency_fullscreen.as_deref() {
        let Some((game, choice)) = raw.rsplit_once('=') else {
            bail!("a game's low-latency full screen is <exe>=<on|off|default>, not {raw:?}");
        };
        let Some(exe) = super::key_map::game_layout_key(game) else {
            bail!("{game:?} does not name a program (an .exe)");
        };
        let choices = &mut record.container_config.low_latency_fullscreen_games;
        adopt_game_key(choices, &exe);
        match low_latency_choice(choice)? {
            Some(on) => choices.insert(exe, on),
            None => choices.remove(&exe),
        };
    }
    if let Some(raw) = update.game_picture_scaling.as_deref() {
        let Some((game, choice)) = raw.rsplit_once('=') else {
            bail!("a game's picture scaling is <exe>=<smooth|sharp|integer|default>, not {raw:?}");
        };
        let Some(exe) = super::key_map::game_layout_key(game) else {
            bail!("{game:?} does not name a program (an .exe)");
        };
        let choices = &mut record.container_config.picture_scaling_games;
        adopt_game_key(choices, &exe);
        match choice.trim() {
            "default" => {
                choices.remove(&exe);
            }
            choice if super::picture_scaling::CHOICES.contains(&choice) => {
                choices.insert(exe, choice.to_string());
            }
            other => bail!("picture scaling is smooth, sharp, integer or default, not {other:?}"),
        }
    }
    if let Some(raw) = update.game_display_limit.as_deref() {
        let Some((game, limit)) = raw.rsplit_once('=') else {
            bail!("a game's display limit is <exe>=<limit>, not {raw:?}");
        };
        let Some(exe) = super::key_map::game_layout_key(game) else {
            bail!("{game:?} does not name a program (an .exe)");
        };
        let limits = &mut record.container_config.game_display_limits;
        adopt_game_key(limits, &exe);
        if limit.trim() == "default" {
            limits.remove(&exe);
        } else {
            let Some(limit) = super::config::normalize_display_resolution_limit(limit) else {
                bail!(
                    "unsupported display limit {limit:?}; expected default, native, WIDTHxHEIGHT (640–8192 wide, 480–4320 high) or a share of the display (10%–99%)"
                );
            };
            limits.insert(exe, limit);
        }
    }
    if let Some(raw) = update.game_render_scale.as_deref() {
        let Some((game, percent)) = raw.rsplit_once('=') else {
            bail!("a game's render resolution is <exe>=<percent> or <exe>=default, not {raw:?}");
        };
        let Some(exe) = super::key_map::game_layout_key(game) else {
            bail!("{game:?} does not name a program (an .exe)");
        };
        let percent: Option<u16> = match percent.trim() {
            "default" => None,
            text => Some(
                text.parse()
                    .map_err(|_| anyhow::anyhow!("{percent:?} is not a percentage"))?,
            ),
        };
        let cfg = &mut record.container_config;
        adopt_game_key(&mut cfg.game_render_scales, &exe);
        if let Some(percent) = percent {
            anyhow::ensure!(
                super::config::is_game_render_scale(percent),
                "a game's render resolution is default, 100, {} percent of the display's, not {percent}",
                super::config::GAME_RENDER_SCALES
                    .iter()
                    .map(|(p, _)| p.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            cfg.game_render_scales.insert(exe, percent);
        } else {
            cfg.game_render_scales.remove(&exe);
        }
    }
    if let Some(position) = update.stats_overlay_position.as_deref().map(str::trim) {
        if !super::config::STATS_OVERLAY_POSITIONS.contains(&position) {
            bail!(
                "the stats overlay's position is top-left, top-right, bottom-left or bottom-right, not {position:?}"
            );
        }
        record.container_config.stats_overlay_position = position.to_string();
    }
    if let Some(size) = update.stats_overlay_size.as_deref().map(str::trim) {
        if !super::config::STATS_OVERLAY_SIZES.contains(&size) {
            bail!("the stats overlay's size is small, medium or large, not {size:?}");
        }
        record.container_config.stats_overlay_size = size.to_string();
    }
    if let Some(percent) = update.stats_overlay_background {
        if !super::config::is_valid_stats_overlay_background(percent) {
            bail!(
                "the stats overlay's background is 30 to 100 percent in steps of 10, not {percent}"
            );
        }
        record.container_config.stats_overlay_background = percent;
    }
    if let Some(mask) = update.stats_overlay_mac_readings {
        anyhow::ensure!(mask <= 1023, "Mac readings must fit in ten bits");
        record.container_config.stats_overlay_mac_readings = mask;
    }
    // Apply row edits to the snapshot imported under the overlay lock.
    // Only a deliberate preset change replaces the entire list.
    if let Some(changes) = update.stats_overlay_item_changes.as_deref() {
        if update.stats_overlay_items.is_some() {
            bail!("choose a preset or individual overlay edits");
        }
        let mut rows = BTreeMap::new();
        for edit in changes.split(',') {
            let Some((key, value)) = edit.split_once('=') else {
                bail!("expected an overlay row and on or off");
            };
            if !(super::config::STATS_OVERLAY_ITEMS.contains(&key)
                || super::config::MAC_READINGS.contains(&key))
                || !matches!(value, "on" | "off")
                || rows.insert(key, value == "on").is_some()
            {
                bail!("invalid or repeated overlay row edit");
            }
        }
        for (i, key) in super::config::MAC_READINGS.iter().enumerate() {
            if let Some(&enabled) = rows.get(key) {
                anyhow::ensure!(
                    update.stats_overlay_mac_readings.is_none(),
                    "Choose one Mac readings edit"
                );
                let mask = &mut record.container_config.stats_overlay_mac_readings;
                *mask = (*mask & !(1 << i)) | (u16::from(enabled) << i);
            }
        }
        let current = &record.container_config.stats_overlay_items;
        let next: Vec<_> = super::config::STATS_OVERLAY_ITEMS
            .iter()
            .filter(|&&key| {
                rows.get(key)
                    .copied()
                    .unwrap_or_else(|| current.iter().any(|item| item == key))
            })
            .map(|key| key.to_string())
            .collect();
        if next.is_empty() && !update.stats_overlay_allow_empty {
            bail!("keep at least one overlay row");
        }
        record.container_config.stats_overlay_items = next;
    }
    if let Some(items) = update.stats_overlay_items.as_deref() {
        let wanted: Vec<&str> = items
            .split(',')
            .map(str::trim)
            .filter(|i| !i.is_empty())
            .collect();
        if let Some(bad) = wanted
            .iter()
            .find(|i| !super::config::STATS_OVERLAY_ITEMS.contains(i))
        {
            bail!(
                "{bad:?} is not a stats overlay row (rows: {})",
                super::config::STATS_OVERLAY_ITEMS.join(", ")
            );
        }
        record.container_config.stats_overlay_items = super::config::STATS_OVERLAY_ITEMS
            .iter()
            .filter(|i| wanted.contains(i))
            .map(|i| i.to_string())
            .collect();
    }
    if let Some(shortcut) = update.stats_overlay_shortcut.as_deref().map(str::trim) {
        if !super::config::is_valid_stats_overlay_shortcut(shortcut) {
            bail!(
                "{shortcut:?} is not a shortcut the overlay understands \
                 (modifiers control, option, command, shift, then a letter, digit or F1-F12)"
            );
        }
        record.container_config.stats_overlay_shortcut = shortcut.to_ascii_lowercase();
    }

    record.updated_at = now_string();
    let overlay_lock = match overlay_lock {
        Some(lock) => lock,
        None => {
            let lock = super::launch_env::lock_overlay(&prefix_dir)?;
            anyhow::ensure!(
                moved || !overlay.try_exists()?,
                "overlay settings changed, retry the update"
            );
            lock
        }
    };
    crate::host_metal_policy::record_prefix_runtime_for(
        &crate::host_metal_policy::ARM64_FEX,
        &prefix_dir,
    )?;
    // A running game reads this file and the compatdb rules. A change that
    // cannot reach them (a full disk) is refused, not saved as if it had.
    // This file goes first: the rest can take seconds on an external drive
    // the game is reading.
    super::launch_env::try_write_stats_overlay_conf(&prefix_dir, &record.container_config)
        .context("the setting could not be saved where the game reads it")?;
    drop(overlay_lock);
    sync_container_drive_mounts(&prefix_dir, &record.container_config.drive_mounts)?;
    if record.container_config.cjk_font_replacements {
        provision_cjk_fonts(&prefix_dir);
    }
    let _ = write_host_metal_compat_reg(&prefix_dir, &record.container_config, &[]);
    sync_classic_ddraw_ini_for_instance(data_dir, &inst_dir, &prefix_dir, &record);
    super::launch_env::refresh_game_only_env_in_compatdb(&prefix_dir, &record.container_config)
        .context("the setting could not be saved where the game reads it")?;
    super::low_latency::write_conf(&prefix_dir, &record.container_config)
        .context("the setting could not be saved where the game reads it")?;
    super::controller::write_conf(&super::controller::ControllerTarget {
        data_dir,
        inst_dir: &inst_dir,
        prefix_dir: &prefix_dir,
        config: &record.container_config,
    })
    .context("the setting could not be saved where the game reads it")?;
    write_instance(&inst_dir, &record)?;

    write_json(&json!({
        "ok": true,
        "instance_id": record.instance_id,
        "prefix_dir": prefix_dir.to_string_lossy(),
        "prefix_path_override": record.prefix_path_override,
        "container_config": shown_container_config(data_dir, &inst_dir, &prefix_dir, &record.container_config)?,
    }))
}

pub fn cmd_container_drive_add(
    data_dir: &Path,
    instance_id: &str,
    letter: &str,
    host_path: &str,
    label: Option<&str>,
) -> Result<()> {
    let inst_dir = instance_dir(data_dir, instance_id);
    let _action = crate::instance::InstanceActionLock::acquire(&inst_dir, instance_id)?;
    let mut record = read_instance(&inst_dir)?;
    let normalized_letter = validate_drive_letter(letter)?;
    let trimmed_path = host_path.trim();
    if trimmed_path.is_empty() {
        bail!("host_path must not be empty");
    }

    let old = record
        .container_config
        .drive_mounts
        .iter()
        .find(|m| m.letter.eq_ignore_ascii_case(&normalized_letter))
        .map(|m| PathBuf::from(m.host_path.trim()));
    if let Some(existing) = record
        .container_config
        .drive_mounts
        .iter_mut()
        .find(|m| m.letter.eq_ignore_ascii_case(&normalized_letter))
    {
        existing.host_path = trimmed_path.to_string();
        existing.label = label.map(str::to_string);
    } else {
        record.container_config.drive_mounts.push(DriveMount {
            letter: normalized_letter.clone(),
            host_path: trimmed_path.to_string(),
            label: label.map(str::to_string),
        });
    }
    record
        .container_config
        .drive_mounts
        .sort_by(|a, b| a.letter.cmp(&b.letter));
    record.updated_at = now_string();

    let mounted = super::drives::commit_drive_edit(
        &inst_dir,
        &record,
        &normalized_letter,
        old.as_deref(),
        Some(Path::new(trimmed_path)),
    )?;

    write_json(&json!({
        "ok": true,
        "instance_id": instance_id,
        "drive_mounts": record.container_config.drive_mounts,
        "mounted": mounted,
    }))
}

pub fn cmd_container_drive_remove(
    data_dir: &Path,
    instance_id: &str,
    letter: &str,
    expected_path_digest: Option<&str>,
    expected_created_at: Option<&str>,
) -> Result<()> {
    use sha2::{Digest, Sha256};

    let inst_dir = instance_dir(data_dir, instance_id);
    let _action = crate::instance::InstanceActionLock::acquire(&inst_dir, instance_id)?;
    let mut record = read_instance(&inst_dir)?;
    let normalized_letter = validate_drive_letter(letter)?;
    let mut matches = record
        .container_config
        .drive_mounts
        .iter()
        .filter(|m| m.letter.eq_ignore_ascii_case(&normalized_letter));
    let mount = matches.next().context("Drive mapping not found.")?;
    anyhow::ensure!(
        record.instance_id == instance_id
            && expected_created_at.is_none_or(|stamp| stamp == record.created_at)
            && matches.next().is_none()
            && expected_path_digest.is_none_or(|expected| {
                format!("{:x}", Sha256::digest(mount.host_path.as_bytes())) == expected
            }),
        "The Windows environment changed. Reopen its settings."
    );
    let old = PathBuf::from(mount.host_path.trim());
    record
        .container_config
        .drive_mounts
        .retain(|m| !m.letter.eq_ignore_ascii_case(&normalized_letter));
    record.updated_at = now_string();

    let mounted =
        super::drives::commit_drive_edit(&inst_dir, &record, &normalized_letter, Some(&old), None)?;

    write_json(&json!({
        "ok": true,
        "instance_id": instance_id,
        "drive_mounts": record.container_config.drive_mounts,
        "mounted": mounted,
    }))
}

pub fn cmd_container_scan_games(
    data_dir: &Path,
    instance_id: &str,
    drives: Option<bool>,
) -> Result<()> {
    let inst_dir = instance_dir(data_dir, instance_id);
    if !inst_dir.join("instance.json").is_file() {
        let slug = instance_id.split('.').next().unwrap_or(instance_id);
        ensure_container(data_dir, instance_id, slug)?;
    }
    let _action = crate::instance::InstanceActionLock::acquire(&inst_dir, instance_id)?;
    let record = read_instance(&inst_dir)?;
    if let Some(allowed) = drives {
        let program = read_registrations(&inst_dir)?.and_then(|store| {
            let path = &store.primary_registration().ok()?.path;
            Some(path.rsplit(['/', '\\']).next()?.to_ascii_lowercase())
        });
        super::library_scan::set_drive_access(&inst_dir, &record, program.as_deref(), allowed)?;
    }
    let result = scan_container_games(&inst_dir, &record)?;
    let registrations = read_registrations(&inst_dir)?;
    write_json(&json!({
        "ok": true,
        "instance_id": instance_id,
        "discovered_count": result.discovered.len(),
        "scan": result,
        "registrations": registrations,
    }))
}

/// The path a registration should store for a picked executable: a `C:/...`
/// guest path when it lives inside the prefix's `drive_c`, so the entry keeps
/// working if the instance moves, otherwise the host path as given.
pub(super) fn registration_path_for_picked_exe(prefix_dir: &Path, exe: &Path) -> String {
    let drive_c = fs::canonicalize(prefix_dir.join("drive_c")).ok();
    if let Some(rel) = drive_c.as_deref().and_then(|c| exe.strip_prefix(c).ok()) {
        let rel = rel.to_string_lossy().replace('\\', "/");
        return format!("C:/{rel}");
    }
    exe.to_string_lossy().into_owned()
}

pub(super) fn user_registration_id(stem: &str, taken: &HashSet<String>) -> String {
    let mut slug: String = stem
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        slug = "program".to_string();
    }
    let base = format!("user-{slug}");
    if !taken.contains(&base) {
        return base;
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|id| !taken.contains(id))
        .expect("an unused id exists")
}

/// Adds a program the user picked to the container's list. It is registered,
/// not run; an executable already in the list is returned as it is.
pub fn add_program_registration(
    data_dir: &Path,
    instance_id: &str,
    exe_path: &Path,
    label: Option<&str>,
    args: &[String],
) -> Result<(ExecutableRegistration, bool)> {
    let inst_dir = instance_dir(data_dir, instance_id);
    let _lock = crate::instance::InstanceActionLock::acquire(&inst_dir, instance_id)?;
    let record = read_instance(&inst_dir)?;
    let exe = fs::canonicalize(exe_path)
        .with_context(|| format!("program not found: {}", exe_path.display()))?;
    if !exe.is_file() {
        bail!("{} is not a file", exe.display());
    }
    let is_exe = exe
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    if !is_exe {
        bail!("{} is not a Windows program (.exe)", exe.display());
    }
    let prefix_dir = resolve_container_prefix_dir(&inst_dir, &record)?;
    let path = registration_path_for_picked_exe(&prefix_dir, &exe);
    let stem = exe
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Program")
        .to_string();
    let label = label
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| stem.clone());

    let mut store = read_registrations(&inst_dir)?;
    if let Some(existing) = store.as_ref().and_then(|s| {
        s.registrations
            .iter()
            .find(|r| r.path.eq_ignore_ascii_case(&path))
            .cloned()
    }) {
        return Ok((existing, false));
    }
    let taken: HashSet<String> = store
        .as_ref()
        .map(|s| s.registrations.iter().map(|r| r.id.clone()).collect())
        .unwrap_or_default();
    let registration = ExecutableRegistration {
        id: user_registration_id(&stem, &taken),
        label,
        path,
        args: args.to_vec(),
        source: RegistrationSource::UserSelected,
        confidence: RegistrationConfidence::UserConfirmed,
        launch_override: None,
        icon_path: None,
    };
    match store.as_mut() {
        Some(s) => s.registrations.push(registration.clone()),
        None => {
            store = Some(RegistrationStore {
                original: None,
                primary_registration_id: registration.id.clone(),
                registrations: vec![registration.clone()],
            })
        }
    }
    write_registrations(&inst_dir, store.as_ref().expect("store set above"))?;
    Ok((registration, true))
}

pub fn cmd_container_add_program(
    data_dir: &Path,
    instance_id: &str,
    exe_path: &Path,
    installed: bool,
    label: Option<&str>,
    args: &[String],
) -> Result<()> {
    crate::edition::enforce_capability_flag(
        data_dir,
        crate::edition::CapabilityKey::CustomAppInstall,
    )?;
    // A program added to a launcher's environment is an ordinary one too.
    let listed = if installed {
        let inst_dir = instance_dir(data_dir, instance_id);
        let record = read_instance(&inst_dir)?;
        Some(super::installed::listed_program(
            &inst_dir,
            &record,
            &exe_path.to_string_lossy(),
        )?)
    } else {
        None
    };
    let (exe_path, label) = match &listed {
        Some((host, name)) => (host.as_path(), label.or(Some(name.as_str()))),
        None => (exe_path, label),
    };
    let (registration, added) =
        add_program_registration(data_dir, instance_id, exe_path, label, args)?;
    let registrations = read_registrations(&instance_dir(data_dir, instance_id))?;
    write_json(&json!({
        "ok": true,
        "instance_id": instance_id,
        "added": added,
        "registration": registration,
        "registrations": registrations,
    }))
}

pub fn cmd_container_remove_program(
    data_dir: &Path,
    instance_id: &str,
    registration_id: &str,
    override_guard: Option<&str>,
) -> Result<()> {
    let inst_dir = instance_dir(data_dir, instance_id);
    let _lock = crate::instance::InstanceActionLock::acquire(&inst_dir, instance_id)?;
    let mut store = registration_for_edit(&inst_dir, instance_id, registration_id, override_guard)?;
    anyhow::ensure!(
        store.primary_registration_id != registration_id,
        "keep the environment's primary program"
    );
    let count = store.registrations.len();
    store
        .registrations
        .retain(|entry| entry.id != registration_id);
    anyhow::ensure!(
        store.registrations.len() != count,
        "program shortcut not found"
    );
    write_registrations(&inst_dir, &store)?;
    write_json(&json!({"ok": true, "message": "Program shortcut removed."}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OverrideGuard {
    created_at: Option<String>,
    registration_id: String,
    registrations_revision: String,
}

// Both edits and removals must check the document under the instance lock.
fn registration_for_edit(
    inst_dir: &Path,
    instance_id: &str,
    registration_id: &str,
    override_guard: Option<&str>,
) -> Result<RegistrationStore> {
    if let Some(raw) = override_guard {
        let guard: OverrideGuard = serde_json::from_str(raw)?;
        anyhow::ensure!(
            guard.registration_id == registration_id,
            "The selected app changed. Reopen its settings."
        );
        let instance = read_instance(inst_dir)?;
        anyhow::ensure!(
            instance.instance_id == instance_id
                && guard
                    .created_at
                    .is_none_or(|stamp| stamp == instance.created_at),
            "The Windows environment changed. Reopen its settings."
        );
        crate::registration::reviewed_registrations(inst_dir, &guard.registrations_revision)
    } else {
        read_registrations(inst_dir)?
            .ok_or_else(|| anyhow::anyhow!("no registrations found for container {instance_id}"))
    }
}

pub fn cmd_container_game_override(
    data_dir: &Path,
    instance_id: &str,
    registration_id: &str,
    graphics_backend: Option<&str>,
    launch_uri: Option<&str>,
    store_app_id: Option<&str>,
    prefer_direct_exe: Option<bool>,
    args: Option<Vec<String>>,
    env_overrides_json: Option<&str>,
    graphics_memory: Option<&str>,
    override_guard: Option<&str>,
) -> Result<()> {
    let inst_dir = instance_dir(data_dir, instance_id);
    let _action = crate::instance::InstanceActionLock::acquire(&inst_dir, instance_id)?;
    let mut store = registration_for_edit(&inst_dir, instance_id, registration_id, override_guard)?;
    let reg = store
        .registrations
        .iter_mut()
        .find(|r| r.id == registration_id)
        .ok_or_else(|| {
            anyhow::anyhow!("registration {registration_id} not found in container {instance_id}")
        })?;

    let ovr = reg
        .launch_override
        .get_or_insert_with(GameLaunchOverride::default);
    if let Some(gfx_raw) = graphics_backend {
        let trimmed = gfx_raw.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("default") {
            ovr.graphics_backend = None;
        } else {
            let parsed_gfx = GraphicsBackend::parse(trimmed)?;
            if parsed_gfx != GraphicsBackend::Auto {
                crate::edition::enforce_capability_flag(
                    data_dir,
                    crate::edition::CapabilityKey::GameModeRendererSelection,
                )?;
            }
            ovr.graphics_backend = Some(parsed_gfx);
        }
    }
    if let Some(uri_raw) = launch_uri {
        let trimmed = uri_raw.trim();
        ovr.launch_uri = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
    }
    if let Some(store_id_raw) = store_app_id {
        let trimmed = store_id_raw.trim();
        ovr.store_app_id = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
    }
    if let Some(memory) = graphics_memory {
        ovr.graphics_memory = match memory.trim() {
            "" | "default" => None,
            choice => Some(GraphicsMemory::parse(choice)?),
        };
    }
    if let Some(direct) = prefer_direct_exe {
        ovr.prefer_direct_exe = Some(direct);
    }
    if let Some(new_args) = args {
        reg.args = new_args;
    }
    if let Some(env_json) = env_overrides_json {
        let trimmed = env_json.trim();
        if trimmed.is_empty() {
            ovr.env_overrides.clear();
        } else {
            let parsed: BTreeMap<String, String> = serde_json::from_str(trimmed)
                .with_context(|| "failed to parse env_overrides JSON object")?;
            enforce_custom_env_capabilities(data_dir, &parsed)?;
            ovr.env_overrides = parsed;
        }
    }

    write_registrations(&inst_dir, &store)?;
    write_json(&json!({
        "ok": true,
        "mode": "shell-http",
        "message": format!("Updated game override for {registration_id} in {instance_id}"),
        "instance_id": instance_id,
        "registration_id": registration_id,
        "registrations": store,
    }))
}

pub fn cmd_container_inspect_pe(target_path: &Path) -> Result<()> {
    let analysis = inspect_pe_executable(target_path)?;
    write_json(&serde_json::to_value(analysis)?)
}
