use std::path::PathBuf;

use anyhow::{Result, bail};
use clap::{Args, Parser, Subcommand, ValueEnum};

use crate::{
    catalog, container, env, instance, metrics, onboarding, profile, redaction, registration,
    runtime, support_bundle, validation,
};

#[derive(Debug, Parser)]
#[command(name = "exevery-core", version, about = "Exevery profile/core CLI")]
pub struct Cli<E: ExtraCommands> {
    #[command(subcommand)]
    command: TopCommand<E>,
}

#[derive(Debug, Subcommand)]
enum TopCommand<E: ExtraCommands> {
    Profile(ProfileCommand),
    /// Verified artwork rules for a single installation.
    LauncherView {
        #[arg(long)]
        data_dir: PathBuf,
        instance_id: String,
    },
    Catalog(CatalogCommand),
    Onboarding(OnboardingCommand),
    App(AppCommand),
    Container(ContainerCommand),
    /// Per-app prefix snapshots on the Windows environment’s volume.
    Snapshot(SnapshotCommand),
    Runtime(RuntimeCommand),
    Env(EnvCommand),
    Metrics(MetricsCommand),
    /// Common Windows runtimes (VC6 MFC42) fetched from Microsoft for every app.
    Redist(RedistCommand),
    /// Microsoft .NET Framework 4.8 for new apps (a base prefix cloned into
    /// each), and for an existing app on request.
    Dotnet(DotnetCommand),
    /// Save one redacted support zip for an instance.
    SupportBundle(SupportBundleCommand),
    /// Redact text with the support-bundle rules: one `{"text": ...}` JSON
    /// request per stdin line, one `{"text": ..., "counts": ...}` reply per
    /// stdout line.
    Redact(RedactCommand),
    /// Which edition of the program this is, as JSON.
    Edition,
    #[command(flatten)]
    Extra(E),
}

/// Commands a program built on this library adds beside the ones here: a clap
/// subcommand enum and what running one does.
pub trait ExtraCommands: Subcommand + std::fmt::Debug {
    fn run(self) -> Result<()>;

    /// The limits of this edition; none when there is no edition to ask.
    fn edition() -> Option<&'static dyn crate::Edition> {
        None
    }
}

/// For a program that adds none.
#[derive(Debug, Subcommand)]
pub enum NoExtraCommands {}

impl ExtraCommands for NoExtraCommands {
    fn run(self) -> Result<()> {
        match self {}
    }
}

#[derive(Debug, Args)]
struct RedactCommand {
    /// Look for this identity instead of this Mac's user and computer names: a
    /// JSON object with `user`, `full_name`, `hosts` and `account_ids`.
    #[arg(long)]
    identity_json: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct SupportBundleCommand {
    /// The instance to report on, e.g. `battlenet.default`.
    #[arg(long = "instance")]
    instance_id: String,
    /// Defaults to `$EXEVERY_DATA_DIR`, then the app's folder in `~/Library/Application Support`.
    #[arg(long)]
    data_dir: Option<PathBuf>,
    /// Where to write the zip. Defaults to `<data-dir>/support-bundles/<instance>-support-<time>.zip`.
    #[arg(long)]
    out: Option<PathBuf>,
    /// The app's own version, for the report (the shell passes it).
    #[arg(long)]
    app_version: Option<String>,
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct SnapshotCommand {
    #[arg(long, global = true)]
    lifecycle_guard: Option<String>,
    #[command(subcommand)]
    command: SnapshotSubcommand,
}

#[derive(Debug, Subcommand)]
enum SnapshotSubcommand {
    /// Snapshot the app's prefix (APFS clone; game libraries and runtime links left out).
    Create {
        #[arg(long)]
        instance: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long, default_value = "manual")]
        reason: String,
        #[arg(long)]
        json: bool,
    },
    /// List the app's snapshots, newest first.
    List {
        #[arg(long)]
        instance: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Replace the app's prefix with a snapshot; the current prefix is kept as a pre-restore snapshot.
    Restore {
        #[arg(long)]
        instance: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        snapshot: String,
        #[arg(long)]
        json: bool,
    },
    /// Delete one snapshot.
    Delete {
        #[arg(long)]
        instance: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        snapshot: String,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Args)]
struct ContainerCommand {
    #[command(subcommand)]
    command: ContainerSubcommand,
}

#[derive(Debug, Subcommand)]
enum ContainerSubcommand {
    /// Create an independent C: drive without starting an installer.
    CreateEnvironment {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long, allow_hyphen_values = true)]
        name: String,
        #[arg(long)]
        json: bool,
    },
    /// Move a stopped app's ARM64 prefix to an APFS folder or back to its instance.
    MovePrefix {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        /// Destination folder. Omit to move back to the instance.
        #[arg(long)]
        directory: Option<PathBuf>,
        /// APFS library attached by the macOS shell.
        #[arg(long, conflicts_with = "directory")]
        library: Option<String>,
    },
    /// Review or apply an explicitly identity-pinned offline private media repair.
    PrivatePrefixRepair {
        #[command(subcommand)]
        command: PrivateRepairCommand,
    },
    /// Get container configuration, drive mounts, and registered games.
    ConfigGet {
        instance_id: String,
        #[arg(long)]
        surface: bool,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Update container configuration (3D graphics backend, wow64fex, Game Mode, etc.).
    ConfigSet {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        engine_backend: Option<String>,
        /// Host Wine engine: only `arm64-fex` is accepted.
        #[arg(long)]
        host_engine: Option<String>,
        #[arg(long)]
        graphics_backend: Option<String>,
        #[arg(long)]
        game_mode_enabled: Option<bool>,
        #[arg(long)]
        metal_hud_enabled: Option<bool>,
        #[arg(long)]
        retina_mode: Option<bool>,
        /// Programs see the Mac's high DPI (true, the default) or all run at 96 DPI, scaled (false)
        #[arg(long)]
        high_dpi: Option<bool>,
        /// Present this environment as a game launcher in the library.
        #[arg(long, action = clap::ArgAction::Set)]
        game_launcher: Option<bool>,
        /// Close the launcher this many seconds after its game has come up
        /// (10 to 3600; 0 leaves it open).
        #[arg(long)]
        close_launcher_after: Option<u32>,
        /// Bundle id of the Mac browser that opens web links from this
        /// environment, or "default" for the Mac's default browser.
        #[arg(long)]
        link_browser: Option<String>,
        #[arg(long)]
        mac_option_is_alt: Option<bool>,
        #[arg(long)]
        mac_command_is_ctrl: Option<bool>,
        /// What the left Option key is to Windows: option, alt, ctrl, win, or default.
        #[arg(long)]
        mac_left_option_key: Option<String>,
        /// What the right Option key is to Windows: option, alt, ctrl, win, or default.
        #[arg(long)]
        mac_right_option_key: Option<String>,
        /// What the left Command key is to Windows: alt, ctrl, win, or default.
        #[arg(long)]
        mac_left_command_key: Option<String>,
        /// What the right Command key is to Windows: alt, ctrl, win, or default.
        #[arg(long)]
        mac_right_command_key: Option<String>,
        /// <name>=<value>: a setting of a program built on this core.
        #[arg(long = "setting")]
        settings: Vec<String>,
        /// A game's render resolution, as <exe>=<percent of the display's>: 100
        /// for every pixel even if the game does not declare its DPI, 75, 67 or
        /// 50 in borderless and windowed modes, or default.
        #[arg(long)]
        game_render_scale: Option<String>,
        /// The display one game sees while it runs: <EXE>=<native|WIDTHxHEIGHT>,
        /// or <EXE>=default for the environment's own limit.
        #[arg(long)]
        game_display_limit: Option<String>,
        /// Reject a stale display edit while the current settings are locked.
        #[arg(long)]
        display_guard: Option<String>,
        /// Reject a per-program change if its executable name is shared.
        #[arg(long)]
        expected_program_name: Option<String>,
        /// A game's D3D11 frame queue depth as <exe>=<1|2>. Takes effect on restart.
        #[arg(long)]
        game_d3d11_frame_latency: Option<String>,
        /// Send a fullscreen game's picture straight to the display (Direct3D 10
        /// and 11 in exclusive full screen): on, off, or default for no choice.
        /// A running game follows at once.
        #[arg(long)]
        low_latency_fullscreen: Option<String>,
        /// One game's own choice: <EXE>=<on|off|default>.
        #[arg(long)]
        game_low_latency_fullscreen: Option<String>,
        /// How one game's picture is enlarged (OpenGL, GDI, DirectDraw, Direct3D 7
        /// and older): <EXE>=<smooth|sharp|integer|default>. For its next start.
        #[arg(long)]
        game_picture_scaling: Option<String>,
        /// <EXE>=on|off|reset|default|0..360 (default inherits the environment FPS cap).
        #[arg(long)]
        game_performance: Option<String>,
        /// Maximum resolution of the Wine session's primary monitor, or native.
        #[arg(long)]
        display_resolution_limit: Option<String>,
        /// Comma-separated additional game menu sizes. Empty clears the list.
        #[arg(long)]
        display_modes: Option<String>,
        #[arg(long)]
        metalfx_upscaling: Option<bool>,
        #[arg(long, action = clap::ArgAction::Set)]
        metalfx_temporal: Option<bool>,
        #[arg(long)]
        metalfx_sharpening: Option<String>,
        /// MetalFX spatial upscaling's scale: 1.25, 1.5, 1.75 or 2.0. Reaches a
        /// running ARM64 game at once when it started with MetalFX on.
        #[arg(long)]
        metalfx_scale: Option<String>,
        /// How much of the prepared shader pack to load at game start: `all`,
        /// `first` (the slowest pipelines only), or a whole number of MiB.
        #[arg(long)]
        shader_memory_limit: Option<String>,
        /// Graphics memory games are told of: `less`, `auto`, `more` or whole GB (`12gb`).
        #[arg(long)]
        graphics_memory: Option<String>,
        #[arg(long)]
        mouselook_enabled: Option<bool>,
        /// Lock the Mac's pointer for every game, not only an old one shown fullscreen.
        #[arg(long)]
        mouselook_always: Option<bool>,
        #[arg(long)]
        korean_account_support: Option<bool>,
        #[arg(long)]
        proxy_auto_detect: Option<bool>,
        /// Use the Visual C++ runtime a program ships instead of the engine's.
        #[arg(long)]
        app_vcruntime: Option<bool>,
        /// Processor cores shown to Windows programs: actual or same
        #[arg(long)]
        cpu_cores: Option<String>,
        /// Processor speed told to Windows programs: actual or counter
        #[arg(long)]
        cpu_clock: Option<String>,
        #[arg(long)]
        cjk_font_replacements: Option<bool>,
        /// Open SDL game controllers with the bundled community mappings
        /// (winebus `Map Controllers`). Defaults to true.
        #[arg(long)]
        map_controllers: Option<bool>,
        /// The controller is a mouse in the launcher's own windows; its games keep the controller.
        #[arg(long)]
        launcher_controller_mouse: Option<bool>,
        /// How PlayStation and Nintendo controllers appear to games: xbox or native.
        #[arg(long)]
        controller_identity: Option<String>,
        #[arg(long)]
        sync_mode: Option<String>,
        #[arg(long)]
        wow64fex_enabled: Option<bool>,
        #[arg(long)]
        fex_tso_mode: Option<String>,
        #[arg(long)]
        avx_enabled: Option<bool>,
        #[arg(long)]
        windows_version: Option<String>,
        #[arg(long)]
        prefix_path_override: Option<String>,
        #[arg(long)]
        custom_env_json: Option<String>,
        #[arg(long)]
        classic_aspect_ratio: Option<String>,
        #[arg(long)]
        classic_window_mode: Option<String>,
        /// Frame-rate limit for every game of the environment: 0 (the game's own pace), up to 360, or 1000 (none, and no wait for the display).
        #[arg(long)]
        max_frame_rate: Option<u32>,
        /// Frame generation (ARM64 engine): 0 (off), 1 (auto: fill the display's refresh), or 2, 3 or 4 frames shown per rendered frame.
        #[arg(long)]
        frame_generation: Option<u32>,
        /// The in-game stats overlay at game start (ARM64 engine): hidden, summary or full.
        #[arg(long)]
        stats_overlay: Option<String>,
        /// The Mac shortcut that cycles the stats overlay, e.g. control+option+o.
        #[arg(long)]
        stats_overlay_shortcut: Option<String>,
        /// Where the stats overlay sits: top-left, top-right, bottom-left or bottom-right.
        #[arg(long)]
        stats_overlay_position: Option<String>,
        /// The stats overlay's size: small, medium or large.
        #[arg(long)]
        stats_overlay_size: Option<String>,
        /// The stats overlay's background opacity, 30-100 in steps of 10.
        #[arg(long)]
        stats_overlay_background: Option<u8>,
        /// Mac readings selected in the stats overlay (ten bits).
        #[arg(long)]
        stats_overlay_mac_readings: Option<u16>,
        /// The stats overlay's rows, comma-separated: fps, graph, times, metalfx, framegen, load, engine.
        #[arg(long)]
        stats_overlay_items: Option<String>,
        /// Change only these overlay rows, for example fps=on,load=off.
        #[arg(long)]
        stats_overlay_item_changes: Option<String>,
        /// Allow the last visible row to be switched off.
        #[arg(long, requires = "stats_overlay_item_changes")]
        stats_overlay_allow_empty: bool,
        /// cnc-ddraw for old DirectDraw games: auto (recommended), on, or off.
        #[arg(long)]
        ddraw_wrapper: Option<String>,
        /// Screen filter for old DirectDraw games: sharp (recommended), smooth, fsr, xbr, or crt.
        #[arg(long)]
        classic_screen_filter: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Mount a host folder or external SSD as a Windows drive letter (D:..Y:) inside the container.
    DriveAdd {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        letter: String,
        #[arg(long)]
        host_path: String,
        #[arg(long)]
        label: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Remove a mounted Windows drive letter from the container.
    DriveRemove {
        instance_id: String,
        #[arg(long)]
        expected_path_digest: Option<String>,
        #[arg(long)]
        expected_created_at: Option<String>,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        letter: String,
        #[arg(long)]
        json: bool,
    },
    /// Register installed games from Steam, Epic, Battle.net, HoYoPlay, STOVE, GOG, EA, PURPLE and Nexon Plug.
    ScanGames {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        /// Change whether the installation recipe may read other drives, then scan.
        #[arg(long)]
        drives: Option<bool>,
        #[arg(long)]
        json: bool,
    },
    /// Hand a URI (e.g. a launcher's `battlenet://` sign-in return) to the
    /// Windows environment that registered its scheme, if it is running.
    OpenUri {
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        uri: String,
        /// Restrict delivery to this running installation.
        #[arg(long, requires = "created_at")]
        instance_id: Option<String>,
        #[arg(long, requires = "instance_id")]
        created_at: Option<String>,
        #[arg(long)]
        runner: Option<PathBuf>,
        #[arg(long)]
        runtime_dir: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// The `scheme:` links the apps of every environment registered (Windows
    /// link handlers), with the environments that take each
    UriSchemes {
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Inspect a running environment or act on a reviewed Windows task.
    Tasks {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        runner: Option<PathBuf>,
        #[arg(long)]
        runtime_dir: Option<PathBuf>,
        #[arg(long)]
        operation: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// List windows and tray icons without starting the environment.
    Windows {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        runner: Option<PathBuf>,
        #[arg(long)]
        runtime_dir: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Act on `window:<hwnd>` with focus, recover, minimize, maximize, restore,
    /// show, close, zoom-100, zoom-150 or zoom-200, or click `tray:<owner>:<id>`
    /// with left, right or double.
    WindowAct {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        target: String,
        #[arg(long)]
        action: String,
        /// For windows, the listed pid, exe, class and session_revision as JSON.
        #[arg(long)]
        window_guard: Option<String>,
        #[arg(long)]
        runner: Option<PathBuf>,
        #[arg(long)]
        runtime_dir: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Size of the container's shader caches (DXMT shaders and pipelines,
    /// DXVK state), or with --clear, empty them. Refused while it runs.
    ShaderCache {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        clear: bool,
        #[arg(long)]
        json: bool,
    },
    /// How the container's last 3D Metal session ended: stopped by the user,
    /// exited normally, crashed, or closed right after starting.
    LastExit {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Add a Windows program (.exe) to the container's list without running it.
    AddProgram {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        /// The .exe on the host; a file inside the prefix is stored as a C: path.
        #[arg(long)]
        path: PathBuf,
        /// `--path` is the Windows path of a program an install record lists
        /// (`scan-games`' `installed_programs`); it is checked against them.
        #[arg(long)]
        installed: bool,
        #[arg(long)]
        label: Option<String>,
        #[arg(long = "arg", allow_hyphen_values = true)]
        args: Vec<String>,
        #[arg(long)]
        json: bool,
    },
    /// Remove a program shortcut without removing the executable or prefix.
    RemoveProgram {
        instance_id: String,
        #[arg(long)]
        override_guard: Option<String>,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        registration_id: String,
        #[arg(long)]
        json: bool,
    },
    /// Check that a program can take the action lock after an interrupted edit.
    CheckActionLock {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
    },
    /// Review installation defaults or restore saved program settings.
    GameRecipe {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        registration_id: String,
        #[arg(long)]
        request: String,
        #[arg(long)]
        json: bool,
    },
    /// Configure per-game overrides (renderer, launch URI, direct .exe mode, launch args) inside a container.
    GameOverride {
        instance_id: String,
        #[arg(long)]
        override_guard: Option<String>,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        registration_id: String,
        #[arg(long)]
        graphics_backend: Option<String>,
        #[arg(long)]
        launch_uri: Option<String>,
        #[arg(long)]
        store_app_id: Option<String>,
        #[arg(long)]
        prefer_direct_exe: Option<bool>,
        /// Graphics memory this game is told of: `less`, `auto`, `more`, whole
        /// GB (`12gb`), or `default` for the environment's.
        #[arg(long)]
        graphics_memory: Option<String>,
        #[arg(long = "arg", allow_hyphen_values = true)]
        args: Option<Vec<String>>,
        /// Remove the game's launch arguments (`--arg` can only add them).
        #[arg(long, conflicts_with = "args")]
        clear_args: bool,
        #[arg(long)]
        env_overrides_json: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Community recommendations (pinned highball-db snapshot) for every Steam
    /// game registered in a container, keyed by registration id. Read-only.
    CommunityRecommendations {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Look up the community recommendation for one Steam app id. Read-only.
    CommunityLookup {
        #[arg(long)]
        steam_appid: String,
        #[arg(long)]
        json: bool,
    },
    /// Inspect a PE executable or game folder and return recommended engine & graphics backend.
    InspectPe {
        path: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Launch a container or specific game registration via the macOS 3D Metal engine.
    LaunchMetal {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        registration_id: Option<String>,
        #[arg(long)]
        utility: Option<String>,
        #[arg(long)]
        runner: Option<PathBuf>,
        #[arg(long)]
        runtime_dir: Option<PathBuf>,
        #[arg(long = "utility-arg", allow_hyphen_values = true)]
        utility_args: Vec<String>,
        #[arg(long = "open-document")]
        documents: Vec<PathBuf>,
        #[arg(long = "program-arg", allow_hyphen_values = true)]
        program_args: Vec<String>,
        /// Override Game Mode for this new runner only.
        #[arg(long, action = clap::ArgAction::Set)]
        game_mode: Option<bool>,
        #[arg(long)]
        lifecycle_guard: Option<String>,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        json: bool,
    },
    /// Stop the running session of a macOS Metal container (or "all").
    StopMetal {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        runtime_dir: Option<PathBuf>,
        /// For quitting the app: also tells whether there was no session to
        /// stop.
        #[arg(long)]
        allow_absent_owner: bool,
        #[arg(long)]
        lifecycle_guard: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// List detected external drives (/Volumes/*) and persisted custom drives with Wine drive letters (E:..H:).
    ExternalDrives {
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Connect a macOS external volume or folder as a Wine drive letter (E:..H:) across all active prefixes.
    ConnectExternalDrive {
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        host_path: String,
        #[arg(long)]
        drive_letter: Option<String>,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Disconnect a previously connected external drive and remove its Wine drive letter symlink.
    DisconnectExternalDrive {
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        id: Option<String>,
        #[arg(long)]
        host_path: Option<String>,
        #[arg(long)]
        drive_letter: Option<String>,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Subcommand)]
enum PrivateRepairCommand {
    /// Print a reviewable plan. The trusted record must be a receipt of a
    /// session that ended cleanly.
    Plan {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        expected_prefix_dev: u64,
        #[arg(long)]
        expected_prefix_ino: u64,
        #[arg(long)]
        expected_uid: u32,
        #[arg(long)]
        trusted_record: PathBuf,
        #[arg(long)]
        trusted_record_sha256: String,
    },
    /// Apply the exact reviewed plan, or recover its incomplete transaction.
    Apply {
        #[arg(long)]
        plan: PathBuf,
        #[arg(long)]
        plan_sha256: String,
        #[arg(long)]
        rollback: bool,
    },
}

#[derive(Debug, Args)]
struct MetricsCommand {
    #[command(subcommand)]
    command: MetricsSubcommand,
}

#[derive(Debug, Subcommand)]
enum MetricsSubcommand {
    /// Collect a one-shot metrics report: disk use and Exevery's processes.
    Report {
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Measure Exevery's known storage locations by filesystem.
    StorageLocations {
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        runtime_cache_dir: PathBuf,
        #[arg(long)]
        app_bundle: Option<PathBuf>,
        /// A mounted filesystem and its backing image, paired by the macOS shell.
        #[arg(long, num_args = 2, value_names = ["MOUNT", "IMAGE"])]
        image_mount: Vec<PathBuf>,
        #[arg(long)]
        refresh: bool,
    },
    /// Remove the `._` files macOS leaves beside games on exFAT and FAT drives
    /// that hold nothing but its provenance mark. For the background, after an
    /// app or an install has ended: it does nothing while one runs, stops when
    /// one starts, and goes through a folder once per session. Always JSON.
    RemoveCompanionFiles {
        #[arg(long)]
        data_dir: PathBuf,
    },
    /// Read or write the user-facing disk quota stored in settings.json.
    /// `--set-gb` writes; without it the current value is reported.
    Quota {
        #[arg(long)]
        data_dir: PathBuf,
        /// New quota in GB. `0` disables the quota.
        #[arg(long)]
        set_gb: Option<u64>,
        #[arg(long)]
        json: bool,
    },
    /// Read the current settings.json (share_dir, quota). Always JSON.
    SettingsGet {
        #[arg(long)]
        data_dir: PathBuf,
    },
    /// Write the user-chosen global shared folder. An empty `--value` clears it
    /// (falls back to `EXEVERY_SHARE_DIR`, then the default folder).
    SettingsSetShareDir {
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        value: String,
    },
}

#[derive(Debug, Args)]
struct DotnetCommand {
    #[command(subcommand)]
    command: DotnetSubcommand,
}

#[derive(Debug, Subcommand)]
enum DotnetSubcommand {
    /// Whether it is on, the downloads and the base prefix (and whether an
    /// app's prefix has it, with --instance-id).
    Status {
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        instance_id: Option<String>,
    },
    /// Turn it on or off for new apps.
    Set {
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long, action = clap::ArgAction::Set)]
        enabled: bool,
    },
    /// Fetch the installers and build the base prefix for this runtime, or
    /// wait for a build that is already running.
    PrepareBase {
        #[arg(long)]
        data_dir: PathBuf,
        /// Do nothing unless the installers are already here.
        #[arg(long)]
        downloaded_only: bool,
        /// The download stops when this file appears, and goes on from there
        /// the next time.
        #[arg(long)]
        cancel_file: Option<PathBuf>,
    },
    /// Install it into an app's prefix (the app must not be running).
    Install {
        instance_id: String,
        #[arg(long, requires = "expected_prefix")]
        lifecycle_guard: Option<String>,
        #[arg(long, requires = "lifecycle_guard")]
        expected_prefix: Option<String>,
        #[arg(long)]
        data_dir: PathBuf,
    },
}

#[derive(Debug, Args)]
struct RedistCommand {
    #[command(subcommand)]
    command: RedistSubcommand,
}

#[derive(Debug, Subcommand)]
enum RedistSubcommand {
    /// Whether common runtimes are on and which are in the local cache. With
    /// `--instance-id`, also which packs that app needs and which of those
    /// the cache still lacks.
    Status {
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        instance_id: Option<String>,
    },
    /// Turn common runtimes on or off.
    Set {
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long, action = clap::ArgAction::Set)]
        enabled: bool,
    },
    /// Download anything missing from the cache: the common runtimes, plus
    /// the packs one app needs (`--instance-id`) or, without it, the packs
    /// any app's last launch found it needed. Does nothing when off.
    Ensure {
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        instance_id: Option<String>,
    },
    /// Add a Windows DLL the user supplies: one a real Windows carries that has
    /// no download, e.g. vb6ko.dll. Every app gets it at launch where Wine has
    /// no file by that name.
    AddUserFile {
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        file: PathBuf,
    },
    /// Remove a DLL the user added. Apps that already have it keep it.
    RemoveUserFile {
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        name: String,
        /// x86 or x64
        #[arg(long)]
        arch: String,
        /// Digest from the reviewed list of shared files.
        #[arg(long)]
        sha256: String,
    },
}

#[derive(Debug, Args)]
struct EnvCommand {
    #[command(subcommand)]
    command: EnvSubcommand,
}

#[derive(Debug, Subcommand)]
enum EnvSubcommand {
    /// List all envs known to this data dir, with overlay sizes.
    List {
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Show a single env's metadata.
    Show {
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// Create a new env. Refuses to overwrite existing ids.
    Create {
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        id: String,
        #[arg(long)]
        display_name: String,
        #[arg(long, default_value = "")]
        description: String,
        #[arg(long)]
        manifest_id: String,
        #[arg(long)]
        manifest_revision: String,
        #[arg(long, default_value = "fex")]
        translation_engine: String,
        /// Optional comma-separated free-form extras tags (e.g.
        /// "fonts:kr-noto,runtime:dotnet6"). Stored as a list on disk.
        #[arg(long, default_value = "")]
        extras: String,
        #[arg(long)]
        json: bool,
    },
    /// Delete an env. Refuses to delete the default env or any env
    /// still referenced by an installed instance.
    Delete {
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// Seed the curated default envs (idempotent). Useful on first-run.
    Init {
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        manifest_id: String,
        #[arg(long)]
        manifest_revision: String,
        #[arg(long, default_value = "fex")]
        translation_engine: String,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Args)]
struct ProfileCommand {
    #[command(subcommand)]
    command: ProfileSubcommand,
}

#[derive(Debug, Subcommand)]
enum ProfileSubcommand {
    Schema {
        #[arg(long)]
        json: bool,
    },
    Validate {
        profile_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// One action of a profile that has a recipe instead of scripts. The core
    /// runs itself with this, the way it runs a script.
    #[command(hide = true)]
    RunWorkflow {
        #[arg(long)]
        launcher: bool,
    },
    #[command(hide = true)]
    RunRecipe {
        action: String,
        recipe: PathBuf,
        #[arg(long)]
        slug: String,
    },
    ValidateLive {
        slug: String,
        #[arg(long)]
        profiles_dir: PathBuf,
        #[arg(long)]
        evidence_dir: PathBuf,
        #[arg(long)]
        instance_id: Option<String>,
        #[arg(long)]
        installer: Option<PathBuf>,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        json: bool,
    },
    List {
        #[command(flatten)]
        filters: CatalogFilterArgs,
        #[arg(long)]
        json: bool,
    },
    Search {
        query: String,
        #[command(flatten)]
        filters: CatalogFilterArgs,
        #[arg(long)]
        json: bool,
    },
    Show {
        slug: String,
        #[arg(long)]
        profiles_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Args)]
struct CatalogCommand {
    #[command(subcommand)]
    command: CatalogSubcommand,
}

#[derive(Debug, Args)]
struct OnboardingCommand {
    #[command(subcommand)]
    command: OnboardingSubcommand,
}

#[derive(Debug, Subcommand)]
enum OnboardingSubcommand {
    /// Stage the official Windows installer for a launcher from the catalogue.
    DownloadLauncher {
        launcher_id: String,
        /// Read one reviewed URL from stdin. Without it, only describe the source.
        #[arg(long)]
        approved_stdin: bool,
        #[arg(long)]
        output_dir: PathBuf,
    },
    Init {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        primary_asset: PathBuf,
        /// Registered library for the new Windows environment.
        #[arg(long)]
        prefix_library: Option<String>,
        #[arg(long)]
        folder_executable: Option<String>,
        #[arg(long)]
        display_name: Option<String>,
        #[arg(long)]
        engine_backend: Option<String>,
        /// Keep known folders (including media) inside a new dedicated instance prefix.
        #[arg(long)]
        private_known_folders: bool,
        /// The program is a game launcher.
        #[arg(long)]
        game_launcher: bool,
        #[arg(long)]
        json: bool,
    },
    Plan {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long, value_enum)]
        mode: Option<OnboardingInstallModeArg>,
        #[arg(long = "installer-arg")]
        installer_arguments: Vec<String>,
        #[arg(long)]
        launcher_recipe: Option<PathBuf>,
        #[arg(long)]
        installation_flow: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    DispatchInstall {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        retry: bool,
        #[arg(long)]
        ndjson: bool,
    },
    FinishInstall {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
    },
    Show {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    Register {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        registration_id: Option<String>,
        #[arg(long)]
        label: Option<String>,
        #[arg(long)]
        path: Option<String>,
        #[arg(long = "arg", allow_hyphen_values = true)]
        registration_arguments: Vec<String>,
        #[arg(long, value_enum)]
        source: Option<RegistrationSourceArg>,
        #[arg(long, value_enum)]
        confidence: Option<RegistrationConfidenceArg>,
        #[arg(long)]
        primary_registration_id: Option<String>,
        #[arg(long)]
        stdin_json: bool,
        #[arg(long)]
        json: bool,
    },
    RecordVerification {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long, value_enum)]
        verdict: VerificationVerdictArg,
        #[arg(long)]
        summary: String,
        #[arg(long)]
        json: bool,
    },
    /// Record that an install which runs without `dispatch-install` (quick
    /// launch of a portable folder) has started: advances plan_ready to
    /// install_running_* without running an install script.
    MarkInstallRunning {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Record the result of such an install; see `mark-install-running`.
    MarkInstallResult {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        ok: bool,
        #[arg(long, default_value = "")]
        message: String,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum OnboardingInstallModeArg {
    Automatic,
    SemiAutomatic,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum RegistrationSourceArg {
    ProfileHint,
    PresetHint,
    AutoDiscovered,
    UserSelected,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum RegistrationConfidenceArg {
    High,
    Medium,
    UserConfirmed,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum VerificationVerdictArg {
    Passed,
    Failed,
}

#[derive(Debug, Subcommand)]
enum CatalogSubcommand {
    List {
        #[command(flatten)]
        filters: CatalogFilterArgs,
        #[arg(long)]
        json: bool,
    },
    Search {
        query: String,
        #[command(flatten)]
        filters: CatalogFilterArgs,
        #[arg(long)]
        json: bool,
    },
    Show {
        slug: String,
        #[arg(long)]
        profiles_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Clone, Args)]
struct CatalogFilterArgs {
    #[arg(long)]
    profiles_dir: PathBuf,
    #[arg(long)]
    category: Option<String>,
    #[arg(long)]
    support_level: Option<String>,
    #[arg(long)]
    risk_level: Option<String>,
    #[arg(long)]
    verified_only: bool,
}

#[derive(Debug, Args)]
struct AppCommand {
    #[command(subcommand)]
    command: AppSubcommand,
}

#[derive(Debug, Subcommand)]
enum AppSubcommand {
    Install {
        profile_slug: String,
        #[arg(long)]
        profiles_dir: PathBuf,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        instance_id: Option<String>,
        #[arg(long)]
        installer: Option<PathBuf>,
        /// Registered library for the new Windows environment.
        #[arg(long)]
        prefix_library: Option<String>,
        /// Host Wine engine: only `arm64-fex` is accepted (the default).
        #[arg(long)]
        host_engine: Option<String>,
        /// Env the new instance is bound to, such as `kr-default` or one the
        /// user created. Defaults to `default`.
        #[arg(long)]
        env_id: Option<String>,
        #[arg(long)]
        ndjson: bool,
    },
    List {
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    Show {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    Clone {
        source_instance_id: String,
        #[arg(long)]
        target_instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    Run {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        ndjson: bool,
    },
    Verify {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        ndjson: bool,
    },
    Repair {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        ndjson: bool,
    },
    Cleanup {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        ndjson: bool,
    },
    Reinstall {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        /// Optional current profile catalog used to refresh the locked profile snapshot before reinstall.
        /// Omit to reinstall against the instance's existing locked profile.
        #[arg(long)]
        profiles_dir: Option<PathBuf>,
        #[arg(long)]
        mode: ReinstallModeArg,
        /// Confirms this destructive reinstall was initiated by an explicit user action.
        /// Automatic retry/cleanup paths must not pass this flag.
        #[arg(long)]
        explicit_user_confirmed: bool,
        #[arg(long)]
        ndjson: bool,
    },
    Reset {
        instance_id: String,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        target: ResetTargetArg,
        #[arg(long)]
        ndjson: bool,
    },
    Uninstall {
        instance_id: String,
        #[arg(long, conflicts_with = "lifecycle_guard")]
        expect_unrecorded: bool,
        #[arg(long)]
        lifecycle_guard: Option<String>,
        #[arg(long)]
        data_dir: PathBuf,
        /// Optional runtime share directory whose staged copy of the instance
        /// is removed as well.
        #[arg(long)]
        runtime_share_dir: Option<PathBuf>,
        #[arg(long)]
        mode: UninstallModeArg,
        /// Confirms this destructive uninstall/delete was initiated by an explicit user action.
        /// Automatic retry/cleanup paths must not pass this flag.
        #[arg(long)]
        explicit_user_confirmed: bool,
        #[arg(long)]
        ndjson: bool,
    },
    /// Set or clear the per-instance shared folder override.
    /// `--value ""` clears the override.
    SetShareDir {
        instance_id: String,
        #[arg(long, requires = "expected_override")]
        expected_created_at: Option<String>,
        #[arg(long, requires = "expected_created_at")]
        expected_override: Option<String>,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        value: String,
    },
}

#[derive(Debug, Args)]
struct RuntimeCommand {
    #[command(subcommand)]
    command: RuntimeSubcommand,
}

#[derive(Debug, Subcommand)]
enum RuntimeSubcommand {
    CacheStatus {
        #[arg(long)]
        manifest: PathBuf,
        #[arg(long)]
        cache_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    CachePrune {
        #[arg(long)]
        manifest: PathBuf,
        #[arg(long)]
        cache_dir: PathBuf,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        json: bool,
    },
    Prepare {
        #[arg(long)]
        manifest: PathBuf,
        #[arg(long)]
        cache_dir: PathBuf,
        #[arg(long)]
        source_dir: Option<PathBuf>,
        #[arg(long)]
        source_url_base: Option<String>,
        #[arg(long)]
        force: bool,
        /// The download stops when this file appears, and goes on from there
        /// the next time.
        #[arg(long)]
        cancel_file: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Verify the host-metal runtime bundle file by file against its
    /// `wine/runtime.json`, stamp it, and point `current` at it. Retired
    /// revisions cannot be activated; `current` is untouched on any failure.
    HostMetalActivate {
        /// Runtime cache root holding `exevery-macos-arm64-fex-wine-v1/`.
        #[arg(long)]
        cache_dir: PathBuf,
        /// The runtime line: `exevery-macos-arm64-fex-wine-v1`, the only one
        /// (and the default).
        #[arg(long)]
        runtime_id: Option<String>,
        /// Defaults to the line's one running revision.
        #[arg(long)]
        revision: Option<String>,
        /// Verify only: write no stamp and leave `current` as it is.
        #[arg(long)]
        check_only: bool,
        #[arg(long)]
        json: bool,
    },
    /// List the files an install downloads, with their addresses, and take one
    /// the user fetched themselves.
    Files {
        #[arg(long)]
        manifest: PathBuf,
        #[arg(long)]
        cache_dir: PathBuf,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        add: Option<PathBuf>,
    },
    /// Report which host-metal runtime a launch from this data dir would use,
    /// or why there is none. Reads only.
    HostMetalSelect {
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Clone, ValueEnum)]
pub enum ReinstallModeArg {
    KeepData,
    CleanPrefix,
    CleanEverything,
}

#[derive(Debug, Clone, ValueEnum)]
pub enum ResetTargetArg {
    Prefix,
    Settings,
    RuntimeCache,
    Logs,
}

#[derive(Debug, Clone, ValueEnum)]
pub enum UninstallModeArg {
    RemoveEntry,
    RemovePrefix,
    RemoveEverything,
}

fn catalog_filters(args: CatalogFilterArgs, query: Option<String>) -> catalog::CatalogFilters {
    catalog::CatalogFilters {
        query,
        category: args.category,
        support_level: args.support_level,
        risk_level: args.risk_level,
        verified_only: args.verified_only,
    }
}

pub fn dispatch<E: ExtraCommands>(cli: Cli<E>) -> Result<()> {
    match cli.command {
        TopCommand::LauncherView {
            data_dir,
            instance_id,
        } => instance::write_json(&crate::launcher_updates::view(&data_dir, &instance_id)?),
        TopCommand::Profile(profile_cmd) => match profile_cmd.command {
            ProfileSubcommand::Schema { .. } => profile::cmd_schema(),
            ProfileSubcommand::Validate { profile_dir, .. } => profile::cmd_validate(&profile_dir),
            ProfileSubcommand::RunWorkflow { launcher } => crate::installation_flow::run(launcher),
            ProfileSubcommand::RunRecipe {
                action,
                recipe,
                slug,
            } => std::process::exit(crate::install_recipe::cmd_run(&action, &recipe, &slug)?),
            ProfileSubcommand::ValidateLive {
                slug,
                profiles_dir,
                evidence_dir,
                instance_id,
                installer,
                dry_run,
                ..
            } => validation::cmd_validate_live(
                &profiles_dir,
                &slug,
                &evidence_dir,
                instance_id.as_deref(),
                installer.as_deref(),
                dry_run,
            ),
            ProfileSubcommand::List { filters, .. } => {
                let profiles_dir = filters.profiles_dir.clone();
                catalog::cmd_list_filtered(&profiles_dir, catalog_filters(filters, None))
            }
            ProfileSubcommand::Search { query, filters, .. } => {
                let profiles_dir = filters.profiles_dir.clone();
                catalog::cmd_search_filtered(&profiles_dir, catalog_filters(filters, Some(query)))
            }
            ProfileSubcommand::Show {
                slug, profiles_dir, ..
            } => catalog::cmd_show(&profiles_dir, &slug),
        },
        TopCommand::Catalog(catalog_cmd) => match catalog_cmd.command {
            CatalogSubcommand::List { filters, .. } => {
                let profiles_dir = filters.profiles_dir.clone();
                catalog::cmd_list_filtered(&profiles_dir, catalog_filters(filters, None))
            }
            CatalogSubcommand::Search { query, filters, .. } => {
                let profiles_dir = filters.profiles_dir.clone();
                catalog::cmd_search_filtered(&profiles_dir, catalog_filters(filters, Some(query)))
            }
            CatalogSubcommand::Show {
                slug, profiles_dir, ..
            } => catalog::cmd_show(&profiles_dir, &slug),
        },
        TopCommand::Onboarding(onboarding_cmd) => match onboarding_cmd.command {
            OnboardingSubcommand::DownloadLauncher {
                launcher_id,
                output_dir,
                approved_stdin,
            } => crate::launcher_download::download(&launcher_id, &output_dir, approved_stdin),
            OnboardingSubcommand::Init {
                instance_id,
                data_dir,
                primary_asset,
                folder_executable,
                display_name,
                engine_backend,
                private_known_folders,
                prefix_library,
                game_launcher,
                ..
            } => onboarding::cmd_init(
                &data_dir,
                &instance_id,
                display_name.as_deref(),
                &primary_asset,
                folder_executable.as_deref(),
                engine_backend.as_deref(),
                private_known_folders,
                game_launcher,
                prefix_library.as_deref(),
            ),
            OnboardingSubcommand::Plan {
                instance_id,
                data_dir,
                mode,
                installer_arguments,
                launcher_recipe,
                installation_flow,
                ..
            } => onboarding::cmd_plan(
                &data_dir,
                &instance_id,
                mode.map(Into::into),
                &installer_arguments,
                launcher_recipe.as_deref(),
                installation_flow.as_deref(),
            ),
            OnboardingSubcommand::DispatchInstall {
                instance_id,
                data_dir,
                retry,
                ..
            } => instance::cmd_onboarding_dispatch_install(&data_dir, &instance_id, retry),
            OnboardingSubcommand::FinishInstall {
                instance_id,
                data_dir,
            } => instance::cmd_onboarding_finish_install(&data_dir, &instance_id),
            OnboardingSubcommand::Show {
                instance_id,
                data_dir,
                ..
            } => onboarding::cmd_show(&data_dir, &instance_id),
            OnboardingSubcommand::Register {
                instance_id,
                data_dir,
                registration_id,
                label,
                path,
                registration_arguments,
                source,
                confidence,
                primary_registration_id,
                stdin_json,
                ..
            } => onboarding::cmd_register(
                &data_dir,
                &instance_id,
                onboarding::RegisterCommandInput {
                    registration_id,
                    label,
                    path,
                    registration_arguments,
                    source: source.map(Into::into),
                    confidence: confidence.map(Into::into),
                    primary_registration_id,
                    stdin_json,
                },
            ),
            OnboardingSubcommand::RecordVerification {
                instance_id,
                data_dir,
                verdict,
                summary,
                ..
            } => onboarding::cmd_record_verification(
                &data_dir,
                &instance_id,
                verdict.into(),
                &summary,
            ),
            OnboardingSubcommand::MarkInstallRunning {
                instance_id,
                data_dir,
                ..
            } => instance::cmd_onboarding_mark_install_running(&data_dir, &instance_id),
            OnboardingSubcommand::MarkInstallResult {
                instance_id,
                data_dir,
                ok,
                message,
                ..
            } => {
                instance::cmd_onboarding_mark_install_result(&data_dir, &instance_id, ok, &message)
            }
        },
        TopCommand::App(app_cmd) => match app_cmd.command {
            AppSubcommand::Install {
                profile_slug,
                profiles_dir,
                data_dir,
                instance_id,
                installer,
                prefix_library,
                host_engine,
                env_id,
                ..
            } => instance::cmd_install(
                &profiles_dir,
                &data_dir,
                &profile_slug,
                instance_id.as_deref(),
                installer.as_deref(),
                env_id.as_deref(),
                host_engine.as_deref(),
                prefix_library.as_deref(),
            ),
            AppSubcommand::List { data_dir, .. } => instance::cmd_list(&data_dir),
            AppSubcommand::Show {
                instance_id,
                data_dir,
                ..
            } => instance::cmd_show(&data_dir, &instance_id),
            AppSubcommand::Clone {
                source_instance_id,
                target_instance_id,
                data_dir,
                ..
            } => instance::cmd_clone(&data_dir, &source_instance_id, &target_instance_id),
            AppSubcommand::Run {
                instance_id,
                data_dir,
                ..
            } => instance::cmd_run(&data_dir, &instance_id),
            AppSubcommand::Verify {
                instance_id,
                data_dir,
                ..
            } => instance::cmd_verify(&data_dir, &instance_id),
            AppSubcommand::Repair {
                instance_id,
                data_dir,
                ..
            } => instance::cmd_repair(&data_dir, &instance_id),
            AppSubcommand::Cleanup {
                instance_id,
                data_dir,
                ..
            } => instance::cmd_cleanup(&data_dir, &instance_id),
            AppSubcommand::Reinstall {
                instance_id,
                data_dir,
                profiles_dir,
                mode,
                explicit_user_confirmed,
                ..
            } => instance::cmd_reinstall(
                &data_dir,
                &instance_id,
                profiles_dir.as_deref(),
                mode.into(),
                explicit_user_confirmed,
            ),
            AppSubcommand::Reset {
                instance_id,
                data_dir,
                target,
                ..
            } => instance::cmd_reset(&data_dir, &instance_id, target.into()),
            AppSubcommand::Uninstall {
                instance_id,
                expect_unrecorded,
                lifecycle_guard,
                data_dir,
                runtime_share_dir,
                mode,
                explicit_user_confirmed,
                ..
            } => instance::cmd_uninstall(
                &data_dir,
                &instance_id,
                mode.into(),
                explicit_user_confirmed,
                runtime_share_dir.as_deref(),
                lifecycle_guard.as_deref(),
                expect_unrecorded,
            ),
            AppSubcommand::SetShareDir {
                instance_id,
                data_dir,
                value,
                expected_created_at,
                expected_override,
            } => instance::cmd_set_share_dir_override(
                &data_dir,
                &instance_id,
                &value,
                expected_created_at
                    .as_deref()
                    .zip(expected_override.as_deref()),
            ),
        },
        TopCommand::Container(container_cmd) => match container_cmd.command {
            ContainerSubcommand::CreateEnvironment {
                instance_id,
                data_dir,
                name,
                ..
            } => container::cmd_create_environment(&data_dir, &instance_id, &name),
            ContainerSubcommand::MovePrefix {
                instance_id,
                data_dir,
                directory,
                library,
            } => container::cmd_move_prefix(
                &data_dir,
                &instance_id,
                directory.as_deref(),
                library.as_deref(),
            ),
            ContainerSubcommand::ConfigGet {
                instance_id,
                data_dir,
                surface,
                ..
            } => {
                if surface {
                    container::cmd_container_surface(&data_dir, &instance_id)
                } else {
                    container::cmd_container_config_get(&data_dir, &instance_id)
                }
            }
            ContainerSubcommand::ConfigSet {
                instance_id,
                data_dir,
                engine_backend,
                host_engine,
                graphics_backend,
                game_mode_enabled,
                metal_hud_enabled,
                retina_mode,
                high_dpi,
                game_launcher,
                close_launcher_after,
                link_browser,
                mac_option_is_alt,
                mac_command_is_ctrl,
                mac_left_option_key,
                mac_right_option_key,
                mac_left_command_key,
                mac_right_command_key,
                settings,
                game_render_scale,
                game_display_limit,
                display_guard,
                expected_program_name,
                game_d3d11_frame_latency,
                low_latency_fullscreen,
                game_low_latency_fullscreen,
                game_picture_scaling,
                game_performance,
                display_resolution_limit,
                display_modes,
                metalfx_upscaling,
                metalfx_temporal,
                metalfx_sharpening,
                metalfx_scale,
                mouselook_enabled,
                mouselook_always,
                korean_account_support,
                proxy_auto_detect,
                app_vcruntime,
                cpu_cores,
                cpu_clock,
                cjk_font_replacements,
                map_controllers,
                launcher_controller_mouse,
                controller_identity,
                sync_mode,
                wow64fex_enabled,
                fex_tso_mode,
                avx_enabled,
                windows_version,
                prefix_path_override,
                custom_env_json,
                classic_aspect_ratio,
                classic_window_mode,
                max_frame_rate,
                frame_generation,
                stats_overlay,
                stats_overlay_shortcut,
                stats_overlay_position,
                stats_overlay_size,
                stats_overlay_background,
                stats_overlay_mac_readings,
                stats_overlay_items,
                stats_overlay_item_changes,
                stats_overlay_allow_empty,
                ddraw_wrapper,
                classic_screen_filter,
                shader_memory_limit,
                graphics_memory,
                ..
            } => container::cmd_container_config_set(
                &data_dir,
                &instance_id,
                container::ContainerConfigUpdate {
                    engine_backend,
                    host_engine,
                    graphics_backend,
                    game_mode_enabled,
                    metal_hud_enabled,
                    retina_mode,
                    high_dpi,
                    game_launcher,
                    close_launcher_after,
                    link_browser,
                    mac_option_is_alt,
                    mac_command_is_ctrl,
                    mac_left_option_key,
                    mac_right_option_key,
                    mac_left_command_key,
                    mac_right_command_key,
                    settings,
                    game_render_scale,
                    game_display_limit,
                    display_guard,
                    expected_program_name,
                    game_d3d11_frame_latency,
                    low_latency_fullscreen,
                    game_low_latency_fullscreen,
                    game_picture_scaling,
                    game_performance,
                    display_resolution_limit,
                    display_modes,
                    metalfx_upscaling,
                    metalfx_temporal,
                    metalfx_sharpening,
                    metalfx_scale,
                    mouselook_enabled,
                    mouselook_always,
                    korean_account_support,
                    proxy_auto_detect,
                    app_vcruntime,
                    cpu_cores,
                    cpu_clock,
                    cjk_font_replacements,
                    map_controllers,
                    launcher_controller_mouse,
                    controller_identity,
                    sync_mode,
                    wow64fex_enabled,
                    fex_tso_mode,
                    avx_enabled,
                    windows_version,
                    prefix_path_override,
                    custom_env_json,
                    classic_aspect_ratio,
                    classic_window_mode,
                    max_frame_rate,
                    frame_generation,
                    stats_overlay,
                    stats_overlay_shortcut,
                    stats_overlay_position,
                    stats_overlay_size,
                    stats_overlay_background,
                    stats_overlay_mac_readings,
                    stats_overlay_items,
                    stats_overlay_item_changes,
                    stats_overlay_allow_empty,
                    ddraw_wrapper,
                    classic_screen_filter,
                    shader_memory_limit,
                    graphics_memory,
                },
            ),
            ContainerSubcommand::DriveAdd {
                instance_id,
                data_dir,
                letter,
                host_path,
                label,
                ..
            } => container::cmd_container_drive_add(
                &data_dir,
                &instance_id,
                &letter,
                &host_path,
                label.as_deref(),
            ),
            ContainerSubcommand::DriveRemove {
                instance_id,
                data_dir,
                letter,
                expected_path_digest,
                expected_created_at,
                ..
            } => container::cmd_container_drive_remove(
                &data_dir,
                &instance_id,
                &letter,
                expected_path_digest.as_deref(),
                expected_created_at.as_deref(),
            ),
            ContainerSubcommand::ScanGames {
                instance_id,
                data_dir,
                drives,
                ..
            } => container::cmd_container_scan_games(&data_dir, &instance_id, drives),
            ContainerSubcommand::OpenUri {
                instance_id,
                created_at,
                data_dir,
                uri,
                runner,
                runtime_dir,
                ..
            } => container::cmd_container_open_uri(
                instance_id.as_deref().zip(created_at.as_deref()),
                &data_dir,
                &uri,
                runner.as_deref(),
                runtime_dir.as_deref(),
            ),
            ContainerSubcommand::UriSchemes { data_dir, .. } => {
                container::cmd_container_uri_schemes(&data_dir)
            }
            ContainerSubcommand::Tasks {
                instance_id,
                data_dir,
                runner,
                runtime_dir,
                operation,
                ..
            } => container::cmd_container_tasks(
                &data_dir,
                &instance_id,
                operation.as_deref(),
                runner.as_deref(),
                runtime_dir.as_deref(),
            ),
            ContainerSubcommand::Windows {
                instance_id,
                data_dir,
                runner,
                runtime_dir,
                ..
            } => container::cmd_container_windows(
                &data_dir,
                &instance_id,
                runner.as_deref(),
                runtime_dir.as_deref(),
            ),
            ContainerSubcommand::WindowAct {
                instance_id,
                data_dir,
                target,
                action,
                window_guard,
                runner,
                runtime_dir,
                ..
            } => container::cmd_container_window_act(
                &data_dir,
                &instance_id,
                &target,
                &action,
                window_guard.as_deref(),
                runner.as_deref(),
                runtime_dir.as_deref(),
            ),
            ContainerSubcommand::ShaderCache {
                instance_id,
                data_dir,
                clear,
                ..
            } => container::cmd_container_shader_cache(&data_dir, &instance_id, clear),
            ContainerSubcommand::LastExit {
                instance_id,
                data_dir,
                ..
            } => container::cmd_container_last_exit(&data_dir, &instance_id),
            ContainerSubcommand::AddProgram {
                instance_id,
                data_dir,
                path,
                installed,
                label,
                args,
                ..
            } => container::cmd_container_add_program(
                &data_dir,
                &instance_id,
                &path,
                installed,
                label.as_deref(),
                &args,
            ),
            ContainerSubcommand::RemoveProgram {
                instance_id,
                data_dir,
                registration_id,
                override_guard,
                ..
            } => container::cmd_container_remove_program(
                &data_dir,
                &instance_id,
                &registration_id,
                override_guard.as_deref(),
            ),
            ContainerSubcommand::CheckActionLock {
                instance_id,
                data_dir,
            } => {
                instance::validate_instance_id_shape(&instance_id)?;
                let dir = instance::instance_dir(&data_dir, &instance_id);
                anyhow::ensure!(dir.symlink_metadata()?.is_dir(), "Invalid instance folder");
                let _lock = instance::InstanceActionLock::acquire(&dir, &instance_id)?;
                println!("{{\"ok\":true}}");
                Ok(())
            }
            ContainerSubcommand::GameRecipe {
                instance_id,
                data_dir,
                registration_id,
                request,
                ..
            } => container::game_recipe::cmd_game_recipe(
                &data_dir,
                &instance_id,
                &registration_id,
                &request,
            ),
            ContainerSubcommand::GameOverride {
                instance_id,
                override_guard,
                data_dir,
                registration_id,
                graphics_backend,
                launch_uri,
                store_app_id,
                prefer_direct_exe,
                graphics_memory,
                args,
                clear_args,
                env_overrides_json,
                ..
            } => container::cmd_container_game_override(
                &data_dir,
                &instance_id,
                &registration_id,
                graphics_backend.as_deref(),
                launch_uri.as_deref(),
                store_app_id.as_deref(),
                prefer_direct_exe,
                if clear_args { Some(Vec::new()) } else { args },
                env_overrides_json.as_deref(),
                graphics_memory.as_deref(),
                override_guard.as_deref(),
            ),
            ContainerSubcommand::CommunityRecommendations {
                instance_id,
                data_dir,
                ..
            } => crate::community_recs::cmd_container_community_recommendations(
                &data_dir,
                &instance_id,
            ),
            ContainerSubcommand::CommunityLookup { steam_appid, .. } => {
                crate::community_recs::cmd_community_lookup(&steam_appid)
            }
            ContainerSubcommand::InspectPe { path, .. } => {
                container::cmd_container_inspect_pe(&path)
            }
            ContainerSubcommand::LaunchMetal {
                instance_id,
                data_dir,
                registration_id,
                utility,
                utility_args,
                documents,
                program_args,
                game_mode,
                lifecycle_guard,
                runner,
                runtime_dir,
                dry_run,
                ..
            } => container::cmd_container_launch_with_documents(
                &data_dir,
                &instance_id,
                registration_id.as_deref(),
                utility.as_deref(),
                runner.as_deref(),
                runtime_dir.as_deref(),
                dry_run,
                &utility_args,
                lifecycle_guard.as_deref(),
                &documents,
                &program_args,
                game_mode,
            ),
            ContainerSubcommand::StopMetal {
                instance_id,
                data_dir,
                runtime_dir,
                allow_absent_owner,
                lifecycle_guard,
                ..
            } => container::cmd_container_stop_metal(
                &data_dir,
                &instance_id,
                runtime_dir.as_deref(),
                allow_absent_owner,
                lifecycle_guard.as_deref(),
            ),
            ContainerSubcommand::PrivatePrefixRepair { command } => {
                let value = match command {
                    PrivateRepairCommand::Plan {
                        instance_id,
                        data_dir,
                        expected_prefix_dev,
                        expected_prefix_ino,
                        expected_uid,
                        trusted_record,
                        trusted_record_sha256,
                    } => serde_json::to_value(crate::private_prefix_repair::plan(
                        data_dir,
                        instance_id,
                        expected_prefix_dev,
                        expected_prefix_ino,
                        expected_uid,
                        trusted_record,
                        trusted_record_sha256,
                    )?)?,
                    PrivateRepairCommand::Apply {
                        plan,
                        plan_sha256,
                        rollback,
                    } => crate::private_prefix_repair::apply(&plan, &plan_sha256, rollback)?,
                };
                println!("{}", serde_json::to_string_pretty(&value)?);
                Ok(())
            }
            ContainerSubcommand::ExternalDrives { data_dir, .. } => {
                let drives = container::list_external_drives_status(&data_dir);
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "ok": true,
                        "drives": drives,
                    }))?
                );
                Ok(())
            }
            ContainerSubcommand::ConnectExternalDrive {
                data_dir,
                host_path,
                drive_letter,
                name: _,
                ..
            } => {
                let drive = container::connect_external_drive(
                    &data_dir,
                    std::path::Path::new(&host_path),
                    drive_letter.as_deref(),
                )?;
                let drives = container::list_external_drives_status(&data_dir);
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "ok": true,
                        "connected_drive": drive,
                        "drives": drives,
                    }))?
                );
                Ok(())
            }
            ContainerSubcommand::DisconnectExternalDrive {
                data_dir,
                id,
                host_path,
                drive_letter,
                ..
            } => {
                let target = id
                    .as_deref()
                    .or(host_path.as_deref())
                    .or(drive_letter.as_deref())
                    .unwrap_or("");
                let drives = container::disconnect_external_drive(&data_dir, target)?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "ok": true,
                        "drives": drives,
                    }))?
                );
                Ok(())
            }
        },
        TopCommand::Runtime(runtime_cmd) => match runtime_cmd.command {
            RuntimeSubcommand::CacheStatus {
                manifest,
                cache_dir,
                ..
            } => runtime::cmd_cache_status(&manifest, &cache_dir),
            RuntimeSubcommand::CachePrune {
                manifest,
                cache_dir,
                dry_run,
                ..
            } => runtime::cmd_cache_prune(&manifest, &cache_dir, dry_run),
            RuntimeSubcommand::Prepare {
                manifest,
                cache_dir,
                source_dir,
                source_url_base,
                force,
                cancel_file,
                ..
            } => {
                crate::download::set_cancel_file(cancel_file);
                runtime::cmd_prepare(
                    &manifest,
                    &cache_dir,
                    source_dir.as_deref(),
                    source_url_base.as_deref(),
                    force,
                )
            }
            RuntimeSubcommand::HostMetalActivate {
                cache_dir,
                runtime_id,
                revision,
                check_only,
                ..
            } => {
                let line = match runtime_id.as_deref() {
                    None => crate::host_metal_policy::ARM64_FEX,
                    Some(id) => crate::host_metal_policy::RuntimeLine::for_id(id)
                        .ok_or_else(|| anyhow::anyhow!("unknown host-metal runtime id {id:?}"))?,
                };
                runtime::cmd_host_metal_activate(
                    &cache_dir,
                    runtime_id.as_deref(),
                    revision.as_deref().unwrap_or(line.revision),
                    check_only,
                )
            }
            RuntimeSubcommand::Files {
                manifest,
                cache_dir,
                data_dir,
                add,
            } => runtime::cmd_files(&manifest, &cache_dir, &data_dir, add.as_deref()),
            RuntimeSubcommand::HostMetalSelect { data_dir, .. } => {
                runtime::cmd_host_metal_select(&data_dir)
            }
        },
        TopCommand::Env(env_cmd) => match env_cmd.command {
            EnvSubcommand::List { data_dir, json } => env_cmd_list(&data_dir, json),
            EnvSubcommand::Show { data_dir, id, json } => env_cmd_show(&data_dir, &id, json),
            EnvSubcommand::Create {
                data_dir,
                id,
                display_name,
                description,
                manifest_id,
                manifest_revision,
                translation_engine,
                extras,
                json,
            } => env_cmd_create(
                &data_dir,
                env::CreateEnvRequest {
                    id,
                    display_name,
                    description,
                    runtime_lock: env::EnvRuntimeLock {
                        manifest_id,
                        manifest_revision,
                        translation_engine,
                    },
                    extras: parse_extras(&extras),
                },
                json,
            ),
            EnvSubcommand::Delete { data_dir, id, json } => env_cmd_delete(&data_dir, &id, json),
            EnvSubcommand::Init {
                data_dir,
                manifest_id,
                manifest_revision,
                translation_engine,
                json,
            } => env_cmd_init(
                &data_dir,
                &env::EnvRuntimeLock {
                    manifest_id,
                    manifest_revision,
                    translation_engine,
                },
                json,
            ),
        },
        TopCommand::Snapshot(s_cmd) => match s_cmd.command {
            SnapshotSubcommand::Create {
                instance,
                data_dir,
                reason,
                ..
            } => crate::snapshot::cmd_create(
                &data_dir,
                &instance,
                &reason,
                s_cmd.lifecycle_guard.as_deref(),
            ),
            SnapshotSubcommand::List {
                instance, data_dir, ..
            } => crate::snapshot::cmd_list(&data_dir, &instance),
            SnapshotSubcommand::Restore {
                instance,
                data_dir,
                snapshot,
                ..
            } => crate::snapshot::cmd_restore(
                &data_dir,
                &instance,
                &snapshot,
                s_cmd.lifecycle_guard.as_deref(),
            ),
            SnapshotSubcommand::Delete {
                instance,
                data_dir,
                snapshot,
                ..
            } => crate::snapshot::cmd_delete(
                &data_dir,
                &instance,
                &snapshot,
                s_cmd.lifecycle_guard.as_deref(),
            ),
        },
        TopCommand::Metrics(m_cmd) => match m_cmd.command {
            MetricsSubcommand::Report { data_dir, json } => metrics_cmd_report(&data_dir, json),
            MetricsSubcommand::StorageLocations {
                data_dir,
                runtime_cache_dir,
                app_bundle,
                image_mount,
                refresh,
            } => {
                let report = metrics::collect_storage_locations(
                    &data_dir,
                    &runtime_cache_dir,
                    app_bundle.as_deref(),
                    &image_mount,
                    refresh,
                );
                println!("{}", serde_json::to_string(&report)?);
                Ok(())
            }
            MetricsSubcommand::RemoveCompanionFiles { data_dir } => {
                crate::companion_files::run_in_background();
                let cleaned = crate::companion_files::clean(&data_dir)?;
                println!("{}", serde_json::to_string(&cleaned)?);
                Ok(())
            }
            MetricsSubcommand::Quota {
                data_dir,
                set_gb,
                json,
            } => metrics_cmd_quota(&data_dir, set_gb, json),
            MetricsSubcommand::SettingsGet { data_dir } => settings_cmd_get(&data_dir),
            MetricsSubcommand::SettingsSetShareDir { data_dir, value } => {
                settings_cmd_set_share_dir(&data_dir, &value)
            }
        },
        TopCommand::Dotnet(d_cmd) => {
            let data_dir = match &d_cmd.command {
                DotnetSubcommand::Status { data_dir, .. }
                | DotnetSubcommand::Set { data_dir, .. }
                | DotnetSubcommand::PrepareBase { data_dir, .. }
                | DotnetSubcommand::Install { data_dir, .. } => data_dir.clone(),
            };
            let mut instance_for_status: Option<String> = None;
            match d_cmd.command {
                DotnetSubcommand::Status { instance_id, .. } => instance_for_status = instance_id,
                DotnetSubcommand::Set { enabled, .. } => {
                    crate::dotnet::set_enabled(&data_dir, enabled)?
                }
                DotnetSubcommand::PrepareBase {
                    downloaded_only,
                    cancel_file,
                    ..
                } => {
                    crate::download::set_cancel_file(cancel_file);
                    let prepared = if !downloaded_only || crate::dotnet::downloads_ready(&data_dir)
                    {
                        crate::dotnet::wait_for_base(&data_dir, !downloaded_only)
                    } else {
                        Ok(())
                    };
                    crate::dotnet::remove_earlier_bases(&data_dir);
                    prepared?;
                }
                DotnetSubcommand::Install {
                    instance_id,
                    lifecycle_guard,
                    expected_prefix,
                    ..
                } => {
                    crate::dotnet::install_for_instance(
                        &data_dir,
                        &instance_id,
                        lifecycle_guard.as_deref(),
                        expected_prefix.as_deref(),
                    )?;
                    instance_for_status = Some(instance_id);
                }
            }
            let mut value = serde_json::to_value(crate::dotnet::status(&data_dir))?;
            if let Some(instance_id) = instance_for_status {
                let inst_dir = crate::instance::instance_dir(&data_dir, &instance_id);
                let installed = crate::instance::read_instance(&inst_dir)
                    .ok()
                    .and_then(|r| {
                        crate::container::resolve_container_prefix_dir(&inst_dir, &r).ok()
                    })
                    .is_some_and(|p| crate::dotnet::prefix_has_dotnet(&p));
                value["instance_id"] = serde_json::json!(instance_id);
                value["installed"] = serde_json::json!(installed);
            }
            println!("{value}");
            Ok(())
        }
        TopCommand::Redist(r_cmd) => match r_cmd.command {
            RedistSubcommand::Status {
                data_dir,
                instance_id,
            } => redist_cmd_status(&data_dir, instance_id.as_deref()),
            RedistSubcommand::Set { data_dir, enabled } => {
                crate::redist::set_enabled(&data_dir, enabled)?;
                redist_cmd_status(&data_dir, None)
            }
            RedistSubcommand::Ensure {
                data_dir,
                instance_id,
            } => redist_cmd_ensure(&data_dir, instance_id.as_deref()),
            RedistSubcommand::AddUserFile { data_dir, file } => {
                crate::redist::add_user_file(&data_dir, &file)?;
                redist_cmd_status(&data_dir, None)
            }
            RedistSubcommand::RemoveUserFile {
                data_dir,
                name,
                arch,
                sha256,
            } => {
                let arch = match arch.as_str() {
                    "x86" => crate::redist::Arch::X86,
                    "x64" => crate::redist::Arch::X64,
                    other => anyhow::bail!("unsupported_dll_architecture: {other}"),
                };
                crate::redist::remove_user_file(&data_dir, &name, arch, &sha256)?;
                redist_cmd_status(&data_dir, None)
            }
        },
        TopCommand::SupportBundle(cmd) => {
            let _ = cmd.json; // The output is always JSON.
            let mut opts = support_bundle::SupportBundleOptions::new(
                resolve_data_dir(cmd.data_dir),
                cmd.instance_id,
            );
            opts.user_home = std::env::var_os("HOME").map(PathBuf::from);
            opts.out = cmd.out;
            opts.app_version = cmd.app_version;
            support_bundle::cmd_support_bundle(opts)
        }
        TopCommand::Redact(cmd) => {
            let identity = match cmd.identity_json {
                Some(path) => {
                    let raw = std::fs::read_to_string(&path).map_err(|e| {
                        anyhow::anyhow!("cannot read --identity-json {}: {e}", path.display())
                    })?;
                    Some(
                        serde_json::from_str::<redaction::RedactionIdentity>(&raw).map_err(
                            |e| {
                                anyhow::anyhow!(
                                    "--identity-json {} is not an identity: {e}",
                                    path.display()
                                )
                            },
                        )?,
                    )
                }
                None => None,
            };
            redaction::cmd_redact_stdio(identity)
        }
        TopCommand::Edition => crate::edition::cmd_edition(),
        TopCommand::Extra(command) => command.run(),
    }
}

/// `explicit`, else `$EXEVERY_DATA_DIR`, else the app's folder in `~/Library/Application Support`.
pub fn resolve_data_dir(explicit: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = explicit {
        return dir;
    }
    if let Some(env_dir) = std::env::var_os("EXEVERY_DATA_DIR").filter(|s| !s.is_empty()) {
        return PathBuf::from(env_dir);
    }
    std::env::var_os("HOME")
        .filter(|s| !s.is_empty())
        .map(|home| crate::edition::app_folder(&PathBuf::from(home), ""))
        .unwrap_or_else(|| PathBuf::from(".exevery-data"))
}

fn redist_cmd_status(data_dir: &std::path::Path, instance_id: Option<&str>) -> Result<()> {
    let mut out = serde_json::json!({
        "ok": true,
        "enabled": crate::redist::enabled(data_dir),
        "packs": crate::redist::status(data_dir),
        "user_files": crate::redist::user_files(data_dir),
    });
    if let Some(id) = instance_id {
        let needed = crate::container::redist_packs_needed_by_instance(data_dir, id)?;
        let missing: Vec<&String> = needed
            .iter()
            .filter(|p| {
                crate::redist::pack(p).is_some_and(|p| !crate::redist::is_ready(data_dir, p))
            })
            .collect();
        out["instance_id"] = serde_json::json!(id);
        out["needed"] = serde_json::json!(needed);
        out["missing"] = serde_json::json!(missing);
    }
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}

/// Packs to fetch: the common runtimes, plus what one app needs or, without
/// one, what any app's last launch recorded.
fn redist_packs_to_ensure(
    data_dir: &std::path::Path,
    instance_id: Option<&str>,
) -> Result<Vec<&'static crate::redist::RedistPack>> {
    let mut ids: Vec<String> = crate::redist::COMMON_RUNTIMES
        .iter()
        .map(|p| p.pack_id.to_string())
        .collect();
    let wanted = match instance_id {
        Some(id) => crate::container::redist_packs_needed_by_instance(data_dir, id)?,
        None => {
            let mut all = Vec::new();
            for inst in std::fs::read_dir(data_dir.join("instances"))
                .into_iter()
                .flatten()
                .flatten()
            {
                for pack in crate::container::recorded_redist_packs(&inst.path()) {
                    if !all.contains(&pack) {
                        all.push(pack);
                    }
                }
            }
            all
        }
    };
    for id in wanted {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Ok(ids
        .iter()
        .filter_map(|id| crate::redist::pack(id))
        .collect())
}

fn redist_cmd_ensure(data_dir: &std::path::Path, instance_id: Option<&str>) -> Result<()> {
    let enabled = crate::redist::enabled(data_dir);
    let mut packs = Vec::new();
    let mut failures = Vec::new();
    if enabled {
        // One pack failing (a mirror down, a disk full) does not keep the
        // others from landing.
        for spec in redist_packs_to_ensure(data_dir, instance_id)? {
            match crate::redist::ensure(data_dir, spec) {
                Ok(outcome) => packs.push(serde_json::json!({
                    "pack_id": spec.pack_id,
                    "downloaded": outcome == crate::redist::EnsureOutcome::Downloaded,
                })),
                Err(err) => {
                    failures.push(format!("{}: {err:#}", spec.pack_id));
                    packs.push(serde_json::json!({
                        "pack_id": spec.pack_id,
                        "error": format!("{err:#}"),
                    }));
                }
            }
        }
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "ok": failures.is_empty(),
            "enabled": enabled,
            "packs": packs,
        }))?
    );
    if !failures.is_empty() {
        bail!("failed to fetch {}", failures.join("; "));
    }
    Ok(())
}

fn settings_cmd_get(data_dir: &std::path::Path) -> Result<()> {
    let settings = metrics::read_settings(data_dir)?;
    let share = container::resolve_shared_folder(data_dir, &settings.share_dir, None);
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "ok": true,
            "disk_quota_bytes": settings.disk_quota_bytes,
            "share_dir": settings.share_dir,
            "effective": share.path,
            "source": share.source,
            "fallback": data_dir.join("share"),
        }))?
    );
    Ok(())
}

fn settings_cmd_set_share_dir(data_dir: &std::path::Path, value: &str) -> Result<()> {
    container::validate_share_selection(value)?;
    let settings = metrics::update_settings(data_dir, |s| s.share_dir = value.trim().to_string())?;
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "ok": true,
            "share_dir": settings.share_dir,
        }))?
    );
    Ok(())
}

fn metrics_cmd_report(data_dir: &std::path::Path, json: bool) -> Result<()> {
    let report = metrics::collect_metrics(data_dir)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "Exevery disk: {:.2} GiB total ({} layers)",
            report.disk.total_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
            report.disk.layers.len()
        );
        if let Some(permille) = report.disk.quota_ratio_permille {
            println!(
                "  quota:   {:.1}% of {:.1} GiB",
                permille as f64 / 10.0,
                report.disk.quota_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
            );
        } else {
            println!("  quota:   (not set)");
        }
        for layer in &report.disk.layers {
            println!(
                "    {:<10} {:>6.2} MiB  {}",
                layer.label,
                layer.bytes as f64 / (1024.0 * 1024.0),
                layer.path
            );
        }
        if !report.disk.instances.is_empty() {
            println!("Installed apps (largest first):");
            for inst in &report.disk.instances {
                let mib = |b: u64| b as f64 / (1024.0 * 1024.0);
                println!(
                    "  {:<34} {:>8.1} MiB  (prefix {:.1} MiB, frees {:.1} MiB on uninstall)",
                    inst.instance_id,
                    mib(inst.bytes),
                    mib(inst.prefix_bytes),
                    mib(inst.reclaimable_bytes)
                );
            }
        }
        println!("Exevery processes:");
        for p in &report.processes.host_processes {
            println!(
                "  pid={} cmd={} rss={:.1} MiB cpu={:.1}%",
                p.pid,
                p.command,
                p.rss_bytes as f64 / (1024.0 * 1024.0),
                p.cpu_percent_x10 as f64 / 10.0
            );
        }
        for w in &report.warnings {
            println!("warning: {w}");
        }
    }
    Ok(())
}

fn metrics_cmd_quota(data_dir: &std::path::Path, set_gb: Option<u64>, json: bool) -> Result<()> {
    let settings = if let Some(gb) = set_gb {
        metrics::update_settings(data_dir, |s| {
            s.disk_quota_bytes = gb.saturating_mul(1024 * 1024 * 1024)
        })?
    } else {
        metrics::read_settings(data_dir)?
    };
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "ok": true,
                "disk_quota_bytes": settings.disk_quota_bytes,
                "disk_quota_gb": settings.disk_quota_bytes / (1024 * 1024 * 1024),
            }))?
        );
    } else if settings.disk_quota_bytes == 0 {
        println!("disk quota: (not set)");
    } else {
        println!(
            "disk quota: {} GB ({} bytes)",
            settings.disk_quota_bytes / (1024 * 1024 * 1024),
            settings.disk_quota_bytes
        );
    }
    Ok(())
}

fn parse_extras(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn env_cmd_list(data_dir: &std::path::Path, json: bool) -> Result<()> {
    let records = env::list_env_records(data_dir)?;
    let summaries: Vec<env::EnvSummary> = records
        .iter()
        .map(|r| env::summarize_env(data_dir, r))
        .collect::<Result<Vec<_>>>()?;
    if json {
        let body = serde_json::json!({
            "envs": summaries,
        });
        println!("{}", serde_json::to_string_pretty(&body)?);
    } else {
        if summaries.is_empty() {
            println!("(no envs — run `exevery-core env init` to seed defaults)");
        }
        for s in &summaries {
            println!(
                "{:<24} {:<24} overlay={:>9} bytes  runtime={}@{}",
                s.id,
                s.display_name,
                s.overlay_bytes,
                s.runtime_lock.manifest_id,
                s.runtime_lock.manifest_revision
            );
        }
    }
    Ok(())
}

fn env_cmd_show(data_dir: &std::path::Path, id: &str, json: bool) -> Result<()> {
    let record = env::read_env_record(data_dir, id)?;
    let summary = env::summarize_env(data_dir, &record)?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "record": record,
                "summary": summary,
            }))?
        );
    } else {
        println!("{:#?}", record);
        println!(
            "overlay path: {} ({} bytes)",
            summary.overlay_path, summary.overlay_bytes
        );
    }
    Ok(())
}

fn env_cmd_create(
    data_dir: &std::path::Path,
    request: env::CreateEnvRequest,
    json: bool,
) -> Result<()> {
    let record = env::create_env(data_dir, request)?;
    let summary = env::summarize_env(data_dir, &record)?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "ok": true,
                "record": record,
                "summary": summary,
            }))?
        );
    } else {
        println!("created env {} at {}", record.id, summary.overlay_path);
    }
    Ok(())
}

fn env_cmd_delete(data_dir: &std::path::Path, id: &str, json: bool) -> Result<()> {
    // Instance records are read directly, so the check matches the data dir as
    // it is now.
    let referencing = referencing_instances(data_dir, id)?;
    env::delete_env(data_dir, id, &referencing)?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "ok": true,
                "deleted": id,
            }))?
        );
    } else {
        println!("deleted env {id}");
    }
    Ok(())
}

fn env_cmd_init(data_dir: &std::path::Path, lock: &env::EnvRuntimeLock, json: bool) -> Result<()> {
    let created = env::ensure_seed_envs(data_dir, lock)?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "ok": true,
                "created": created.iter().map(|r| r.id.clone()).collect::<Vec<_>>(),
            }))?
        );
    } else {
        if created.is_empty() {
            println!("seed envs already present");
        } else {
            for r in &created {
                println!("seeded env {}", r.id);
            }
        }
    }
    Ok(())
}

/// The ids of the instances whose `instance.json` names this env.
fn referencing_instances(data_dir: &std::path::Path, env_id: &str) -> Result<Vec<String>> {
    let instances_dir = data_dir.join("instances");
    if !instances_dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut hits = Vec::new();
    for entry in std::fs::read_dir(&instances_dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let instance_json = entry.path().join("instance.json");
        if !instance_json.is_file() {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&instance_json) else {
            continue;
        };
        let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let id = parsed
            .get("env_id")
            .and_then(|v| v.as_str())
            .unwrap_or(env::DEFAULT_ENV_ID);
        if id == env_id {
            if let Some(name) = entry.file_name().to_str() {
                hits.push(name.to_string());
            }
        }
    }
    hits.sort();
    Ok(hits)
}

impl From<ReinstallModeArg> for instance::ReinstallMode {
    fn from(value: ReinstallModeArg) -> Self {
        match value {
            ReinstallModeArg::KeepData => instance::ReinstallMode::KeepData,
            ReinstallModeArg::CleanPrefix => instance::ReinstallMode::CleanPrefix,
            ReinstallModeArg::CleanEverything => instance::ReinstallMode::CleanEverything,
        }
    }
}

impl From<ResetTargetArg> for instance::ResetTarget {
    fn from(value: ResetTargetArg) -> Self {
        match value {
            ResetTargetArg::Prefix => instance::ResetTarget::Prefix,
            ResetTargetArg::Settings => instance::ResetTarget::Settings,
            ResetTargetArg::RuntimeCache => instance::ResetTarget::RuntimeCache,
            ResetTargetArg::Logs => instance::ResetTarget::Logs,
        }
    }
}

impl From<UninstallModeArg> for instance::UninstallMode {
    fn from(value: UninstallModeArg) -> Self {
        match value {
            UninstallModeArg::RemoveEntry => instance::UninstallMode::RemoveEntry,
            UninstallModeArg::RemovePrefix => instance::UninstallMode::RemovePrefix,
            UninstallModeArg::RemoveEverything => instance::UninstallMode::RemoveEverything,
        }
    }
}

impl From<OnboardingInstallModeArg> for onboarding::InstallMode {
    fn from(value: OnboardingInstallModeArg) -> Self {
        match value {
            OnboardingInstallModeArg::Automatic => onboarding::InstallMode::Automatic,
            OnboardingInstallModeArg::SemiAutomatic => onboarding::InstallMode::SemiAutomatic,
        }
    }
}

impl From<RegistrationSourceArg> for registration::RegistrationSource {
    fn from(value: RegistrationSourceArg) -> Self {
        match value {
            RegistrationSourceArg::ProfileHint => registration::RegistrationSource::ProfileHint,
            RegistrationSourceArg::PresetHint => registration::RegistrationSource::PresetHint,
            RegistrationSourceArg::AutoDiscovered => {
                registration::RegistrationSource::AutoDiscovered
            }
            RegistrationSourceArg::UserSelected => registration::RegistrationSource::UserSelected,
        }
    }
}

impl From<RegistrationConfidenceArg> for registration::RegistrationConfidence {
    fn from(value: RegistrationConfidenceArg) -> Self {
        match value {
            RegistrationConfidenceArg::High => registration::RegistrationConfidence::High,
            RegistrationConfidenceArg::Medium => registration::RegistrationConfidence::Medium,
            RegistrationConfidenceArg::UserConfirmed => {
                registration::RegistrationConfidence::UserConfirmed
            }
        }
    }
}

impl From<VerificationVerdictArg> for onboarding::VerificationVerdict {
    fn from(value: VerificationVerdictArg) -> Self {
        match value {
            VerificationVerdictArg::Passed => onboarding::VerificationVerdict::Passed,
            VerificationVerdictArg::Failed => onboarding::VerificationVerdict::Failed,
        }
    }
}
