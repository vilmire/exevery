use super::*;
mod staging;
use staging::{Staging, WRAPPER};

/// The cnc-ddraw renderer settings for a screen filter, and the shader files
/// (relative to the bundled `ddraw` directory) the filter needs beside the game.
pub(super) fn classic_screen_filter_settings(
    filter: &str,
) -> (
    &'static [(&'static str, &'static str)],
    &'static [&'static str],
) {
    match filter {
        "smooth" => (&[("renderer", "direct3d9"), ("d3d9_filter", "2")], &[]),
        "fsr" => (
            &[
                ("renderer", "opengl"),
                ("shader", "Shaders\\interpolation\\fsr.glsl"),
            ],
            &[
                "Shaders/interpolation/fsr.glsl",
                "Shaders/interpolation/fsr.glsl.pass1",
            ],
        ),
        "xbr" => (
            &[
                ("renderer", "opengl"),
                ("shader", "Shaders\\xbr\\xbr-lv2-noblend.glsl"),
            ],
            &["Shaders/xbr/xbr-lv2-noblend.glsl"],
        ),
        "crt" => (
            &[
                ("renderer", "opengl"),
                (
                    "shader",
                    "Shaders\\crt\\crt-lottes-fast-no-warp-bilinear.glsl",
                ),
            ],
            &["Shaders/crt/crt-lottes-fast-no-warp-bilinear.glsl"],
        ),
        _ => (&[("renderer", "gdi")], &[]),
    }
}

pub(super) const EXEVERY_SHADERS_STAGED_MARKER: &str = ".exevery-shaders-staged";

/// Copies the shader files a screen filter needs from the bundled cnc-ddraw
/// directory into the game folder, recording what it copied so it can be
/// removed with the rest of the staged wrapper. Files the user put there are
/// left alone.
pub(super) fn stage_classic_filter_shaders(
    bundled_dir: Option<&Path>,
    game_dir: &Path,
    filter: &str,
) -> Result<()> {
    let mut files = Staging::open(game_dir, EXEVERY_SHADERS_STAGED_MARKER)?;
    let (_, shaders) = classic_screen_filter_settings(filter);
    let mut required = Vec::new();
    for &rel in shaders {
        staging::shader_parent(&game_dir.join(rel), true)?;
        if files
            .contents(rel)?
            .as_deref()
            .is_some_and(|b| !files.owns(rel, b))
        {
            continue;
        }
        let src = bundled_dir
            .context("missing bundled cnc-ddraw directory")?
            .join(rel);
        let data =
            fs::read(src).with_context(|| format!("the {filter} screen filter needs {rel}"))?;
        required.push((rel, data));
    }
    files.cleanup(STAGEABLE_FILTER_SHADERS)?;
    for (rel, data) in required {
        staging::shader_parent(&game_dir.join(rel), true)?;
        files.install(rel, None, &data)?;
    }
    Ok(())
}

/// Every shader path a screen filter can copy. Cleanup deletes only these: the
/// marker sits in the game folder, which holds whatever was downloaded, so its
/// contents are a record of what was copied, never a list of paths to trust.
pub(super) const STAGEABLE_FILTER_SHADERS: &[&str] = &[
    "Shaders/interpolation/fsr.glsl",
    "Shaders/interpolation/fsr.glsl.pass1",
    "Shaders/xbr/xbr-lv2-noblend.glsl",
    "Shaders/crt/crt-lottes-fast-no-warp-bilinear.glsl",
];

pub(super) fn cleanup_staged_filter_shaders(game_dir: &Path) {
    if let Ok(mut files) = Staging::open(game_dir, EXEVERY_SHADERS_STAGED_MARKER) {
        let _ = files.cleanup(STAGEABLE_FILTER_SHADERS);
    }
}

pub fn effective_classic_window_mode(config: &ContainerConfig) -> String {
    if let Ok(env_val) = std::env::var("EXEVERY_CLASSIC_WINDOW_MODE") {
        let trimmed = env_val.trim().to_ascii_lowercase();
        if !trimmed.is_empty() {
            return trimmed;
        }
    }
    if let Some(custom_val) = config.custom_env.get("EXEVERY_CLASSIC_WINDOW_MODE") {
        let trimmed = custom_val.trim().to_ascii_lowercase();
        if !trimmed.is_empty() {
            return trimmed;
        }
    }
    let configured = config.classic_window_mode.trim().to_ascii_lowercase();
    if configured.is_empty() {
        default_classic_window_mode()
    } else {
        configured
    }
}

pub(super) fn find_bundled_ddraw_dir(data_dir: &Path) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(env_prof) = std::env::var("EXEVERY_PROFILES_DIR") {
        let trimmed = env_prof.trim();
        if !trimmed.is_empty() {
            candidates.push(PathBuf::from(trimmed).join("common/ddraw"));
        }
    }
    candidates.push(data_dir.join("profiles/common/ddraw"));
    if let Ok(cur_exe) = std::env::current_exe() {
        if let Some(exe_dir) = cur_exe.parent() {
            candidates.push(exe_dir.join("../profiles/common/ddraw"));
            candidates.push(exe_dir.join("../Resources/profiles/common/ddraw"));
            candidates.push(exe_dir.join("../../profiles/common/ddraw"));
            candidates.push(exe_dir.join("../../../profiles/common/ddraw"));
        }
    }
    candidates.push(PathBuf::from("profiles/common/ddraw"));
    if let Some(repo_root) = crate::source_root() {
        candidates.push(repo_root.join("profiles/common/ddraw"));
    }
    candidates.push(PathBuf::from(
        "/Applications/Exevery.app/Contents/Resources/profiles/common/ddraw",
    ));

    candidates
        .into_iter()
        .find(|dir| dir.join("ddraw.dll").is_file())
}

pub const EXEVERY_DDRAW_INI_MARKER: &str = "; Generated by Exevery for cnc-ddraw";

/// SHA-256 of the cnc-ddraw `ddraw.dll` the app ships (scripts/fetch-classic-runtime-assets.sh).
pub(super) const SHIPPED_CNC_DDRAW_SHA256: &str =
    "85e0f7d530dfda134793a57cb3e76b0287dcc96892ee57162dd68f47283b03a9";

/// Drive targets may belong to the user. Apply the same checks as on disable.
pub fn remove_staged_cnc_ddraw_from_drive_targets(instance_dir: &Path) {
    let Ok(instance_dir) = instance_dir.canonicalize() else {
        return;
    };
    let prefix = instance_dir.join(ARM64_FEX_PREFIX_DIR_NAME);
    let prefix = if matches!(prefix.try_exists(), Ok(false)) {
        instance_dir.join("prefix")
    } else {
        prefix
    };
    let devices = prefix.join("dosdevices");
    if ![prefix, devices.clone()]
        .iter()
        .all(|d| fs::symlink_metadata(d).is_ok_and(|m| m.is_dir()))
    {
        return;
    }
    let Ok(entries) = fs::read_dir(devices) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name.len() != 2 || !name.ends_with(':') || matches!(name.as_str(), "c:" | "z:") {
            continue;
        }
        let Ok(target) = fs::canonicalize(entry.path()) else {
            continue;
        };
        if !entry.path().is_symlink() || target.starts_with(&instance_dir) {
            continue;
        }
        if target.join(WRAPPER).is_file() || target.join(EXEVERY_SHADERS_STAGED_MARKER).is_file() {
            cleanup_exevery_staged_ddraw_in_dir(&target);
        }
    }
}

pub(super) fn is_ddraw_override_reset_sentinel(val: &str) -> bool {
    let t = val.trim();
    t.is_empty() || t.eq_ignore_ascii_case("__reset__") || t.eq_ignore_ascii_case("null")
}

pub(super) fn default_ddraw_ini_value_for_key(key_lower: &str) -> Option<&'static str> {
    match key_lower {
        "width" => Some("640"),
        "height" => Some("480"),
        "fullscreen" => Some("false"),
        "windowed" => Some("true"),
        "maintas" => Some("true"),
        "boxing" => Some("false"),
        "maxfps" => Some("60"),
        "vsync" => Some("false"),
        "adjmouse" => Some("false"),
        "posx" => Some("-32000"),
        "posy" => Some("-32000"),
        "renderer" => Some("gdi"),
        "devmode" => Some("true"),
        "border" => Some("true"),
        "savesettings" => Some("0"),
        "resizable" => Some("true"),
        "center_window" => Some("1"),
        "noactivateapp" => Some("true"),
        "maxgameticks" => Some("0"),
        "minfps" => Some("-2"),
        "nonexclusive" => Some("true"),
        "vhack" => Some("false"),
        "singlecpu" => Some("true"),
        "fixpitch" => Some("true"),
        "toggle_borderless" => Some("true"),
        _ => None,
    }
}

/// Merges `overrides` into a `ddraw.ini`, keeping comments and unrelated keys.
/// - A key repeated within a section keeps its last value at its first position.
/// - An unqualified key goes to `[ddraw]` and every game's section; a qualified
///   one (`"ddraw.width"`) only to the section it names.
/// - `""`, `"__reset__"` or `"null"` restores a standard key's default and
///   removes any other key.
pub fn merge_ini_sections_in_place(
    existing_ini: &str,
    exe_stem: Option<&str>,
    overrides: &BTreeMap<String, String>,
) -> String {
    let use_crlf = existing_ini.contains("\r\n") || existing_ini.is_empty();
    let line_ending = if use_crlf { "\r\n" } else { "\n" };

    #[derive(Clone)]
    enum IniLine {
        Raw(String),
        KeyVal { key: String, val: String },
    }

    #[derive(Clone)]
    struct IniSection {
        header_name: Option<String>, // None for preamble before first [section]
        lines: Vec<IniLine>,
    }

    let mut sections: Vec<IniSection> = vec![IniSection {
        header_name: None,
        lines: Vec::new(),
    }];

    for raw_line in existing_ini.lines() {
        let line = raw_line.trim_end_matches('\r');
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.len() >= 2 {
            let sec_name = trimmed[1..trimmed.len() - 1].trim().to_string();
            sections.push(IniSection {
                header_name: Some(sec_name),
                lines: Vec::new(),
            });
            continue;
        }

        let cur_sec = sections.last_mut().expect("at least one section");
        if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
            cur_sec.lines.push(IniLine::Raw(line.to_string()));
            continue;
        }

        if let Some((k_raw, v_raw)) = line.split_once('=') {
            let k_trim = k_raw.trim().to_string();
            let v_trim = v_raw.trim().to_string();
            if !k_trim.is_empty() {
                // A repeated key replaces the earlier value.
                if let Some(existing_kv) = cur_sec.lines.iter_mut().find(|item| match item {
                    IniLine::KeyVal { key, .. } => key.eq_ignore_ascii_case(&k_trim),
                    _ => false,
                }) {
                    if let IniLine::KeyVal { val, .. } = existing_kv {
                        *val = v_trim;
                    }
                } else {
                    cur_sec.lines.push(IniLine::KeyVal {
                        key: k_trim,
                        val: v_trim,
                    });
                }
                continue;
            }
        }
        cur_sec.lines.push(IniLine::Raw(line.to_string()));
    }

    let mut merged_sections: Vec<IniSection> = Vec::new();
    for sec in sections {
        if let Some(ref name) = sec.header_name {
            if let Some(existing) = merged_sections.iter_mut().find(|s| {
                s.header_name
                    .as_deref()
                    .is_some_and(|h| h.eq_ignore_ascii_case(name))
            }) {
                for line in sec.lines {
                    match line {
                        IniLine::KeyVal { key, val } => {
                            if let Some(existing_kv) =
                                existing.lines.iter_mut().find(|item| match item {
                                    IniLine::KeyVal { key: ek, .. } => {
                                        ek.eq_ignore_ascii_case(&key)
                                    }
                                    _ => false,
                                })
                            {
                                if let IniLine::KeyVal { val: ev, .. } = existing_kv {
                                    *ev = val;
                                }
                            } else {
                                existing.lines.push(IniLine::KeyVal { key, val });
                            }
                        }
                        raw => existing.lines.push(raw),
                    }
                }
                continue;
            }
        }
        merged_sections.push(sec);
    }

    if !merged_sections.iter().any(|s| {
        s.header_name
            .as_deref()
            .is_some_and(|h| h.eq_ignore_ascii_case("ddraw"))
    }) {
        merged_sections.push(IniSection {
            header_name: Some("ddraw".to_string()),
            lines: Vec::new(),
        });
    }

    let clean_exe_stem = exe_stem
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("ddraw"))
        .map(|stem| {
            stem.strip_suffix(".exe")
                .or_else(|| stem.strip_suffix(".EXE"))
                .unwrap_or(stem)
                .to_string()
        });

    if let Some(ref stem) = clean_exe_stem {
        let has_stem_sec = merged_sections.iter().any(|s| {
            s.header_name
                .as_deref()
                .is_some_and(|h| h.eq_ignore_ascii_case(stem))
        });
        if !has_stem_sec
            && overrides
                .values()
                .any(|v| !is_ddraw_override_reset_sentinel(v))
        {
            merged_sections.push(IniSection {
                header_name: Some(stem.clone()),
                lines: Vec::new(),
            });
        }
    }

    for (raw_key, raw_val) in overrides {
        let kt = raw_key.trim();
        if kt.is_empty() {
            continue;
        }
        let vt = raw_val.trim();
        let is_reset = is_ddraw_override_reset_sentinel(vt);

        let (explicit_section, actual_key) = match kt.split_once('.') {
            Some((sec, k)) if !sec.trim().is_empty() && !k.trim().is_empty() => {
                (Some(sec.trim()), k.trim())
            }
            _ => (None, kt),
        };
        if actual_key.is_empty() {
            continue;
        }

        if let Some(sec_name) = explicit_section {
            if !merged_sections.iter().any(|s| {
                s.header_name
                    .as_deref()
                    .is_some_and(|h| h.eq_ignore_ascii_case(sec_name))
            }) && !is_reset
            {
                merged_sections.push(IniSection {
                    header_name: Some(sec_name.to_string()),
                    lines: Vec::new(),
                });
            }
        }

        for sec in &mut merged_sections {
            let Some(ref hname) = sec.header_name else {
                continue;
            };
            let matches_target = if let Some(exp_sec) = explicit_section {
                hname.eq_ignore_ascii_case(exp_sec)
            } else {
                hname.eq_ignore_ascii_case("ddraw")
                    || clean_exe_stem
                        .as_deref()
                        .is_some_and(|stem| hname.eq_ignore_ascii_case(stem))
                    || !hname.is_empty()
            };
            if !matches_target {
                continue;
            }

            if is_reset {
                let key_low = actual_key.to_ascii_lowercase();
                if let Some(default_val) = default_ddraw_ini_value_for_key(&key_low) {
                    if let Some(existing_kv) = sec.lines.iter_mut().find(|item| match item {
                        IniLine::KeyVal { key, .. } => key.eq_ignore_ascii_case(actual_key),
                        _ => false,
                    }) {
                        if let IniLine::KeyVal { val, .. } = existing_kv {
                            *val = default_val.to_string();
                        }
                    }
                } else {
                    sec.lines.retain(|item| match item {
                        IniLine::KeyVal { key, .. } => !key.eq_ignore_ascii_case(actual_key),
                        _ => true,
                    });
                }
            } else if let Some(existing_kv) = sec.lines.iter_mut().find(|item| match item {
                IniLine::KeyVal { key, .. } => key.eq_ignore_ascii_case(actual_key),
                _ => false,
            }) {
                if let IniLine::KeyVal { val, .. } = existing_kv {
                    *val = vt.to_string();
                }
            } else {
                let insert_pos = sec
                    .lines
                    .iter()
                    .rposition(|item| !matches!(item, IniLine::Raw(s) if s.trim().is_empty()))
                    .map(|idx| idx + 1)
                    .unwrap_or(0);
                sec.lines.insert(
                    insert_pos,
                    IniLine::KeyVal {
                        key: actual_key.to_string(),
                        val: vt.to_string(),
                    },
                );
            }
        }
    }

    let mut out_lines: Vec<String> = Vec::new();
    for (idx, sec) in merged_sections.iter().enumerate() {
        if let Some(ref hname) = sec.header_name {
            if idx > 0
                && !out_lines.is_empty()
                && !out_lines.last().is_some_and(|l| l.trim().is_empty())
            {
                out_lines.push(String::new());
            }
            out_lines.push(format!("[{hname}]"));
        }
        for item in &sec.lines {
            match item {
                IniLine::Raw(raw) => out_lines.push(raw.clone()),
                IniLine::KeyVal { key, val } => out_lines.push(format!("{key}={val}")),
            }
        }
    }

    let mut result = out_lines.join(line_ending);
    if !result.ends_with(line_ending) {
        result.push_str(line_ending);
    }
    result
}

pub fn render_classic_ddraw_ini_with_overrides(
    config: &ContainerConfig,
    launched_exe_stem: Option<&str>,
    ddraw_overrides: &BTreeMap<String, String>,
) -> String {
    let config = &*super::picture_scaling::classic_config(config, launched_exe_stem);
    let (maintas, boxing) = match config
        .classic_aspect_ratio
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "stretch" => ("false", "false"),
        "integer" => ("true", "true"),
        _ => ("true", "false"),
    };
    let mode = effective_classic_window_mode(config);
    let (
        fullscreen,
        windowed,
        border,
        resizable,
        width,
        height,
        center_window,
        adjmouse,
        pos_coord,
    ) = match mode.as_str() {
        "fullscreen_window" | "fullscreen" => {
            // The rest is the window Alt+Enter leaves to, the default one.
            ("true", "true", "true", "true", 1280, 960, 1, "true", -32000)
        }
        // The game's own resolution (cnc-ddraw reads 0 as "the size the game
        // set"), whatever it is: on a Retina display this is a quarter of it.
        "windowed_1x" => ("false", "true", "true", "true", 0, 0, 1, "false", -32000),
        // The default window is twice the pixels, which a Retina display (every
        // MacBook) shows at the game's own 640×480 size. `windowed_2x` is the
        // older name for the same thing.
        _ => (
            "false", "true", "true", "true", 1280, 960, 1, "false", -32000,
        ),
    };
    let maxfps = frame_pace::classic_limit(config);
    let filter = config.classic_screen_filter.trim().to_ascii_lowercase();
    let filter_lines: String = classic_screen_filter_settings(&filter)
        .0
        .iter()
        .map(|(k, v)| format!("{k}={v}\r\n"))
        .collect();
    let mut base_ini = format!(
        "{EXEVERY_DDRAW_INI_MARKER}\r\n\
         [ddraw]\r\n\
         width={width}\r\n\
         height={height}\r\n\
         fullscreen={fullscreen}\r\n\
         windowed={windowed}\r\n\
         maintas={maintas}\r\n\
         boxing={boxing}\r\n\
         maxfps={maxfps}\r\n\
         vsync=false\r\n\
         adjmouse={adjmouse}\r\n\
         posX={pos_coord}\r\n\
         posY={pos_coord}\r\n\
         {filter_lines}\
         devmode=true\r\n\
         border={border}\r\n\
         savesettings=0\r\n\
         resizable={resizable}\r\n\
         center_window={center_window}\r\n\
         noactivateapp=true\r\n\
         maxgameticks=0\r\n\
         minfps=-2\r\n\
         nonexclusive=true\r\n\
         toggle_borderless=true\r\n\
         vhack=false\r\n\
         singlecpu=true\r\n\
         fixpitch=true\r\n"
    );
    if let Some(stem) = launched_exe_stem
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("ddraw"))
    {
        let clean_stem = stem
            .strip_suffix(".exe")
            .or_else(|| stem.strip_suffix(".EXE"))
            .unwrap_or(stem);
        base_ini.push_str(&format!(
            "\r\n\
             [{clean_stem}]\r\n\
             width={width}\r\n\
             height={height}\r\n\
             windowed={windowed}\r\n\
             fullscreen={fullscreen}\r\n\
             border={border}\r\n\
             adjmouse={adjmouse}\r\n\
             posX={pos_coord}\r\n\
             posY={pos_coord}\r\n\
             singlecpu=true\r\n\
             devmode=true\r\n\
             nonexclusive=true\r\n\
             vhack=false\r\n\
             maxgameticks=0\r\n\
             minfps=-2\r\n"
        ));
    }
    merge_ini_sections_in_place(&base_ini, launched_exe_stem, ddraw_overrides)
}

pub(super) fn is_exevery_managed_ddraw_dir(dir: &Path) -> bool {
    dir.join(WRAPPER).is_file()
        && Staging::open(dir, WRAPPER).is_ok_and(|files| {
            ["ddraw.dll", "ddraw.ini"].into_iter().any(
                |name| matches!(files.contents(name), Ok(Some(bytes)) if files.owns(name,&bytes)),
            )
        })
}

/// Only regenerate a file that still matches the last generated contents.
/// Preserve a user's own file, merging explicit overrides after a backup.
pub fn update_or_create_ddraw_ini_in_dir(
    game_dir: &Path,
    config: &ContainerConfig,
    launched_exe_stem: Option<&str>,
    ddraw_overrides: &BTreeMap<String, String>,
    preserve_user_ddraw_ini: Option<bool>,
) -> bool {
    (|| -> Result<()> {
        let mut files = Staging::open(game_dir, WRAPPER)?;
        let before = files.contents("ddraw.ini")?;
        if let Some(bytes) = before.as_deref()
            && (preserve_user_ddraw_ini == Some(true) || !files.owns("ddraw.ini", bytes))
        {
            if ddraw_overrides.is_empty() {
                return Ok(());
            }
            let old = std::str::from_utf8(bytes)?;
            let merged = merge_ini_sections_in_place(old, launched_exe_stem, ddraw_overrides);
            return files.merge_user_ini(bytes, merged.as_bytes());
        }
        let rendered =
            render_classic_ddraw_ini_with_overrides(config, launched_exe_stem, ddraw_overrides);
        files.install("ddraw.ini", before.as_deref(), rendered.as_bytes())
    })()
    .is_ok()
}

pub fn cleanup_exevery_staged_ddraw_in_dir(dir: &Path) {
    cleanup_staged_filter_shaders(dir);
    if let Ok(mut files) = Staging::open(dir, WRAPPER) {
        let _ = files.cleanup(&["ddraw.dll", "ddraw.ini"]);
    }
}

pub(super) fn sync_classic_ddraw_ini_for_instance(
    data_dir: &Path,
    inst_dir: &Path,
    prefix_dir: &Path,
    record: &InstanceRecord,
) {
    let recipe_opt = read_compatibility_recipe(inst_dir);
    let ddraw_overrides = recipe_opt
        .as_ref()
        .map(|r| r.ddraw_config.clone())
        .unwrap_or_default();
    let preserve_user = recipe_opt.as_ref().and_then(|r| r.preserve_user_ddraw_ini);
    let primary_asset = inst_dir.join("shared/primary-asset");
    let primary_stem = find_primary_exe_in_dir(&primary_asset).and_then(|rel| {
        Path::new(&rel)
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.to_string())
    });
    if primary_asset.is_dir()
        && (is_exevery_managed_ddraw_dir(&primary_asset)
            || primary_asset.join("ddraw.ini").is_file())
    {
        let _ = update_or_create_ddraw_ini_in_dir(
            &primary_asset,
            &record.container_config,
            primary_stem.as_deref(),
            &ddraw_overrides,
            preserve_user,
        );
    }
    if let Ok(Some(store)) = read_registrations(inst_dir) {
        for reg in &store.registrations {
            if let Some(host_exe) =
                resolve_host_metal_executable_path(data_dir, inst_dir, prefix_dir, &reg.path)
            {
                if let Some(game_dir) = host_exe.parent() {
                    if is_exevery_managed_ddraw_dir(game_dir)
                        || game_dir.join("ddraw.ini").is_file()
                    {
                        let stem = host_exe.file_stem().and_then(|s| s.to_str());
                        let _ = update_or_create_ddraw_ini_in_dir(
                            game_dir,
                            &record.container_config,
                            stem,
                            &ddraw_overrides,
                            preserve_user,
                        );
                    }
                }
            }
        }
    }
}

/// Copy the bundled `cnc-ddraw` wrapper into `game_dir`, or fail the launch.
///
/// Without the wrapper the game would silently run on Wine's builtin
/// `ddraw.dll`, where the settings in `ddraw.ini` do nothing. A `ddraw.dll`
/// already in the folder (the user's own, or staged earlier) is fine.
pub(super) fn stage_cnc_ddraw_dll(
    bundled_dir: Option<&Path>,
    game_dir: &Path,
    exe_name: &str,
) -> Result<()> {
    let mut files = Staging::open(game_dir, WRAPPER)?;
    let before = files.contents("ddraw.dll")?;
    if before
        .as_deref()
        .is_some_and(|bytes| !files.owns("ddraw.dll", bytes))
    {
        return Ok(());
    }
    if let Some(bundle) = bundled_dir
        && bundle.join("ddraw.dll").is_file()
    {
        return files.install(
            "ddraw.dll",
            before.as_deref(),
            &fs::read(bundle.join("ddraw.dll"))?,
        );
    }
    if before.is_none() {
        bail!(
            "{exe_name} needs the cnc-ddraw wrapper, but ddraw.dll could not be staged into {} \
             (bundled copy: {}). Reinstall the app, or in a source checkout run \
             scripts/fetch-classic-runtime-assets.sh.",
            game_dir.display(),
            bundled_dir.map_or("not found".to_string(), |d| d.display().to_string()),
        );
    }
    Ok(())
}

/// Stages cnc-ddraw for a 32-bit DirectDraw game about to start, so the app's
/// classic-game settings (window mode, aspect ratio, frame cap, screen filter)
/// apply: they are `ddraw.ini` values. The user's wrapper choice wins; on
/// `auto` a compatibility recipe decides, then the executable: it imports
/// `ddraw.dll`, no Direct3D 8+ or DXGI, and is not a visual-novel engine.
/// Returns whether the wrapper is staged (and `ddraw=n,b` set); otherwise any
/// wrapper staged earlier is taken back.
pub(super) fn stage_arm64_pe32_ddraw_if_needed(
    data_dir: &Path,
    prefix_dir: &Path,
    host_exe: &Path,
    config: &ContainerConfig,
    env_map: &mut BTreeMap<String, String>,
) -> Result<bool> {
    let Some(game_dir) = host_exe.parent().map(Path::to_path_buf) else {
        return Ok(false);
    };
    let Some(exe_name) = host_exe.file_name().and_then(|n| n.to_str()) else {
        return Ok(false);
    };
    if is_launcher_or_system_exe(exe_name) {
        return Ok(false);
    }
    // Only 32-bit programs can use this wrapper. Avoid scanning every import
    // and binary marker in large 64-bit launchers on each start.
    if matches!(read_pe_machine(host_exe), Some(0x8664 | 0xaa64)) {
        return Ok(false);
    }
    let Ok(pe) = inspect_pe_executable(host_exe) else {
        return Ok(false);
    };
    if pe.is_64bit || pe.is_16bit_or_dos {
        return Ok(false);
    }
    let recipe = infer_instance_dir_from_prefix(prefix_dir)
        .as_deref()
        .and_then(read_compatibility_recipe);
    let recipe_renderer = recipe
        .as_ref()
        .and_then(|r| r.renderer.as_deref())
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let imports_ddraw = pe
        .imported_graphics_dlls
        .iter()
        .any(|d| d.eq_ignore_ascii_case("ddraw.dll"));
    let imports_d3d_or_dxgi = pe.imported_graphics_dlls.iter().any(|d| {
        matches!(
            d.to_ascii_lowercase().as_str(),
            "d3d8.dll"
                | "d3d9.dll"
                | "d3d10.dll"
                | "d3d10core.dll"
                | "d3d11.dll"
                | "d3d12.dll"
                | "dxgi.dll"
        )
    });
    let stage = match config.ddraw_wrapper.trim().to_ascii_lowercase().as_str() {
        "on" => true,
        "off" => false,
        _ if recipe_renderer.as_deref() == Some("cnc-ddraw") => true,
        _ if recipe_renderer.is_some() => false,
        _ => {
            imports_ddraw
                && !imports_d3d_or_dxgi
                && detect_vn_engine_and_cjk_in_dir(&game_dir, Some(host_exe))
                    .engine_name
                    .is_none()
        }
    };
    if !stage {
        cleanup_exevery_staged_ddraw_in_dir(&game_dir);
        return Ok(false);
    }

    let bundled = find_bundled_ddraw_dir(data_dir);
    stage_cnc_ddraw_dll(bundled.as_deref(), &game_dir, exe_name)?;
    stage_classic_filter_shaders(
        bundled.as_deref(),
        &game_dir,
        &super::picture_scaling::classic_config(config, Some(exe_name))
            .classic_screen_filter
            .trim()
            .to_ascii_lowercase(),
    )?;
    let ini = game_dir.join("ddraw.ini");
    if !ini.is_file()
        || is_exevery_managed_ddraw_dir(&game_dir)
        || game_dir.join("ddraw.dll").is_file()
    {
        let overrides = recipe
            .as_ref()
            .map(|r| r.ddraw_config.clone())
            .unwrap_or_default();
        let preserve = recipe.as_ref().and_then(|r| r.preserve_user_ddraw_ini);
        let stem = host_exe.file_stem().and_then(|s| s.to_str());
        let _ = update_or_create_ddraw_ini_in_dir(&game_dir, config, stem, &overrides, preserve);
    }
    let current = env_map.get("WINEDLLOVERRIDES").cloned().unwrap_or_default();
    if !current
        .split(';')
        .any(|e| e.trim_start().to_ascii_lowercase().starts_with("ddraw="))
    {
        let updated = if current.is_empty() {
            "ddraw=n,b".to_string()
        } else {
            format!("{current};ddraw=n,b")
        };
        env_map.insert("WINEDLLOVERRIDES".to_string(), updated);
    }
    Ok(true)
}
