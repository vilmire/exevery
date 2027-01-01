//! Recipes see only the documented machine facts and selected Windows settings.
//! A recipe never inherits the shell's environment, custom variables or paths.
use crate::container::*;
use std::{collections::BTreeMap, ffi::CStr, sync::LazyLock};

#[cfg(target_os = "macos")]
mod displays;

pub type Variables = BTreeMap<String, String>;

fn sysctl_text(name: &CStr) -> Option<String> {
    let mut bytes = [0u8; 128];
    let mut size = bytes.len();
    // SAFETY: the key is terminated and the buffer has the advertised capacity.
    let status = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            bytes.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if status != 0 {
        return None;
    }
    let value = CStr::from_bytes_until_nul(bytes.get(..size)?)
        .ok()?
        .to_str()
        .ok()?
        .trim();
    (!value.is_empty() && !value.chars().any(char::is_control)).then(|| value.into())
}

static HOST: LazyLock<Variables> = LazyLock::new(|| {
    let mut values = Variables::from([
        (
            "EXEVERY_RUNTIME_ID".into(),
            crate::host_metal_policy::ARM64_FEX_RUNTIME_ID.into(),
        ),
        (
            "EXEVERY_RUNTIME_REVISION".into(),
            crate::host_metal_policy::ARM64_FEX_REVISION.into(),
        ),
        ("EXEVERY_ENGINE_BACKEND".into(), ENGINE_HOST_METAL_V1.into()),
        ("EXEVERY_HOST_ENGINE".into(), HOST_ENGINE_ARM64_FEX.into()),
        ("MAC_ARCH".into(), std::env::consts::ARCH.into()),
    ]);
    for (key, name) in [
        ("MAC_MODEL", c"hw.model"),
        ("MAC_CHIP", c"machdep.cpu.brand_string"),
        ("MAC_OS_VERSION", c"kern.osproductversion"),
    ] {
        if let Some(value) = sysctl_text(name) {
            values.insert(key.into(), value);
        }
    }
    if let Some(mb) = mac_memory_megabytes() {
        values.insert("MAC_MEMORY_MB".into(), mb.to_string());
    }
    if let Ok(n) = std::thread::available_parallelism() {
        values.insert("MAC_CPU_CORES".into(), n.to_string());
    }
    values
});

/// These are configured values before launch, independent of runtime patch availability.
pub fn recipe_variables(config: Option<&ContainerConfig>) -> Variables {
    let mut values = HOST.clone();
    if let Some(c) = config {
        values.extend([
            (
                "EXEVERY_GAME_MODE".into(),
                u8::from(c.game_mode_enabled).to_string(),
            ),
            (
                "EXEVERY_RETINA_MODE".into(),
                u8::from(c.retina_mode).to_string(),
            ),
            (
                "EXEVERY_CLOSE_LAUNCHER_AFTER".into(),
                c.close_launcher_after.to_string(),
            ),
            (
                "DXMT_FRAME_GENERATION".into(),
                frame_generation_value(c).unwrap_or_else(|| "0".into()),
            ),
            ("DXMT_OVERLAY".into(), stats_overlay_state(c).into()),
            ("EXEVERY_METALFX_SCALE".into(), c.metalfx_scale.clone()),
            (
                "EXEVERY_METALFX_SPATIAL".into(),
                u8::from(c.metalfx_upscaling).to_string(),
            ),
            (
                "EXEVERY_METALFX_TEMPORAL".into(),
                u8::from(c.metalfx_temporal_enabled()).to_string(),
            ),
            (
                "EXEVERY_MAX_FRAME_RATE".into(),
                c.max_frame_rate.to_string(),
            ),
            ("EXEVERY_HIGH_DPI".into(), u8::from(c.high_dpi).to_string()),
        ]);
    }
    values
}

pub fn with_displays(mut variables: Variables) -> Variables {
    #[cfg(target_os = "macos")]
    displays::append(&mut variables);
    variables
}

pub fn variable_api(lua: &mlua::Lua, variables: Variables) -> mlua::Result<mlua::Table> {
    let api = lua.create_table()?;
    // A VM gets one snapshot even if the desktop changes between calls.
    let snapshot = std::rc::Rc::new(std::cell::LazyCell::new(move || with_displays(variables)));
    let names = snapshot.clone();
    api.set(
        "list",
        lua.create_function(move |lua, (): ()| lua.create_sequence_from(names.keys().cloned()))?,
    )?;
    api.set(
        "get",
        lua.create_function(move |_, name: String| Ok(snapshot.get(&name).cloned()))?,
    )?;
    Ok(api)
}
