use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserInstalledGptk {
    /// Folder the user's GPTK / D3DMetal files were found in.
    pub root_dir: PathBuf,
    /// Directory containing `D3DMetal.framework`.
    pub framework_dir: PathBuf,
    /// Path to `libd3dshared.dylib`.
    pub libd3dshared_path: PathBuf,
    /// Directory containing `d3d11.dll` and `d3d12.dll`.
    pub windows_x64_dll_dir: PathBuf,
    /// Optional directory containing `x86_64-unix` `.so` bridges if present.
    pub unix_x64_dir: Option<PathBuf>,
}

pub(super) fn probe_gptk_root(
    cand: &Path,
    allow_system_framework_fallback: bool,
) -> Option<UserInstalledGptk> {
    if cand.as_os_str().is_empty() || !cand.exists() {
        return None;
    }

    // D3DMetal.framework/D3DMetal, or its Versions/A/D3DMetal.
    let fw_dir_candidates = [
        cand.to_path_buf(),
        cand.join("external"),
        cand.join("lib/external"),
        cand.join("wine/lib/external"),
        cand.join("lib"),
        cand.join("wine/lib"),
    ];
    let mut found_fw_dir: Option<PathBuf> = None;
    for dir in &fw_dir_candidates {
        let fw_bin = dir.join("D3DMetal.framework/D3DMetal");
        let fw_ver_bin = dir.join("D3DMetal.framework/Versions/A/D3DMetal");
        if fw_bin.is_file() || fw_ver_bin.is_file() {
            found_fw_dir = Some(dir.clone());
            break;
        }
    }
    if found_fw_dir.is_none()
        && cand
            .file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.eq_ignore_ascii_case("D3DMetal.framework"))
            .unwrap_or(false)
    {
        if cand.join("D3DMetal").is_file() || cand.join("Versions/A/D3DMetal").is_file() {
            found_fw_dir = cand.parent().map(Path::to_path_buf);
        }
    }
    if found_fw_dir.is_none() && allow_system_framework_fallback {
        let sys_fw = Path::new("/Library/Frameworks/D3DMetal.framework/D3DMetal");
        if sys_fw.is_file() {
            found_fw_dir = Some(PathBuf::from("/Library/Frameworks"));
        }
    }
    let framework_dir = found_fw_dir?;

    let d3dshared_candidates = [
        cand.join("libd3dshared.dylib"),
        cand.join("external/libd3dshared.dylib"),
        cand.join("lib/external/libd3dshared.dylib"),
        cand.join("wine/lib/external/libd3dshared.dylib"),
        cand.join("lib/libd3dshared.dylib"),
        cand.join("wine/lib/libd3dshared.dylib"),
    ];
    let libd3dshared_path = d3dshared_candidates.into_iter().find(|p| p.is_file())?;

    let dll_dir_candidates = [
        cand.join("x86_64-windows"),
        cand.join("wine/x86_64-windows"),
        cand.join("lib/wine/x86_64-windows"),
        cand.join("wine/lib/wine/x86_64-windows"),
        cand.to_path_buf(),
    ];
    let windows_x64_dll_dir = dll_dir_candidates
        .into_iter()
        .find(|d| d.join("d3d11.dll").is_file() && d.join("d3d12.dll").is_file())?;

    let unix_dir_candidates = [
        cand.join("x86_64-unix"),
        cand.join("wine/x86_64-unix"),
        cand.join("lib/wine/x86_64-unix"),
        cand.join("wine/lib/wine/x86_64-unix"),
    ];
    let unix_x64_dir = unix_dir_candidates.into_iter().find(|d| d.is_dir());

    Some(UserInstalledGptk {
        root_dir: cand.to_path_buf(),
        framework_dir,
        libd3dshared_path,
        windows_x64_dll_dir,
        unix_x64_dir,
    })
}

/// Detect whether a user-installed Apple Game Porting Toolkit (`D3DMetal`) is present on the host.
///
/// Probes `EXEVERY_USER_GPTK_DIR` first if set; otherwise probes `<rt_dir>/renderers/d3dmetal`
/// (if manually placed by a user) and standard user-installed GPTK locations:
/// - `/Applications/Game Porting Toolkit.app/Contents/Resources/wine/lib`
/// - `/opt/homebrew/opt/game-porting-toolkit/libexec/lib`
/// - `/usr/local/opt/game-porting-toolkit/libexec/lib`
/// - `/Library/Frameworks/D3DMetal.framework`
///
/// Requires `D3DMetal.framework/D3DMetal`, `libd3dshared.dylib`, and `d3d11.dll` + `d3d12.dll`.
pub fn detect_user_installed_d3dmetal(rt_dir: &Path) -> Option<UserInstalledGptk> {
    if let Ok(env_val) = std::env::var("EXEVERY_USER_GPTK_DIR") {
        let trimmed = env_val.trim();
        if !trimmed.is_empty() {
            if let Some(found) = probe_gptk_root(Path::new(trimmed), false) {
                return Some(found);
            }
        }
        if !rt_dir.as_os_str().is_empty() {
            return probe_gptk_root(&rt_dir.join("renderers/d3dmetal"), false);
        }
        return None;
    }

    if !rt_dir.as_os_str().is_empty() {
        if let Some(found) = probe_gptk_root(&rt_dir.join("renderers/d3dmetal"), true) {
            return Some(found);
        }
    }

    let standard_roots = [
        Path::new("/Applications/Game Porting Toolkit.app/Contents/Resources/wine/lib"),
        Path::new("/Applications/Game Porting Toolkit.app/Contents/Resources/wine"),
        Path::new("/Applications/Game Porting Toolkit.app/Contents/Resources"),
        Path::new("/opt/homebrew/opt/game-porting-toolkit/libexec/lib"),
        Path::new("/opt/homebrew/opt/game-porting-toolkit/libexec"),
        Path::new("/usr/local/opt/game-porting-toolkit/libexec/lib"),
        Path::new("/Library/Frameworks/D3DMetal.framework"),
    ];
    for root in standard_roots {
        if let Some(found) = probe_gptk_root(root, true) {
            return Some(found);
        }
    }
    None
}

/// The DXMT pipeline cache namespace. DXMT keys its cache folder on this, the
/// macOS version and the Metal device, and the runner computes the same folder
/// name to carry learned pipelines across reboots. Recipes are keyed by shader
/// content, so one namespace serves every runtime revision.
pub const DXMT_PIPELINE_CACHE_NAMESPACE: &str = "exevery-v1";

/// `load.json` for DXMT's pipeline pack: "all", "first", or a whole number of
/// MiB (as Recall's Shader memory setting). Anything else loads all of it.
pub(super) fn dxmt_pipeline_load_json(setting: &str) -> String {
    let limit = match normalize_shader_memory_limit(setting).as_deref() {
        Some("all") | None => "\"all\"".to_string(),
        Some("first") => "\"first\"".to_string(),
        Some(mib) => mib.to_string(),
    };
    format!("{{\"schema\":1,\"limit\":{limit}}}\n")
}

/// Writes `<prefix>/.exevery-runtime-links/dxmt.conf` and creates the shader and
/// pipeline cache directories, following Recall's `portable_setup.m` and `portable_metalfx.h`.
pub(super) fn write_dxmt_config_and_caches(
    prefix_dir: &Path,
    config: &ContainerConfig,
    game_executables: &[String],
) -> Result<(PathBuf, PathBuf, PathBuf)> {
    let runtime_links = prefix_dir.join(".exevery-runtime-links");
    let shader_cache_dir = runtime_links.join("cache").join("shaders");
    let pipeline_cache_dir = runtime_links.join("cache").join("pipelines");
    fs::create_dir_all(&shader_cache_dir)?;
    fs::create_dir_all(&pipeline_cache_dir)?;

    // DXMT reads `load.json` at the pipeline cache root as
    // `{"limit": "all" | "first" | <MiB>}`; written every launch so a changed
    // setting takes effect on the next start.
    let _ = fs::write(
        pipeline_cache_dir.join("load.json"),
        dxmt_pipeline_load_json(&config.shader_memory_limit),
    );

    // The D3D11 temporal pass reads sharpness independently of the spatial scaler.
    let sharpness_amount = if config.metalfx_temporal_enabled() {
        match config
            .metalfx_sharpening
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "off" | "0" | "none" => None,
            "high" => Some("0.8".to_string()),
            "low" | "" => Some("0.4".to_string()),
            other => Some(other.to_string()),
        }
    } else {
        None
    };

    let mut lines = vec![
        "# Generated by Exevery host-metal-v1".to_string(),
        "d3d11.releaseShaderIR = True".to_string(),
        "d3d11.shaderCompilerThreads = 8".to_string(),
        "dxgi.maxFrameLatency = 1".to_string(),
        "dxgi.presentPacing = True".to_string(),
        "dxgi.presentPacingMode = 3".to_string(),
        "d3d11.maxFrameLatency = 1".to_string(),
        // Exclusive fullscreen goes through winemac's fixed canvas: native macOS
        // fullscreen, the picture aspect-fitted and centred, and mouse input
        // mapped back the same way. Without it DXMT keeps the native display mode
        // and stretches any other resolution to fill it. 1920x1080 is only the
        // registration size winemac accepts; the canvas then follows the
        // swapchain's actual size.
        "dxgi.fullscreenCanvasWidth = 1920".to_string(),
        "dxgi.fullscreenCanvasHeight = 1080".to_string(),
        "dxgi.nativeFullscreen = True".to_string(),
        // DXMT describes any Mac display that can go above white as HDR10, but
        // what a game then presents is shown with its white at the Mac's own white
        // and everything brighter cut off. So the output is SDR.
        "dxgi.forceSDR = True".to_string(),
    ];
    if config.metalfx_upscaling {
        lines.push(format!(
            "d3d11.metalSpatialUpscaleFactor = {}",
            metalfx_scale_factor(&config.metalfx_scale)
        ));
    }
    if let Some(ref sharp) = sharpness_amount {
        lines.push(format!("d3d11.metalfxSharpness = {sharp}"));
    }
    for launcher_exe in super::launcher_library::call::<Vec<String>>("processes", "frame") {
        lines.push(String::new());
        lines.push(format!("[{launcher_exe}]"));
        lines.push("d3d11.metalSpatialUpscaleFactor = 1".to_string());
    }
    if let Some(ref sharp) = sharpness_amount {
        for exe in game_executables {
            lines.push(String::new());
            lines.push(format!("[{exe}]"));
            lines.push(format!("d3d11.metalfxSharpness = {sharp}"));
        }
    }
    lines.push(String::new());
    // Only the options the engine's DXMT reads, so that none appears to apply
    // while doing nothing.
    lines.retain(|line| match dxmt_conf_key(line) {
        Some(key) => arm64_fex_dxmt_reads(key),
        None => true,
    });

    let dxmt_conf_path = runtime_links.join("dxmt.conf");
    fs::write(&dxmt_conf_path, lines.join("\n"))?;
    Ok((dxmt_conf_path, shader_cache_dir, pipeline_cache_dir))
}

/// The options the engine's DXMT reads, checked against its source when the
/// runtime is built.
const ARM64_FEX_DXMT_OPTIONS: &str =
    include_str!("../../../runtimes/exevery-macos-arm64-fex-wine-v1/patches/DXMT_OPTIONS");

pub(super) fn arm64_fex_dxmt_reads(key: &str) -> bool {
    ARM64_FEX_DXMT_OPTIONS
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .any(|l| l == key)
}

/// DXMT's `d3d11.metalSpatialUpscaleFactor` for the app's MetalFX scale; an
/// unknown value falls back to the default, 1.5.
pub(crate) fn metalfx_scale_factor(scale: &str) -> &'static str {
    super::config::METALFX_SCALES
        .iter()
        .find(|s| **s == scale.trim())
        .copied()
        .unwrap_or("1.5")
}

/// The option a `dxmt.conf` line sets, if it sets one.
fn dxmt_conf_key(line: &str) -> Option<&str> {
    let line = line.trim();
    if line.starts_with('#') || line.starts_with('[') {
        return None;
    }
    line.split_once('=').map(|(key, _)| key.trim())
}

/// Moves `DXMT_CONFIG` entries into dxmt.conf's global section.
///
/// DXMT reads the file and then `DXMT_CONFIG` with one parser state, so the
/// variable's entries would fall under whatever `[exe]` section the file ended
/// in. They follow the generated globals, so a user's value still wins.
pub(super) fn fold_dxmt_env_config(dxmt_conf_path: &Path, env_line: &str) -> Result<()> {
    let entries: Vec<String> = env_line
        .split(';')
        .map(str::trim)
        .filter(|entry| entry.contains('=') && !entry.starts_with('['))
        .map(|entry| {
            let (key, value) = entry.split_once('=').unwrap_or((entry, ""));
            format!("{} = {}", key.trim(), value.trim())
        })
        .collect();
    if entries.is_empty() {
        return Ok(());
    }
    let existing = fs::read_to_string(dxmt_conf_path).unwrap_or_default();
    let mut lines: Vec<String> = existing.lines().map(str::to_string).collect();
    let first_section = lines
        .iter()
        .position(|line| line.trim_start().starts_with('['))
        .unwrap_or(lines.len());
    lines.splice(first_section..first_section, entries);
    lines.push(String::new());
    fs::write(dxmt_conf_path, lines.join("\n"))?;
    Ok(())
}
