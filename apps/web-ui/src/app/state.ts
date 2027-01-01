import type { SheetEdit } from './sheetEdits';
import type {
  GoneGame,
  InstalledProgram,
  RuntimePreparation,
    CommunityRecommendation,
  CommunitySourceInfo,
  CustomInstallPhase,
  RuntimeByteProgress,
  SnapshotListResponse,
  AppInstance,
  CatalogApp,
    EnvRecord,
  ExeInspectResponse,
  ExportDiagnosticsBundleResponse,
  ExternalDriveItem,
  LibraryImageOffer,
  PrefixLibraryVolume,
  FolderExecutableCandidate,
  LaunchCandidate,
  LiveDiagnosticLogEntry,
  ExeveryBridge,
  RuntimeMetrics,
  StorageLocation,
  StorageImageMaintenanceStatus,
  StorageImageChange,
  StorageImageChangeResult,
  StorageVolume,
      WindowsRuntimesInfo,
  LauncherLinksInfo,
  LauncherCertificatesInfo,
    ShareDirInfo,
  WebLinkRow,
  WebLinksInfo,
  DisplaysState,
} from '../bridge/types';
import { type LibraryOpenSessionState } from '../runtime/openSessionState';
import { type LiveLogFilterPill } from '../runtime/diagnosticLog';
import { type LibraryFilterChip } from '../runtime/libraryFilter';
import { type ObservedInstallStage, type UnifiedInstallStageName } from '../runtime/progress';
import { type SupportBundleOutcome } from '../runtime/supportBundle';
import { type InstallStageName } from './install';

export type Page = 'library' | 'recipes' | 'containers' | 'system' | 'help';

interface SnapshotPanelState {
  installation?: string;
  listError?: boolean;
  loading?: boolean;
  data?: SnapshotListResponse;
  /** What is in progress: `create`, or `restore:<id>` / `delete:<id>`. */
  busy?: string;
  message?: { text: string; cls: string };
}

export interface AppEntry {
  installOptions?: import('./installOptions').ProfileOptions;
  app: CatalogApp;
  instance: AppInstance | undefined;
  session: LibraryOpenSessionState;
  actionFeedback?: { message: string; cls: string; registrationId?: string };
  installStage?: UnifiedInstallStageName;
  observedInstallStages?: ObservedInstallStage[];
  observedInstallBytes?: RuntimeByteProgress;
  installMessage?: string;
  progressStartedAtMs?: number;
}

export type CustomInstallStep = 'drop' | 'confirm' | 'installing' | 'installer-finished' | 'pick-launch' | 'web-links' | 'done';
type CustomPrimaryKind = 'installer-file' | 'portable-folder' | 'unknown';

export interface CustomInstallWizardState {
  recipeName?: string;
  recording?: import('../community/recording').Recording;
  launcherRecipe?: string;
  installOptions?: import('./installOptions').ProfileOptions;
  recipeDialog?: boolean;
  launcherSetup?: import('../community/automate').LauncherSetup;
  environmentCode?: string;
  communityTemplate?: import('../community/library').Item;
  ruleStatus?: 'running' | 'applied' | 'failed';
  folderScan?: number;
  installerReview?: import('../community/environment').InstallerReview;
  createMacShortcut?: boolean;
  shortcutPending?: boolean;
  shortcutError?: string;
  shortcutLabel?: string;
  shortcutTarget?: string;
  step: CustomInstallStep;
  launcherCatalogId?: string;
  gameLauncher?: boolean;
  primaryPath: string;
  primaryKind: CustomPrimaryKind;
  displayName: string;
  installType: 'folder-manual' | 'single-file';
  installMode: 'automatic' | 'semi-automatic';
  folderExecutableOverride: string;
  folderExecutables?: FolderExecutableCandidate[];
  folderExecutablesLoading?: boolean;
  folderExecutablesError?: string;
  installerArgs: string;
  /**
   * Windows locale the installer and the app run under; `auto` follows
   * this Mac. Chosen before install because installers write text in the
   * system code page, so changing it afterwards can be too late.
   */
  locale: string;
  instanceId: string;
  installStage?: InstallStageName;
  installPhase?: CustomInstallPhase;
  installRuntimePhases?: CustomInstallPhase[];
  installRuntimeBytes?: RuntimeByteProgress;
  installCancelled?: boolean;
  finishedWithoutProgram?: boolean;
  existingEnvironmentId?: string;
  installError?: string;
  /**
   * Where the user chose to install, as the Windows folder to give the
   * installer when it asks (`E:\\Games\\Name` on an external drive);
   * shown while it runs. Unset for this Mac (the installer's own default).
   */
  installFolderHint?: string;
  installDriveId?: string;
  openAfterSetup?: boolean;
  /** The recipe whose drive access the user allowed. */
  scanDrivesAllowed?: object;
  signInConsent?: string;
  applyRecipeSettings?: boolean;
  installDotnetAfter?: boolean;
  installerComponent?: { script:string; path:string; installed?:string };
  rememberFolder?: boolean;
  recipeError?: string;
  finishingRecipe?: boolean;
  candidates?: LaunchCandidate[];
  candidatesError?: string;
  candidatesLoading?: boolean;
  selectedCandidate?: LaunchCandidate;
  manualLaunchTarget: string;
  launchArgs: string;
  registerError?: string;
  registering?: boolean;
  /** The program was started from the last step ("Register and start"). */
  startedAfterRegister?: boolean;
  /**
   * Installed as a game started from its website (a plugin that registers a
   * link scheme): the last step allows its links instead of picking a program.
   */
  webStart?: boolean;
  webLinks?: WebLinkRow[];
  webLinksBusy?: boolean;
  webLinksError?: string;
  /** Which steps have their Advanced disclosure open, kept across re-renders. */
  advancedOpen: Partial<Record<CustomInstallStep, boolean>>;
}

/**
 * Windows locales an app can run under. No language comes first: Auto follows
 * this Mac, and the rest are sorted by English name.
 */
export const WINDOWS_LOCALE_OPTIONS: ReadonlyArray<{ value: string; label: string }> = [
  { value: 'auto', label: 'Auto (System Default)' },
  { value: 'ar_SA.UTF-8', label: 'العربية (Arabic · CP1256)' },
  { value: 'zh_CN.UTF-8', label: '简体中文 (Chinese, Simplified · GBK)' },
  { value: 'zh_TW.UTF-8', label: '繁體中文 (Chinese, Traditional · Big5)' },
  { value: 'en_US.UTF-8', label: 'English (US · CP1252)' },
  { value: 'fr_FR.UTF-8', label: 'Français (French · CP1252)' },
  { value: 'de_DE.UTF-8', label: 'Deutsch (German · CP1252)' },
  { value: 'el_GR.UTF-8', label: 'Ελληνικά (Greek · CP1253)' },
  { value: 'he_IL.UTF-8', label: 'עברית (Hebrew · CP1255)' },
  { value: 'it_IT.UTF-8', label: 'Italiano (Italian · CP1252)' },
  { value: 'ja_JP.UTF-8', label: '日本語 (Japanese · Shift-JIS)' },
  { value: 'ko_KR.UTF-8', label: '한국어 (Korean · CP949)' },
  { value: 'pl_PL.UTF-8', label: 'Polski (Polish · CP1250)' },
  { value: 'pt_BR.UTF-8', label: 'Português (Portuguese · CP1252)' },
  { value: 'ru_RU.UTF-8', label: 'Русский (Russian · CP1251)' },
  { value: 'es_ES.UTF-8', label: 'Español (Spanish · CP1252)' },
  { value: 'th_TH.UTF-8', label: 'ไทย (Thai · CP874)' },
  { value: 'tr_TR.UTF-8', label: 'Türkçe (Turkish · CP1254)' },
  { value: 'uk_UA.UTF-8', label: 'Українська (Ukrainian · CP1251)' },
  { value: 'vi_VN.UTF-8', label: 'Tiếng Việt (Vietnamese · CP1258)' }
];

export function resetCustomInstall(state: AppState): void {
  state.customInstall = defaultCustomInstallState();
}

export function openNewCustomInstall(state: AppState): void {
  if (state.customInstalls?.[state.customInstall.instanceId] === state.customInstall) {
    resetCustomInstall(state);
  }
  state.customInstallOpen = true;
}

export function defaultCustomInstallState(): CustomInstallWizardState {
  return {
    step: 'drop',
    primaryPath: '',
    primaryKind: 'unknown',
    displayName: '',
    installType: 'folder-manual',
    installMode: 'semi-automatic',
    folderExecutableOverride: '',
    installerArgs: '',
    locale: 'auto',
    instanceId: '',
    manualLaunchTarget: '',
    launchArgs: '',
    advancedOpen: {}
  };
}

export interface AppState {
  launchFailure?: string;
  bridge: ExeveryBridge;
  entries: AppEntry[];
  selectedSlug: string | null;
  /**
   * When a game tile under a launcher (or any extra program in an
   * environment) was clicked, the sheet shows that app, not its environment.
   */
  selectedRegId?: string;
  sheetTargetChanged?: boolean;
  /** The page shown, chosen in the top bar. */
  activePage: Page;
  /** The Help page: the topic it shows, and what is searched for. */
  help?: { topic?: string; query: string };
  /** Whether the "Add Windows app" flow is open in the library. */
  customInstallOpen: boolean;
  preparedApps?: {
    from: 'library' | 'add';
    query: string;
    filter: 'all' | 'built-in' | 'installer';
  };
  /** The page of a shelf source (app/shelfSources.ts) that is open, by its id. */
  shelfPage?: string;
  /** The Settings group shown (General when unset). */
  settingsCategory?: string;
  /** A part of the app (app/parts.ts) shows its own screen in place of the pages. */
  ownScreen?: boolean;
  /** Getting the Windows runtime ready, as the status bar shows it. */
  runtimePreparation?: RuntimePreparation;
  runtimeDownloadSeconds?: number;
  recipeAfterSetup?: { name: string; resume: () => void };
  /** A file opened while the runtime was missing; it goes on once it is there. */
  fileAwaitingRuntime?: string;
  /** Whether an app's sheet is open over the library. */
  libraryDetailOpen: boolean;
  /**
   * Feedback for the System page's settings controls, keyed by control. It
   * lives in state because saving re-renders the section, which would discard a
   * message written to the DOM.
   */
  settingsFeedback?: Record<string, { message: string; cls: string }>;
  customLastInstanceId?: string;
  /** The "Add Windows app" wizard: drop, confirm, install, pick the program, done. */
  customInstall: CustomInstallWizardState;
  customInstalls?: Record<string, CustomInstallWizardState>;
  dismissedInstallActivity?: Set<string>;
  /**
   * Resource use; undefined until the first poll. A failed poll sets the error
   * and keeps the last numbers.
   */
  runtimeMetrics?: RuntimeMetrics;
  runtimeMetricsError?: string;
  storageVolumes?: StorageVolume[];
  storageVolumesLoading?: boolean;
  storageVolumesError?: boolean;
  storageDetailsOpen?: boolean;
  storageLocations?: StorageLocation[];
  storageImageMaintenance?: StorageImageMaintenanceStatus;
  storageImageAction?: StorageImageChange;
  storageImageConfirmation?: {
    change: Exclude<StorageImageChange, { operation: 'plan' }>;
    images: NonNullable<StorageImageChangeResult['mountedImages']>;
  };
  quotaDraft?: { text: string; original: number };
  savingQuota?: boolean;
  changingShare?: boolean;
  storageImageDrafts?: Record<string, string>;
  storageLocationsLoading?: boolean;
  storageLocationsError?: boolean;
  openStorageVolumes?: Set<string>;
  shaderReview?: Map<string, { busy: boolean; bytes?: number; error?: string }>;
  /**
   * Per-app prefix snapshots, keyed by instance id; loaded when the app's
   * Advanced section first renders.
   */
  snapshots?: Record<string, SnapshotPanelState>;
  windowsRuntimes?: WindowsRuntimesInfo;
  windowsRuntimesError?: boolean;
  /** Microsoft .NET for new apps (Settings), and per app (keyed by instance id). */
  dotnet?: import('../bridge/types').DotnetInfo;
  /** The files of the runtime card's own-file part; undefined while it is closed. */
  runtimeFiles?: import('../bridge/types').RuntimeFile[];
  runtimeFileError?: string;
  dotnetByInstance?: Record<string, import('../bridge/types').DotnetInfo>;
  dotnetInstalling?: string;
  webLinks?: WebLinksInfo;
  webLinksDetailInstanceId?: string;
  webLinkDraft?: { instanceId?: string; scheme: string };
  launcherLinks?: LauncherLinksInfo;
  launcherCertificates?: LauncherCertificatesInfo;
  /** Windows environments (`exevery-core env list`); undefined until fetched. */
  envs?: EnvRecord[];
  envsError?: string;
  envsActionInFlight?: 'create' | 'delete';
  envsActionFeedback?: { message: string; cls: string };
  /** The global shared folder and what it resolves to; undefined until fetched. */
  shareDir?: ShareDirInfo;
  /**
   * Why there is no shareDir, so that a failed fetch does not read as one still
   * loading.
   */
  shareDirError?: string;
  /** True once a fetch has been attempted, successfully or not. */
  shareDirLoaded?: boolean;
  /** Whether the environments' Advanced section is open; for this session only. */
  advancedEnvsOpen?: boolean;
  advancedDetailOpen?: boolean;
  openRecipe?:string;
  /** Modal prompt shown when an unregistered .exe is opened or dropped. */
  exePromptModal?: {
    inspect: ExeInspectResponse;
    /**
     * An installer's dialog: the app's name, the drive to install on
     * ('' = this Mac, else an external drive's letter such as 'E:'), and
     * the Windows environment ('new' or an existing one's instance id).
     */
    installName?: string;
    installDrive?: string;
    installDriveId?: string;
    installSubfolder?: string;
    installShortcut?: boolean;
    /** What the installer is: an ordinary program, or a website's game plugin. */
    installKind?: 'app' | 'web';
    installEnv?: string;
    busy?: boolean;
    busyMessage?: string;
    error?: string;
  };
  detailExePickerOpenFor?: string;
  detailExePickerCandidates?: FolderExecutableCandidate[];
  detailExePickerLoading?: boolean;
  selectedContainerInstanceId?: string;
  nameEdits?: Map<string, { value: string; saving?: boolean; error?: string }>;
  containerAdvancedOpen?: boolean;
  containerDriveDraft?: { instanceId: string; letter: string; path: string };
  /**
   * Community recommendations (highball-db) per instance, keyed by
   * registration id. Read-only until the user presses Apply.
   */
  communityRecommendationsEnabled?: boolean;
  /** Undefined without a shell that knows them. */
  displays?: DisplaysState;
  communityRecs?: Record<string, CommunityRecsState>;
  sheetEdits?: Map<string, SheetEdit>;
  containerActionFeedback?: { message: string; cls: string };
  /** The last scan's installed programs, by environment. */
  containerInstalledPrograms?: Record<string, InstalledProgram[]>;
  /** The last scan's games their launcher no longer lists, by environment. */
  containerGoneGames?: Record<string, GoneGame[]>;
  loopbackAliasEditors?: Map<string, HTMLDetailsElement>;
  containerBusy?: boolean;
  newDriveName?: string;
  driveCreateError?: string;
  driveDeleting?: string;
  sidebarActionFeedback?: { message: string; cls: string };
  openSourceNoticesOpen?: boolean;
  openSourceNoticesLoading?: boolean;
  openSourceNoticesMarkdown?: string;
  openSourceNoticesPath?: string | null;
  openSourceNoticesError?: string;
  libraryFilter?: LibraryFilterChip | 'recent';
  librarySearchQuery?: string;
  diagnosticLogRevealedForSlug?: string;
  containerDiagnosticLogRevealed?: boolean;
  /** The live log drawer. */
  liveLogDrawerOpen?: boolean;
  liveLogInstanceId?: string;
  liveLogRequestId?: number;
  liveLogSourceFilter?: LiveLogFilterPill;
  liveLogPaused?: boolean;
  liveLogEntries?: LiveDiagnosticLogEntry[];
  liveLogCopyFeedback?: boolean;
  liveLogExporting?: boolean;
  liveLogExportResult?: ExportDiagnosticsBundleResponse;
  liveLogError?: string;
  /** Instance whose support zip is being created right now. */
  supportBundleCreatingFor?: string;
  supportBundleOutcome?: SupportBundleOutcome;
  /** What to know about an app that is open (`Access.opened`), by its id. */
  openNotes?: Map<string, string>;
  bundles?: {
    inventory?: import('../bridge/types').BundleInventory;
    draft?: import('../bridge/types').BundleChange;
    transfer?: { id: string; source: string; destination?: string };
    busy?: boolean;
    feedback?: string;
    error?: boolean;
  };
  externalDrives?: ExternalDriveItem[];
  storageHosts?: import('../bridge/types').StorageHost[];
  macStorage?: { totalBytes: number; freeBytes: number };
  prefixLibraries?: PrefixLibraryVolume[];
  externalDrivesModal?: {
    pane?: 'storage' | 'mappings';
    scroll?: Partial<Record<'storage' | 'mappings', number>>;
    open: boolean;
    busy?: boolean;
    feedbackMessage?: string;
    feedbackIsError?: boolean;
    customPathDraft?: string;
    selectedLetterDraft?: string;
    /** A drive that needs a storage image before it can hold a library. */
    onAttached?: (id: string) => void;
    libraryImageOffer?: LibraryImageOffer & { path: string; host?: import('../bridge/types').StorageHost };
  };
}

const COMMUNITY_RECOMMENDATIONS_PREFERENCE = 'exevery.ui.communityRecommendations';

export function readCommunityRecommendationsPreference(): boolean {
  try {
    return globalThis.localStorage?.getItem(COMMUNITY_RECOMMENDATIONS_PREFERENCE) === 'enabled';
  } catch {
    return false;
  }
}

export function setCommunityRecommendationsPreference(state: AppState, enabled: boolean): void {
  state.communityRecommendationsEnabled = enabled;
  if (!enabled) delete state.communityRecs;
  try {
    if (enabled) globalThis.localStorage?.setItem(COMMUNITY_RECOMMENDATIONS_PREFERENCE, 'enabled');
    else globalThis.localStorage?.removeItem(COMMUNITY_RECOMMENDATIONS_PREFERENCE);
  } catch {
    // This view can still honor the choice when storage is unavailable.
  }
}

export interface CommunityRecsState {
  status: 'loading' | 'ready' | 'error';
  /** Registration ids the last fetch covered; a new one means fetch again. */
  fetchedFor: string[];
  source?: CommunitySourceInfo;
  recs: Record<string, CommunityRecommendation>;
}
