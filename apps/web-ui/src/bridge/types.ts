export type SupportLevel = 'verified' | 'partial' | 'experimental' | 'unknown';
export type RiskLevel = 'standard' | 'experimental';
export type RuntimePolicyMode = 'shared' | 'dedicated' | 'isolated';
export type BridgeMode = 'mock' | 'shell-http' | 'test';

export interface RuntimePolicy {
  mode: RuntimePolicyMode;
  group: 'general' | 'finance' | 'experimental' | 'custom';
}

export interface CatalogApp {
  slug: string;
  name: string;
  summary: string;
  support_level: SupportLevel;
  risk_level: RiskLevel;
  runtime_policy: RuntimePolicy;
  launchable: boolean;
  installer_source: 'official_download' | 'official_url' | 'user_supplied';
  installer_download?: { filename: string; url: string; pageOnly?: boolean; terms?: string } | null;
  warning?: string;
}

export interface CatalogResponse {
  apps: CatalogApp[];
}

/** 3D Metal on the Mac, the only engine. The core moves older records onto it. */
export type EngineBackendType = 'host-metal-v1';
export type GraphicsBackendType = 'auto' | 'dxmt' | 'd3dmetal' | 'dxvk' | 'd9vk' | 'wined3d';
export type FexTsoMode = 'relaxed' | 'full';
export type CpuCores = 'actual' | 'same';
export type CpuClock = 'actual' | 'counter';

export type WineSyncMode = 'msync' | 'esync' | 'none';

export interface DriveMount {
  letter: string;
  host_path: string;
  label?: string;
}

export type MetalFXSharpeningLevel = 'off' | 'low' | 'high';
/** Shares of the Mac's display, in percent; Wine works out their size for the display there is. */
export const DISPLAY_SHARES = ['75%', '67%', '50%'] as const;
/** Common sizes for the primary Windows display, for games that take no other. */
export const DISPLAY_RESOLUTION_LIMITS = [
  'native', '2560x1600', '2560x1440', '1920x1200', '1920x1080', '1600x900', '1280x800', '1280x720',
] as const;
export type DisplayResolutionLimit = 'native' | `${number}x${number}` | `${number}%`;

/** MetalFX Spatial scale (output image / game frame). */
export const METALFX_SCALES = ['1.25', '1.5', '1.75', '2.0'] as const;
export type MetalFXScale = (typeof METALFX_SCALES)[number];
export type StatsOverlayState = 'hidden' | 'summary' | 'full';
/** What a Mac Option or Command key is to Windows ("option" only for Option keys); "default" follows the on/off setting. */
export type MacModifierKeyChoice = 'option' | 'alt' | 'ctrl' | 'win' | 'mo1' | 'mo2' | 'mo3' | 'default';
export const MAC_MODIFIER_KEYS = ['mac_left_option_key', 'mac_right_option_key', 'mac_left_command_key', 'mac_right_command_key'] as const;
export type MacModifierKey = (typeof MAC_MODIFIER_KEYS)[number];
/** A controller's buttons and triggers, by core's names (controller.rs). */
export const CONTROLLER_CONTROLS = ['a', 'b', 'x', 'y', 'lb', 'rb', 'lt', 'rt', 'ls', 'rs', 'up', 'down', 'left', 'right', 'back', 'start', 'guide'] as const;
export type ControllerControl = (typeof CONTROLLER_CONTROLS)[number];
export type ControllerFamily = 'xbox' | 'playstation' | 'nintendo' | 'other';
export interface ConnectedController {
  name: string;
  family: ControllerFamily;
  battery_percent?: number;
  charging?: boolean;
}
export type StatsOverlayPosition = 'top-left' | 'top-right' | 'bottom-left' | 'bottom-right';
export type StatsOverlaySize = 'small' | 'medium' | 'large';
/** The overlay's rows, in core's order and names. */
export const STATS_OVERLAY_ITEMS = ['fps', 'graph', 'times', 'metalfx', 'framegen', 'load', 'engine'] as const;
// In the same bit order as the runtime's Mac readings.
export const MAC_READINGS = [
  'mac_temperature',
  'mac_gpu_clock',
  'mac_gpu_power',
  'mac_ram',
  'mac_thermal',
  'mac_cpu_clock',
  'mac_cpu_power',
  'mac_gpu_memory',
  'mac_swap',
  'mac_pressure',
] as const;
export type MacReading = (typeof MAC_READINGS)[number];
export type StatsOverlayItem = (typeof STATS_OVERLAY_ITEMS)[number];
export type ClassicAspectRatio = '4:3' | 'stretch' | 'integer';
export type ClassicWindowMode = 'windowed' | 'fullscreen_window' | 'fullscreen' | 'windowed_2x' | 'windowed_1x';
export type DdrawWrapperChoice = 'auto' | 'on' | 'off';
export type ClassicScreenFilter = 'sharp' | 'smooth' | 'fsr' | 'xbr' | 'crt';

/** The Wine engine of a host-metal app: ARM64 + FEX, the only one. */
export type HostEngine = 'arm64-fex';

/** How a picture smaller than the display is enlarged. */
export type PictureScaling = 'smooth' | 'sharp' | 'integer';

export interface ContainerConfig {
  game_launcher?: boolean;
  engine_backend: EngineBackendType;
  /** Always `arm64-fex`; the core moves older records onto it. */
  host_engine?: HostEngine;
  graphics_backend: GraphicsBackendType;
  fex_avx: boolean;
  fex_tso_mode: FexTsoMode;
  sync_mode: WineSyncMode;
  game_mode: boolean;
  metal_hud: boolean;
  /** Mac Option acts as Alt (default on); off keeps Option for typing @ € ~ on non-US layouts. */
  mac_option_is_alt?: boolean;
  mac_left_option_key?: MacModifierKeyChoice;
  mac_right_option_key?: MacModifierKeyChoice;
  mac_left_command_key?: MacModifierKeyChoice;
  mac_right_command_key?: MacModifierKeyChoice;
  /** Mac Command acts as Ctrl (default on). */
  mac_command_is_ctrl?: boolean;
  /** Frame-rate cap for DXMT/DXVK games; 0 or absent is no cap. */
  max_frame_rate?: number;
  /** Seconds after a game has come up at which its launcher is closed; 0 leaves it open. */
  close_launcher_after?: number;
  /** Bundle id of the Mac browser that opens web links; `default` is the Mac's default. */
  link_browser?: string;
  /** The Mac's installed browsers (shell only, never saved). */
  mac_browsers?: Array<{ id: string; name: string }>;
  /** Frame generation: frames shown per rendered frame (2-4); 0 or absent is off. */
  frame_generation?: number;
  /** The in-game stats overlay's state at game start. */
  stats_overlay?: StatsOverlayState;
  overlay_choices_supported?: boolean;
  /** The Mac shortcut that cycles the overlay, e.g. "control+option+o". */
  stats_overlay_shortcut?: string;
  /** The overlay's corner, size, background opacity (30-100) and rows; also changed in game. */
  stats_overlay_position?: StatsOverlayPosition;
  stats_overlay_size?: StatsOverlaySize;
  stats_overlay_background?: number;
  stats_overlay_mac_readings?: number;
  stats_overlay_items?: StatsOverlayItem[];
  /** A game's render resolution by exe name: percent of the display's in each
   * dimension. 100 shows the game every pixel even if it does not declare its
   * DPI awareness; absent leaves that to the game. */
  game_render_scales?: Record<string, number>;
  game_performance_profiles?: Record<string, {
    executable: string; enabled: boolean; fps?: number | null;
    parked_display?: DisplayResolutionLimit | null; parked_scale?: number | null; parked_queue?: number | null;
  }>;
  /** The display a game sees while it runs, chosen in its overlay, by exe name. */
  game_display_limits?: Record<string, DisplayResolutionLimit>;
  /** The main display in the pixels Windows sees, e.g. "2940x1912" (from the shell, not stored). */
  main_display?: `${number}x${number}`;
  game_d3d11_frame_latencies?: Record<string, number>;
  /** What holds for a game without its own choice; missing where the installed runtime has no such option. */
  low_latency_fullscreen?: boolean;
  low_latency_fullscreen_inherited?: boolean;
  /** False where the displays in use keep games on the normal path (from the shell, not stored). */
  low_latency_fullscreen_display?: boolean;
  low_latency_fullscreen_games?: Record<string, boolean>;
  /** Whether the installed runtime lets a game choose its picture scaling. */
  picture_scaling_supported?: boolean;
  /** Games (lower-case exe names) whose last run had no use for it; one that has not run is not listed. */
  picture_scaling_idle_games?: string[];
  /** One game's own choice; OpenGL, GDI, DirectDraw and Direct3D 7 and older only. */
  picture_scaling_games?: Record<string, PictureScaling>;
  metalfx: boolean;
  metalfx_temporal?: boolean;
  metalfx_temporal_inherited?: boolean;
  metalfx_sharpening?: MetalFXSharpeningLevel;
  metalfx_scale?: MetalFXScale;
  display_resolution_limit?: DisplayResolutionLimit;
  display_modes?: string[];
  /** "all", "first", or a whole number of MiB; see runtime/shaderMemoryLimit.ts. */
  shader_memory_limit?: string;
  /** The Mac's memory, filled in by the shell. */
  mac_memory_gb?: number;
  /** Graphics memory games are told of. */
  graphics_memory?: GraphicsMemory;
  mouselook_enabled?: boolean;
  /** Lock the pointer for every game, not only an old one shown fullscreen. */
  mouselook_always?: boolean;
  korean_account_support?: boolean;
  proxy_auto_detect?: boolean;
  /** Programs use the Visual C++ runtime they ship; unset follows the launcher catalog. */
  app_vcruntime?: boolean;
  /** Processor cores and speed shown to Windows programs; unset follows the default. */
  cpu_cores?: CpuCores;
  cpu_clock?: CpuClock;
  /** What the core applies while nothing is chosen. Read only. */
  cpu_cores_default?: CpuCores;
  cpu_clock_default?: CpuClock;
  cjk_font_replacements?: boolean;
  /** Open game controllers with the bundled SDL mappings (winebus "Map Controllers"); on unless false. */
  map_controllers?: boolean;
  /** The controller is a mouse in the launcher's own windows, not in its games. */
  launcher_controller_mouse?: boolean;
  /** How PlayStation and Nintendo controllers appear to games. */
  controller_identity?: 'xbox' | 'native';
  classic_aspect_ratio?: ClassicAspectRatio;
  classic_window_mode?: ClassicWindowMode;
  ddraw_wrapper?: DdrawWrapperChoice;
  classic_screen_filter?: ClassicScreenFilter;
  retina_mode: boolean;
  /** Programs draw at the Mac's DPI (default); off, at 96 and scaled. */
  high_dpi?: boolean;
  drive_mounts: DriveMount[];
  custom_env?: Record<string, string>;
}

/** Graphics memory games are told of; whole GB as `12gb`. */
export type GraphicsMemory = 'less' | 'auto' | 'more' | `${number}gb`;

export interface GameLaunchOverride {
  artwork?: Record<string, string>;
  /** This game's own; absent follows the environment's. */
  graphics_memory?: GraphicsMemory;
  graphics_backend?: GraphicsBackendType;
  launch_uri?: string;
  store_app_id?: string;
  steam_build_id?: number;
  epic_catalog_id?: string;
  prefer_direct_exe?: boolean;
  env_overrides?: Record<string, string>;
  /** Install folder (Windows path) of a game that starts through its launcher. */
  install_dir?: string;
}

export interface ExecutableRegistration {
  id: string;
  source?: 'profile_hint' | 'preset_hint' | 'auto_discovered' | 'user_selected';
  label: string;
  path: string;
  args?: string[];
  working_dir?: string;
  icon_path?: string;
  icon_data_url?: string;
  launch_override?: GameLaunchOverride;
}

export interface AppInstance {
  instance_id: string;
  profile_slug: string;
  display_name: string;
  app_name_override?: string;
  environment_name?: string;
  /** Present when the installation recipe asks to read other drives: whether the user allows it. */
  drive_access?: boolean;
  status: 'installed' | 'installing' | 'waiting_for_registration' | 'install_failed' | 'install_cleanup_unresolved' | 'cancelled' | 'running' | 'stopped';
  last_error?: { category: string; message: string } | null;
  /** Raw onboarding.json `state` when present (raw-onboarding installs). */
  onboarding_state?: string;
  install_phase?: CustomInstallPhase;
  install_runtime_phases?: CustomInstallPhase[];
  install_runtime_bytes?: RuntimeByteProgress;
  saved_installer_path?: string;
  installed_at?: string;
  /** The environment the app lives in; `"default"` for records without one. */
  env_id?: string;
  /** ISO timestamp the core writes; `installed_at` is the bridge's older name for it. */
  created_at?: string;
  /** ISO timestamp of the last change. */
  updated_at?: string;
  /** The installer that exevery-core copied into the instance's folder. */
  installer_path?: string;
  active_session_id?: string;
  active_session_revision?: string;
  runtime_ready?: boolean;
  /**
   * Per-instance shared-folder override. When set, takes precedence
   * over the global setting at launch time. Empty / absent = use global.
   */
  share_dir_override?: string;
  windows_drive_paths?: Record<string, string>;
  relative_executable_path?: string;
  source_folder?: string;
  locale?: string;
  font_override?: string;
  icon_data_url?: string;
  engine_backend?: EngineBackendType;
  container_config?: ContainerConfig;
  prefix_path_override?: string;
  registrations?: ExecutableRegistration[];
  background_revision?: string;
  registrations_revision?: string;
  primary_registration_id?: string;
  active_registration_id?: string;
  active_registration_label?: string;
  /** Set during an environment update or while a launch is waiting for its window. */
  launch_phase?: 'preparing' | 'updating_environment' | 'starting_app';
  launch_started_at_ms?: number;
  pe_architecture?: string;
  imported_graphics_dlls?: string[];
}

export interface AppearanceGuard {
  created_at?: string;
  registrations_revision?: string;
  registration_path?: string;
}

export interface AppAppearanceRequest extends AppearanceGuard {
  instance_id: string;
  registration_id?: string;
  name?: string;
  environment_name?: string;
  icon_action?: 'choose' | 'reset';
}

/**
 * Shared-folder resolution surfaced by GET /share-dir. `global` is
 * the user-chosen value persisted in settings.json (empty = unset).
 * `effective` is the resolved path the next launch will use, and
 * `source` explains which layer won the resolution.
 */
export interface ShareDirInfo {
  share_dir: string;
  effective: string;
  source: 'settings' | 'env' | 'default';
  fallback: string;
}

export interface InstancesResponse {
  instances: AppInstance[];
}

export type MockActionType = 'install' | 'open' | 'stop' | 'verify' | 'repair' | 'cleanup' | 'reinstall' | 'uninstall';
export type BridgeClientMode = BridgeMode;

export interface MockActionRecord {
  type: MockActionType;
  mode: BridgeMode;
  target: string;
  at: string;
}

export interface InstallAppRequest {
  prefix_library?: string;
  profile_slug: string;
  instance_id: string;
  installer_path?: string;
  /**
   * Layered env (wine prefix) the new install binds to. Defaults to
   * `"default"` server-side when omitted.
   */
  env_id?: string;
}

/** A Windows environment (`exevery-core env list`). The shell adds `instance_ids`. */
export interface EnvRecord {
  id: string;
  /** Human-readable name from `env list --json` (`display_name`). */
  label?: string;
  description?: string;
  created_at?: string;
  /** The apps in it; the environment cannot be deleted while there are any. */
  instance_ids?: string[];
  runtime_lock?: {
    manifest_id: string;
    manifest_revision: string;
    translation_engine: string;
  };
}

export interface EnvsResponse {
  envs: EnvRecord[];
}

export interface CreateEnvRequest {
  id: string;
  label?: string;
}

export interface DeleteEnvRequest {
  id: string;
}

export interface RuntimePreparation {
  ok: boolean;
  state: 'ready' | 'preparing' | 'failed' | 'missing';
  phase?: RuntimeInstallPhase;
  /** The user cancelled; it stops in a moment. */
  cancelling?: boolean;
  bytes?: { completed: number; total: number };
  code?: string;
  /** The runtime is here but Microsoft .NET is not; apps can be added without it. */
  dotnet_missing?: boolean;
  /** An earlier runtime is here, so this one is an update. */
  update?: boolean;
  download_bytes?: number;
  /** With `insufficient_disk_space`: how much has to be free. */
  needed_bytes?: number;
}

/** A file an install downloads, which the user can also fetch themselves. */
export interface RuntimeFile { name: string; url: string; size_bytes: number; ready: boolean }
export interface RuntimeFilesResponse { ok: boolean; files: RuntimeFile[] }

export type RuntimeInstallPhase = 'runtime_downloading' | 'runtime_verifying' | 'runtime_checking_space'
  | 'runtime_unpacking' | 'runtime_checking_archive' | 'runtime_extracting' | 'runtime_activating'
  | 'dotnet_downloading' | 'dotnet_installing';
export type CustomInstallPhase = 'downloading' | 'queued' | 'preparing' | 'starting' | 'installing' | 'ready_to_finish' | 'finishing' | 'cancelling'
  | RuntimeInstallPhase;
export interface RuntimeByteProgress {
  completed: number;
  total: number;
}
export type CustomInstallProgress = (phase: CustomInstallPhase, runtimePhases?: CustomInstallPhase[], runtimeBytes?: RuntimeByteProgress) => void;

export interface InstallationRecipe {
  id?: string;
  title?: string;
  revision?: number;
  code?: string;
  source: string;
  authored?: string;
  locale?: string;
}
export interface InstallationRecipeResponse {
  instance_id?: string;
  created_at?: string;
  recipe?: InstallationRecipe;
}
export interface InstallationFlow {
  script:string;
  packages:{filename:string; url:string; sha256:string}[];
}

export interface CustomInstallRequest {
  installation_flow?: InstallationFlow;
  prefix_library?: string;
  required_loopback?: string;
  installation_recipe?: InstallationRecipe;
  launcher_recipe?: string;
  library_scan?: string;
  library_scan_drives?: boolean;
  template_installer?: { expected: string; approved?: string };
  instance_id: string;
  display_name: string;
  primary_asset_path?: string;
  game_launcher?: boolean;
  folder_executable?: string;
  install_mode?: 'automatic' | 'semi-automatic';
  installer_arguments?: string[];
  /** Windows locale (e.g. `ja_JP.UTF-8`) set before the installer runs; omitted means Auto. */
  locale?: string;
  /** The Windows folder chosen to install in; an Inno Setup or NSIS installer opens with it filled in. */
  install_folder?: string;
}

export interface CustomLaunchTargetRequest {
  instance_id: string;
  label?: string;
  target_path: string;
  arguments?: string[];
}

/**
 * A program found after an install, as a row of the wizard's "Pick the app to
 * launch" step.
 */
export interface LaunchCandidate {
  name: string;
  windows_path: string;
  host_path: string;
  kind: 'exe' | 'lnk';
  shortcut_origin?: 'start_menu' | 'desktop' | 'other';
  install_evidence?: 'start_menu' | 'desktop' | 'process';
  install_change?: 'created' | 'replaced' | 'modified' | 'unchanged' | 'unknown';
  directory: string;
}

export interface LaunchCandidatesResponse {
  candidates: LaunchCandidate[];
}

export interface RecipeInstallReview {
  uiLanguage?: string;
  name: string;
  nameLabel: string;
  libraryLabel: string;
  languageLabel: string;
  libraries: {id:string; label:string}[];
  languages: {id:string; label:string}[];
  locale: string;
  startLabel?: string;
  shortcutLabel?: string;
  // Present when the recipe asks to read connected drives; off unless the user turns it on.
  driveLabel?: string;
  scanFolderNotice?: string;
  signIn?: { id: string; label: string; note: string };
  start: boolean;
  shortcut: boolean;
}

export interface RecipeInstallerSelection extends NativePathSelection {
  downloadedBytes?: number;
  selection?: {name:string; library:string; locale:string; start:boolean; shortcut:boolean; drives?:boolean; signInID?:string; trustSignIn?:boolean; scanFolderNotice?:string; install:boolean};
  installerDigest?: string;
}

export interface NativePathSelection {
  ok: true;
  cancelled: boolean;
  path: string;
}

export interface LifecycleGuard {
  instance_id: string;
  created_at: string;
  registrations_revision?: string;
  registration_id?: string;
  active_registration_id?: string;
  active_session_revision?: string;
}

export interface InstanceActionRequest {
  lifecycle_guard?: LifecycleGuard;
  record_fps?: boolean;
  instance_id: string;
}

export interface StopAppRequest {
  lifecycle_guard?: LifecycleGuard;
  session_id: string;
  session_file?: string;
}

export interface BridgeActionResult {
  ok: true;
  mode: BridgeMode;
  message: string;
  status?: 'ok' | 'cancelled';
  added?: boolean;
  removed?: boolean;
  registration_id?: string;
}

export interface FolderExecutableCandidate {
  name: string;
  relative_path: string;
  directory: string;
  depth: number;
  looks_like_installer: boolean;
  looks_like_stub: boolean;
}

export interface FolderExecutablesResponse {
  ok: boolean;
  folder_path: string;
  executables: FolderExecutableCandidate[];
}

export interface ExeInspectResponse {
  ok: boolean;
  is_directory?: boolean;
  exe_path?: string;
  exe_name?: string;
  folder_path: string;
  folder_name: string;
  relative_exe_path?: string;
  already_registered?: boolean;
  matched_instance_id?: string;
  matched_display_name?: string;
  matched_entrypoint?: string;
  looks_like_installer?: boolean;
  is_loose_in_common_dir?: boolean;
  icon_data_url?: string;
  architecture?: string;
  is_64bit?: boolean;
  imported_graphics_dlls?: string[];
}

export type ExeQuickLaunchMode = 'register-and-run' | 'quick-run-unregistered';

export interface ExeQuickLaunchRequest {
  exe_path: string;
  mode: ExeQuickLaunchMode;
  display_name?: string;
  engine_backend?: EngineBackendType;
  graphics_backend?: GraphicsBackendType;
}

export interface ContainerConfigResponse {
  source_removed?: boolean;
  ok: boolean;
  instance_id: string;
  engine_backend: EngineBackendType;
  container_config: ContainerConfig;
  display_status?: ContainerDisplayStatus | null;
  /** By exe name, whether a registered game declares its DPI awareness and so
   * sees every pixel already; one that cannot be read is missing. */
  games_declare_dpi?: Record<string, boolean>;
  prefix_path_override?: string;
  registrations?: ExecutableRegistration[];
  primary_registration_id?: string;
  active_registration_id?: string;
  active_registration_label?: string;
  /** Set during an environment update or while a launch is waiting for its window. */
  launch_phase?: 'preparing' | 'updating_environment' | 'starting_app';
  launch_started_at_ms?: number;
  pe_architecture?: string;
  imported_graphics_dlls?: string[];
}

export interface ContainerSurface {
  instance_id?: string;
  created_at?: string;
  active_registration_id?: string;
  active_program?: string;
  display_status?: ContainerDisplayStatus;
}

export interface ContainerDisplayStatus {
  program?: string;
  render_fps?: number;
  display_fps?: number;
  graph_target?: number;
  graph_adaptive?: boolean;
  p99_tenths_ms?: number;
  hitches?: number;
  fg_multiplier?: number;
  fg_state?: 'off' | 'starting' | 'running' | 'paused' | 'idle' | 'reduced' | 'failed' | 'too_slow' | 'game' | 'unavailable';
  latency_state?: 'active' | 'covered' | 'display' | 'slow' | 'waiting' | 'off' | 'inactive' | 'capture' | 'window' | 'failed';
  output_width: number;
  output_height: number;
  /** What each step did to the picture, worked out by the core; one that did nothing is missing. */
  steps?: { picture?: [number, number]; upscale?: PictureStep; fit?: PictureStep };
}

export type PictureStep = [number, number, number, number];

export interface SetContainerConfigRequest {
  display_guard?: {
    created_at?: string;
    registration_id?: string;
    registration_count?: number;
    registrations_revision?: string;
    expected?: string | number | boolean | boolean[] | string[];
    inherit_temporal?: boolean;
  };
  /** Registered library ID, or an empty string to return to the instance. */
  move_prefix_to_library?: string;
  /** A game's render resolution (by exe name): 100 (every pixel of the
   * display), 75, 67 or 50 percent, or `default` to leave it to the game. */
  game_performance_game?: string;
  game_performance?: 'on' | 'off' | 'reset' | 'default' | `${number}`;
  game_render_scale_game?: string;
  game_render_scale?: number | 'default';
  game_display_limit_game?: string;
  /** `default` follows the environment's display_resolution_limit. */
  game_display_limit?: DisplayResolutionLimit | 'default';
  game_d3d11_frame_latency_game?: string;
  game_d3d11_frame_latency?: 1 | 2;
  low_latency_fullscreen?: boolean | 'default';
  game_low_latency_fullscreen_game?: string;
  /** `default` follows low_latency_fullscreen. */
  game_low_latency_fullscreen?: 'on' | 'off' | 'default';
  game_picture_scaling_game?: string;
  game_picture_scaling?: PictureScaling | 'default';
  instance_id: string;
  engine_backend?: EngineBackendType;
  graphics_backend?: GraphicsBackendType;
  fex_avx?: boolean;
  fex_tso_mode?: FexTsoMode;
  sync_mode?: WineSyncMode;
  game_mode?: boolean;
  metal_hud?: boolean;
  mac_option_is_alt?: boolean;
  mac_left_option_key?: MacModifierKeyChoice;
  mac_right_option_key?: MacModifierKeyChoice;
  mac_left_command_key?: MacModifierKeyChoice;
  mac_right_command_key?: MacModifierKeyChoice;
  mac_command_is_ctrl?: boolean;
  max_frame_rate?: number;
  /** Seconds after a game has come up at which its launcher is closed; 0 leaves it open. */
  close_launcher_after?: number;
  /** A browser's bundle id, or `default`. */
  link_browser?: string;
  frame_generation?: number;
  stats_overlay?: StatsOverlayState;
  stats_overlay_shortcut?: string;
  stats_overlay_position?: StatsOverlayPosition;
  stats_overlay_size?: StatsOverlaySize;
  stats_overlay_background?: number;
  stats_overlay_mac_readings?: number;
  stats_overlay_item_changes?: Partial<Record<StatsOverlayItem | MacReading, 'on' | 'off'>>;
  stats_overlay_allow_empty?: boolean;
  stats_overlay_items?: StatsOverlayItem[];
  game_launcher?: boolean;
  metalfx?: boolean;
  metalfx_temporal?: boolean;
  metalfx_sharpening?: MetalFXSharpeningLevel;
  metalfx_scale?: MetalFXScale;
  display_resolution_limit?: DisplayResolutionLimit;
  display_modes?: string[];
  /** "all", "first", or a whole number of MiB; see runtime/shaderMemoryLimit.ts. */
  shader_memory_limit?: string;
  /** Graphics memory games are told of. */
  graphics_memory?: GraphicsMemory;
  mouselook_enabled?: boolean;
  /** Lock the pointer for every game, not only an old one shown fullscreen. */
  mouselook_always?: boolean;
  korean_account_support?: boolean;
  proxy_auto_detect?: boolean;
  /** Programs use the Visual C++ runtime they ship; unset follows the launcher catalog. */
  app_vcruntime?: boolean;
  cpu_cores?: CpuCores;
  cpu_clock?: CpuClock;
  cjk_font_replacements?: boolean;
  /** Open game controllers with the bundled SDL mappings (winebus "Map Controllers"); on unless false. */
  map_controllers?: boolean;
  launcher_controller_mouse?: boolean;
  /** How PlayStation and Nintendo controllers appear to games. */
  controller_identity?: 'xbox' | 'native';
  classic_aspect_ratio?: ClassicAspectRatio;
  classic_window_mode?: ClassicWindowMode;
  ddraw_wrapper?: DdrawWrapperChoice;
  classic_screen_filter?: ClassicScreenFilter;
  retina_mode?: boolean;
  high_dpi?: boolean;
  prefix_path_override?: string;
  custom_env?: Record<string, string>;
}

export interface ContainerDriveAddRequest {
  instance_id: string;
  letter: string;
  host_path: string;
  label?: string;
}

export interface ContainerDriveRemoveRequest {
  expected_path: string;
  expected_created_at?: string;
  instance_id: string;
  letter: string;
}

export interface ExternalDriveItem {
  id: string;
  name: string;
  hostPath: string;
  driveLetter: string;
  connected: boolean;
  mounted: boolean;
  autoMount: boolean;
  totalBytes: number;
  /** Free space; the shell sends it as `freeBytes`. */
  availableBytes?: number;
  freeBytes?: number;
  mountedContainerCount: number;
  failedContainerCount?: number;
  /** A folder connected as a drive, rather than a whole external volume. */
  isCustomFolder?: boolean;
}

/** A drive's free space, under either name the bridge uses. */
export function driveFreeBytes(d: { freeBytes?: number; availableBytes?: number }): number {
  return d.freeBytes ?? d.availableBytes ?? 0;
}

export interface StorageVolume {
  id: string;
  mountPath: string;
  name: string;
  totalBytes: number;
  freeBytes: number;
}

export interface StorageLocation {
  category: 'app' | 'cache' | 'app-data' | 'runtime' | 'environments' | 'windows' | 'games' | 'disk-image';
  path: string;
  mount_path: string;
  bytes: number | null;
  image_volumes?: Array<{ mount_path: string; total_bytes: number; free_bytes: number }>;
}

export interface StorageImageMaintenanceStatus {
  busy: boolean;
  canResize: boolean;
  hostingExeveryMounts?: string[];
  recovery?: { path: string; mountPath: string };
}

interface ReviewedStorageImage {
  path: string;
  mountPath: string;
  identity: string;
}

export type StorageImageChange =
  | { operation: 'resize'; path: string; sizeBytes: number; approvedImages?: ReviewedStorageImage[] }
  | { operation: 'compact' | 'reconnect'; path: string; approvedImages?: ReviewedStorageImage[] }
  | { operation: 'plan'; path: string };

export interface StorageImageChangeResult {
  ok: boolean;
  reclaimedBytes?: number;
  mountedImages?: ReviewedStorageImage[];
}

export type StorageHost = BundleInventory['hosts'][number];

export interface ExternalDrivesResponse {
  storageHosts?: StorageHost[];
  ok: boolean;
  drives: ExternalDriveItem[];
  macStorage?: { totalBytes: number; freeBytes: number };
  prefixLibraries?: PrefixLibraryVolume[];
  mounted_container_count: number;
  connected_drive?: ExternalDriveItem;
  drive?: ExternalDriveItem;
  disconnected?: string;
  cancelled?: boolean;
  message?: string;
}

export type BundleOperation = 'create' | 'copy' | 'move' | 'rename' | 'trash' | 'reconnect' | 'disconnect';
export interface BundleChange {
  operation: BundleOperation;
  id?: string;
  expectedName?: string;
  expectedHost?: string;
  name?: string;
  destination?: string;
  confirmation?: string;
}

export interface BundleInventory {
  localFreeBytes?: number;
  ok: boolean;
  hosts: { id: string; name: string; path: string; freeBytes: number; format: string; capacity: number }[];
  prefixLibraries: PrefixLibraryVolume[];
  originalKept?: boolean;
}

export interface PrefixLibraryVolume {
  hostID?: string;
  bundleName?: string;
  accessDenied?: boolean;
  id: string;
  name: string;
  connected: boolean;
  path?: string;
  freeBytes?: number;
  totalBytes?: number;
  /** In a storage image Exevery opens and closes itself. */
  image?: boolean;
  /** The connected drive holding that image. */
  driveName?: string;
}

/** Sent with `library_image_needed`: the drive is not APFS. */
export interface LibraryImageOffer {
  volumeName: string;
  format: string;
  exists: boolean;
  capacityBytes?: number;
}

export interface ConnectExternalDriveRequest {
  hostPath?: string;
  host_path?: string;
  driveLetter?: string;
  drive_letter?: string;
  name?: string;
  pickFolder?: boolean;
  pick_folder?: boolean;
}

export interface DisconnectExternalDriveRequest {
  id?: string;
  hostPath?: string;
  host_path?: string;
  driveLetter?: string;
  drive_letter?: string;
}

/** A program Windows' uninstall records list that nothing in the environment starts yet. */
export interface InstalledProgram {
  name: string;
  publisher?: string;
  /** Windows path of its folder. */
  folder: string;
  /** The same folder on the Mac, where the file picker starts. */
  folder_host_path: string;
  /** The program, when the record names one; otherwise the user picks it. */
  exe?: string;
}

/** A game a scan registered that its launcher no longer lists. */
export interface GoneGame {
  id: string;
  label: string;
}

export interface ContainerScanGamesResponse {
  ok: boolean;
  instance_id: string;
  discovered_count: number;
  registrations: ExecutableRegistration[];
  scan?: { installed_programs?: InstalledProgram[]; gone?: GoneGame[] };
}

export interface GameRecipeCommands {
  history: { recipe: {v:1; scope:'history'; remove?:string; group?:string} };
  defaults: { recipe: {v:1; scope:'defaults'} & Record<string,unknown> };
}

export interface GameRecipeResponse {
  targetStamp?: string;
  issue?: string;
  receiptId?: string;
  current?: {field:string; value:unknown; source:'program'|'default'|'recipe'|'modified'; id?:string}[];
  applied?: {id:string; batch?:string; time:number|null; parts:{scope:string; status?:'active'|'modified'|'overridden'|'unknown'; summary:{field:string; value:unknown}[]|null}[]}[];
  ok: true;
  token?: string;
  changes?: {field: string; before: unknown; after: unknown; target?:string}[];
  saved?: true;
}

export interface SetContainerGameOverrideRequest {
  override_guard?: {
    created_at?: string;
    registration_id: string;
    registrations_revision?: string;
    expected?: { path: string; args: string[]; launch_override: GameLaunchOverride };
  };
  instance_id: string;
  registration_id: string;
  graphics_backend?: GraphicsBackendType | '';
  launch_uri?: string;
  store_app_id?: string;
  prefer_direct_exe?: boolean;
  /** '' follows the environment's. */
  graphics_memory?: GraphicsMemory | '';
  /** The game's launch arguments; an empty list clears them. */
  args?: string[];
}

/** Where community recommendations come from: a pinned highball-db snapshot. */
export interface CommunitySourceInfo {
  name: string;
  url: string;
  commit: string;
  license: string;
  anticheat_source: string;
  anticheat_license: string;
}

export type CommunityProvenanceKind = 'maintainer_verified' | 'upstream_report' | 'community_report' | 'blocked';

export interface CommunityRendererRecommendation {
  /** highball-db's name for it. */
  upstream: string;
  /** Our graphics_backend value, when we ship that renderer. */
  backend?: GraphicsBackendType;
  available: boolean;
  unavailable_reason?: 'not_bundled' | 'not_supported';
}

export interface CommunityKnownIssue {
  symptom: string;
  cause?: string;
  fix?: string;
}

export interface CommunityGameRecommendation {
  id: string;
  title: string;
  status: string;
  provenance_kind: CommunityProvenanceKind;
  provenance: string;
  last_verified?: string;
  notes?: string;
  renderer?: CommunityRendererRecommendation;
  launch_args: string[];
  dropped_launch_args?: Array<{ value: string; reason: string }>;
  /** Informational only; Apply never writes these. */
  env?: Array<{ name: string; value: string }>;
  /** Informational only; Apply never writes these. */
  dll_overrides?: string[];
  dropped_settings: number;
  known_issues: CommunityKnownIssue[];
}

export interface CommunityAnticheatNotice {
  names: string[];
  verdict: 'blocked' | 'warning' | string;
  note?: string;
}

export interface CommunityRecommendation {
  steam_appid: string;
  entry?: CommunityGameRecommendation;
  anticheat?: CommunityAnticheatNotice;
}

export interface ContainerCommunityRecommendationsResponse {
  ok: boolean;
  instance_id: string;
  source: CommunitySourceInfo;
  /** Keyed by registration id; only Steam games highball-db knows appear. */
  recommendations: Record<string, CommunityRecommendation>;
}

export interface LaunchContainerMetalRequest {
  lifecycle_guard?: LifecycleGuard;
  record_fps?: boolean;
  instance_id: string;
  registration_id?: string;
}

export interface ContainerUtilityRequest {
  override_guard?: SetContainerGameOverrideRequest['override_guard'];
  lifecycle_guard?: LifecycleGuard;
  expected_created_at?: string;
  instance_id: string;
  utility: 'winecfg' | 'regedit' | 'open_drive_c' | string;
  arguments?: string[];
  registration_id?: string;
  /** add_program: a program from `installed_programs`, added without a picker. */
  installed_exe?: string;
  candidate_exe?: string;
  /** add_program: the folder the picker starts in. */
  start_folder?: string;
}

export interface PendingOpenFilesResponse {
  ok: boolean;
  files: string[];
  /** Finder supplies recipe text only. A null entry is an unreadable file. */
  recipe_files?: (string | null)[];
  recipe_applications?: Record<string,string>;
  /** What happened to launcher links macOS handed the shell since last poll. */
  launcher_link_notices?: Array<{ status?: string; launcher?: string; scheme?: string }>;
}

export interface OpenSourceNoticesResponse {
  ok: boolean;
  title: string;
  path?: string | null;
  markdown: string;
}

export type BridgeEventType =
  | 'bridge.ready'
  | 'instances.changed'
  | 'action.started'
  | 'action.progress'
  | 'action.finished'
  | 'envs.changed'
  | 'share_dir.changed'
  | 'shell.open-file'
  /** An app built on this one has more of them. */
  | (string & {});

/**
 * Coarse install stages, which the shell derives from exevery-core's progress
 * markers.
 */
export type InstallProgressStage =
  | 'preparing'
  | 'staging'
  | 'fetching_installer'
  | 'running_installer'
  | 'verifying'
  | 'finalizing';

export interface BridgeEvent {
  type: BridgeEventType | string;
  at?: string;
  action?: string;
  target?: string;
  ok?: boolean;
  message?: string;
  reason?: string;
  /** Present on `action.progress` events for install lifecycle. */
  stage?: InstallProgressStage;
  runtime_bytes?: RuntimeByteProgress;
  percent?: number;
  [key: string]: unknown;
}

export interface BridgeEventSubscription {
  close(): void;
}

export interface OpenAppResult extends BridgeActionResult {
}

export interface HealthResponse {
  ok: true;
  mode: 'mock-fixture' | 'test' | 'shell-http';
}
export type BridgeHealth = HealthResponse;

/** Disk, memory and CPU use (`exevery-core metrics report`), as raw numbers. */
export interface RuntimeMetricsDiskLayer {
  label: string;
  path: string;
  bytes: number;
  state: 'ready' | 'missing' | string;
}

/** One installed app's footprint, from `metrics report`. */
export interface RuntimeMetricsInstance {
  instance_id: string;
  bytes: number;
  exclusive_bytes?: number | null;
  windows_files_bytes?: number | null;
  windows_folder_bytes?: number | null;
  additional_bytes?: number | null;
  installer_bytes?: number;
  has_external_prefix?: boolean;
  /** Bytes under prefix/ — the Wine prefix, normally almost all of it. */
  prefix_bytes: number;
  /** What uninstalling this app would actually free. */
  reclaimable_bytes: number;
  /** Clone-aware size of the app's automatic backups. */
  backups_bytes?: number;
  /** Bytes on the app's shared folder. */
  share_bytes?: number;
  /** No readable instance.json: an install that died early and is missing from the app list. */
  incomplete?: boolean;
}

export interface RuntimeMetricsDisk {
  total_bytes: number;
  windows_base_bytes?: number;
  quota_bytes: number;
  quota_ratio_permille: number | null;
  layers: RuntimeMetricsDiskLayer[];
  /** Per-app breakdown of the instances layer, largest first. */
  instances?: RuntimeMetricsInstance[];
}

export interface RuntimeMetricsHostProcess {
  pid: number;
  command: string;
  rss_bytes: number;
  cpu_percent_x10: number;
}

export interface RuntimeMetrics {
  schema_version: number;
  captured_at_unix_seconds: number;
  data_dir: string;
  settings: { disk_quota_bytes: number };
  disk: RuntimeMetricsDisk;
  processes: {
    host_processes: RuntimeMetricsHostProcess[];
  };
  warnings: string[];
}

/** One prefix snapshot (`exevery-core snapshot list`), newest first. */
export interface SnapshotInfo {
  id: string;
  instance_id: string;
  /** `manual`, `pre-migration`, `pre-install` or `pre-restore`. */
  reason: string;
  created_at: string;
  created_at_unix: number;
  runtime_revision?: string | null;
  file_count: number;
  bytes: number;
  exclusions: { path: string; kind: string }[];
  method: string;
}

export interface SnapshotListResponse {
  ok: boolean;
  instance_id: string;
  snapshots: SnapshotInfo[];
  retention?: { keep: number; keeps_oldest_pre_migration: boolean };
  /** The last automatic snapshot attempt, including why it was skipped. */
  last_auto?: {
    reason: string;
    at: string;
    status: 'created' | 'skipped';
    snapshot?: string;
    skipped_reason?: string;
  } | null;
}

export interface SnapshotActionResponse {
  ok: boolean;
  instance_id: string;
  snapshot?: SnapshotInfo;
  restored?: string;
  pre_restore?: string;
  deleted?: string;
  /** Game libraries left out of snapshots; a restore keeps the current ones. */
  game_trees?: { path: string; kind: string; status: string }[];
  retention_deleted?: string[];
}

export interface ExeveryBridge {
  /** A recipe's text from a file the user picks; `cancelled` when they pick none. */
  openRecipeFile?(): Promise<{ cancelled: boolean; text: string }>;
  saveRecipeFile?(body: { name: string; text: string }): Promise<{ cancelled: boolean }>;
  /** This app's and runtime's versions, for recipes that need a certain one. */
  getHostVersions?(): Promise<{ host?: { runtime?: string; app?: string } }>;
  readonly actions: MockActionRecord[];
  readonly mode: BridgeMode;
  readonly label: string;
  health(): Promise<HealthResponse>;
  getCatalog(): Promise<CatalogResponse>;
  getInstances(options?: { currentSettings?: boolean }): Promise<InstancesResponse>;
  /**
   * One resource report, polled at a slow interval. A rejected promise is
   * transient.
   */
  getRuntimeMetrics(): Promise<RuntimeMetrics>;
  installApp(request: InstallAppRequest): Promise<BridgeActionResult>;
  /** The Windows environments, with the apps in each. */
  getEnvs(): Promise<EnvsResponse>;
  createWindowsEnvironment?(name: string): Promise<{ ok: boolean; instance_id: string }>;
  createEnv(request: CreateEnvRequest): Promise<BridgeActionResult>;
  deleteEnv(request: DeleteEnvRequest): Promise<BridgeActionResult>;
  customInstallApp(request: CustomInstallRequest, onProgress?: CustomInstallProgress): Promise<BridgeActionResult>;
  controlCustomInstall?(instanceId: string, action: 'retry' | 'cancel' | 'finish'): Promise<BridgeActionResult>;
  customRegisterLaunchTarget(request: CustomLaunchTargetRequest): Promise<BridgeActionResult>;
  setAppAppearance?(request: AppAppearanceRequest): Promise<{ ok: boolean; cancelled?: boolean }>;
  selectFile?(registrationInstanceId?: string): Promise<NativePathSelection>;
  downloadInstaller?(source: { filename: string; url: string; terms?:string; pageOnly?:boolean; review?:RecipeInstallReview }): Promise<RecipeInstallerSelection | { local: true }>;
  selectRecipeInstaller?(source: string, values?:Record<string,unknown>, review?:RecipeInstallReview): Promise<RecipeInstallerSelection | { local: true }>;
  selectFolder?(): Promise<NativePathSelection>;
  /** Read the global shared folder setting + effective resolution. */
  getShareDir?(): Promise<ShareDirInfo>;
  /** Write (or clear, by passing empty string) the global shared folder. */
  setShareDir?(value: string): Promise<BridgeActionResult>;
  /** Write (or clear) a per-instance shared-folder override. */
  setInstanceShareDirOverride?(instanceID: string, value: string, expected: { expected_created_at: string; expected_override: string }): Promise<BridgeActionResult>;
  /** Write the disk quota exevery-core enforces on install. `0` clears it. */
  setDiskQuotaGB?(gb: number): Promise<BridgeActionResult>;
  getWindowsRuntimes?(): Promise<WindowsRuntimesInfo>;
  getDotnet?(instanceId?: string): Promise<DotnetInfo>;
  setDotnetEnabled?(enabled: boolean): Promise<DotnetInfo>;
  /** Installs Microsoft .NET into an app's prefix (minutes; the app must not run). */
  installDotnet?(instanceId: string, guard: LifecycleGuard, expectedPrefix: string): Promise<DotnetInfo>;
  getLauncherLinks?(): Promise<LauncherLinksInfo>;
  claimLauncherLink?(scheme: string): Promise<LauncherLinksInfo>;
  getWebLinks?(): Promise<WebLinksInfo>;
  claimWebLink?(scheme: string): Promise<WebLinksInfo>;
  getLauncherCertificates?(): Promise<LauncherCertificatesInfo>;
  trustLauncherCertificate?(id: string, instanceID?: string): Promise<LauncherCertificatesInfo>;
  downloadWindowsRuntimes?(): Promise<{accepted: boolean}>;
  setWindowsRuntimesEnabled?(enabled: boolean): Promise<WindowsRuntimesInfo>;
  addWindowsRuntimeUserFile?(path: string): Promise<WindowsRuntimesInfo>;
  removeWindowsRuntimeUserFile?(name: string, arch: 'x86' | 'x64', sha256: string): Promise<WindowsRuntimesInfo>;
  /** Open a folder in macOS Finder. */
  openInFinder?(path: string, createIfMissing?: boolean): Promise<BridgeActionResult>;
  /**
   * Scan a freshly installed instance's wineprefix for likely launch
   * targets (.exe / .lnk) and return them ranked. Used by the
   * post-install wizard step.
   */
  getLaunchCandidates?(instance_id: string, scope?: 'library'): Promise<LaunchCandidatesResponse>;
  listFolderExecutables?(folder_path: string): Promise<FolderExecutablesResponse>;
  installerChecksum?(path: string): Promise<{sha256:string}>;
  inspectExe?(exe_path: string): Promise<ExeInspectResponse>;
  quickLaunchExe?(request: ExeQuickLaunchRequest): Promise<OpenAppResult>;
  getPendingOpenFiles?(): Promise<PendingOpenFilesResponse>;
  getOpenSourceNotices?(): Promise<OpenSourceNoticesResponse>;
  getLiveDiagnosticLogs?(request?: LiveDiagnosticLogsRequest): Promise<LiveDiagnosticLogsResponse>;
  exportDiagnosticsBundle?(request?: ExportDiagnosticsBundleRequest): Promise<ExportDiagnosticsBundleResponse>;
  /** "Create support report": one redacted zip for an instance (host-metal included), saved and shown in Finder. */
  createSupportBundle?(request: CreateSupportBundleRequest): Promise<CreateSupportBundleResponse>;
  setInstanceLocale?(instanceID: string, locale: string): Promise<BridgeActionResult>;
  listSnapshots?(instanceID: string): Promise<SnapshotListResponse>;
  createSnapshot?(instanceID: string, guard?: LifecycleGuard): Promise<SnapshotActionResponse>;
  restoreSnapshot?(instanceID: string, snapshotID: string, guard?: LifecycleGuard): Promise<SnapshotActionResponse>;
  deleteSnapshot?(instanceID: string, snapshotID: string, guard?: LifecycleGuard): Promise<SnapshotActionResponse>;
  setInstanceFont?(instanceID: string, path: string): Promise<BridgeActionResult>;
  changeInstanceExecutable?(instanceID: string, relativeExePath: string): Promise<BridgeActionResult>;
  getContainerSurface?(instance_id: string): Promise<ContainerSurface>;
  getInstallationRecipe?(instance_id: string): Promise<InstallationRecipeResponse>;
  getContainerConfig?(instance_id: string): Promise<ContainerConfigResponse>;
  getLoopbackAliases?(instance_id: string): Promise<{ addresses: Array<{ address: string; active: boolean; saved: boolean; required?: boolean }> }>;
  saveLoopbackAlias?(instance_id: string, address: string, previous_address?: string): Promise<{ ok: boolean }>;
  applyLoopbackAlias?(instance_id: string, address: string): Promise<{ ok: boolean; cancelled?: boolean }>;
  /** How the instance's last 3D Metal session ended (crash, quick close, normal exit). */
  getContainerLastExit?(instance_id: string): Promise<ContainerLastExit>;
  getContainerWindows?(instance_id: string): Promise<ContainerWindowsResponse>;
  getContainerTasks?(instance_id: string): Promise<WindowsTasks>;
  actContainerTask?(instance_id: string, operation: WindowsTaskOperation): Promise<{ok:boolean; status:string}>;
  getContainerUsage?(instance_id: string, identifyGames?: boolean): Promise<ContainerUsageResponse>;
  getSystemUsage?(): Promise<SystemUsageResponse>;
  /** Whether the Windows runtime is ready, and how far getting it ready is. */
  getRuntimePreparation?(): Promise<RuntimePreparation>;
  /** The same, starting the download; only for the user pressing Install. */
  startRuntimePreparation?(): Promise<RuntimePreparation>;
  /** Stops a download; what has arrived stays for the next time. */
  cancelRuntimePreparation?(): Promise<RuntimePreparation>;
  getRuntimeFiles?(): Promise<RuntimeFilesResponse>;
  /** Asks for a file the user fetched and takes it when it is a needed one. */
  addRuntimeFile?(): Promise<RuntimeFilesResponse>;
  actContainerWindow?(instance_id: string, target: string, action: ContainerWindowAction | ContainerTrayClick, window_guard?: ContainerWindowGuard): Promise<ContainerWindowActResponse>;
  /** Read-only: community notes for this container's Steam games. */
  getContainerCommunityRecommendations?(instance_id: string): Promise<ContainerCommunityRecommendationsResponse>;
  /** Size of an app's shader caches; `clearShaderCache` empties them (refused while it runs). */
  getShaderCache?(instance_id: string): Promise<ShaderCacheInfo>;
  clearShaderCache?(instance_id: string): Promise<ShaderCacheInfo>;
  setContainerConfig?(request: SetContainerConfigRequest): Promise<ContainerConfigResponse>;
  /** The displays, and what the player chose about them. */
  getDisplays?(): Promise<DisplaysState>;
  /** Fails when it names a display that is not connected. */
  setDisplays?(request: DisplayRequest): Promise<DisplaysState>;
  /** The game controllers macOS has connected. */
  getControllers?(): Promise<{ ok: boolean; controllers: ConnectedController[] }>;
  /** Artwork already on this Mac for a library item. Nothing is downloaded. */
  getLibraryArtwork?(instance_id: string, kind: LibraryArtworkKind, registration_id?: string, size?: 'card'): Promise<LibraryArtworkResponse>;
  /** What the user wants to see behind a game or app. */
  getLibraryBackground?(instance_id: string, registration_id?: string): Promise<LibraryBackground>;
  setLibraryBackground?(change: LibraryBackgroundChange): Promise<LibraryBackground>;
  /** The loop a game's launcher plays behind it, when it keeps one on this Mac. */
  getLibraryVideo?(instance_id: string, registration_id: string): Promise<Blob | null>;
  addContainerDrive?(request: ContainerDriveAddRequest): Promise<ContainerConfigResponse>;
  removeContainerDrive?(request: ContainerDriveRemoveRequest): Promise<ContainerConfigResponse>;
  getStorageImageMaintenance?(): Promise<StorageImageMaintenanceStatus>;
  changeStorageImage?(request: StorageImageChange): Promise<StorageImageChangeResult>;
  revealStorageImage?(path: string): Promise<{ ok: boolean }>;
  getStorageLocations?(refresh?: boolean): Promise<{ locations: StorageLocation[] }>;
  getStorageVolumes?(): Promise<{ volumes: StorageVolume[] }>;
  storageBundles?(change?: BundleChange): Promise<BundleInventory>;
  /** Only an explicit library ID can reopen a disconnected storage image. */
  getExternalDrives?(libraryId?: string): Promise<ExternalDrivesResponse>;
  attachPrefixLibrary?(path: string, createImage?: boolean, host?: StorageHost): Promise<{ ok: boolean; attachedID?: string; prefixLibraries: PrefixLibraryVolume[] }>;
  disconnectPrefixLibrary?(id: string): Promise<{ ok: boolean; prefixLibraries: PrefixLibraryVolume[] }>;
  connectExternalDrive?(request?: ConnectExternalDriveRequest): Promise<ExternalDrivesResponse>;
  disconnectExternalDrive?(request: DisconnectExternalDriveRequest): Promise<ExternalDrivesResponse>;
  scanContainerGames?(instance_id: string, drives?: boolean): Promise<ContainerScanGamesResponse>;
  gameRecipe?(request: {
    instance_id: string;
    registration_id: string;
    game_recipe: GameRecipeCommands[keyof GameRecipeCommands] & {confirm?:string; diagnose?:boolean};
  }): Promise<GameRecipeResponse>;
  setContainerGameOverride?(request: SetContainerGameOverrideRequest): Promise<BridgeActionResult>;
  launchContainerMetal?(request: LaunchContainerMetalRequest): Promise<OpenAppResult>;
  runContainerUtility?(request: ContainerUtilityRequest): Promise<BridgeActionResult>;
  openApp(request: InstanceActionRequest): Promise<OpenAppResult>;
  stopApp(request: StopAppRequest): Promise<BridgeActionResult>;
  verifyApp(request: InstanceActionRequest): Promise<BridgeActionResult>;
  repairApp(request: InstanceActionRequest): Promise<BridgeActionResult>;
  cleanupApp(request: InstanceActionRequest): Promise<BridgeActionResult>;
  reinstallApp(request: InstanceActionRequest): Promise<BridgeActionResult>;
  uninstallApp(request: InstanceActionRequest & { expect_unrecorded?: boolean }): Promise<BridgeActionResult>;
  subscribeEvents?(
    onEvent: (event: BridgeEvent) => void,
    onError?: (error: Event) => void
  ): BridgeEventSubscription;
}

/**
 * Launcher links (battlenet://, steam://…): whether macOS opens them with
 * Exevery, which hands them to the Windows launcher that registered them.
 */
export interface LauncherLinkRow {
  scheme: string;
  launcher: string;
  handled_by_exevery: boolean;
  handler_name?: string;
}

/**
 * A link scheme a Windows app registered in an environment (`neople:`),
 * opened from the browser through Exevery Links once the user allows it.
 */
export interface WebLinkRow {
  scheme: string;
  apps: string[];
  instances: Array<{ instance_id: string; display_name: string; handler_path: string }>;
  handled_by_exevery: boolean;
  /** The Mac app macOS opens the scheme with now, when it is not Exevery. */
  handler_name?: string;
}

export interface WebLinksInfo {
  launcher_schemes?: string[];
  ok: boolean;
  links: WebLinkRow[];
}

export interface LauncherLinksInfo {
  ok: boolean;
  /** False for a development binary, which cannot be a URL handler. */
  can_claim: boolean;
  links: LauncherLinkRow[];
  addresses?: Array<{ launcher:string; address:string; active:boolean }>;
}

/**
 * Launcher certificates: the self-signed certificate a launcher's loopback
 * sign-in server presents (Battle.net: localbattle.net). Trusting it in the
 * Mac keychain lets Safari hand a browser sign-in back to the launcher.
 */
export interface LauncherCertificateRow {
  id: string;
  launcher: string;
  hostname: string;
  status: 'trusted' | 'untrusted' | 'not_found';
}

export interface LauncherCertificatesInfo {
  pending?: boolean;
  ok: boolean;
  certificates: LauncherCertificateRow[];
}

/** Microsoft .NET Framework 4.8 for new apps (exevery-core `dotnet status`). */
export interface DotnetInfo {
  enabled: boolean;
  downloads_ready: boolean;
  base_ready: boolean;
  /** With an instance: whether its prefix has Microsoft's .NET. */
  instance_id?: string;
  installed?: boolean;
}

export interface WindowsRuntimesInfo {
  ok: boolean;
  enabled: boolean;
  packs: { pack_id: string; ready: boolean; cache_dir: string; common?: boolean; urls?: string[] }[];
  /**
   * DLLs the user added in Settings, given to every app at launch where
   * Wine has no file by that name.
   */
  user_files?: WindowsRuntimeUserFile[];
}

export interface WindowsRuntimeUserFile {
  name: string;
  arch: 'x86' | 'x64';
  size_bytes: number;
  sha256: string;
}

export type DiagnosticLogSource = 'all' | 'wine' | 'fex' | 'dxmt' | 'shell';

export interface LiveDiagnosticLogsRequest {
  source?: DiagnosticLogSource;
  tail?: number;
  instance_id?: string;
}

export interface LiveDiagnosticLogEntry {
  source: Exclude<DiagnosticLogSource, 'all'> | string;
  file: string;
  line: string;
}

export interface LiveDiagnosticLogsResponse {
  ok: boolean;
  source: DiagnosticLogSource | string;
  tail: number;
  sanitized: boolean;
  privacy_notice: string;
  entries: LiveDiagnosticLogEntry[];
  lines: string[];
}

export interface ExportDiagnosticsBundleRequest {
  instance_id?: string;
  reveal_in_finder?: boolean;
}

export interface ExportDiagnosticsBundleResponse {
  ok: boolean;
  bundle_dir: string;
  archive_path: string;
  manifest_path: string;
  manifest_summary: string;
  included_files: string[];
  excluded_items: string[];
  sanitized: boolean;
  privacy_notice: string;
}

/** POST /api/diagnostics/support-bundle (shell → `exevery-core support-bundle`). */
export interface CreateSupportBundleRequest {
  instance_id: string;
  /** Defaults to true: the saved zip is selected in Finder. */
  reveal_in_finder?: boolean;
}

export interface CreateSupportBundleResponse {
  ok: boolean;
  status: string;
  instance_id: string;
  zip_path: string;
  zip_bytes: number;
  /** Log files included, newest first. */
  files: number;
  /** Redactions per category (`mac_user_name`, `email`, `secret`, ...). */
  removed: Record<string, number>;
  removed_total?: number;
  within_limit?: boolean;
  revealed?: boolean;
}

export type ContainerLastExitVerdict =
  | 'running'
  | 'stopped_by_user'
  | 'exited'
  | 'crashed'
  | 'exited_quickly'
  | 'failed_to_start';

/** Pictures a launcher keeps on this Mac for one of its games; `icon` is the program's own, at its largest. */
export type LibraryArtworkKind = 'cover' | 'hero' | 'logo' | 'icon';
export interface LibraryArtworkResponse {
  ok: boolean;
  /** Missing when there is no such picture. */
  data_url?: string;
  /** The launcher's server is being asked for it: ask again in a moment. */
  pending?: boolean;
  /** A wide picture that has the game's title in it. */
  titled?: boolean;
}

export type LibraryBackgroundSource = 'automatic' | 'wide' | 'box' | 'own' | 'none';
export interface LibraryBackground {
  ok: boolean;
  /** The file dialog was closed; nothing changed. */
  cancelled?: boolean;
  source: LibraryBackgroundSource;
  /** The part that stays in view, in percent; missing where nobody chose. */
  x?: number;
  y?: number;
  /** How much darker, 0 to 80 percent. */
  dim: number;
  /** The address of the user's own picture, shown or not. */
  picture?: string;
}
export interface LibraryBackgroundChange extends AppearanceGuard {
  instance_id: string;
  registration_id?: string;
  /** Ask for a file, take the one at `path`, or forget it all. */
  action?: 'choose' | 'use' | 'reset' | 'installed';
  path?: string;
  source?: LibraryBackgroundSource;
  x?: number;
  y?: number;
  dim?: number;
}

export interface ContainerWindow {
  /** The window handle, hexadecimal; the target is `window:<hwnd>`. */
  hwnd: string;
  pid: number;
  exe: string;
  title: string;
  class: string;
  visible: boolean;
  minimized: boolean;
  maximized: boolean;
  foreground: boolean;
  width: number;
  height: number;
  /** Current native presentation scale. Omitted for windows without zoom support. */
  zoom?: 100 | 150 | 200;
}

/** A notification-area (tray) icon of a running app; the target is `tray:<owner>:<id>`. */
export interface ContainerTrayIcon {
  owner: string;
  id: number;
  pid: number;
  exe: string;
  tip: string;
  hidden: boolean;
  /** Side of the square image, when there is one. */
  image_size?: number;
  /** The image, bottom-up BGRA with alpha, base64. */
  image_bgra?: string;
}

export interface ContainerWindowGuard extends Pick<ContainerWindow, 'pid' | 'exe' | 'class'> {
  session_revision: string;
}

export interface ContainerWindowsResponse {
  session_revision?: string | null;
  ok: boolean;
  /** running; not_running (no session); unsupported (the runtime predates the helper); failed. */
  status: 'running' | 'not_running' | 'unsupported' | 'failed';
  instance_id: string;
  can_recover?: boolean;
  windows: ContainerWindow[];
  tray: ContainerTrayIcon[];
}

/** What a set of Windows processes uses right now. */
export interface ResourceUsage {
  ok: boolean;
  process_count: number;
  /** Physical footprint of the processes, summed. */
  memory_bytes: number;
  /** Tenths of a percent of one core, summed; absent until an interval has been measured. */
  cpu_percent_x10?: number;
  /** The Mac's cores and memory, so a meter can show a share. */
  cpu_cores?: number;
  memory_total_bytes?: number;
}

/** Local only. Never forward the executable name or fingerprint to the API. */
export interface ObservedProduct {
  store: 'gog' | 'ubisoft' | 'product' | 'binary' | 'registration';
  game_id: string;
  exe: string;
  registration?: string;
  version?: string;
  fps: number;
  low?: number;
}

export interface WindowsTask {
  name: string;
  pid: number;
  started: string;
  cpu_100ns?: number;
  sample_ms?: number;
  private_bytes?: number;
  allowed: boolean;
  state?: number;
}
export interface WindowsTasks {
  ok: boolean;
  status: string;
  instance_id: string;
  session_revision?: string;
  processes?: WindowsTask[];
  services?: WindowsTask[];
  services_available?: boolean;
}
export interface WindowsTaskOperation extends Pick<WindowsTask, 'name'|'pid'|'started'> {
  action: 'end-task'|'stop-service';
  session_revision: string;
}

/** One environment's processes (`GET /containers/usage`). */
export interface ContainerUsageResponse extends ResourceUsage {
  /** Observed display FPS in tenths per matched executable registration. */
  display_fps_x10?: Record<string, number>;
  low_fps_x10?: Record<string, number>;
  game_products?: ObservedProduct[];
  compatibility_host?: { chip: string; macos: number; memory_gb: number; runtime: number };
  instance_id: string;
}

/** Everything Exevery is running (`GET /system/usage`). */
export interface SystemUsageResponse extends ResourceUsage {
  /** The whole Mac's GPU load: macOS gives no per-app figure. Absent when not reported. */
  gpu_percent?: number;
}

export type ContainerWindowAction = 'focus' | 'recover' | 'minimize' | 'maximize' | 'restore' | 'show' | 'close'
  | 'zoom-100' | 'zoom-150' | 'zoom-200';
export type ContainerTrayClick = 'left' | 'right' | 'double';

export interface ContainerWindowActResponse {
  ok: boolean;
  status: 'done' | 'not_found' | 'not_running' | 'unsupported' | 'failed';
  instance_id: string;
  target: string;
  action: string;
}

export interface ContainerLastExit {
  ok: boolean;
  instance_id: string;
  verdict: ContainerLastExitVerdict | null;
  registration_id?: string | null;
  ended_at_unix?: number;
  duration_secs?: number;
  exception_codes?: string[];
  /** The newest process the runner stopped to keep the Mac from running out of memory. */
  memory_guard?: { process_name: string; reason: string; footprint_mb: number; at_unix: number } | null;
  log_path?: string;
}

export interface ShaderCacheInfo {
  ok: boolean;
  instance_id: string;
  bytes: number;
  cleared_bytes: number;
}

export type DisplayUse = 'always' | 'ask' | 'never';
/** Ids are macOS's display UUIDs; `mac` is the Mac's own. */
export interface DisplaysState {
  ok: boolean;
  /** The other displays ever connected, in the player's order. */
  displays: { id: string; name: string; use: DisplayUse; connected: boolean; last_seen: number }[];
  /** The Mac's own; the main one while its lid is closed. */
  home: { id: string; name: string; built_in: boolean };
  connected: number;
  /** Where games are, or open next. */
  here: string;
  /** By `<instance>/<registration>`: a display's id or `mac`. */
  games: Record<string, string>;
  /** Only in answer to `question`: the displays to ask about. */
  ask?: { id: string; name: string }[];
}
export type DisplayRequest =
  | { action: 'question'; instance_id?: string; registration_id?: string }
  | { action: 'answer'; display: string; asked: string[]; remember: boolean }
  | { action: 'move' | 'forget'; display: string }
  | { action: 'use'; display: string; use: DisplayUse }
  | { action: 'order'; order: string[] }
  | { action: 'game'; instance_id: string; registration_id: string; display: string };
