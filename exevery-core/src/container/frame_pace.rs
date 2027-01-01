//! How fast a game may draw: one choice for every graphics API, old and new.
//!
//! The app stores one number per environment and one per game. Every renderer
//! of the runtime reads the same two variables, for an environment from its
//! own environment and for a game from its `WINE_COMPATDB_FILE` rule, so a new
//! renderer needs nothing here.

use super::config::ContainerConfig;

/// The limit in frames per second; 0 is none.
const LIMIT_ENV: &str = "EXEVERY_MAX_FRAME_RATE";
/// "off" lifts the game's own wait for the display, "game" keeps it.
const VSYNC_ENV: &str = "EXEVERY_VSYNC";

/// The choice that stands for "as fast as the Mac can": no limit, and no wait
/// for the display either. 0 leaves the pace to the game.
pub const UNLIMITED: u32 = 1000;

/// What a DirectDraw game gets when nobody chose: many of them run their game
/// logic once a frame, and are far too fast without a limit.
const CLASSIC_DEFAULT: u32 = 60;

/// Whether the user can choose this: 0 to 360, or `UNLIMITED`.
pub fn is_choice(fps: u32) -> bool {
    fps <= 360 || fps == UNLIMITED
}

/// The variables of a choice, both always there: a game's own choice replaces
/// all of its environment's.
pub(super) fn env(choice: u32) -> [(&'static str, String); 2] {
    let (limit, vsync) = if choice == UNLIMITED {
        (0, "off")
    } else {
        (choice, "game")
    };
    [
        (LIMIT_ENV, limit.to_string()),
        (VSYNC_ENV, vsync.to_string()),
    ]
}

/// The limit of the DirectDraw wrapper, which has its own settings file. What
/// an older version of the app stored for it alone holds until the user makes
/// the common choice.
pub(super) fn classic_limit(config: &ContainerConfig) -> u32 {
    match config.max_frame_rate {
        0 if config.classic_max_fps == 0 => 0,
        0 => config.classic_max_fps.min(240),
        UNLIMITED => 0,
        fps => fps,
    }
}

pub(super) fn default_classic_limit() -> u32 {
    CLASSIC_DEFAULT
}
