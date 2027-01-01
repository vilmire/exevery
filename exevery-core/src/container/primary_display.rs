//! The display Windows takes for its primary one: games then open there, and
//! the Mac's own arrangement stays as it is.
//!
//! The Mac app chooses and writes the file, also while a game runs; core only
//! names it to the window driver. Without the file it is the Mac's main
//! display.

use std::path::{Path, PathBuf};

/// The file's path, for winemac.
pub(super) const ENV: &str = "WINE_PRIMARY_DISPLAY_FILE";

/// One line, `display=<UUID>`. It belongs to the prefix, not to one program:
/// all its programs share one desktop.
pub(super) fn conf_path(prefix_dir: &Path) -> PathBuf {
    prefix_dir
        .join(".exevery-runtime-links")
        .join("primary-display.conf")
}
