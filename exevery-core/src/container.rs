#[path = "metal_instance_control.rs"]
pub(crate) mod metal_instance_control;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use unicode_normalization::UnicodeNormalization;

use crate::{
    instance::{
        InstanceRecord, instance_dir, now_string, read_instance, write_instance, write_json,
    },
    registration::{
        ExecutableRegistration, RegistrationConfidence, RegistrationSource, RegistrationStore,
        read_registrations, write_registrations,
    },
};

mod config;
mod overlay_options;
pub use config::*;
pub mod controller;
pub mod key_map;
mod util;
pub use util::*;
mod locale;
pub use locale::*;
mod fonts;
pub use fonts::*;
mod fonts_cjk;
pub use fonts_cjk::*;
mod pe;
pub use pe::*;
mod arm64x;
mod dpi_manifest;
pub use arm64x::*;
mod vn_detect;
pub use vn_detect::*;
mod exe_select;
pub use exe_select::*;
mod redist;
pub use redist::*;
mod prefix;
pub use prefix::*;
pub(crate) mod prefix_move;
pub use prefix_move::cmd_move_prefix;
mod registrations;
mod share_folder;
pub(crate) use share_folder::{resolve_shared_folder, validate_share_selection};
mod prefix_renderers;
pub(crate) use prefix_renderers::*;
mod drives;
pub use drives::*;
mod graphics;
pub use graphics::*;
mod classic;

mod frame_pace;
pub use classic::*;
mod library_paths;
pub use library_paths::*;
pub(crate) mod game_recipe;
mod recipe;
pub use recipe::*;
mod portable;
pub use portable::*;
mod catalog_readers;
mod installed;
pub(crate) mod launcher_library;
pub mod launcher_updates;
pub(crate) use launcher_library::POLICY as LAUNCHER_POLICY;

pub fn is_launcher_registration(id: &str) -> bool {
    launcher_library::call("is_preset", id)
}

pub fn reserved_launcher_scheme(scheme: &str) -> bool {
    LAUNCHER_POLICY.reserved_schemes.iter().any(|s| s == scheme)
        || LAUNCHER_POLICY.clients.iter().any(|c| c.scheme == scheme)
        || crate::launcher_catalog::PROFILE_SCHEMES
            .iter()
            .any(|s| *s == scheme)
}
mod launcher_rules;
mod library_scan;
pub(crate) fn launcher_scan(launcher: &str) -> Option<&'static str> {
    crate::launcher_catalog::library_script(launcher)
}
mod scan;
pub use scan::*;
mod registry;
pub(crate) use registry::*;
pub(crate) mod launch_env;
pub(crate) mod low_latency;
pub(crate) mod picture_scaling;
mod primary_display;
pub use launch_env::*;
pub(crate) mod launch;
pub use launch::*;
mod session;
pub use session::*;
mod windows;
pub use windows::*;
mod self_heal;
pub use self_heal::*;
pub(crate) mod commands;
pub use commands::*;
mod diag_common;
pub use diag_common::*;
mod diag_launch_log;
pub use diag_launch_log::*;
