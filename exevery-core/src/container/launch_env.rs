use super::*;

/// Whether `WINEMAC_MOUSELOOK` is set for this app's games: always when the
/// user asks for it, else with a fullscreen classic window mode, or with
/// `EXEVERY_WINEMAC_MOUSELOOK=1` in the environment or the app's custom
/// environment.
fn mouselook_requested(config: &ContainerConfig) -> bool {
    let truthy = |v: &str| {
        let t = v.trim();
        t == "1" || t.eq_ignore_ascii_case("true")
    };
    let forced = std::env::var("EXEVERY_WINEMAC_MOUSELOOK")
        .map(|v| truthy(&v))
        .unwrap_or(false)
        || config
            .custom_env
            .get("EXEVERY_WINEMAC_MOUSELOOK")
            .map(|v| truthy(v))
            .unwrap_or(false);
    let classic_mode = effective_classic_window_mode(config);
    let classic_fullscreen_requested =
        matches!(classic_mode.as_str(), "fullscreen" | "fullscreen_window");
    config.mouselook_always || (config.mouselook_enabled && classic_fullscreen_requested) || forced
}

/// `WINE_APP_DPI` for the Retina setting. It covers the app's own programs (its
/// launch target and the games its launcher has on record), not only the
/// launchers' windows.
fn retina_app_dpi(game_executables: &[String]) -> String {
    let mut retina_exes: Vec<String> = super::launcher_library::call("processes", "retina");
    for exe in game_executables {
        if !retina_exes.iter().any(|e| e.eq_ignore_ascii_case(exe)) {
            retina_exes.push(exe.clone());
        }
    }
    format!("192:{}", retina_exes.join(";"))
}

/// What winemac's fixed fullscreen canvas reads besides `dxmt.conf`'s
/// `dxgi.fullscreenCanvas*`/`dxgi.nativeFullscreen`: three drawables, and no
/// overlay presentation window.
const DXMT_CANVAS_ENV: [(&str, &str); 2] =
    [("DXMT_CANVAS_DRAWABLES", "3"), ("DXMT_CANVAS_OVERLAY", "0")];

/// mtld3d's options for Direct3D 9 (`key=value`, separated by `;`).
const MTLD3D_CONFIG: &str = "MTLD3D_CONFIG";

/// The app's own Direct3D 9 option, where the user's (`own`) do not name it:
/// the picture is SDR, as Direct3D 11's is. On an EDR display mtld3d would
/// brighten it into HDR and change the game's colours.
fn mtld3d_config(own: Option<&str>) -> String {
    let own = own.unwrap_or_default().trim().trim_matches(';');
    let named = own
        .split(';')
        .any(|entry| entry.split('=').next().map(str::trim) == Some("color.hdr.enable"));
    match (named, own.is_empty()) {
        (true, _) => own.to_string(),
        (false, true) => "color.hdr.enable=false".to_string(),
        (false, false) => format!("color.hdr.enable=false;{own}"),
    }
}

/// The rules with each game's own frame rate.
fn with_game_frame_limits(mut rules: String, config: &ContainerConfig) -> String {
    for (key, profile) in &config.game_performance_profiles {
        let Some(fps) = profile.fps.filter(|n| frame_pace::is_choice(*n)) else {
            continue;
        };
        if !profile.enabled
            || !profile.executable.eq_ignore_ascii_case(key)
            || !super::config::performance_exe(&profile.executable)
        {
            continue;
        }
        let field = frame_pace::env(fps)
            .map(|(name, value)| format!("env={name}={value}"))
            .join(";");
        rules = with_program_field(&rules, &compatdb_escape(&profile.executable), &field);
    }
    rules
}

/// Who reads the graphics memory, in MiB: KosmicKrisp for Vulkan and DXMT for
/// Direct3D 10 to 12.
const GRAPHICS_MEMORY_ENV: [&str; 2] = ["KK_HEAP_LIMIT_MB", "DXMT_VIDEO_MEMORY_MB"];

/// The rules with each game's own graphics memory. A launcher starts its games
/// from its own environment, so the choice is a rule for the game's programs:
/// a Steam game by its app id, any other by its exe, and one that only its
/// launcher can start (Battle.net) by the programs in its install folder.
fn with_game_graphics_memory(
    mut rules: String,
    registrations: &[crate::registration::ExecutableRegistration],
    total: u64,
    programs_in: impl Fn(&str) -> Vec<String>,
) -> String {
    for reg in registrations {
        let Some(ovr) = reg.launch_override.as_ref() else {
            continue;
        };
        let Some(choice) = ovr.graphics_memory else {
            continue;
        };
        let programs = registration_programs(reg, ovr, &programs_in);
        let megabytes = choice.megabytes(total);
        let field = GRAPHICS_MEMORY_ENV
            .map(|key| format!("env={key}={megabytes}"))
            .join(";");
        for program in programs {
            rules = with_program_field(&rules, &compatdb_escape(&program), &field);
        }
    }
    rules
}

/// The variable that names a program's Direct3D 12: the bundle's ntdll puts
/// `lib/wine/d3d12/<value>` first on its builtin search path.
const D3D12_IMPL_ENV: &str = "WINE_D3D12_IMPL";

/// The D3D12 upscalers built by Exevery, in place of a game's own copies.
/// They reach MetalFX through DXMT's D3D12, in a bundle where that can upscale
/// ([`arm64_fex_bundle_upscales_on_dxmt_d3d12`]).
const D3D12_UPSCALER_OVERRIDE: &str = "amd_fidelityfx_dx12,libxess=b";

/// The programs a registration's own rules name: its executable unless that is
/// a launcher (a Steam game by `steam:<app id>`), and the programs in its
/// install folder when it has one.
fn registration_programs(
    reg: &crate::registration::ExecutableRegistration,
    ovr: &GameLaunchOverride,
    programs_in: &impl Fn(&str) -> Vec<String>,
) -> Vec<String> {
    let mut programs: Vec<String> = Vec::new();
    if let Some(exe) = extract_exe_basename(&reg.path) {
        if !is_launcher_or_system_exe(&exe) {
            programs.push(exe);
        } else if let Some(key) = super::launcher_library::call::<Option<String>>(
            "process_key",
            (
                exe,
                ovr.store_app_id
                    .as_deref()
                    .and_then(|id| id.trim().parse::<u32>().ok()),
            ),
        ) {
            programs.push(key);
        }
    }
    if let Some(dir) = ovr.install_dir.as_deref() {
        programs.extend(programs_in(dir));
    }
    programs
}

pub(crate) fn mac_memory_megabytes() -> Option<u64> {
    let mut bytes: u64 = 0;
    let mut size = std::mem::size_of::<u64>();
    // SAFETY: both out-pointers are valid for the size given.
    let ok = unsafe {
        libc::sysctlbyname(
            c"hw.memsize".as_ptr(),
            (&raw mut bytes).cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    } == 0;
    (ok && bytes > 0).then_some(bytes >> 20)
}

/// The compatdb fields (athei/mach9's per-program rules, `compatdb.so`) for a
/// renderer choice: DXMT for Direct3D 10/11, or Wine's own wined3d for Direct3D
/// 9-11 over Apple's OpenGL (`opengl=cgl`; over the bundle's default EGL/Zink
/// path wined3d crashes on Apple GPUs). `None` leaves the bundle's choice (DXMT,
/// mtld3d for Direct3D 9); D3DMetal, DXVK and D9VK are not in the bundle.
pub(crate) fn arm64_fex_compatdb_renderer(backend: GraphicsBackend) -> Option<&'static str> {
    match backend {
        GraphicsBackend::Dxmt => Some("dxgi=dxmt"),
        GraphicsBackend::Wined3d => Some("dxgi=wined3d;d3d9=wined3d;opengl=cgl"),
        GraphicsBackend::Auto
        | GraphicsBackend::D3dmetal
        | GraphicsBackend::Dxvk
        | GraphicsBackend::D9vk => None,
    }
}

/// A compatdb value with `;`, `%` and control characters escaped as `%XX`.
fn compatdb_escape(value: &str) -> String {
    let mut out = String::new();
    for c in value.chars() {
        if c == ';' || c == '%' || c.is_control() {
            let mut buf = [0u8; 4];
            for b in c.encode_utf8(&mut buf).bytes() {
                out.push_str(&format!("%{b:02X}"));
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The renderer rules of an app, for `WINE_COMPATDB_FILE`: the app's renderer
/// for every program (`exe=*`), then each registered game's own choice by its
/// file name, which wins over `*` whatever the order. A game set back to
/// automatic under an app-wide choice names the bundle's own renderers, because
/// `default` in compatdb is Wine's upstream behaviour (wined3d for Direct3D 9).
fn arm64_fex_compatdb_rules(
    config: &ContainerConfig,
    games: &[(String, Option<GraphicsBackend>)],
) -> String {
    let mut lines = Vec::new();
    let global = arm64_fex_compatdb_renderer(config.graphics_backend);
    if let Some(fields) = global {
        lines.push(format!("exe=*;{fields}"));
    }
    let mut seen: Vec<String> = Vec::new();
    for (exe, choice) in games {
        let Some(name) = extract_exe_basename(exe) else {
            continue;
        };
        if seen.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            continue;
        }
        let Some(choice) = choice else { continue };
        seen.push(name.clone());
        match arm64_fex_compatdb_renderer(*choice) {
            Some(fields) => lines.push(format!("exe={};{fields}", compatdb_escape(&name))),
            None if global.is_some() => lines.push(format!(
                "exe={};dxgi=dxmt;d3d9=mtld3d;opengl=egl",
                compatdb_escape(&name)
            )),
            None => {}
        }
    }
    // The stats overlay, MetalFX spatial upscaling and frame generation are for
    // games only. A launcher's pages draw through DXMT too, and these would only
    // cost it work and blur its text. It has no overlay at all, not a hidden one:
    // the overlay also follows its settings file, so frame generation switched on
    // in a game would start in the launcher. DXMT itself leaves out windows drawn
    // for another process.
    //
    // A game is the launcher's child and inherits its environment, so the app's
    // setting is stated for every program (`exe=*`) and the exceptions on the
    // launchers' own rules: a rule replaces an inherited value, and a named rule
    // is applied after `*`.
    let (mut every, launchers) = game_only_env_fields(config);
    // High DPI off: every program at Windows' 96 DPI, scaled, whatever its
    // manifest says. Not `WINE_APP_DPI=96` as well: the program's DPI would then
    // be the display's, nothing would be scaled, and its windows would be half
    // size on a 2x display. A game's render-resolution rule names it and wins
    // over `*`.
    if !config.high_dpi {
        every.push("dpi_aware=false".to_string());
    }
    if !every.is_empty() {
        let every = every.join(";");
        match lines.iter_mut().find(|l| l.starts_with("exe=*;")) {
            Some(line) => {
                line.push(';');
                line.push_str(&every);
            }
            None => lines.insert(0, format!("exe=*;{every}")),
        }
        let launchers = launchers.join(";");
        for name in LAUNCHER_GAME_ONLY_EXES.iter() {
            let prefix = format!("exe={};", compatdb_escape(name));
            // One rule per program: a launcher with its own renderer rule gets
            // the variables added to it.
            match lines.iter_mut().find(|l| {
                l.to_ascii_lowercase()
                    .starts_with(&prefix.to_ascii_lowercase())
            }) {
                Some(line) => {
                    line.push(';');
                    line.push_str(&launchers);
                }
                None => lines.push(format!("{prefix}{launchers}")),
            }
        }
    }
    // A game's render resolution (ContainerConfig::game_render_scales). At 100
    // it is DPI aware whatever it declares, so it sees every pixel. Below, the
    // game alone is DPI unaware at the DPI that scales the display down by
    // that much. Its WINE_APP_DPI replaces the app's for that program only;
    // win32u converts the DPIs it exchanges with wineserver, so its windows
    // and input agree with every other program's.
    for (exe, percent) in &config.game_render_scales {
        let fields = if *percent == super::config::GAME_RENDER_FULL {
            "dpi_aware=true".to_string()
        } else if let Some(dpi) = super::config::game_render_scale_dpi(*percent) {
            format!("dpi_aware=false;{}", app_dpi_field(exe, dpi))
        } else {
            continue;
        };
        let prefix = format!("exe={};", compatdb_escape(exe));
        match lines.iter_mut().find(|l| {
            l.to_ascii_lowercase()
                .starts_with(&prefix.to_ascii_lowercase())
        }) {
            Some(line) => {
                line.push(';');
                line.push_str(&fields);
            }
            None => lines.push(format!("{prefix}{fields}")),
        }
    }
    for (exe, depth) in &config.game_d3d11_frame_latencies {
        if *depth != 2 {
            continue;
        }
        let prefix = format!("exe={};", compatdb_escape(exe));
        let setting = format!("env=DXMT_FRAME_QUEUE_EXE={}", compatdb_escape(exe));
        if let Some(line) = lines.iter_mut().find(|line| {
            line.get(..prefix.len())
                .is_some_and(|candidate| candidate.eq_ignore_ascii_case(&prefix))
        }) {
            line.push(';');
            line.push_str(&setting);
        } else {
            lines.push(format!("{prefix}{setting}"));
        }
    }
    set_display_limit_dpi(&mut lines, config);
    add_picture_scaling(&mut lines, config);
    let mut text = lines.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    text
}

const APP_DPI_FIELD: &str = "env=WINE_APP_DPI=";

/// The rule field that gives the program `exe` its own Windows DPI.
fn app_dpi_field(exe: &str, dpi: u32) -> String {
    format!("{APP_DPI_FIELD}{dpi}:{}", compatdb_escape(exe))
}

/// Windows' scale for each game with its own display
/// ([`ContainerConfig::game_display_limits`]). The game sees fewer pixels, and
/// at the environment's 200% half of the display would be a desktop too small
/// for some games to start. A render resolution
/// ([`ContainerConfig::game_render_scales`]) that sets a DPI is a share of the
/// display the game sees and stays as it is.
///
/// The field is always the first of its rule. That tells it from a render
/// resolution's when the limit changes, here and in the runner's
/// `GameSettingsSync`.
fn set_display_limit_dpi(lines: &mut Vec<String>, config: &ContainerConfig) {
    lines.retain_mut(|line| {
        let mut fields: Vec<&str> = line.split(';').collect();
        if !fields.get(1).is_some_and(|f| f.starts_with(APP_DPI_FIELD)) {
            return true;
        }
        fields.remove(1);
        let more = fields.len() > 1;
        *line = fields.join(";");
        more
    });
    for (exe, limit) in &config.game_display_limits {
        let Some(dpi) = super::config::windows_dpi_for_program_limit(limit) else {
            continue;
        };
        let prefix = format!("exe={};", compatdb_escape(exe));
        let field = app_dpi_field(exe, dpi);
        match lines.iter_mut().find(|line| {
            line.get(..prefix.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(&prefix))
        }) {
            Some(line) => {
                if !line.split(';').any(|f| f.starts_with(APP_DPI_FIELD)) {
                    line.insert_str(prefix.len(), &format!("{field};"));
                }
            }
            None => lines.push(format!("{prefix}{field}")),
        }
    }
}

/// Each game's own picture scaling (`picture_scaling`), on its own rule.
fn add_picture_scaling(lines: &mut Vec<String>, config: &ContainerConfig) {
    for (exe, choice) in &config.picture_scaling_games {
        let prefix = format!("exe={};", compatdb_escape(exe));
        let field = format!("{}{choice}", super::picture_scaling::ENV_FIELD);
        match lines.iter_mut().find(|line| {
            line.get(..prefix.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(&prefix))
        }) {
            Some(line) => {
                line.push(';');
                line.push_str(&field);
            }
            None => lines.push(format!("{prefix}{field}")),
        }
    }
}

/// The game-only variables of the rules file: for every program (`exe=*`),
/// and the empty values that take them away from the launchers.
fn game_only_env_fields(config: &ContainerConfig) -> (Vec<String>, Vec<String>) {
    let mut every = vec![format!("env=DXMT_OVERLAY={}", stats_overlay_state(config))];
    // An empty value removes the variable the launcher would inherit.
    let mut launchers = vec!["env=DXMT_OVERLAY=".to_string()];
    if let Some(value) = frame_generation_value(config) {
        every.push(format!("env=DXMT_FRAME_GENERATION={value}"));
        launchers.push("env=DXMT_FRAME_GENERATION=".to_string());
    }
    if config.metalfx_upscaling {
        every.push("env=DXMT_METALFX_SPATIAL_SWAPCHAIN=1".to_string());
        launchers.push("env=DXMT_METALFX_SPATIAL_SWAPCHAIN=".to_string());
    }
    (every, launchers)
}

const GAME_ONLY_ENV_KEYS: [&str; 3] = [
    "env=DXMT_OVERLAY=",
    "env=DXMT_FRAME_GENERATION=",
    "env=DXMT_METALFX_SPATIAL_SWAPCHAIN=",
];

/// Brings the game-only variables of an existing rules file in line with
/// `config`, leaving every other rule as the last launch wrote it.
///
/// Each program reads the rules file as it starts, so a game started from a
/// launcher that is already open gets the settings changed since the launch.
pub fn refresh_game_only_env_in_compatdb(
    prefix_dir: &Path,
    config: &ContainerConfig,
) -> Result<()> {
    let path = prefix_dir
        .join(".exevery-runtime-links")
        .join("compatdb.rules");
    refresh_rules(&path, config)?;
    // A trial owns its rules until this session ends. Later games in the
    // same launcher still need the user's live display choices.
    if let Some(dir) = infer_instance_dir_from_prefix(prefix_dir) {
        let session = dir.join(".metal-owned-control");
        if fs::symlink_metadata(&session).is_ok_and(|m| m.is_dir()) {
            refresh_rules(&session.join("trial.rules"), config)?;
        }
    }
    Ok(())
}

fn refresh_rules(path: &Path, config: &ContainerConfig) -> Result<()> {
    if !fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) {
        return Ok(()); // written at the next launch
    }
    let Ok(text) = fs::read_to_string(path) else {
        return Ok(());
    };
    let updated = with_game_only_env(&text, config);
    if updated != text {
        crate::json_file::PendingFile::prepare(path, updated.as_bytes())?.publish()?;
    }
    Ok(())
}

fn with_game_only_env(text: &str, config: &ContainerConfig) -> String {
    let (every, launchers) = game_only_env_fields(config);
    let strip = |line: &str| -> Vec<String> {
        line.split(';')
            .filter(|field| !GAME_ONLY_ENV_KEYS.iter().any(|key| field.starts_with(key)))
            .filter(|field| !field.starts_with(super::picture_scaling::ENV_FIELD))
            .map(str::to_string)
            .collect()
    };
    let mut out = Vec::new();
    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        let mut fields = strip(line);
        if lower.starts_with("exe=*;") {
            fields.extend(every.iter().cloned());
        } else if LAUNCHER_GAME_ONLY_EXES.iter().any(|name| {
            lower.starts_with(&format!("exe={};", compatdb_escape(name)).to_ascii_lowercase())
        }) {
            fields.extend(launchers.iter().cloned());
        }
        // A rule that held nothing but what was taken away.
        if fields.len() > 1 || line.split(';').count() == 1 {
            out.push(fields.join(";"));
        }
    }
    set_display_limit_dpi(&mut out, config);
    add_picture_scaling(&mut out, config);
    let mut text = out.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    text
}

/// The stats overlay's state when a game starts.
pub(crate) fn stats_overlay_state(config: &ContainerConfig) -> &str {
    match config.stats_overlay.as_str() {
        state @ ("summary" | "full") => state,
        _ => "hidden",
    }
}

/// `DXMT_FRAME_GENERATION` for the user's setting, none when it is off.
pub(crate) fn frame_generation_value(config: &ContainerConfig) -> Option<String> {
    match config.frame_generation {
        1 => Some("auto".to_string()),
        n @ 2..=4 => Some(n.to_string()),
        _ => None,
    }
}

/// The launchers' own programs, which never show the stats overlay or get
/// MetalFX upscaling or frame generation.
static LAUNCHER_GAME_ONLY_EXES: std::sync::LazyLock<Vec<String>> =
    std::sync::LazyLock::new(|| super::launcher_library::call("processes", "excluded"));

/// A language tag such as `ko` or `zh-Hant`, and nothing else.
fn is_locale_tag(value: &str) -> bool {
    (2..=16).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// The DXMT patches the launch environment depends on, by the names a bundle's
/// `EXEVERY_BUILD.json` records under `rebuilt_dxmt`.
const ARM64_FEX_SHADER_PACK_PATCH: &str = "dxmt-shader-pack-arm64.patch";
const ARM64_FEX_PREPARE_SHADERS_PATCH: &str = "dxmt-prepare-shaders-arm64.patch";
const ARM64_FEX_FRAME_GENERATION_PATCH: &str = "dxmt-frame-generation-arm64.patch";
/// The DXMT patch that changes frame generation and MetalFX while a game runs
/// and adds frame generation's auto mode.
const ARM64_FEX_LIVE_GAME_SETTINGS_PATCH: &str = "dxmt-live-game-settings-arm64.patch";
const ARM64_FEX_STATS_OVERLAY_PATCH: &str = "dxmt-stats-overlay-arm64.patch";
/// The overlay's look as the user's (corner, size, background, rows), with
/// an in-game settings card; the settings live in a file (DXMT_OVERLAY_CONFIG).
const ARM64_FEX_STATS_OVERLAY_SETTINGS_PATCH: &str = "dxmt-stats-overlay-settings-arm64.patch";
const ARM64_FEX_DISPLAY_LIMIT_PATCH: &str = "dxmt-overlay-display-limit-arm64.patch";
/// The overlay's "detailed" state, Apple's Metal Performance HUD next to the
/// panel.
const ARM64_FEX_STATS_OVERLAY_METAL_HUD_PATCH: &str = "dxmt-stats-overlay-metal-hud-arm64.patch";
const ARM64_FEX_OVERLAY_CHOICES_PATCH: &str = "dxmt-overlay-choices-arm64.patch";
/// The overlay switches that HUD on and off for good, from its settings file
/// (`metal_hud`), while the game runs.
const ARM64_FEX_OVERLAY_API_PATCH: &str = "dxmt-overlay-api-arm64.patch";
/// The Metal HUD items the detailed state shows: what the panel does not
/// (no fps, frame interval, device name or CPU/GPU load, which it has).
const ARM64_FEX_METAL_HUD_ELEMENTS: &str = "layersize,layerscale,memory,thermal,gputime,presentdelay,\
frameintervalgraph,frameintervalhistogram,metalcpu,shaders,gputimeline,disk";
/// Where that bundle keeps the shader pack's preparation tools; the metal
/// runner looks for them in the same place.
pub(crate) const ARM64_FEX_DXMT_TOOLS_DIR: &str = "wine/lib/wine/dxgi/dxmt/tools";

pub(crate) fn overlay_choices_supported(data_dir: &Path) -> bool {
    crate::runtime::arm64_fex_bundle_dir(data_dir).is_some_and(|dir| {
        arm64_fex_dxmt_patches(&dir)
            .iter()
            .any(|p| p == ARM64_FEX_OVERLAY_CHOICES_PATCH)
    })
}

fn arm64_fex_dxmt_patches(rt_dir: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(rt_dir.join("wine/EXEVERY_BUILD.json")) else {
        return Vec::new();
    };
    let Ok(build) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    build["rebuilt_dxmt"]["patches"]
        .as_array()
        .map(|patches| {
            patches
                .iter()
                .filter_map(|p| p["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// The shader pack and shader preparation environment, only for what this
/// bundle's DXMT carries. The pack needs its preparation tools too, or nothing
/// would ever add to it.
pub(crate) fn arm64_fex_dxmt_shader_env(
    rt_dir: &Path,
    pipeline_cache_dir: &Path,
) -> Vec<(&'static str, String)> {
    let patches = arm64_fex_dxmt_patches(rt_dir);
    let has = |name: &str| patches.iter().any(|p| p == name);
    let mut env = Vec::new();
    if has(ARM64_FEX_SHADER_PACK_PATCH)
        && rt_dir
            .join(ARM64_FEX_DXMT_TOOLS_DIR)
            .join("pipeline-prepare")
            .is_file()
    {
        env.push((
            "DXMT_PIPELINE_CACHE_PATH",
            pipeline_cache_dir.to_string_lossy().to_string(),
        ));
        env.push((
            "DXMT_PIPELINE_CACHE_NAMESPACE",
            DXMT_PIPELINE_CACHE_NAMESPACE.to_string(),
        ));
        // The game program's own Metal cache, the one the preparation tools fill.
        env.push(("DXMT_USE_DEFAULT_METAL_CACHE", "1".to_string()));
    }
    if has(ARM64_FEX_PREPARE_SHADERS_PATCH) {
        env.push(("DXMT_PREPARE_SHADERS", "1".to_string()));
    }
    env
}

/// `DXMT_FRAME_GENERATION` when the user turned frame generation on for this
/// app and the bundle's DXMT carries the patch that reads it.
pub(crate) fn arm64_fex_frame_generation_env(
    rt_dir: &Path,
    config: &ContainerConfig,
) -> Option<(&'static str, String)> {
    let value = frame_generation_value(config)?;
    let patches = arm64_fex_dxmt_patches(rt_dir);
    if !patches
        .iter()
        .any(|p| p == ARM64_FEX_FRAME_GENERATION_PATCH)
    {
        return None;
    }
    // Auto needs the live-settings DXMT, which reads it; an older one would
    // take "auto" as off.
    if value == "auto"
        && !patches
            .iter()
            .any(|p| p == ARM64_FEX_LIVE_GAME_SETTINGS_PATCH)
    {
        return None;
    }
    Some(("DXMT_FRAME_GENERATION", value))
}

/// The stats overlay's settings file in a prefix.
pub fn stats_overlay_conf_path(prefix_dir: &Path) -> PathBuf {
    prefix_dir
        .join(".exevery-runtime-links")
        .join("stats-overlay.conf")
}

/// What the app last wrote into the settings file. A line that differs from it
/// was changed in a game; the rest is a copy of the app's record.
fn stats_overlay_written_path(prefix_dir: &Path) -> PathBuf {
    stats_overlay_conf_path(prefix_dir).with_extension("conf.app")
}

/// Takes the choices made in a game from the settings file's `text` into
/// `config`. A line the app wrote itself is no choice: the record owns the
/// value, and an old copy must not bring back what it held.
/// The limits per program are taken whole, as a removed line is a choice too.
/// Returns whether anything changed.
pub(crate) fn take_overlay_choices(
    prefix_dir: &Path,
    config: &mut ContainerConfig,
    text: &str,
) -> bool {
    let Ok(written) = fs::read_to_string(stats_overlay_written_path(prefix_dir)) else {
        return super::config::apply_stats_overlay_conf(config, text);
    };
    let written: BTreeSet<&str> = written.lines().collect();
    let chosen: String = text
        .lines()
        .filter(|line| line.starts_with("program_display_limit=") || !written.contains(line))
        .flat_map(|line| [line, "\n"])
        .collect();
    super::config::apply_stats_overlay_conf(config, &chosen)
}

/// Before a start, writes the settings file anew if it does not say what
/// `config`, which already has the choices made in a game, says.
pub(crate) fn refresh_stats_overlay_conf(
    prefix_dir: &Path,
    config: &ContainerConfig,
) -> Result<()> {
    let path = stats_overlay_conf_path(prefix_dir);
    if !path.is_file() {
        return Ok(());
    }
    let _guard = lock_overlay(prefix_dir)?;
    let text = fs::read_to_string(&path)?;
    let mut current = config.clone();
    take_overlay_choices(prefix_dir, &mut current, &text);
    if super::config::apply_stats_overlay_conf(&mut current.clone(), &text) {
        try_write_stats_overlay_conf(prefix_dir, &current)?;
    }
    Ok(())
}

/// The settings file is replaced by rename. Lock a stable sibling across
/// the read and the replacement, including in-game edits from other processes.
pub(crate) fn lock_overlay(prefix: &Path) -> Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let path = stats_overlay_conf_path(prefix).with_extension("conf.lock");
    fs::create_dir_all(path.parent().unwrap())?;
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    if !file.metadata()?.is_file() {
        anyhow::bail!("invalid overlay lock");
    }
    file.lock()?;
    Ok(file)
}

/// Writes the overlay's settings file from `config`, whole, through a
/// temporary file; best effort, as the overlay falls back to its defaults.
pub(crate) fn write_stats_overlay_conf(prefix_dir: &Path, config: &ContainerConfig) {
    if let Ok(_guard) = lock_overlay(prefix_dir)
        && !stats_overlay_conf_path(prefix_dir).exists()
    {
        let _ = try_write_stats_overlay_conf(prefix_dir, config);
    }
}

/// [`write_stats_overlay_conf`] for a caller that must not report a change
/// it could not make: a running game reads its MetalFX and frame generation
/// from this file, so a failed write (a full disk) leaves the game as it was.
pub(crate) fn try_write_stats_overlay_conf(
    prefix_dir: &Path,
    config: &ContainerConfig,
) -> Result<()> {
    let path = stats_overlay_conf_path(prefix_dir);
    let dir = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("{} has no parent", path.display()))?;
    fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    let tmp = path.with_extension("conf.exevery-tmp");
    let mut text = super::config::stats_overlay_conf_text(config);
    text.push_str(&super::game_recipe::overlay_targets(prefix_dir, config));
    // Favourites are local to the card and survive app-side changes.
    if let Ok(previous) = fs::read_to_string(&path)
        && let Some(mask) = previous
            .lines()
            .find_map(|l| l.strip_prefix("favorites=")?.parse::<u64>().ok())
    {
        text.push_str(&format!("favorites={mask}\n"));
    }
    if let Err(err) = fs::write(&tmp, &text) {
        let _ = fs::remove_file(&tmp);
        return Err(err).with_context(|| format!("write {}", tmp.display()));
    }
    fs::rename(&tmp, &path).with_context(|| format!("replace {}", path.display()))?;
    // After the file: with an older copy its new lines count as choices, and
    // they say what the record says. Without a copy every line counts.
    let written = stats_overlay_written_path(prefix_dir);
    if fs::write(&tmp, &text)
        .and_then(|()| fs::rename(&tmp, &written))
        .is_err()
    {
        let _ = fs::remove_file(&tmp);
        let _ = fs::remove_file(&written);
    }
    Ok(())
}

/// Where FEX looks for settings files. Its default is `~/.config/fex-emu`, which
/// another FEX on this Mac may use and which would override an app's settings
/// here. Nothing creates this folder.
const FEX_CONFIG_DIR: &str = r"C:\ProgramData\Exevery\fex\";

/// `FEX_HYPERVISOR_CPUID`, optional `FEX_HYPERVISOR_VENDOR_ID`, and
/// `FEX_HIDEHYPERVISORBIT` for the ARM64 FEX DLLs.
///
/// `Hide` goes with the runtime's closed modules: without them FEX answers as
/// upstream does. A vendor the user chose is kept.
pub(crate) fn arm64_fex_hypervisor_cpuid_env(
    config: &super::config::ContainerConfig,
    closed_modules: bool,
) -> Vec<(String, String)> {
    use super::config::FexHypervisorCpuidMode as Mode;
    let mode = match config.wow64fex.hypervisor_cpuid_mode {
        Mode::Hide if !closed_modules => Mode::Stock,
        mode => mode,
    };
    let mut env = vec![(
        "FEX_HYPERVISOR_CPUID".to_string(),
        mode.as_str().to_string(),
    )];
    if mode != Mode::Stock {
        env.push(("FEX_HIDEHYPERVISORBIT".to_string(), "1".to_string()));
    }
    if mode == Mode::Custom {
        if let Some(vendor) = config
            .wow64fex
            .hypervisor_vendor_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            env.push(("FEX_HYPERVISOR_VENDOR_ID".to_string(), vendor.to_string()));
        }
    }
    env
}

/// Keep in-game choices when upgrading a prefix that predates the MetalFX rows.
fn complete_overlay_settings(path: &Path, config: &ContainerConfig, choices: bool, options: bool) {
    let Ok(text) = fs::read_to_string(path) else {
        return;
    };
    let hud = super::config::metal_hud_conf_line(config);
    let mut next = text.clone();
    if !text.lines().any(|line| line == hud) {
        next = text
            .lines()
            .filter(|line| !line.starts_with("metal_hud="))
            .map(|line| format!("{line}\n"))
            .collect();
        next.push_str(&hud);
        next.push('\n');
    }
    if choices {
        for line in super::config::metalfx_launch_lines(config).lines() {
            let Some((key, _)) = line.split_once('=') else {
                continue;
            };
            if !text
                .lines()
                .any(|l| l.split_once('=').is_some_and(|(k, _)| k == key))
            {
                if !next.ends_with('\n') {
                    next.push('\n');
                }
                next.push_str(line);
                next.push('\n');
            }
        }
    }
    if options {
        let mut updated = String::new();
        for line in next
            .lines()
            .filter(|s| !s.starts_with("pref_") && !s.starts_with("program_graph_target="))
        {
            updated.push_str(line);
            updated.push('\n');
        }
        updated.push_str(&super::overlay_options::snapshot(config));
        if let Some(prefix) = path.parent().and_then(Path::parent) {
            updated.push_str(&super::game_recipe::overlay_targets(prefix, config));
        }
        next = updated;
    }
    if next != text {
        let tmp = path.with_extension("conf.upgrade");
        if fs::write(&tmp, next).is_err() || fs::rename(&tmp, path).is_err() {
            let _ = fs::remove_file(tmp);
        }
    }
}

/// The stats overlay's environment: `DXMT_OVERLAY` (its state when the game
/// starts) and `DXMT_OVERLAY_KEY` (the shortcut that cycles it), when the
/// bundle's DXMT carries the patch that reads them. Always set then, so the
/// shortcut works even when the overlay starts hidden.
pub(crate) fn arm64_fex_stats_overlay_env(
    rt_dir: &Path,
    config: &ContainerConfig,
    prefix_dir: Option<&Path>,
) -> Vec<(&'static str, String)> {
    let patches = arm64_fex_dxmt_patches(rt_dir);
    if !patches.iter().any(|p| p == ARM64_FEX_STATS_OVERLAY_PATCH) {
        return Vec::new();
    }
    let state = stats_overlay_state(config).to_string();
    let shortcut = if super::config::is_valid_stats_overlay_shortcut(&config.stats_overlay_shortcut)
    {
        config.stats_overlay_shortcut.clone()
    } else {
        super::config::default_stats_overlay_shortcut()
    };
    let mut env = vec![("DXMT_OVERLAY", state), ("DXMT_OVERLAY_KEY", shortcut)];
    // The app's language, which only its shell knows; without it the overlay
    // takes the Mac's.
    if let Some(locale) = std::env::var("EXEVERY_UI_LOCALE")
        .ok()
        .filter(|locale| is_locale_tag(locale))
    {
        env.push(("EXEVERY_UI_LOCALE", locale));
    }
    if let Some(prefix_dir) = prefix_dir
        && patches
            .iter()
            .any(|p| p == ARM64_FEX_STATS_OVERLAY_SETTINGS_PATCH)
    {
        // The file wins over the app's record: the overlay rewrites it when
        // the user changes it in game, and config-set writes both.
        let path = stats_overlay_conf_path(prefix_dir);
        if !path.is_file() {
            write_stats_overlay_conf(prefix_dir, config);
        } else if patches.iter().any(|p| p == ARM64_FEX_OVERLAY_API_PATCH) {
            let choices = patches.iter().any(|p| p == ARM64_FEX_OVERLAY_CHOICES_PATCH);
            let options = patches
                .iter()
                .any(|p| p == "dxmt-overlay-options-arm64.patch");
            if let Ok(_guard) = lock_overlay(prefix_dir) {
                complete_overlay_settings(&path, config, choices, options);
            }
        }
        env.push(("DXMT_OVERLAY_CONFIG", path.to_string_lossy().to_string()));
        if patches.iter().any(|p| p == ARM64_FEX_DISPLAY_LIMIT_PATCH) {
            let limit =
                super::config::normalize_display_resolution_limit(&config.display_resolution_limit)
                    .unwrap_or_else(|| "native".to_string());
            env.push(("EXEVERY_WINDOWS_DISPLAY_LIMIT", limit));
        }
    }
    // The detailed state needs the Metal HUD in the process, which only
    // MTL_HUD_ENABLED at its start gives; winemac then starts every layer with it
    // hidden and the overlay shows it on the game's layer. Not when the user
    // keeps the HUD on all the time (metal_hud_enabled) on a runtime whose
    // overlay cannot switch it: that HUD is theirs, on every layer.
    let switched = patches.iter().any(|p| p == ARM64_FEX_OVERLAY_API_PATCH);
    if (switched || !config.metal_hud_enabled)
        && patches
            .iter()
            .any(|p| p == ARM64_FEX_STATS_OVERLAY_METAL_HUD_PATCH)
    {
        env.extend([
            ("MTL_HUD_ENABLED", "1".to_string()),
            // Its menu-bar item would show it on every layer, unknown to the
            // overlay.
            ("MTL_HUD_DISABLE_MENU_BAR", "1".to_string()),
            ("WINEMAC_METAL_HUD_HIDDEN", "1".to_string()),
            ("DXMT_OVERLAY_METAL_HUD", "1".to_string()),
        ]);
        // The user's own HUD is Apple's, whole; the items hold for the process.
        if !switched {
            env.push(("MTL_HUD_ELEMENTS", ARM64_FEX_METAL_HUD_ELEMENTS.to_string()));
        }
    }
    env
}

/// Whether a bundle ships Wine Mono where mscoree finds a shared install
/// (`share/wine/mono/wine-mono-<version>`).
pub(crate) fn arm64_fex_bundle_has_wine_mono(rt_dir: Option<&Path>) -> bool {
    let Some(mono) = rt_dir.map(|rt| rt.join("wine/share/wine/mono")) else {
        return false;
    };
    let Ok(entries) = fs::read_dir(&mono) else {
        return false;
    };
    entries.flatten().any(|e| {
        let dir = e.path();
        e.file_name().to_string_lossy().starts_with("wine-mono-")
            && dir.join("support/winemono-support.msi").is_file()
            && dir.join("bin/libmono-2.0-x86_64.dll").is_file()
    })
}

/// The compatdb rule that lets MSI custom actions use the bundle's Wine Mono.
/// mach9's built-in rules turn mscoree off for `rundll32.exe`, the host of
/// every MSI custom action; with it off, managed (WiX DTF) custom actions fail
/// and so do installers that use them, such as Epic Online Services. A rule
/// from the rules file replaces the built-in one.
pub(crate) const ARM64_FEX_RUNDLL32_MSCOREE_RULE: &str = "exe=rundll32.exe;dll_overrides=mscoree=b";

/// The compatdb field, for the `exe=*` rule, that keeps mshtml on when the
/// bundle ships Wine Gecko. mach9's built-in rules turn mshtml off for every
/// program and win over `WINEDLLOVERRIDES`; an embedded web view would stay an
/// empty box.
pub(crate) const ARM64_FEX_MSHTML_FIELD: &str = "dll_overrides=mshtml=b";

/// The compatdb field, for the `exe=*` rule of an app with High DPI on: a
/// program is DPI-aware only if its manifest or its own call says so, as on
/// Windows. mach9's built-in rule makes every process DPI-aware; `default`
/// hands the choice back to Wine. A program that declares nothing then sees
/// the display at 96 DPI and is scaled.
const ARM64_FEX_DECLARED_DPI_FIELD: &str = "dpi_aware=default";

/// `rules` with [`ARM64_FEX_MSHTML_FIELD`] on its `exe=*` rule.
pub(crate) fn with_mshtml_rule(rules: &str) -> String {
    with_every_program_field(rules, ARM64_FEX_MSHTML_FIELD)
}

/// `rules` with `field` on its `exe=*` rule.
fn with_every_program_field(rules: &str, field: &str) -> String {
    with_program_field(rules, "*", field)
}

/// `rules` with `field` on the rule of the program `exe`. compatdb reads one
/// rule per program, the first, so the field joins that line rather than
/// starting a second one, which would be ignored.
fn with_program_field(rules: &str, exe: &str, field: &str) -> String {
    let mut lines: Vec<String> = rules.lines().map(str::to_string).collect();
    let prefix = format!("exe={exe};").to_ascii_lowercase();
    match lines
        .iter_mut()
        .find(|line| line.to_ascii_lowercase().starts_with(&prefix))
    {
        Some(line) => {
            line.push(';');
            line.push_str(field);
        }
        None if exe == "*" => lines.insert(0, format!("exe=*;{field}")),
        None => lines.push(format!("exe={exe};{field}")),
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Whether Microsoft's .NET Framework 4.x is installed in the prefix (its CLR,
/// `clr.dll`, which Wine Mono's support package does not put there). Some
/// programs need what Wine Mono has not implemented.
pub(crate) fn prefix_has_microsoft_dotnet(prefix_dir: &Path) -> bool {
    prefix_dir
        .join("drive_c/windows/Microsoft.NET/Framework/v4.0.30319/clr.dll")
        .is_file()
}

/// With Microsoft's .NET in the prefix, its own mscoree loads (Wine would take
/// its builtin, which hands programs to Wine Mono).
pub(crate) fn with_microsoft_dotnet(overrides: String, dotnet: bool) -> String {
    if !dotnet {
        return overrides;
    }
    let rest = overrides
        .split(';')
        .map(|item| item.replacen("mscoree,", "", 1))
        .filter(|item| !item.starts_with("mscoree="))
        .collect::<Vec<_>>()
        .join(";");
    if rest.is_empty() {
        "mscoree=n,b".to_string()
    } else {
        format!("mscoree=n,b;{rest}")
    }
}

/// Whether a bundle ships Wine Gecko where mshtml looks for a shared install
/// (`share/wine/gecko/wine-gecko-<version>-<arch>`): both architectures, so a
/// 32-bit and a 64-bit program each find theirs.
pub(crate) fn arm64_fex_bundle_has_wine_gecko(rt_dir: Option<&Path>) -> bool {
    let Some(gecko) = rt_dir.map(|rt| rt.join("wine/share/wine/gecko")) else {
        return false;
    };
    let Ok(entries) = fs::read_dir(&gecko) else {
        return false;
    };
    let names: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().join("xul.dll").is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    ["-x86", "-x86_64"].iter().all(|arch| {
        names
            .iter()
            .any(|name| name.starts_with("wine-gecko-") && name.ends_with(arch))
    })
}

/// Whether programs get the Visual C++ runtime they ship (`WINE_APP_VCRUNTIME`):
/// the user's choice, else on for a launcher the catalog names. Packed programs
/// resolve their own imports and can fail or hang on the engine's runtime.
fn app_vcruntime_enabled(prefix_dir: &Path, config: &ContainerConfig, targets: &[String]) -> bool {
    if let Some(choice) = config.app_vcruntime {
        return choice;
    }
    let registered = infer_instance_dir_from_prefix(prefix_dir)
        .and_then(|dir| crate::registration::read_registrations(&dir).ok().flatten())
        .map(|store| store.registrations)
        .unwrap_or_default();
    registered
        .iter()
        .map(|registration| registration.path.as_str())
        .chain(targets.iter().map(String::as_str))
        .filter_map(extract_exe_basename)
        .any(|name| crate::launcher_download::launcher_uses_app_vcruntime(&name))
}

/// Completes a launch's environment. This is the last word: neither a variable of
/// the app's own nor one in its record switches the closed modules on.
pub(crate) fn finish_launch_environment(
    data_dir: &Path,
    prefix_dir: &Path,
    config: &ContainerConfig,
    env_map: &mut BTreeMap<String, String>,
) {
    let (name, value) = crate::edition::closed_modules_env(data_dir, prefix_dir, Some(config));
    let on = value != "0" && env_map.get(name).is_none_or(|own| own != "0");
    env_map.insert(name.to_string(), if on { value } else { "0".to_string() });
    for (key, value) in arm64_fex_hypervisor_cpuid_env(config, on) {
        env_map.entry(key).or_insert(value);
    }
}

/// `WINEDLLOVERRIDES` for an app.
///
/// `mshtml` and `mscoree` are on only when the bundle ships Wine Gecko and Wine
/// Mono; otherwise Wine would open an installer dialog on the first boot of
/// every new prefix.
///
/// With MetalFX upscaling on, the bundle's upscaler DLLs replace a program's own
/// copies: `=b` makes Wine take the builtin.
/// - `libxess_dx11.dll` (Intel XeSS for D3D11) is DXMT's, answered with MetalFX
///   Temporal. Intel's own copy drives Intel's driver and does nothing on a Mac.
/// - `amd_fidelityfx_dx12.dll` (FSR 3.1) and `libxess.dll`, for D3D12, are built
///   by Exevery and replaced only where DXMT's D3D12 can upscale.
pub(crate) fn arm64_fex_dll_overrides(rt_dir: Option<&Path>, metalfx_temporal: bool) -> String {
    let mut off = Vec::new();
    if !arm64_fex_bundle_has_wine_mono(rt_dir) {
        off.push("mscoree");
    }
    if !arm64_fex_bundle_has_wine_gecko(rt_dir) {
        off.push("mshtml");
    }
    let disabled = (!off.is_empty()).then(|| format!("{}=", off.join(",")));
    let mut overrides: Vec<&str> = disabled.as_deref().into_iter().collect();
    if metalfx_temporal && arm64_fex_bundle_has_dxmt_dll(rt_dir, "libxess_dx11.dll") {
        overrides.push("libxess_dx11=b");
    }
    if metalfx_temporal
        && arm64_fex_bundle_has_d3d12_upscalers(rt_dir)
        && arm64_fex_bundle_upscales_on_dxmt_d3d12(rt_dir)
    {
        overrides.push(D3D12_UPSCALER_OVERRIDE);
    }
    overrides.join(";")
}

/// Whether a bundle presents a D3D11 swap chain on a window of another process.
/// A Chromium GPU process can then present for its browser process, and
/// Battle.net does not need `--in-process-gpu`.
pub(crate) fn arm64_fex_bundle_has_cross_process_swapchains(rt_dir: Option<&Path>) -> bool {
    rt_dir.is_some_and(|rt| {
        arm64_fex_dxmt_patches(rt)
            .iter()
            .any(|p| p == "dxmt-cross-process-window-arm64.patch")
    })
}

fn arm64_fex_bundle_has_dxmt_dll(rt_dir: Option<&Path>, name: &str) -> bool {
    rt_dir.is_some_and(|rt| {
        rt.join("wine/lib/wine/dxgi/dxmt/aarch64-windows")
            .join(name)
            .is_file()
    })
}

/// Whether a bundle ships DXMT's own Direct3D 12 as a tree a program can be
/// given (`lib/wine/d3d12/dxmt`).
fn arm64_fex_bundle_has_dxmt_d3d12(rt_dir: Option<&Path>) -> bool {
    rt_dir.is_some_and(|rt| {
        rt.join("wine/lib/wine/d3d12/dxmt/aarch64-windows/d3d12.dll")
            .is_file()
    })
}

/// Whether the bundle's DXMT D3D12 records MetalFX temporal upscales. The D3D12
/// upscalers built with it use that on a DXMT device.
fn arm64_fex_bundle_upscales_on_dxmt_d3d12(rt_dir: Option<&Path>) -> bool {
    rt_dir.is_some_and(|rt| {
        arm64_fex_dxmt_patches(rt)
            .iter()
            .any(|p| p == "dxmt-d3d12-metalfx-temporal-arm64.patch")
    })
}

fn arm64_fex_bundle_has_d3d12_upscalers(rt_dir: Option<&Path>) -> bool {
    arm64_fex_bundle_has_dxmt_dll(rt_dir, "amd_fidelityfx_dx12.dll")
        && arm64_fex_bundle_has_dxmt_dll(rt_dir, "libxess.dll")
}

pub fn program_rules(
    prefix_dir: &Path,
    config: &ContainerConfig,
    game_override: Option<&GameLaunchOverride>,
    rt_dir: Option<&Path>,
    extra_target_executables: &[String],
) -> String {
    // The renderer setting, app-wide and per game, as compatdb rules next to
    // dxmt.conf. The games' own choices come from the app's registrations and
    // the game being launched.
    let mut renderer_games: Vec<(String, Option<GraphicsBackend>)> = Vec::new();
    if let Some(ovr) = game_override {
        if let Some(exe) = extra_target_executables.first() {
            renderer_games.push((exe.clone(), ovr.graphics_backend));
        }
    }
    if let Some(store) = infer_instance_dir_from_prefix(prefix_dir)
        .and_then(|d| crate::registration::read_registrations(&d).ok().flatten())
    {
        for reg in &store.registrations {
            renderer_games.push((
                reg.path.clone(),
                reg.launch_override
                    .as_ref()
                    .and_then(|o| o.graphics_backend),
            ));
        }
    }
    let mut compatdb_rules =
        with_game_frame_limits(arm64_fex_compatdb_rules(config, &renderer_games), config);
    if let (Some(total), Some(store)) = (
        mac_memory_megabytes(),
        infer_instance_dir_from_prefix(prefix_dir)
            .and_then(|d| crate::registration::read_registrations(&d).ok().flatten()),
    ) {
        compatdb_rules =
            with_game_graphics_memory(compatdb_rules, &store.registrations, total, |install_dir| {
                let Some(dir) = map_win_path_in_prefix(prefix_dir, install_dir) else {
                    return Vec::new();
                };
                let mut found = Vec::new();
                push_folder_game_executables(dir, &mut 0, &mut found);
                found
            });
    }
    if config.high_dpi {
        compatdb_rules = with_every_program_field(&compatdb_rules, ARM64_FEX_DECLARED_DPI_FIELD);
        for exe in &super::launcher_library::policy(|p| p.dpi_unaware.clone()) {
            compatdb_rules = with_program_field(&compatdb_rules, exe, "dpi_aware=false");
        }
    }
    if arm64_fex_bundle_has_wine_mono(rt_dir) {
        compatdb_rules.push_str(ARM64_FEX_RUNDLL32_MSCOREE_RULE);
        compatdb_rules.push('\n');
    }
    if arm64_fex_bundle_has_wine_gecko(rt_dir) {
        compatdb_rules = with_mshtml_rule(&compatdb_rules);
    }
    compatdb_rules
}

pub fn prepare_launch_environment(
    prefix_dir: &Path,
    config: &ContainerConfig,
    game_override: Option<&GameLaunchOverride>,
    runtime_dir: Option<&Path>,
    extra_target_executables: &[String],
) -> Result<BTreeMap<String, String>> {
    crate::known_folders::validate(prefix_dir, config.private_known_folders)?;
    fs::create_dir_all(prefix_dir)
        .with_context(|| format!("failed to create prefix dir {}", prefix_dir.display()))?;
    // First: everything below may write to what this puts back.
    if registrations::restore_unfinished_registrations(prefix_dir)? {
        eprintln!("note: an update of the environment had been cut off and was undone");
    }
    sync_container_drive_mounts(prefix_dir, &config.drive_mounts)?;
    // Only a verified bundle of this engine is accepted.
    let rt_dir = match runtime_dir {
        Some(dir) if crate::runtime::validate_arm64_fex_runtime_dir(dir).is_ok() => {
            Some(dir.to_path_buf())
        }
        Some(dir) => bail!(
            "{} is not a verified {} bundle; the ARM64 + FEX engine runs only its own runtime",
            dir.display(),
            crate::host_metal_policy::ARM64_FEX_RUNTIME_ID
        ),
        None => None,
    };
    if prefix_dir
        .join("drive_c/windows/system32/kernel32.dll")
        .is_file()
    {
        let _ = fs::write(prefix_dir.join(".update-timestamp"), b"disable\n");
        if let Some(login) = arm64_fex_legacy_user_name() {
            migrate_arm64_fex_login_user_dir(prefix_dir, &login);
        }
        // Wine's own prefix update is off (above), so the prefix's copies of
        // the builtins would stay those of the runtime that made it.
        if let Some(rt) = rt_dir.as_deref() {
            let replaced = sync_arm64_fex_prefix_builtin_copies(prefix_dir, rt);
            if replaced > 0 {
                eprintln!(
                    "note: {replaced} copies of Wine builtins in the prefix were replaced with the runtime's files"
                );
            }
        }
    }

    let mut game_executables: Vec<String> = Vec::new();
    for name in extra_target_executables
        .iter()
        .filter_map(|e| extract_exe_basename(e))
        .chain(launcher_recorded_game_executables(prefix_dir))
    {
        if !is_launcher_or_system_exe(&name)
            && !game_executables
                .iter()
                .any(|e| e.eq_ignore_ascii_case(&name))
        {
            game_executables.push(name);
        }
    }
    let (dxmt_conf_path, shader_cache_dir, pipeline_cache_dir) =
        write_dxmt_config_and_caches(prefix_dir, config, &game_executables)?;
    let compatdb_path = dxmt_conf_path.with_file_name("compatdb.rules");
    let compatdb_rules = program_rules(
        prefix_dir,
        config,
        game_override,
        rt_dir.as_deref(),
        extra_target_executables,
    );
    if compatdb_rules.is_empty() {
        let _ = fs::remove_file(&compatdb_path);
    } else {
        fs::write(&compatdb_path, &compatdb_rules)
            .with_context(|| format!("write {}", compatdb_path.display()))?;
    }
    let compat_reg_path =
        write_host_metal_compat_reg(prefix_dir, config, extra_target_executables)?;
    let resolved_locale = apply_windows_locale_and_cjk_fonts_to_prefix(
        prefix_dir,
        config,
        rt_dir.as_deref(),
        extra_target_executables,
        &compat_reg_path,
    );

    let mut env_map = BTreeMap::new();
    env_map.insert(
        "EXEVERY_HOST_ENGINE".to_string(),
        HOST_ENGINE_ARM64_FEX.to_string(),
    );
    env_map.insert(
        "EXEVERY_ENGINE_BACKEND".to_string(),
        config.engine_backend.clone(),
    );
    env_map.insert(
        "WINEPREFIX".to_string(),
        prefix_dir.to_string_lossy().to_string(),
    );
    if let Some(rt_dir) = &rt_dir {
        env_map.insert(
            "EXEVERY_METAL_RUNTIME_DIR".to_string(),
            rt_dir.to_string_lossy().to_string(),
        );
        env_map.insert(
            "EXEVERY_HOST_WINE_BIN".to_string(),
            rt_dir.join("wine/bin/wine").to_string_lossy().to_string(),
        );
    }
    env_map.insert("EXEVERY_GRAPHICS_BACKEND".to_string(), "mach9".to_string());
    if arm64_fex_bundle_has_dxmt_d3d12(rt_dir.as_deref()) {
        env_map.insert(D3D12_IMPL_ENV.to_string(), "dxmt".to_string());
    }
    // Without it a CEF process stops on an int3 when VirtualProtect reports
    // PAGE_WRITECOPY as the old protection.
    env_map.insert("WINE_SIMULATE_WRITECOPY".to_string(), "1".to_string());
    env_map.insert(
        "EXEVERY_HOST_METAL_REG_FILE".to_string(),
        compat_reg_path.to_string_lossy().to_string(),
    );
    env_map.insert(
        "WINEDEBUG".to_string(),
        wine_debug_default(std::env::var("WINEDEBUG").ok().as_deref()),
    );
    let metalfx_temporal = config.metalfx_temporal_enabled();
    env_map.insert(
        "WINEDLLOVERRIDES".to_string(),
        with_microsoft_dotnet(
            arm64_fex_dll_overrides(rt_dir.as_deref(), metalfx_temporal),
            prefix_has_microsoft_dotnet(prefix_dir),
        ),
    );
    // MetalFX for games that ask for DLSS: DXMT reports an NVIDIA adapter, answers
    // nvapi64 and points NGX at system32, where its nvngx.dll goes. A bundle
    // without that DLL copies nothing.
    sync_metalfx_nvngx_dll(prefix_dir, rt_dir.as_deref(), metalfx_temporal);
    if metalfx_temporal
        && rt_dir.as_deref().is_some_and(|rt| {
            rt.join("wine/lib/wine/dxgi/dxmt/aarch64-windows/nvngx.dll")
                .is_file()
        })
    {
        env_map.insert("DXMT_ENABLE_NVEXT".to_string(), "1".to_string());
    }
    if config.map_controllers {
        env_map.insert(
            SDL_GAMECONTROLLERCONFIG_FILE.to_string(),
            write_sdl_gamecontrollerdb(prefix_dir)?
                .to_string_lossy()
                .to_string(),
        );
    }
    // A button is the one at its place, as on an Xbox controller. SDL would
    // otherwise swap A/B and X/Y on Nintendo controllers to follow their labels,
    // on top of a layout made by pressing them.
    env_map.insert(
        "SDL_GAMECONTROLLER_USE_BUTTON_LABELS".to_string(),
        "0".to_string(),
    );
    // Always named, so a layout made while the game runs reaches it.
    env_map.insert(
        super::controller::LAYOUT_ENV.to_string(),
        super::controller::conf_for_launch(prefix_dir)?
            .to_string_lossy()
            .to_string(),
    );
    // Always named, so the display can still be chosen while the game runs.
    env_map.insert(
        super::primary_display::ENV.to_string(),
        super::primary_display::conf_path(prefix_dir)
            .to_string_lossy()
            .to_string(),
    );
    if let Some(rt_dir) = &rt_dir
        && super::low_latency::supported(rt_dir)
    {
        env_map.insert(
            super::low_latency::ENV.to_string(),
            super::low_latency::write_conf(prefix_dir, config)?
                .to_string_lossy()
                .to_string(),
        );
    }
    for (key, value) in sync_mode_env(config.sync_mode) {
        env_map.insert(key.to_string(), value.to_string());
    }
    // Without these two, DXMT reads neither `dxmt.conf` nor the shader cache the
    // app shows and clears.
    env_map.insert(
        "DXMT_CONFIG_FILE".to_string(),
        dxmt_conf_path.to_string_lossy().to_string(),
    );
    env_map.insert(
        "DXMT_SHADER_CACHE_PATH".to_string(),
        shader_cache_dir.to_string_lossy().to_string(),
    );
    if let Some(rt_dir) = &rt_dir {
        for (key, value) in arm64_fex_dxmt_shader_env(rt_dir, &pipeline_cache_dir) {
            env_map.insert(key.to_string(), value);
        }
        if let Some((key, value)) = arm64_fex_frame_generation_env(rt_dir, config) {
            env_map.insert(key.to_string(), value);
        }
    }
    if config.metal_hud_enabled {
        env_map.insert("MTL_HUD_ENABLED".to_string(), "1".to_string());
        env_map.insert(
            "DXMT_HUD".to_string(),
            "fps,devinfo,submissions".to_string(),
        );
    } else {
        env_map.insert("MTL_HUD_ENABLED".to_string(), "0".to_string());
    }
    // After the HUD setting: the overlay's detailed state turns the HUD on
    // (hidden until asked for) when the setting leaves it off.
    if let Some(rt_dir) = &rt_dir {
        for (key, value) in arm64_fex_stats_overlay_env(rt_dir, config, Some(prefix_dir)) {
            env_map.insert(key.to_string(), value);
        }
    }
    env_map.insert(
        "EXEVERY_GAME_MODE".to_string(),
        if config.game_mode_enabled { "1" } else { "0" }.to_string(),
    );
    if let Some(total) = mac_memory_megabytes() {
        let megabytes = config.graphics_memory.megabytes(total).to_string();
        for key in GRAPHICS_MEMORY_ENV {
            env_map.insert(key.to_string(), megabytes.clone());
        }
    }
    if config.close_launcher_after > 0 {
        env_map.insert(
            "EXEVERY_CLOSE_LAUNCHER_AFTER".to_string(),
            config.close_launcher_after.to_string(),
        );
    }
    if !compatdb_rules.is_empty() {
        env_map.insert(
            "WINE_COMPATDB_FILE".to_string(),
            compatdb_path.to_string_lossy().to_string(),
        );
    }
    // With these, the canvas options in `dxmt.conf` letterbox exclusive
    // fullscreen.
    for (key, value) in DXMT_CANVAS_ENV {
        env_map.insert(key.to_string(), value.to_string());
    }
    env_map.insert(
        "WINE_CUSTOM_FRAME".to_string(),
        super::launcher_library::call::<Vec<String>>("processes", "frame").join(";"),
    );
    if mouselook_requested(config) {
        env_map.insert("WINEMAC_MOUSELOOK".to_string(), game_executables.join(";"));
    }
    if config.retina_mode {
        env_map.insert("EXEVERY_RETINA_MODE".to_string(), "1".to_string());
        env_map.insert(
            "WINE_APP_DPI".to_string(),
            retina_app_dpi(&game_executables),
        );
    }
    if app_vcruntime_enabled(prefix_dir, config, extra_target_executables) {
        env_map.insert("WINE_APP_VCRUNTIME".to_string(), "1".to_string());
    }
    for (key, value) in processor_env(Some(config)) {
        env_map.insert(key.to_string(), value);
    }
    if config.korean_account_support {
        env_map.insert("WINEMAC_SCREEN_READBACK".to_string(), "1".to_string());
    }
    if resolved_locale.locale_name != "en-US" {
        env_map.insert("LANG".to_string(), resolved_locale.posix_lang.to_string());
        env_map.insert("LC_ALL".to_string(), resolved_locale.posix_lang.to_string());
    }
    env_map.insert(
        "EXEVERY_WINDOWS_LOCALE".to_string(),
        resolved_locale.locale_name.to_string(),
    );
    env_map.insert(
        "EXEVERY_WINDOWS_ACP".to_string(),
        resolved_locale.acp.to_string(),
    );
    env_map.insert(
        "FEX_APP_CONFIG_LOCATION".to_string(),
        FEX_CONFIG_DIR.to_string(),
    );
    for (k, v) in &config.custom_env {
        env_map.insert(k.clone(), v.clone());
    }
    if let Some(ovr) = game_override {
        for (k, v) in &ovr.env_overrides {
            env_map.insert(k.clone(), v.clone());
        }
    }
    let mtld3d = mtld3d_config(env_map.get(MTLD3D_CONFIG).map(String::as_str));
    env_map.insert(MTLD3D_CONFIG.to_string(), mtld3d);
    for (name, value) in frame_pace::env(config.max_frame_rate) {
        env_map.entry(name.to_string()).or_insert(value);
    }
    if let Some(line) = env_map.remove("DXMT_CONFIG") {
        fold_dxmt_env_config(&dxmt_conf_path, &line)?;
    }
    Ok(env_map)
}

/// The environment of an installer: that of the app it belongs to, so whatever a
/// launch gives a program an installer has as well, and the launcher or game it
/// starts at its end. Different is only what is drawn over or into a game's
/// picture, which an installer has no use for, and the display's scale:
/// installers size their window to a bitmap and place controls in dialog units,
/// which at 192 DPI can fall outside the window.
pub(crate) fn prepare_install_environment(
    prefix_dir: &Path,
    config: &ContainerConfig,
    runtime_dir: Option<&Path>,
) -> Result<BTreeMap<String, String>> {
    let config = ContainerConfig {
        high_dpi: false,
        retina_mode: false,
        metal_hud_enabled: false,
        metalfx_upscaling: false,
        metalfx_temporal: Some(false),
        frame_generation: 0,
        mouselook_enabled: false,
        mouselook_always: false,
        close_launcher_after: 0,
        ..config.clone()
    };
    let mut env = prepare_launch_environment(prefix_dir, &config, None, runtime_dir, &[])?;
    // The overlay's own file belongs to the app's games and is left as it is.
    env.retain(|name, _| !name.starts_with("DXMT_OVERLAY"));
    Ok(env)
}

pub(super) fn wine_debug_default(explicit: Option<&str>) -> String {
    explicit.unwrap_or("err+all").to_string()
}
