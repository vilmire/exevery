use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SelfHealReport {
    pub missing_dlls_detected: Vec<String>,
    pub provisioned_dlls: Vec<String>,
    pub renderer_init_failed: bool,
    pub errors: Vec<String>,
}

pub fn parse_launch_log_diagnostics(log_text: &str) -> (Vec<String>, Vec<String>, bool) {
    let mut missing_dlls: Vec<String> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut renderer_init_failed = false;

    for raw_line in log_text.lines() {
        let cleaned = raw_line.replace('\0', "");
        let line = cleaned.trim();
        if line.is_empty() {
            continue;
        }
        let lower = line.to_ascii_lowercase();

        if is_publisher_wine_proton_block_log_line(line) {
            let banner = format!(
                "[{PUBLISHER_BLOCKED_WINE_PROTON_CODE}] {PUBLISHER_BLOCKED_WINE_PROTON_MESSAGE}"
            );
            if !errors.contains(&banner) {
                errors.insert(0, banner);
            }
            if errors.len() < 32 && !errors.contains(&line.to_string()) {
                errors.push(line.to_string());
            }
        }

        if let Some(idx) = lower.find("import_dll library ") {
            let after = &line[idx + "import_dll library ".len()..];
            let dll_token = after
                .split(|c: char| c.is_whitespace() || c == '(' || c == '"' || c == '\'')
                .find(|s| !s.is_empty())
                .unwrap_or("");
            if dll_token.to_ascii_lowercase().ends_with(".dll")
                && !missing_dlls
                    .iter()
                    .any(|d| d.eq_ignore_ascii_case(dll_token))
            {
                missing_dlls.push(dll_token.to_string());
            }
            if errors.len() < 32 {
                errors.push(line.to_string());
            }
        } else if lower.contains("c0000135") || lower.contains("status_dll_not_found") {
            for tok in line.split(|c: char| {
                c.is_whitespace() || matches!(c, '(' | ')' | '"' | '\'' | ',' | ';' | ':')
            }) {
                let clean = tok.trim_matches(['\\', '/']);
                if clean.to_ascii_lowercase().ends_with(".dll")
                    && !missing_dlls.iter().any(|d| d.eq_ignore_ascii_case(clean))
                {
                    missing_dlls.push(clean.to_string());
                }
            }
            if errors.len() < 32 {
                errors.push(line.to_string());
            }
        }

        if lower.contains("failed to initialize dxmt")
            || lower.contains("dxmt: failed")
            || lower.contains("mtlcreatesystemdefaultdevice failed")
            || lower.contains("opengl init failed")
            || lower.contains("wglcreatecontext failed")
            || lower.contains("glxbadfbconfig")
            || lower.contains("err:d3d:wined3d_adapter_gl_init")
            || lower.contains("d3d11_device_create_swapchain failed")
            || lower.contains("renderer init failed")
        {
            renderer_init_failed = true;
            if errors.len() < 32 {
                errors.push(line.to_string());
            }
        } else if (lower.starts_with("err:") || lower.contains("unhandled page fault"))
            && errors.len() < 32
        {
            errors.push(line.to_string());
        }
    }

    (missing_dlls, errors, renderer_init_failed)
}

/// The note older versions left with a wined3d choice they made themselves.
const AUTOMATIC_WINED3D_NOTE: &str =
    "Auto-healed fallback renderer to wined3d after renderer initialization failure";

/// Takes back a wined3d choice an older version made after a failed launch. It
/// is slower and stops some games from starting. A renderer is the user's
/// choice; a failure is only reported.
fn drop_automatic_renderer_fallback(inst_dir: &Path) {
    let Some(mut recipe) = read_compatibility_recipe(inst_dir) else {
        return;
    };
    if recipe.notes.as_deref() == Some(AUTOMATIC_WINED3D_NOTE)
        && recipe.renderer.as_deref() == Some("wined3d")
    {
        recipe.renderer = None;
        recipe.notes = None;
        let _ = write_compatibility_recipe(inst_dir, &recipe);
    }
}

/// Adds the DLLs earlier launches logged as missing: Wine's own, and with
/// `use_packs` Microsoft's from the downloaded packs.
pub fn self_heal_container_from_launch_logs(
    inst_dir: &Path,
    prefix_dir: &Path,
    config: &ContainerConfig,
    runtime_dir: Option<&Path>,
    use_packs: bool,
) -> SelfHealReport {
    let mut report = SelfHealReport::default();
    drop_automatic_renderer_fallback(inst_dir);
    let mut combined_logs = String::new();
    let logs_dir = inst_dir.join("logs");
    if logs_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&logs_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("log") {
                    if let Ok(text) = fs::read_to_string(&p) {
                        combined_logs.push_str(&text);
                        combined_logs.push('\n');
                    }
                }
            }
        }
    }
    for extra_log in [
        inst_dir.join("metal-launch.log"),
        inst_dir.join("launch.log"),
    ] {
        if extra_log.is_file() {
            if let Ok(text) = fs::read_to_string(&extra_log) {
                combined_logs.push_str(&text);
                combined_logs.push('\n');
            }
        }
    }

    if combined_logs.is_empty() {
        return report;
    }

    let (missing_dlls, errors, renderer_init_failed) = parse_launch_log_diagnostics(&combined_logs);
    report.missing_dlls_detected = missing_dlls.clone();
    report.errors = errors;
    report.renderer_init_failed = renderer_init_failed;

    if !missing_dlls.is_empty() {
        let folders = SystemFolders::new(prefix_dir, runtime_dir);
        for dll in &missing_dlls {
            let dll_lower = dll.to_ascii_lowercase();
            let mut provisioned_any = false;

            for arch in crate::redist::Arch::ALL {
                let dst = folders.path(arch, &dll_lower);
                if let Some(builtin) = folders.builtin(arch, &dll_lower)
                    && !dst.exists()
                {
                    match copy_whole(&builtin, &dst) {
                        Ok(()) => provisioned_any = true,
                        Err(error) => report.errors.push(format!("{error:#}")),
                    }
                }
            }
            if use_packs {
                for pack in crate::redist::PACKS {
                    provisioned_any |= !add_pack_files(
                        &folders,
                        config,
                        pack,
                        Some(&dll_lower),
                        &mut report.errors,
                    )
                    .is_empty();
                }
            }

            if provisioned_any
                && !report
                    .provisioned_dlls
                    .iter()
                    .any(|d| d.eq_ignore_ascii_case(&dll_lower))
            {
                report.provisioned_dlls.push(dll_lower);
            }
        }
    }

    report
}
