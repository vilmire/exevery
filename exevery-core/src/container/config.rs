use super::*;

/// The engine backend, Wine drawing straight to Metal on the Mac itself. It is
/// the only one: every stored record reads as this
/// ([`deserialize_engine_backend`]).
pub const ENGINE_HOST_METAL_V1: &str = "host-metal-v1";
/// Values older versions wrote, refused by name when a caller asks for one.
const FORMER_ENGINE_BACKENDS: [&str; 2] = ["vm-guest-v2", "vm-guest-shared"];

/// How stored paths name an app's own folder, `<root><instance id>/…`, wherever
/// the data folder is on this Mac.
pub const STORED_INSTANCES_ROOT: &str = "/mnt/exevery/instances/";

/// `container_config.host_engine`: ARM64-native Wine + FEX, the only engine.
pub const HOST_ENGINE_ARM64_FEX: &str = "arm64-fex";

/// A `host_engine` value older versions wrote. A record with it reads as
/// [`HOST_ENGINE_ARM64_FEX`] ([`deserialize_host_engine`]); asking for it is
/// refused.
pub const FORMER_HOST_ENGINE: &str = "rosetta";

/// The engine's prefix directory in an instance. An older `prefix` directory
/// beside it is left untouched: it belongs to another engine, and prefixes are
/// not portable between engines.
pub const ARM64_FEX_PREFIX_DIR_NAME: &str = "prefix-arm64-fex";

pub(super) fn default_host_engine() -> String {
    HOST_ENGINE_ARM64_FEX.to_string()
}

/// Every stored `host_engine` reads as [`HOST_ENGINE_ARM64_FEX`], including
/// records of older versions with another value or none. Nothing on disk is
/// moved or deleted by this.
fn deserialize_host_engine<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let _stored = <Option<String> as Deserialize>::deserialize(deserializer)?;
    Ok(HOST_ENGINE_ARM64_FEX.to_string())
}

/// Refuse a `host_engine` a caller asks for unless it is
/// [`HOST_ENGINE_ARM64_FEX`].
pub fn validate_requested_host_engine(value: &str) -> anyhow::Result<()> {
    let value = value.trim();
    if value == HOST_ENGINE_ARM64_FEX {
        return Ok(());
    }
    if value == FORMER_HOST_ENGINE {
        anyhow::bail!(
            "host_engine {value:?} is an engine this version no longer has; every app runs on {HOST_ENGINE_ARM64_FEX}"
        );
    }
    anyhow::bail!("unsupported host_engine {value:?}; expected {HOST_ENGINE_ARM64_FEX}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GraphicsBackend {
    #[default]
    Auto,
    Dxmt,
    D3dmetal,
    Dxvk,
    D9vk,
    Wined3d,
}

impl GraphicsBackend {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" | "" => Ok(Self::Auto),
            "dxmt" => Ok(Self::Dxmt),
            "d3dmetal" | "gptk" => Ok(Self::D3dmetal),
            "dxvk" => Ok(Self::Dxvk),
            "d9vk" => Ok(Self::D9vk),
            "wined3d" | "opengl" => Ok(Self::Wined3d),
            other => bail!(
                "unsupported graphics_backend {other:?}; expected auto, dxmt, d3dmetal, dxvk, d9vk, or wined3d"
            ),
        }
    }

    /// Resolve `Auto` to the concrete default renderer (`Dxmt` on host-metal-v1).
    pub fn resolved(self) -> Self {
        match self {
            Self::Auto => Self::Dxmt,
            concrete => concrete,
        }
    }
}

/// `actual` is the Mac's fast and efficient cores as they are, `same` makes all
/// alike.
pub const CPU_CORES_CHOICES: [&str; 2] = ["actual", "same"];
/// `actual` is the processor's own clock, `counter` the rate of the time stamp
/// counter, for programs that time themselves by the clock.
pub const CPU_CLOCK_CHOICES: [&str; 2] = ["actual", "counter"];
/// What an app has while nothing is chosen.
pub(crate) const DEFAULT_CPU_CORES: &str = "actual";
pub(crate) const DEFAULT_CPU_CLOCK: &str = "actual";
const CPU_CORES_ENV: &str = "WINE_EXEVERY_CPU_CORES";
const CPU_CLOCK_ENV: &str = "WINE_EXEVERY_CPU_CLOCK";

/// What the environment's Wine session is told about the processor. Always
/// both, so that nothing inherited decides; the user's own environment entry of
/// the same name wins. A stored value this version does not know is the default.
pub(crate) fn processor_env(config: Option<&ContainerConfig>) -> [(&'static str, String); 2] {
    let value = |name: &str, stored: Option<&String>, choices: &[&str], default: &str| {
        config
            .and_then(|config| config.custom_env.get(name).cloned())
            .unwrap_or_else(|| {
                stored
                    .filter(|value| choices.contains(&value.as_str()))
                    .map_or(default, String::as_str)
                    .to_string()
            })
    };
    [
        (
            CPU_CORES_ENV,
            value(
                CPU_CORES_ENV,
                config.and_then(|config| config.cpu_cores.as_ref()),
                &CPU_CORES_CHOICES,
                DEFAULT_CPU_CORES,
            ),
        ),
        (
            CPU_CLOCK_ENV,
            value(
                CPU_CLOCK_ENV,
                config.and_then(|config| config.cpu_clock.as_ref()),
                &CPU_CLOCK_CHOICES,
                DEFAULT_CPU_CLOCK,
            ),
        ),
    ]
}

/// The `WINEMSYNC` / `WINEESYNC` pair for a sync mode. The wineserver and
/// every client in a prefix must agree: a client that asks for msync cannot
/// join a server started without it.
pub(crate) fn sync_mode_env(mode: SyncMode) -> [(&'static str, &'static str); 2] {
    match mode {
        SyncMode::Msync => [("WINEMSYNC", "1"), ("WINEESYNC", "0")],
        SyncMode::Esync => [("WINEMSYNC", "0"), ("WINEESYNC", "1")],
        SyncMode::None => [("WINEMSYNC", "0"), ("WINEESYNC", "0")],
    }
}

/// How much memory games are told the graphics card has.
///
/// It is what a game plans its textures for, not a limit it is held to. A Mac
/// has one pool for graphics and everything else, so the whole of it cannot be
/// promised: a game shown 12 GB of a 16 GB Mac can fill that on top of its
/// own memory, and the Mac restarts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(from = "String", into = "String")]
pub enum GraphicsMemory {
    /// A quarter of the Mac's memory.
    Less,
    /// Half of it, or all but 10 GB where that is more.
    #[default]
    Auto,
    /// Three quarters of it, the most Metal recommends.
    More,
    /// So many GB, `12gb`: the user's own figure, told as it is.
    Gigabytes(u16),
}

/// A value this build does not know opens as automatic: a setting is no reason
/// for an app not to open.
impl From<String> for GraphicsMemory {
    fn from(raw: String) -> Self {
        Self::parse(&raw).unwrap_or_default()
    }
}

impl From<GraphicsMemory> for String {
    fn from(value: GraphicsMemory) -> Self {
        match value {
            GraphicsMemory::Less => "less".into(),
            GraphicsMemory::Auto => "auto".into(),
            GraphicsMemory::More => "more".into(),
            GraphicsMemory::Gigabytes(n) => format!("{n}gb"),
        }
    }
}

impl GraphicsMemory {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "less" => Ok(Self::Less),
            "auto" => Ok(Self::Auto),
            "more" => Ok(Self::More),
            other => match other.strip_suffix("gb").map(str::trim).map(str::parse) {
                Some(Ok(n @ 1..=999)) => Ok(Self::Gigabytes(n)),
                _ => bail!(
                    "unsupported graphics_memory {other:?}; expected less, auto, more or a whole number of GB (12gb)"
                ),
            },
        }
    }

    /// In MiB, for a Mac with `total` MiB.
    pub fn megabytes(self, total: u64) -> u64 {
        const KEPT_FOR_THE_REST: u64 = 10 * 1024;
        let most = total / 4 * 3;
        match self {
            Self::Less => total / 4,
            Self::Auto => (total / 2)
                .max(total.saturating_sub(KEPT_FOR_THE_REST))
                .min(most),
            Self::More => most,
            Self::Gigabytes(n) => u64::from(n) * 1024,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SyncMode {
    #[default]
    Msync,
    Esync,
    None,
}

impl SyncMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Msync => "msync",
            Self::Esync => "esync",
            Self::None => "none",
        }
    }

    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "msync" | "" => Ok(Self::Msync),
            "esync" => Ok(Self::Esync),
            "none" | "server" | "off" => Ok(Self::None),
            other => bail!("unsupported sync_mode {other:?}; expected msync, esync, or none"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FexTsoMode {
    Full,
    #[default]
    Relaxed,
}

impl FexTsoMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Relaxed => "relaxed",
        }
    }

    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "full" | "strict" => Ok(Self::Full),
            "relaxed" | "fast" | "" => Ok(Self::Relaxed),
            other => bail!("unsupported tso_mode {other:?}; expected full or relaxed"),
        }
    }
}

/// How FEX answers CPUID hypervisor leaves (`0x40000000` / `0x40000001`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FexHypervisorCpuidMode {
    /// Zero leaves. The default for new apps.
    #[default]
    Hide,
    /// Upstream FEX's answer (its vendor id and interface leaf).
    Stock,
    /// `0x40000000` with a user-chosen 12-byte vendor (`hypervisor_vendor_id`).
    Custom,
}

impl FexHypervisorCpuidMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hide => "hide",
            Self::Stock => "stock",
            Self::Custom => "custom",
        }
    }

    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "hide" | "hidden" | "bare" | "bare_metal" | "off" | "" => Ok(Self::Hide),
            "stock" | "fex" | "default" => Ok(Self::Stock),
            "custom" | "vendor" => Ok(Self::Custom),
            other => bail!(
                "unsupported hypervisor_cpuid_mode {other:?}; expected hide, stock, or custom"
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wow64FexConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub tso_mode: FexTsoMode,
    #[serde(default = "default_true")]
    pub avx_enabled: bool,
    #[serde(default)]
    pub hypervisor_cpuid_mode: FexHypervisorCpuidMode,
    /// Hypervisor vendor id for [`FexHypervisorCpuidMode::Custom`] (max 12 ASCII bytes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hypervisor_vendor_id: Option<String>,
}

impl Default for Wow64FexConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            tso_mode: FexTsoMode::Relaxed,
            avx_enabled: true,
            hypervisor_cpuid_mode: FexHypervisorCpuidMode::Hide,
            hypervisor_vendor_id: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriveMount {
    pub letter: String,
    pub host_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct GameLaunchOverride {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub artwork: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graphics_backend: Option<GraphicsBackend>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch_uri: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store_app_id: Option<String>,
    /// Public Steam manifest build. Never infer it from a file path or label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steam_build_id: Option<u32>,
    /// Catalog identity, distinct from the Epic AppName used for launching.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub epic_catalog_id: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env_overrides: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefer_direct_exe: Option<bool>,
    /// Where a game that starts through its launcher is installed, as a
    /// Windows path (`E:/Games/Example`). Battle.net games are registered
    /// as `Battle.net.exe --exec=launch <code>`, so their `path` names the
    /// launcher, not the game; this is how the shell tells which of them is
    /// the one running.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install_dir: Option<String>,
    /// This game's own [`GraphicsMemory`]; unset follows the environment's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graphics_memory: Option<GraphicsMemory>,
}

/// The render resolutions a game can be given ([`ContainerConfig::game_render_scales`]),
/// as a percentage of the display's, and the DPI that gives a DPI-unaware
/// program that size: it sees the display at 96 / DPI of its pixels.
pub const GAME_RENDER_SCALES: [(u16, u32); 3] = [(75, 128), (67, 144), (50, 192)];

/// Every pixel of the display, for a game that does not declare its DPI
/// awareness and would be enlarged.
pub const GAME_RENDER_FULL: u16 = 100;

/// A percentage a game's render resolution can be set to.
pub fn is_game_render_scale(percent: u16) -> bool {
    percent == GAME_RENDER_FULL || game_render_scale_dpi(percent).is_some()
}

/// The DPI for a render scale, or `None` for one not offered.
pub fn game_render_scale_dpi(percent: u16) -> Option<u32> {
    GAME_RENDER_SCALES
        .iter()
        .find(|(p, _)| *p == percent)
        .map(|(_, dpi)| *dpi)
}

/// Parked per-game settings, keyed like the other game maps. Only the values
/// of a game whose own settings are switched off live here, so every reader of
/// those maps falls back to the environment's.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GamePerformanceProfile {
    pub executable: String,
    pub enabled: bool,
    pub fps: Option<u32>,
    pub parked_display: Option<String>,
    pub parked_scale: Option<u16>,
    pub parked_queue: Option<u8>,
}

pub fn performance_exe(name: &str) -> bool {
    name.len() > 4
        && name.len() <= 255
        && name.trim() == name
        && name.to_ascii_lowercase().ends_with(".exe")
        && !name
            .chars()
            .any(|c| c.is_control() || r#"[]/\:*?"<>|;="#.contains(c))
        && !super::scan::is_launcher_or_system_exe(name)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContainerConfig {
    /// Chosen when the app is made and never changed after.
    #[serde(default)]
    pub private_known_folders: bool,
    #[serde(
        default = "default_engine_backend",
        deserialize_with = "deserialize_engine_backend"
    )]
    pub engine_backend: String,
    /// See [`HOST_ENGINE_ARM64_FEX`]. Always written: older versions read a
    /// missing field as another engine.
    #[serde(
        default = "default_host_engine",
        deserialize_with = "deserialize_host_engine"
    )]
    pub host_engine: String,
    #[serde(default)]
    pub graphics_backend: GraphicsBackend,
    #[serde(default = "default_true")]
    pub game_mode_enabled: bool,
    #[serde(default)]
    pub metal_hud_enabled: bool,
    #[serde(default)]
    pub retina_mode: bool,
    /// Every program sees the Mac's 192 DPI and draws sharp (the default).
    /// Off, they all run at Windows' 96 DPI and are scaled: for programs
    /// whose dialogs come out wrong at a high DPI (buttons outside a window
    /// sized to its bitmap). A game's own render resolution still applies.
    #[serde(default = "default_true")]
    pub high_dpi: bool,
    /// Close the game launcher this many seconds after a game it started has
    /// come up, so the game has its memory; 0 leaves it open. The runner does
    /// it (LauncherCloser.swift).
    #[serde(default)]
    pub close_launcher_after: u32,
    /// Bundle id of the Mac browser that opens web links from this
    /// environment; none is the Mac's default browser.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_browser: Option<String>,
    /// Present this environment as a game launcher in the library.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub game_launcher: bool,
    /// The Mac's Option key acts as Alt in Windows. Off, Option keeps its Mac
    /// role so keyboard layouts that type @, € or ~ with it work in Windows
    /// text fields.
    #[serde(default = "default_true")]
    pub mac_option_is_alt: bool,
    /// The Mac's Command key acts as Ctrl in Windows.
    #[serde(default = "default_true")]
    pub mac_command_is_ctrl: bool,
    /// What each Option and Command key is to Windows, key by key: one of
    /// [`MAC_OPTION_KEY_CHOICES`] / [`MAC_COMMAND_KEY_CHOICES`]. Unset, the
    /// key follows `mac_option_is_alt` / `mac_command_is_ctrl`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mac_left_option_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mac_right_option_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mac_left_command_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mac_right_command_key: Option<String>,
    /// A game's render resolution, as a percentage of the display's in each
    /// dimension, by its exe name in lower case. Unset is the game's own way.
    /// At [`GAME_RENDER_FULL`] the game is DPI aware whatever it declares and
    /// sees every pixel. Below ([`GAME_RENDER_SCALES`], borderless and windowed
    /// modes) it is DPI unaware and given the DPI that scales it by that much
    /// (`WINE_APP_DPI`, a compatdb rule for the game alone), so it renders
    /// smaller and MetalFX spatial upscaling, when on, takes it to the display.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub game_render_scales: BTreeMap<String, u16>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub game_performance_profiles: BTreeMap<String, GamePerformanceProfile>,
    /// D3D11 frame queue depth overrides keyed by executable name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub game_d3d11_frame_latencies: BTreeMap<String, u8>,
    /// A fullscreen game's picture goes straight to the display while nothing
    /// lies over it (`low_latency`). `None` is no choice made: the default
    /// there holds, whatever it becomes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub low_latency_fullscreen: Option<bool>,
    /// One game's own choice, by its exe name in lower case; a game that is
    /// not here follows `low_latency_fullscreen`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub low_latency_fullscreen_games: BTreeMap<String, bool>,
    /// How one game's picture is enlarged when it draws less than the display
    /// has (`picture_scaling::CHOICES`), by its exe name in lower case. For
    /// OpenGL, GDI, DirectDraw and Direct3D 7 and older.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub picture_scaling_games: BTreeMap<String, String>,
    /// The display one game sees, by its exe name in lower case: chosen in that
    /// game's overlay, in force while it runs and gone when it exits, so the
    /// launcher and the environment's other programs keep
    /// `display_resolution_limit`. Values as there. Windows' scale follows it
    /// from the game's next start (`WINE_APP_DPI`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub game_display_limits: BTreeMap<String, String>,
    /// Maximum resolution of the Wine session's primary monitor, for every
    /// program of the environment: "native", "1920x1080", or a share of the
    /// Mac's display such as "75%", which Wine works out for the display there is.
    #[serde(default = "default_display_resolution_limit")]
    pub display_resolution_limit: String,
    /// Extra choices in each game's own menu. Only the app edits this list.
    #[serde(default, deserialize_with = "read_display_modes")]
    pub display_modes: Vec<String>,
    #[serde(default = "default_true")]
    pub metalfx_upscaling: bool,
    /// The game's own temporal upscaling, apart from the spatial scaler. Unset
    /// follows `metalfx_upscaling`, as in records of older versions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metalfx_temporal: Option<bool>,
    #[serde(default = "default_metalfx_sharpening")]
    pub metalfx_sharpening: String,
    /// How much larger than the game's frame MetalFX spatial upscaling draws
    /// the final image: one of [`METALFX_SCALES`]. Changed live while the game
    /// runs (the settings file), if the game started with MetalFX on.
    #[serde(default = "default_metalfx_scale")]
    pub metalfx_scale: String,
    #[serde(default = "default_true")]
    pub mouselook_enabled: bool,
    /// Lock the Mac's pointer for every game that hides and confines its own.
    /// Off, only an old game shown fullscreen gets it (`mouselook_enabled`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mouselook_always: bool,
    /// Installs the cross-signed DigiCert Trusted Root G4 certificate in the
    /// prefix and turns on screen readback. The name is kept for stored
    /// configs; it selects no language. Off unless the user turns it on.
    #[serde(default)]
    pub korean_account_support: bool,
    #[serde(default)]
    pub proxy_auto_detect: bool,
    /// Programs that ship their own Visual C++ runtime get those files, as on
    /// Windows, instead of the engine's. Unset follows the launcher catalog
    /// (`launcher_download::launcher_uses_app_vcruntime`), else off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_vcruntime: Option<bool>,
    /// The processor cores Windows programs are shown: one of
    /// [`CPU_CORES_CHOICES`]. Unset follows [`DEFAULT_CPU_CORES`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_cores: Option<String>,
    /// The processor speed they are told: one of [`CPU_CLOCK_CHOICES`]. Unset
    /// follows [`DEFAULT_CPU_CLOCK`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_clock: Option<String>,
    #[serde(default = "default_true")]
    pub cjk_font_replacements: bool,
    /// Whether winebus opens SDL game controllers with the bundled community
    /// mappings (Wine's `Map Controllers`). On unless the user turns it off.
    #[serde(default = "default_true")]
    pub map_controllers: bool,
    /// The controller is a mouse in the launcher's own windows; games started
    /// from it keep the controller ([`super::controller`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub launcher_controller_mouse: bool,
    #[serde(
        default,
        skip_serializing_if = "super::controller::ControllerIdentity::is_default"
    )]
    pub controller_identity: super::controller::ControllerIdentity,
    #[serde(default = "default_shader_memory_limit")]
    pub shader_memory_limit: String,
    #[serde(default, skip_serializing_if = "is_default_graphics_memory")]
    pub graphics_memory: GraphicsMemory,
    #[serde(default = "default_video_memory_size_mb")]
    pub video_memory_size_mb: u32,
    #[serde(default)]
    pub sync_mode: SyncMode,
    #[serde(default)]
    pub wow64fex: Wow64FexConfig,
    #[serde(default = "default_windows_version")]
    pub windows_version: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drive_mounts: Vec<DriveMount>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub custom_env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store_preset: Option<String>,
    #[serde(default = "default_classic_aspect_ratio")]
    pub classic_aspect_ratio: String,
    #[serde(default = "default_classic_window_mode")]
    pub classic_window_mode: String,
    /// Whether old DirectDraw games get the cnc-ddraw wrapper: `auto` (the
    /// recommendation, decided from the executable), `on` or `off`.
    #[serde(default = "default_ddraw_wrapper")]
    pub ddraw_wrapper: String,
    /// How cnc-ddraw scales an old game's picture: `sharp` (the
    /// recommendation, plain pixels), `smooth`, `fsr`, `xbr` or `crt`.
    #[serde(default = "default_classic_screen_filter")]
    pub classic_screen_filter: String,
    /// The old-game frame limit of older versions; see `frame_pace`.
    #[serde(default = "default_classic_max_fps")]
    pub classic_max_fps: u32,
    /// Frame-rate limit; 0 leaves the pace to the game, `frame_pace::UNLIMITED`
    /// also lifts the game's own wait for the display.
    #[serde(default)]
    pub max_frame_rate: u32,
    /// Frame generation: frames shown per frame a game renders (2, 3 or 4),
    /// interpolated by VideoToolbox where DXMT presents; 1 is auto (as many as
    /// fill the display's refresh); 0, the default, is off.
    #[serde(default)]
    pub frame_generation: u32,
    /// The in-game stats overlay's state when a game starts: `hidden`,
    /// `summary` (one line) or `full`. The shortcut cycles it while the game
    /// runs.
    #[serde(default = "default_stats_overlay")]
    pub stats_overlay: String,
    /// The Mac shortcut that cycles the overlay, e.g. `control+option+o`:
    /// modifiers (control, option, command, shift) and a letter, digit or
    /// F1-F12. The game never receives it.
    #[serde(default = "default_stats_overlay_shortcut")]
    pub stats_overlay_shortcut: String,
    /// Where the overlay sits: one of [`STATS_OVERLAY_POSITIONS`].
    #[serde(default = "default_stats_overlay_position")]
    pub stats_overlay_position: String,
    /// One of [`STATS_OVERLAY_SIZES`].
    #[serde(default = "default_stats_overlay_size")]
    pub stats_overlay_size: String,
    /// The panel's background opacity in percent: 30 to 100, in tens.
    #[serde(default = "default_stats_overlay_background")]
    pub stats_overlay_background: u8,
    /// Selected Mac readings on the detailed panel. Never store the samples.
    #[serde(default)]
    pub stats_overlay_mac_readings: u16,
    /// The panel's rows that are on, from [`STATS_OVERLAY_ITEMS`].
    #[serde(default = "default_stats_overlay_items")]
    pub stats_overlay_items: Vec<String>,
    /// What this core does not know: settings of a program built on it, or of a
    /// newer version. Kept as they are.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// What an Option key can be to Windows: the Mac's Option (no Windows key; it
/// types characters such as @ or € on some layouts), Alt, Ctrl, the Windows
/// key, or a key layer while it is held (`mo1`..`mo3`, QMK's MO(n); see
/// [`super::key_map::modifier_registry`]). A Command key can be any of them
/// but the Mac's Option.
pub const MAC_OPTION_KEY_CHOICES: [&str; 7] = ["option", "alt", "ctrl", "win", "mo1", "mo2", "mo3"];
pub const MAC_COMMAND_KEY_CHOICES: [&str; 6] = ["alt", "ctrl", "win", "mo1", "mo2", "mo3"];

impl ContainerConfig {
    pub(crate) fn metalfx_temporal_enabled(&self) -> bool {
        self.metalfx_temporal.unwrap_or(self.metalfx_upscaling)
    }

    /// What the four keys are to Windows, in the order left Option, right
    /// Option, left Command, right Command: each key's own choice, else the
    /// default. The default puts Windows' keys where a PC keyboard has them
    /// beside the space bar (Ctrl, Win, Alt | Alt, Ctrl): left Option is Win,
    /// left Command Alt, right Command Ctrl, right Option Alt. The older
    /// on/off settings, turned off, keep Option the Mac's / Command Alt on
    /// both sides.
    pub fn mac_modifier_keys(&self) -> [&str; 4] {
        let (left_option, right_option) = if self.mac_option_is_alt {
            ("win", "alt")
        } else {
            ("option", "option")
        };
        let (left_command, right_command) = if self.mac_command_is_ctrl {
            ("alt", "ctrl")
        } else {
            ("alt", "alt")
        };
        let pick = |set: &Option<String>,
                    allowed: &[&'static str],
                    fallback: &'static str|
         -> &'static str {
            set.as_deref()
                .and_then(|v| allowed.iter().copied().find(|a| *a == v))
                .unwrap_or(fallback)
        };
        [
            pick(
                &self.mac_left_option_key,
                &MAC_OPTION_KEY_CHOICES,
                left_option,
            ),
            pick(
                &self.mac_right_option_key,
                &MAC_OPTION_KEY_CHOICES,
                right_option,
            ),
            pick(
                &self.mac_left_command_key,
                &MAC_COMMAND_KEY_CHOICES,
                left_command,
            ),
            pick(
                &self.mac_right_command_key,
                &MAC_COMMAND_KEY_CHOICES,
                right_command,
            ),
        ]
    }
}

/// The stats overlay's corners, sizes and rows, in the names its settings
/// file uses (winemetal.so reads and writes the same names).
pub const STATS_OVERLAY_POSITIONS: [&str; 4] =
    ["top-left", "top-right", "bottom-left", "bottom-right"];
pub const STATS_OVERLAY_SIZES: [&str; 3] = ["small", "medium", "large"];
pub const MAC_READINGS: [&str; 10] = [
    "mac_temperature",
    "mac_gpu_clock",
    "mac_gpu_power",
    "mac_ram",
    "mac_thermal",
    "mac_cpu_clock",
    "mac_cpu_power",
    "mac_gpu_memory",
    "mac_swap",
    "mac_pressure",
];

pub const STATS_OVERLAY_ITEMS: [&str; 7] = [
    "fps", "graph", "times", "metalfx", "framegen", "load", "engine",
];

pub(super) fn default_stats_overlay_position() -> String {
    "top-left".to_string()
}

pub(super) fn default_stats_overlay_size() -> String {
    "medium".to_string()
}

pub(super) fn default_stats_overlay_background() -> u8 {
    80
}

pub(super) fn default_stats_overlay_items() -> Vec<String> {
    STATS_OVERLAY_ITEMS.iter().map(|s| s.to_string()).collect()
}

fn default_display_resolution_limit() -> String {
    "native".to_string()
}

pub fn normalize_display_resolution_limit(value: &str) -> Option<String> {
    let value = value.trim();
    if value == "native" || value == "100%" {
        return Some(default_display_resolution_limit());
    }
    if let Some(percent) = value.strip_suffix('%') {
        return (percent.len() == 2 && percent.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| percent.parse::<u32>().ok())
            .flatten()
            .filter(|percent| *percent >= 10)
            .map(|percent| format!("{percent}%"));
    }
    let (width, height) = value.split_once(['x', 'X', '×'])?;
    let dimension = |size: &str| {
        (size.len() <= 4 && size.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| size.parse::<u32>().ok())
            .flatten()
    };
    let (width, height) = (dimension(width)?, dimension(height)?);
    ((640..=8192).contains(&width) && (480..=4320).contains(&height))
        .then(|| format!("{width}x{height}"))
}

fn read_display_modes<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let modes = Vec::<String>::deserialize(d)?;
    Ok(display_modes(&modes, false).unwrap_or_default())
}

pub(super) fn display_modes(values: &[String], strict: bool) -> Result<Vec<String>> {
    let mut modes = Vec::new();
    for input in values {
        let Some(mode) = normalize_display_resolution_limit(input).filter(|v| v != "native") else {
            if strict {
                bail!("Invalid display mode. Use 640x480 to 8192x4320 or 10% to 99%.");
            }
            continue;
        };
        if !modes.contains(&mode) {
            if modes.len() == 16 {
                if strict {
                    bail!("At most 16 additional display modes are allowed.");
                }
                break;
            }
            modes.push(mode);
        }
    }
    Ok(modes)
}

pub fn is_valid_stats_overlay_background(percent: u8) -> bool {
    (30..=100).contains(&percent) && percent % 10 == 0
}

/// The Windows DPI an app runs at. A Retina Mac shows Windows its backing
/// pixels at 192 DPI (200%). A display limit shrinks the pixels Windows is
/// given without shrinking the DPI, and at 200% a 1920x1200 limit leaves a
/// 960x600 desktop: smaller than a launcher's minimum window, which then
/// hangs off the screen. So a limited display takes the largest scale that
/// still leaves a 1280x720 desktop.
pub fn windows_dpi_for_display_limit(limit: &str) -> u32 {
    windows_dpi_for_display_limit_on(limit, main_display_pixels)
}

pub(crate) fn windows_dpi_for_display_limit_on(
    limit: &str,
    display: impl Fn() -> Option<(u32, u32)>,
) -> u32 {
    display_limit_size(limit, display).map_or(192, windows_dpi_for_size)
}

/// The DPI of a program with its own display limit
/// ([`ContainerConfig::game_display_limits`]), by the same rule; `None` when
/// it sees the whole display. Wine ignores a limit larger than the display.
pub(crate) fn windows_dpi_for_program_limit(limit: &str) -> Option<u32> {
    windows_dpi_for_program_limit_on(limit, main_display_pixels)
}

pub(crate) fn windows_dpi_for_program_limit_on(
    limit: &str,
    display: impl Fn() -> Option<(u32, u32)>,
) -> Option<u32> {
    let size = display_limit_size(limit, &display)?;
    display()
        .is_none_or(|whole| size.0 <= whole.0 && size.1 <= whole.1)
        .then(|| windows_dpi_for_size(size))
}

fn windows_dpi_for_size((width, height): (u32, u32)) -> u32 {
    [192, 168, 144, 120]
        .into_iter()
        .find(|dpi| width * 96 / dpi >= 1280 && height * 96 / dpi >= 720)
        .unwrap_or(96)
}

/// The pixels a limit comes to; `None` for the whole display. A share is worked
/// out as Wine does it (`exevery_display_limit_size`): never under 640x480.
fn display_limit_size(limit: &str, display: impl Fn() -> Option<(u32, u32)>) -> Option<(u32, u32)> {
    let limit = normalize_display_resolution_limit(limit)?;
    if let Some((width, height)) = limit.split_once('x') {
        return Some((width.parse().ok()?, height.parse().ok()?));
    }
    let percent: u32 = limit.strip_suffix('%')?.parse().ok()?;
    let (width, height) = display().filter(|(width, height)| *width > 0 && *height > 0)?;
    let percent = percent
        .max(64_000_u32.div_ceil(width))
        .max(48_000_u32.div_ceil(height));
    (percent < 100).then(|| (width * percent / 100 & !1, height * percent / 100 & !1))
}

/// The main display's real pixels, as the shell shows them in the settings.
#[cfg(target_os = "macos")]
fn main_display_pixels() -> Option<(u32, u32)> {
    use std::ffi::c_void;
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGMainDisplayID() -> u32;
        fn CGDisplayCopyDisplayMode(display: u32) -> *mut c_void;
        fn CGDisplayModeGetPixelWidth(mode: *mut c_void) -> usize;
        fn CGDisplayModeGetPixelHeight(mode: *mut c_void) -> usize;
        fn CGDisplayModeRelease(mode: *mut c_void);
    }
    unsafe {
        let mode = CGDisplayCopyDisplayMode(CGMainDisplayID());
        if mode.is_null() {
            return None;
        }
        let size = (
            CGDisplayModeGetPixelWidth(mode),
            CGDisplayModeGetPixelHeight(mode),
        );
        CGDisplayModeRelease(mode);
        Some((u32::try_from(size.0).ok()?, u32::try_from(size.1).ok()?))
    }
}

#[cfg(not(target_os = "macos"))]
fn main_display_pixels() -> Option<(u32, u32)> {
    None
}

/// The same for a prefix whose settings are not in hand: the limit is read
/// from the overlay's settings file, which holds the app's current one.
pub fn windows_dpi_for_prefix(prefix_dir: &std::path::Path) -> u32 {
    let text =
        std::fs::read_to_string(prefix_dir.join(".exevery-runtime-links/stats-overlay.conf"))
            .unwrap_or_default();
    text.lines()
        .find_map(|line| line.strip_prefix("display_resolution_limit="))
        .map_or(192, windows_dpi_for_display_limit)
}

/// Older clients folded the entire filename. Resolve that alias only when
/// editing the setting, keeping the core value if both spellings exist.
pub(super) fn adopt_game_key<T>(map: &mut BTreeMap<String, T>, key: &str) {
    if !key.is_ascii() {
        let old = key.to_lowercase();
        if old != key
            && let Some(value) = map.remove(&old)
        {
            map.entry(key.to_owned()).or_insert(value);
        }
    }
}

/// The overlay's settings file for `config`: what winemetal.so reads at
/// game start and rewrites when the user changes the overlay in game.
pub fn stats_overlay_conf_text(config: &ContainerConfig) -> String {
    let items: Vec<&str> = STATS_OVERLAY_ITEMS
        .iter()
        .copied()
        .filter(|i| config.stats_overlay_items.iter().any(|on| on == i))
        .collect();
    let display_limit = normalize_display_resolution_limit(&config.display_resolution_limit)
        .unwrap_or_else(default_display_resolution_limit);
    let modes = display_modes(&config.display_modes, false).unwrap_or_default();
    let mode_line = if modes.is_empty() {
        String::new()
    } else {
        format!("display_modes={}\n", modes.join(","))
    };
    let game_limits: String = config
        .game_display_limits
        .iter()
        .filter_map(|(exe, limit)| {
            let limit = normalize_display_resolution_limit(limit)?;
            Some(format!("program_display_limit={limit}:{exe}\n"))
        })
        .collect();
    format!(
        "# Exevery stats overlay. Also changed in game with the overlay's settings shortcut.\n\
         state={}\nposition={}\nsize={}\nbackground={}\nmac_readings={}\nitems={}\n\
         frame_generation={}\nmetalfx_upscaling={}\nmetalfx_scale={}\n{}display_resolution_limit={}\n{mode_line}{}\n{}",
        config.stats_overlay,
        config.stats_overlay_position,
        config.stats_overlay_size,
        config.stats_overlay_background,
        config.stats_overlay_mac_readings & 1023,
        items.join(","),
        config.frame_generation,
        config.metalfx_upscaling,
        config.metalfx_scale,
        metalfx_launch_lines(config),
        display_limit,
        metal_hud_conf_line(config),
        game_limits
    ) + &super::overlay_options::snapshot(config)
}

/// Older records follow the spatial switch until the user chooses a temporal setting.
pub(super) fn metalfx_launch_lines(config: &ContainerConfig) -> String {
    let temporal = match config.metalfx_temporal {
        Some(true) => "true",
        Some(false) => "false",
        None => "auto",
    };
    let sharp = match config.metalfx_sharpening.as_str() {
        "off" => "off",
        "high" => "high",
        _ => "low",
    };
    format!("metalfx_temporal={temporal}\nmetalfx_sharpening={sharp}\n")
}

/// The app's persistent choice for Apple's Metal Performance HUD.
pub(super) fn metal_hud_conf_line(config: &ContainerConfig) -> String {
    format!("metal_hud={}", u8::from(config.metal_hud_enabled))
}

/// Takes what the settings file says into `config`, value by value; a value
/// the overlay would not accept is ignored, as winemetal.so ignores it.
/// Returns whether anything changed.
///
/// The settings card also sets game settings while the game runs (frame
/// generation, MetalFX upscaling and its scale); they are the app's own
/// settings, so the next launch starts with them. The file is also how the app
/// changes them in a running game: the game watches it.
pub fn apply_stats_overlay_conf(config: &mut ContainerConfig, text: &str) -> bool {
    let before = (
        config.stats_overlay_position.clone(),
        config.stats_overlay_size.clone(),
        config.stats_overlay_background,
        config.stats_overlay_mac_readings,
        config.stats_overlay_items.clone(),
        config.frame_generation,
        config.metalfx_upscaling,
        config.metalfx_scale.clone(),
        config.metalfx_temporal,
        config.metalfx_sharpening.clone(),
        config.display_resolution_limit.clone(),
        std::mem::take(&mut config.game_display_limits),
    );
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if line.starts_with('#') {
            continue;
        }
        let value = value.trim();
        match key.trim() {
            "position" if STATS_OVERLAY_POSITIONS.contains(&value) => {
                config.stats_overlay_position = value.to_string()
            }
            "size" if STATS_OVERLAY_SIZES.contains(&value) => {
                config.stats_overlay_size = value.to_string()
            }
            "background" => {
                if let Ok(b) = value.parse::<u8>()
                    && (30..=100).contains(&b)
                {
                    config.stats_overlay_background = b / 10 * 10;
                }
            }
            "mac_readings" => {
                if let Ok(mask @ 0..=1023) = value.parse::<u16>() {
                    config.stats_overlay_mac_readings = mask;
                }
            }
            "items" => {
                config.stats_overlay_items = STATS_OVERLAY_ITEMS
                    .iter()
                    .filter(|i| value.split(',').any(|v| v.trim() == **i))
                    .map(|i| i.to_string())
                    .collect()
            }
            "frame_generation" => {
                if let Ok(n) = value.parse::<u32>()
                    && n <= 4
                {
                    config.frame_generation = n;
                }
            }
            "metalfx_upscaling" => match value {
                "true" => config.metalfx_upscaling = true,
                "false" => config.metalfx_upscaling = false,
                _ => {}
            },
            "metalfx_temporal" => match value {
                "true" => config.metalfx_temporal = Some(true),
                "false" => config.metalfx_temporal = Some(false),
                "auto" => config.metalfx_temporal = None,
                _ => {}
            },
            "metalfx_sharpening" if matches!(value, "off" | "low" | "high") => {
                config.metalfx_sharpening = value.to_string()
            }
            "metalfx_scale" if METALFX_SCALES.contains(&value) => {
                config.metalfx_scale = value.to_string()
            }
            "display_resolution_limit" => {
                if let Some(limit) = normalize_display_resolution_limit(value) {
                    config.display_resolution_limit = limit;
                }
            }
            "program_display_limit" => {
                if let Some((limit, exe)) = value.split_once(':')
                    && let Some(limit) = normalize_display_resolution_limit(limit)
                    && !exe.is_empty()
                {
                    config
                        .game_display_limits
                        .insert(exe.to_ascii_lowercase(), limit);
                }
            }
            _ => {}
        }
    }
    super::overlay_options::import(config, text)
        || before
            != (
                config.stats_overlay_position.clone(),
                config.stats_overlay_size.clone(),
                config.stats_overlay_background,
                config.stats_overlay_mac_readings,
                config.stats_overlay_items.clone(),
                config.frame_generation,
                config.metalfx_upscaling,
                config.metalfx_scale.clone(),
                config.metalfx_temporal,
                config.metalfx_sharpening.clone(),
                config.display_resolution_limit.clone(),
                config.game_display_limits.clone(),
            )
}

pub(super) fn default_true() -> bool {
    true
}

/// Refuse an `engine_backend` a caller asks for unless it is
/// [`ENGINE_HOST_METAL_V1`]. A name older versions used gets its own message.
pub fn validate_requested_engine_backend(value: &str) -> anyhow::Result<()> {
    let value = value.trim();
    if value == ENGINE_HOST_METAL_V1 {
        return Ok(());
    }
    if FORMER_ENGINE_BACKENDS.contains(&value) {
        anyhow::bail!(
            "engine_backend {value:?} is an engine this version no longer has; every app runs on {ENGINE_HOST_METAL_V1}"
        );
    }
    anyhow::bail!("unsupported engine_backend {value:?}; expected {ENGINE_HOST_METAL_V1}")
}

pub(super) fn default_engine_backend() -> String {
    ENGINE_HOST_METAL_V1.to_string()
}

/// Every stored `engine_backend` reads as [`ENGINE_HOST_METAL_V1`], including
/// records of older versions with another value or none.
fn deserialize_engine_backend<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let _stored = <Option<String> as Deserialize>::deserialize(deserializer)?;
    Ok(ENGINE_HOST_METAL_V1.to_string())
}

pub(super) fn default_windows_version() -> String {
    "win10".to_string()
}

/// The MetalFX spatial scales the app offers (output size / game frame size).
pub const METALFX_SCALES: [&str; 4] = ["1.25", "1.5", "1.75", "2.0"];

pub(super) fn default_metalfx_scale() -> String {
    "1.5".to_string()
}

pub(super) fn default_metalfx_sharpening() -> String {
    "low".to_string()
}

pub(super) fn default_stats_overlay() -> String {
    "hidden".to_string()
}

pub(super) fn default_stats_overlay_shortcut() -> String {
    "control+option+o".to_string()
}

/// Whether `s` is a shortcut the overlay understands: at least one of
/// control, option, command, shift, then one letter, digit or F1-F12.
pub fn is_valid_stats_overlay_shortcut(s: &str) -> bool {
    let parts: Vec<String> = s
        .split('+')
        .map(|p| p.trim().to_ascii_lowercase())
        .collect();
    let Some((key, mods)) = parts.split_last() else {
        return false;
    };
    let mods_ok = !mods.is_empty()
        && mods.iter().all(|m| {
            matches!(
                m.as_str(),
                "control" | "ctrl" | "option" | "alt" | "command" | "cmd" | "shift"
            )
        });
    let key_ok = (key.len() == 1 && key.chars().all(|c| c.is_ascii_alphanumeric()))
        || key
            .strip_prefix('f')
            .and_then(|n| n.parse::<u32>().ok())
            .is_some_and(|n| (1..=12).contains(&n));
    mods_ok && key_ok
}

fn is_default_graphics_memory(value: &GraphicsMemory) -> bool {
    *value == GraphicsMemory::Auto
}

pub(super) fn default_shader_memory_limit() -> String {
    "all".to_string()
}

pub(super) fn default_video_memory_size_mb() -> u32 {
    8192
}

pub(super) fn default_classic_aspect_ratio() -> String {
    "4:3".to_string()
}

pub(super) fn default_classic_window_mode() -> String {
    "windowed".to_string()
}

pub(super) fn default_ddraw_wrapper() -> String {
    "auto".to_string()
}

pub(super) fn default_classic_screen_filter() -> String {
    "sharp".to_string()
}

pub(super) fn default_classic_max_fps() -> u32 {
    super::frame_pace::default_classic_limit()
}

impl Default for ContainerConfig {
    fn default() -> Self {
        Self {
            private_known_folders: false,
            engine_backend: default_engine_backend(),
            host_engine: default_host_engine(),
            graphics_backend: GraphicsBackend::Auto,
            game_mode_enabled: true,
            metal_hud_enabled: false,
            retina_mode: false,
            high_dpi: true,
            close_launcher_after: 0,
            link_browser: None,
            game_launcher: false,
            mac_option_is_alt: true,
            mac_command_is_ctrl: true,
            mac_left_option_key: None,
            mac_right_option_key: None,
            mac_left_command_key: None,
            mac_right_command_key: None,
            game_render_scales: BTreeMap::new(),
            game_performance_profiles: BTreeMap::new(),
            game_display_limits: BTreeMap::new(),
            game_d3d11_frame_latencies: BTreeMap::new(),
            low_latency_fullscreen: None,
            low_latency_fullscreen_games: BTreeMap::new(),
            picture_scaling_games: BTreeMap::new(),
            display_resolution_limit: default_display_resolution_limit(),
            display_modes: Vec::new(),
            metalfx_upscaling: true,
            metalfx_temporal: None,
            metalfx_sharpening: default_metalfx_sharpening(),
            metalfx_scale: default_metalfx_scale(),
            mouselook_enabled: true,
            mouselook_always: false,
            korean_account_support: false,
            proxy_auto_detect: false,
            app_vcruntime: None,
            cpu_cores: None,
            cpu_clock: None,
            cjk_font_replacements: true,
            map_controllers: true,
            launcher_controller_mouse: false,
            controller_identity: Default::default(),
            shader_memory_limit: default_shader_memory_limit(),
            graphics_memory: GraphicsMemory::Auto,
            video_memory_size_mb: default_video_memory_size_mb(),
            sync_mode: SyncMode::Msync,
            wow64fex: Wow64FexConfig::default(),
            windows_version: default_windows_version(),
            drive_mounts: Vec::new(),
            custom_env: BTreeMap::new(),
            store_preset: None,
            classic_aspect_ratio: default_classic_aspect_ratio(),
            classic_window_mode: default_classic_window_mode(),
            ddraw_wrapper: default_ddraw_wrapper(),
            classic_screen_filter: default_classic_screen_filter(),
            classic_max_fps: default_classic_max_fps(),
            max_frame_rate: 0,
            frame_generation: 0,
            stats_overlay: default_stats_overlay(),
            stats_overlay_shortcut: default_stats_overlay_shortcut(),
            stats_overlay_position: default_stats_overlay_position(),
            stats_overlay_size: default_stats_overlay_size(),
            stats_overlay_background: default_stats_overlay_background(),
            stats_overlay_items: default_stats_overlay_items(),
            stats_overlay_mac_readings: 0,
            extra: Default::default(),
        }
    }
}

impl ContainerConfig {
    /// The default config for a profile slug.
    pub fn for_profile_slug(slug: &str) -> Self {
        let launcher: bool = super::launcher_library::call("store_identifier", slug);
        let store_preset = launcher.then(|| slug.to_string());
        let graphics_backend = if launcher {
            GraphicsBackend::Dxmt
        } else {
            GraphicsBackend::Auto
        };
        let windows_version = default_windows_version();
        Self {
            engine_backend: ENGINE_HOST_METAL_V1.to_string(),
            graphics_backend,
            store_preset,
            windows_version,
            korean_account_support: false,
            ..Self::default()
        }
    }
}
