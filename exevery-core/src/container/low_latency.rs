//! Low-latency full screen: a fullscreen game's picture goes straight to the
//! display while nothing lies over it (winemac's canvas).
//!
//! The choice is the user's, in general and per game. It reaches the game
//! through one file per prefix, named in the environment: a game reads its own
//! line as it starts and again whenever [`CHANGED`] is posted, so a change
//! takes effect in a running game at once.

use super::config::ContainerConfig;
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

/// What holds where the user has chosen nothing.
pub(super) const DEFAULT: bool = true;

/// The runtime patch that reads the file; without it there is no such option.
pub(super) const PATCH: &str = "wine-winemac-canvas-low-latency-arm64.patch";
/// The file's path, for winemac.
pub(super) const ENV: &str = "WINE_CANVAS_LOW_LATENCY";
/// Darwin notification: a settings file was changed.
const CHANGED: &std::ffi::CStr = c"com.exevery.canvas.settings";

/// The value of a game without its own, on a runtime that has the option.
pub(super) fn general(config: &ContainerConfig) -> bool {
    config.low_latency_fullscreen.unwrap_or(DEFAULT)
}

/// Whether the bundle at `rt_dir` carries the option.
pub(super) fn supported(rt_dir: &Path) -> bool {
    has_patch(rt_dir, PATCH)
}

/// Whether the bundle at `rt_dir` was built with the Wine patch `name`.
pub(super) fn has_patch(rt_dir: &Path, name: &str) -> bool {
    fs::read_to_string(rt_dir.join("wine/EXEVERY_BUILD.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|build| {
            build["rebuilt"]["patches"]
                .as_array()
                .map(|patches| patches.iter().any(|p| p["name"] == name))
        })
        .unwrap_or(false)
}

/// The settings as an interface shows them: `low_latency_fullscreen_effective`
/// is what holds for a game without its own choice, and is missing where the
/// installed runtime has no such option.
pub(crate) fn shown_config(config: &ContainerConfig, supported: bool) -> Result<Value> {
    let mut value = serde_json::to_value(config)?;
    if supported {
        value["low_latency_fullscreen_effective"] = json!(general(config));
    }
    Ok(value)
}

pub(super) fn conf_path(prefix_dir: &Path) -> PathBuf {
    prefix_dir
        .join(".exevery-runtime-links")
        .join("low-latency.conf")
}

/// `*=on` and a line per game with its own choice.
fn conf_text(config: &ContainerConfig) -> String {
    let word = |on: bool| if on { "on" } else { "off" };
    let mut text = format!("*={}\n", word(general(config)));
    for (exe, on) in &config.low_latency_fullscreen_games {
        let name = super::controller::mac_driver_program_name(exe);
        text.push_str(&format!("{name}={}\n", word(*on)));
    }
    text
}

/// Writes the file, whole, and tells the running games when it changed.
pub(super) fn write_conf(prefix_dir: &Path, config: &ContainerConfig) -> Result<PathBuf> {
    let path = conf_path(prefix_dir);
    let text = conf_text(config);
    if fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("conf.exevery-tmp");
        fs::write(&tmp, text).with_context(|| format!("write {}", tmp.display()))?;
        fs::rename(&tmp, &path).with_context(|| format!("replace {}", path.display()))?;
        announce();
    }
    Ok(path)
}

#[cfg(target_os = "macos")]
fn announce() {
    unsafe extern "C" {
        fn notify_post(name: *const std::ffi::c_char) -> u32;
    }
    // SAFETY: a constant C string; notify_post only reads it.
    unsafe { notify_post(CHANGED.as_ptr()) };
}

#[cfg(not(target_os = "macos"))]
fn announce() {
    let _ = CHANGED;
}
