//! The core of Exevery: profiles, app lifecycle, the Windows runtime and the
//! JSON contracts of the `exevery-core` program.
//!
//! `main.rs` is that program. Another program can be built on this library with
//! commands of its own: it gives them to [`main_with`]. What is public here is
//! what such a program may use.

use clap::Parser;

mod catalog;
mod cli;
mod community_recs;
mod companion_files;
mod container;
pub use container::launcher_updates;
mod crash_signals;
mod dotnet;
mod download;
pub mod edition;
mod env;
pub mod environments;
mod event;
mod host_metal_policy;
mod install_recipe;
mod installation_flow;
mod installer_outcome;
mod instance;
mod json_file;
mod known_folders;
mod launcher_catalog;
mod launcher_download;
mod metrics;
mod onboarding;
mod private_prefix_repair;
mod profile;
mod recipe_env;
mod redaction;
mod redist;
mod registration;
mod runtime;
mod script;
mod snapshot;
mod support_bundle;
mod validation;
mod wine_links;

pub use cli::{ExtraCommands, NoExtraCommands, resolve_data_dir};
pub use edition::{CapabilityGateError, CapabilityKey, Edition};
pub use runtime::select_arm64_fex_runtime;

/// Names the app and the runtime's window and gamepad code both use. The two
/// have to agree.
pub mod runtime_contract {
    pub use crate::container::controller::{CONTROLS, LAYOUT_ENV, NO_CONTROL};
    pub use crate::container::{is_launcher_registration, reserved_launcher_scheme};
    pub use crate::install_recipe::launcher_plan;
    pub use crate::installation_flow::validate_installation_flow;
    pub use crate::launcher_catalog::{launcher_declarations, official_launchers};

    /// The library scan a launcher's recipe shows, when it has a script.
    pub fn launcher_scan(launcher: &str) -> Option<&'static str> {
        crate::container::launcher_scan(launcher)
    }
    pub use crate::recipe_env::{recipe_variables, variable_api, with_displays};
}

/// The repository this was built from, for a build run out of its source tree.
/// Packaging sets EXEVERY_PACKAGED_BUILD: the shipped program has no source tree
/// to look in, and must not name a folder of the Mac that built it.
pub(crate) fn source_root() -> Option<&'static std::path::Path> {
    match option_env!("EXEVERY_PACKAGED_BUILD") {
        Some(_) => None,
        None => std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent(),
    }
}

/// The whole program: parses the command line, runs the command, and exits with
/// 1 after printing what went wrong.
pub fn main_with<E: ExtraCommands>() {
    download::remember_parent();
    if let Some(edition) = E::edition() {
        edition::set_edition(edition);
    }
    if let Err(err) = cli::dispatch(cli::Cli::<E>::parse()) {
        eprintln!("error: {err:#}");
        std::process::exit(1);
    }
}
