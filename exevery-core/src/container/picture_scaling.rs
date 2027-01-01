//! How a game's picture is enlarged when the game draws less than the display
//! has: smooth, sharp pixels, or sharp pixels at a whole multiple.
//!
//! The choice is the user's, per game. The runtime applies it wherever an
//! OpenGL, GDI, DirectDraw or Direct3D 7 (and older) frame is enlarged; it is
//! read when the game starts, from the game's own compatdb rule. A DirectDraw
//! game that runs on the bundled cnc-ddraw is enlarged by that instead, so the
//! same choice goes into its `ddraw.ini`. Direct3D 8 and later do not follow it.

use super::config::ContainerConfig;
use serde::Deserialize;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::time::SystemTime;

/// The runtime patch that reads the choice; without it none is offered.
const PATCH: &str = "wine-win32u-picture-scaling-arm64.patch";
/// The rule's variable, for win32u.
pub(super) const ENV_FIELD: &str = "env=EXEVERY_PICTURE_SCALING=";
/// The choices, in win32u's words.
pub(super) const CHOICES: [&str; 3] = ["smooth", "sharp", "integer"];

/// Whether the bundle at `rt_dir` carries the option.
pub(super) fn supported(rt_dir: &Path) -> bool {
    super::low_latency::has_patch(rt_dir, PATCH)
}

/// The settings `config` gives the program `exe` (or its stem) on cnc-ddraw:
/// the general old-game settings, but for what its own choice decides.
pub(super) fn classic_config<'a>(
    config: &'a ContainerConfig,
    exe: Option<&str>,
) -> Cow<'a, ContainerConfig> {
    let own = exe.and_then(|exe| {
        let name = exe.trim().to_ascii_lowercase();
        let name = name.strip_suffix(".exe").unwrap_or(&name);
        config.picture_scaling_games.get(&format!("{name}.exe"))
    });
    let Some(own) = own else {
        return Cow::Borrowed(config);
    };
    let mut config = config.clone();
    let whole = config
        .classic_aspect_ratio
        .trim()
        .eq_ignore_ascii_case("integer");
    match own.as_str() {
        "smooth" => config.classic_screen_filter = "smooth".to_string(),
        "integer" => {
            config.classic_screen_filter = "sharp".to_string();
            config.classic_aspect_ratio = "integer".to_string();
        }
        _ => config.classic_screen_filter = "sharp".to_string(),
    }
    if own != "integer" && whole {
        config.classic_aspect_ratio = "4:3".to_string();
    }
    Cow::Owned(config)
}

/// What the renderer left of a run (`display-status-<pid>.json`), as far as it
/// concerns the choice. A runtime that does not say leaves the fields out.
#[derive(Deserialize)]
struct LastRun {
    program: Option<String>,
    picture_scaling: Option<bool>,
}

/// The programs, by lower-case file name, whose last run did not go through
/// the scaling the choice is for, so the app need not offer it for them. A
/// game that has not run is not among them, nor one that runs on the bundled
/// cnc-ddraw, which takes the choice by its own settings file.
pub(crate) fn idle_games(data_dir: &Path, inst_dir: &Path, prefix_dir: &Path) -> BTreeSet<String> {
    let mut idle = last_runs_without_scaling(prefix_dir);
    if idle.is_empty() {
        return idle;
    }
    let store = crate::registration::read_registrations(inst_dir)
        .ok()
        .flatten();
    for registration in store.iter().flat_map(|store| &store.registrations) {
        let Some(name) = registration.path.rsplit(['/', '\\']).next() else {
            continue;
        };
        let name = name.to_ascii_lowercase();
        if !idle.contains(&name) {
            continue;
        }
        let wrapped = super::launch::resolve_host_metal_executable_path(
            data_dir,
            inst_dir,
            prefix_dir,
            &registration.path,
        )
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .is_some_and(|dir| dir.join(".exevery-ddraw-staged").is_file());
        if wrapped {
            idle.remove(&name);
        }
    }
    idle
}

fn last_runs_without_scaling(prefix_dir: &Path) -> BTreeSet<String> {
    let conf = super::launch_env::stats_overlay_conf_path(prefix_dir);
    let mut last: BTreeMap<String, (SystemTime, bool)> = BTreeMap::new();
    for entry in conf
        .parent()
        .and_then(|dir| fs::read_dir(dir).ok())
        .into_iter()
        .flatten()
        .flatten()
    {
        let name = entry.file_name();
        if !name
            .to_str()
            .is_some_and(|name| name.starts_with("display-status-") && name.ends_with(".json"))
        {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() || meta.len() > 1024 {
            continue;
        }
        let run = fs::read(entry.path())
            .ok()
            .and_then(|bytes| serde_json::from_slice::<LastRun>(&bytes).ok());
        let (
            Some(LastRun {
                program: Some(program),
                picture_scaling: Some(acts),
            }),
            Ok(modified),
        ) = (run, meta.modified())
        else {
            continue;
        };
        let known = last
            .entry(program.to_ascii_lowercase())
            .or_insert((modified, acts));
        if modified > known.0 {
            *known = (modified, acts);
        }
    }
    last.into_iter()
        .filter(|(_, (_, acts))| !acts)
        .map(|(program, _)| program)
        .collect()
}
