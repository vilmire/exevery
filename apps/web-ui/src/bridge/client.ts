import { isWineTool } from '../runtime/environmentTools';
import { addedRoutes } from './extend';
import { createMockBridge } from './mockBridge';
import { PictureStore } from './pictures';
import type {
    ConnectedController,
  DisplayRequest,
  DisplaysState,
  GameRecipeResponse,
  SnapshotActionResponse,
  SnapshotListResponse,
  BridgeActionResult,
  BridgeClientMode,
  BridgeEvent,
  BridgeEventType,
  BridgeHealth,
  CatalogResponse,
  ConnectExternalDriveRequest,
  ContainerConfigResponse,
  ContainerSurface,
  ContainerLastExit,
  ContainerTrayClick,
  ContainerWindowAction,
  ContainerWindowGuard,
  ContainerWindowActResponse,
  ContainerUsageResponse,
  WindowsTasks,
  RuntimeFilesResponse,
  RuntimePreparation,
  SystemUsageResponse,
  ContainerWindowsResponse,
  LibraryArtworkKind,
  LibraryArtworkResponse,
  LibraryBackground,
  LibraryBackgroundChange,
  ContainerCommunityRecommendationsResponse,
  ShaderCacheInfo,
  ContainerDriveAddRequest,
  ContainerDriveRemoveRequest,
  ContainerScanGamesResponse,
  ContainerUtilityRequest,
  CreateEnvRequest,
  CustomInstallRequest,
  InstallationRecipeResponse,
  CustomInstallProgress,
  CustomLaunchTargetRequest,
  DeleteEnvRequest,
      DisconnectExternalDriveRequest,
  EnvsResponse,
  ExeInspectResponse,
  ExeQuickLaunchRequest,
  ExportDiagnosticsBundleRequest,
  CreateSupportBundleRequest,
  CreateSupportBundleResponse,
  ExportDiagnosticsBundleResponse,
  ExternalDrivesResponse,
  StorageVolume,
  StorageLocation,
  StorageImageMaintenanceStatus,
  StorageImageChangeResult,
  FolderExecutablesResponse,
  InstallAppRequest,
  InstanceActionRequest,
  InstancesResponse,
  LaunchCandidatesResponse,
  LaunchContainerMetalRequest,
  LiveDiagnosticLogsRequest,
  LiveDiagnosticLogsResponse,
  MockActionRecord,
  NativePathSelection,
  OpenAppResult,
  OpenSourceNoticesResponse,
  PendingOpenFilesResponse,
  ExeveryBridge,
  RuntimeMetrics,
      SetContainerConfigRequest,
  SetContainerGameOverrideRequest,
  ShareDirInfo,
  StopAppRequest,
  WindowsRuntimesInfo,
  DotnetInfo,
  LauncherLinksInfo,
  LauncherCertificatesInfo,
  WebLinksInfo,
} from './types';

export type { BridgeClientMode } from './types';

export type FetchJson = (input: RequestInfo | URL, init?: RequestInit) => Promise<Response>;

export interface BridgeClientConfig {
  mode?: BridgeClientMode;
  shellHttpBaseUrl?: string;
  shellHttpToken?: string;
  testBridge?: ExeveryBridge;
  fetchJson?: FetchJson;
  timeoutMs?: number;
}

export interface BridgeClientConfigInput {
  mode?: string;
  search?: string;
  env?: Record<string, string | undefined>;
}

const supportedModes: BridgeClientMode[] = ['mock', 'shell-http', 'test'];
const localHostnames = new Set(['127.0.0.1', 'localhost', '::1', '[::1]']);
const defaultTimeoutMs = 15_000;
const fileDialogTimeoutMs = 5 * 60 * 1000;
// Installs, repairs and opens block until exevery-core finishes, which can take
// many minutes; they share this budget rather than the 15 s default.
const storageTransferTimeoutMs = 24 * 60 * 60 * 1000;
const lifecycleTimeoutMs = 30 * 60 * 1000;
// An installation has no time limit (0): only the user stops one, and only the
// shell says it failed.
const noTimeLimit = 0;
const customInstallPollIntervalMs = 1_000;
const customInstallDispatchCompleteOnboardingStates = new Set([
  'waiting_for_registration',
  // The installer has returned. Verifying a registration is a separate action.
  'verification_running',
  'completed'
]);

export function resolveBridgeMode(input: BridgeClientConfigInput): BridgeClientMode {
  const params = new URLSearchParams(stripLeadingQuestion(input.search ?? ''));
  const rawMode = input.mode ?? params.get('exevery_bridge') ?? input.env?.VITE_EXEVERY_BRIDGE_MODE ?? 'mock';
  if (supportedModes.includes(rawMode as BridgeClientMode)) {
    return rawMode as BridgeClientMode;
  }

  throw new Error(`unsupported bridge mode: ${rawMode}`);
}

export function resolveBridgeClientConfig(input: BridgeClientConfigInput): BridgeClientConfig {
  const params = new URLSearchParams(stripLeadingQuestion(input.search ?? ''));
  const mode = resolveBridgeMode(input);

  if (mode !== 'shell-http') {
    return { mode };
  }

  return {
    mode,
    shellHttpBaseUrl:
      params.get('exevery_bridge_url') ?? input.env?.VITE_EXEVERY_BRIDGE_URL ?? undefined,
    shellHttpToken:
      params.get('exevery_bridge_token') ?? input.env?.VITE_EXEVERY_BRIDGE_TOKEN ?? undefined
  };
}

export function createBridgeClient(config: BridgeClientConfig): ExeveryBridge {
  const mode = resolveBridgeMode({ mode: config.mode });

  if (mode === 'mock') {
    return createMockBridge();
  }

  if (mode === 'test') {
    return config.testBridge ?? createMockBridge({ mode: 'test' });
  }

  return createShellHttpBridge(config);
}

export function createBridgeClientFromBrowser(): ExeveryBridge {
  const env = (import.meta as unknown as { env?: Record<string, string | undefined> }).env ?? {};
  const config = resolveBridgeClientConfig({
    search: globalThis.location?.search ?? '',
    env
  });

  return createBridgeClient(config);
}

function createShellHttpBridge(config: BridgeClientConfig): ExeveryBridge {
  const baseUrl = normalizeLocalShellUrl(config.shellHttpBaseUrl);
  const token = requireToken(config.shellHttpToken);
  const timeoutMs = config.timeoutMs ?? defaultTimeoutMs;
  const fetchJson = config.fetchJson ?? ((input, init) => fetch(input, init));
  const actions: MockActionRecord[] = [];

  const request = async <T>(
    path: string,
    init: RequestInit = {},
    requestTimeoutMs = timeoutMs
  ): Promise<T> => {
    const controller = new AbortController();
    const timeout = requestTimeoutMs > 0 ? setTimeout(() => controller.abort(), requestTimeoutMs) : undefined;
    const headers = {
      accept: 'application/json',
      authorization: `Bearer ${token}`,
      'x-exevery-bridge-token': token,
      ...(init.body ? { 'content-type': 'application/json' } : {})
    };

    try {
      const response = await fetchJson(`${baseUrl}${path}`, {
        ...init,
        method: init.method ?? 'GET',
        headers,
        signal: init.signal ?? controller.signal
      });

      if (!response.ok) {
        const body = await safeResponseText(response);
        const retryAfterHeader =
          response.headers?.get?.('retry-after') ??
          response.headers?.get?.('Retry-After') ??
          undefined;
        const detail = compactShellHttpErrorBody(body, retryAfterHeader);
        const err = new Error(
          `shell-http ${init.method ?? 'GET'} ${path} failed ${response.status} ${response.statusText}${detail ? `: ${detail}` : ''}`
        ) as Error & { code?: string; status?: number; serverMessage?: string; details?: Record<string, unknown>; answer?: unknown };
        err.status = response.status;
        try {
          const parsed = JSON.parse(body) as {
            code?: string;
            details?: Record<string, unknown>;
            error?: { code?: string; message?: string; details?: Record<string, unknown> };
          };
          err.answer = parsed;
          const errCode = parsed?.error?.code ?? parsed?.code;
          if (errCode) err.code = errCode;
          if (typeof parsed?.error?.message === 'string') err.serverMessage = parsed.error.message;
          const detailsObj = parsed?.error?.details ?? parsed?.details;
          if (detailsObj) err.details = detailsObj;
        } catch {
          // ignore non-JSON body
        }
        throw err;
      }

      return (await response.json()) as T;
    } catch (error) {
      if (error instanceof DOMException && error.name === 'AbortError') {
        throw new Error(`shell-http bridge request timed out after ${requestTimeoutMs}ms: ${path}`);
      }
      throw error;
    } finally {
      clearTimeout(timeout);
    }
  };

  const pictures = new PictureStore(async (name) => {
    const response = await fetchJson(`${baseUrl}/library/picture?name=${encodeURIComponent(name)}`, {
      headers: { authorization: `Bearer ${token}`, 'x-exevery-bridge-token': token },
    });
    return response.ok ? response.blob() : null;
  });
  const getInstances = async (options?: { currentSettings?: boolean }): Promise<InstancesResponse> => {
    if (options?.currentSettings) return request<InstancesResponse>('/instances?settings=1&pictures=1');
    const response = await request<InstancesResponse>('/instances?pictures=1');
    await pictures.fillIcons(response.instances ?? []);
    return response;
  };
  const withPicture = async (background: LibraryBackground & { picture?: string }): Promise<LibraryBackground> =>
    ({ ...background, picture: background.picture && await pictures.url(background.picture) });

  const delay = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

  const acceptCustomInstallThenPoll = async (
    body: CustomInstallRequest, onProgress?: CustomInstallProgress,
  ): Promise<BridgeActionResult> => {
    type InstallAcceptance = BridgeActionResult & {
      accepted?: boolean;
    };
    // One status read that got no answer in time says nothing about the
    // installation (the shell may be busy starting Windows); ask again.
    const poll = async <T>(path: string): Promise<T> => {
      for (;;) {
        try {
          return await request<T>(path);
        } catch (error) {
          // Only "no answer": our own request budget, or the fetch itself
          // failing (a TypeError). An answer that reports a failure is one.
          const unanswered = error instanceof TypeError
            || (error instanceof Error && error.message.startsWith('shell-http bridge request timed out after'));
          if (!unanswered) throw error;
          await delay(customInstallPollIntervalMs);
        }
      }
    };
    const accept = await post<InstallAcceptance>(
      body.template_installer ? '/custom/install-template' : '/custom/install',
      body,
      request,
      noTimeLimit
    );
    if (!accept?.accepted) {
      return accept;
    }
    const instanceId = body.instance_id;
    for (;;) {
      const list = await poll<InstancesResponse>('/instances');
      const inst = list.instances?.find((item) => item.instance_id === instanceId);
      if (!inst) {
        throw new Error(`shell-http custom install: instance ${instanceId} disappeared`);
      }
      const onboardingState = inst.onboarding_state;
      onProgress?.(
        inst.install_phase === 'cancelling' || inst.install_phase === 'ready_to_finish' || inst.install_phase === 'finishing' ? inst.install_phase
          : onboardingState?.startsWith('install_running') ? 'installing'
          : onboardingState === 'discovery_running' || onboardingState === 'verification_running' ? 'finishing'
          : inst.install_phase ?? 'preparing',
        inst.install_runtime_phases,
        inst.install_runtime_bytes,
      );
      if (inst.status === 'cancelled' || onboardingState === 'cancelled') {
        throw Object.assign(new Error('custom_install_cancelled'), { code: 'custom_install_cancelled' });
      }
      if (inst.status === 'install_failed' || inst.status === 'install_cleanup_unresolved' || onboardingState === 'failed') {
        throw Object.assign(new Error(inst.last_error?.message ?? inst.last_error?.category ?? 'installer_failed'), {
          code: inst.last_error?.category, terminalInstallFailure: true
        });
      }
      if (inst.status === 'installed') {
        return { ok: true, mode: 'shell-http', message: 'Custom install completed.' };
      }
      if (customInstallDispatchCompleteOnboardingStates.has(onboardingState ?? inst.status)) {
        return { ok: true, mode: 'shell-http', message: 'Custom install completed.' };
      }
      await delay(customInstallPollIntervalMs);
    }
  };

  return {
    actions,
    mode: 'shell-http',
    label: 'shell-http bridge',
    health: () => request<BridgeHealth>('/health'),
    getCatalog: () => request<CatalogResponse>('/catalog'),
    getInstances,
    getRuntimeMetrics: () => request<RuntimeMetrics>('/metrics'),
    installApp: (body: InstallAppRequest) =>
      post<BridgeActionResult>('/app/install', body, request, noTimeLimit),
    customInstallApp: acceptCustomInstallThenPoll,
    controlCustomInstall: (instanceId, action) =>
      post<BridgeActionResult>('/custom/install-control', { instance_id: instanceId, action }, request, noTimeLimit),
    customRegisterLaunchTarget: (body: CustomLaunchTargetRequest) =>
      post<BridgeActionResult>('/custom/register-launch-target', body, request, lifecycleTimeoutMs),
    setAppAppearance: (body) =>
      post<{ ok: boolean; cancelled?: boolean }>('/app/appearance', body, request, fileDialogTimeoutMs),
    getLoopbackAliases: (instance_id) =>
      request<{ addresses: Array<{ address: string; active: boolean; saved: boolean }> }>(
        `/container/loopback-aliases?${new URLSearchParams({ instance_id })}`
      ),
    saveLoopbackAlias: (instance_id, address, previous_address) =>
      put<{ ok: boolean }>('/container/loopback-aliases', { instance_id, address, previous_address }, request),
    applyLoopbackAlias: (instance_id, address) =>
      post<{ ok: boolean; cancelled?: boolean }>('/container/loopback-aliases', { instance_id, address }, request, fileDialogTimeoutMs),
    downloadInstaller: source => post('/dialog/download-installer', source, request, noTimeLimit),
    selectFile: (instanceId) => post<NativePathSelection>('/dialog/select-file',
      instanceId ? { instance_id: instanceId } : {}, request, fileDialogTimeoutMs),
    selectFolder: () => post<NativePathSelection>('/dialog/select-folder', {}, request, fileDialogTimeoutMs),
    // Opening blocks until the core has launched the app, which takes minutes on a
    // first launch (runtime preparation, prefix setup).
    openApp: (body: InstanceActionRequest) =>
      post<OpenAppResult>('/app/open', body, request, lifecycleTimeoutMs),
    stopApp: (body: StopAppRequest) => post<BridgeActionResult>('/app/stop', body, request),
    verifyApp: (body: InstanceActionRequest) =>
      post<BridgeActionResult>('/app/verify', body, request, lifecycleTimeoutMs),
    repairApp: (body: InstanceActionRequest) =>
      post<BridgeActionResult>('/app/repair', body, request, noTimeLimit),
    cleanupApp: (body: InstanceActionRequest) =>
      post<BridgeActionResult>('/app/cleanup', body, request, lifecycleTimeoutMs),
    reinstallApp: (body: InstanceActionRequest) =>
      post<BridgeActionResult>('/app/reinstall', body, request, noTimeLimit),
    uninstallApp: (body: InstanceActionRequest) =>
      post<BridgeActionResult>('/app/uninstall', body, request, lifecycleTimeoutMs),
    getEnvs: () => request<EnvsResponse>('/envs'),
    createWindowsEnvironment: (name: string) =>
      post<{ ok: boolean; instance_id: string }>('/containers/create', { name }, request, lifecycleTimeoutMs),
    createEnv: (body: CreateEnvRequest) =>
      post<BridgeActionResult>('/envs', body, request, lifecycleTimeoutMs),
    deleteEnv: (body: DeleteEnvRequest) =>
      post<BridgeActionResult>('/envs/delete', body, request, lifecycleTimeoutMs),
    getShareDir: () => request<ShareDirInfo>('/share-dir'),
    setShareDir: (value: string) =>
      put<BridgeActionResult>('/share-dir', { value }, request, lifecycleTimeoutMs),
    setDiskQuotaGB: (gb: number) =>
      put<BridgeActionResult>('/settings/disk-quota', { gb }, request, lifecycleTimeoutMs),
    getWindowsRuntimes: () => request<WindowsRuntimesInfo>('/settings/windows-runtimes'),
    getDotnet: (instanceId?: string) =>
      request<DotnetInfo>(`/settings/dotnet${instanceId ? `?instance_id=${encodeURIComponent(instanceId)}` : ''}`),
    setDotnetEnabled: (enabled: boolean) => put<DotnetInfo>('/settings/dotnet', { enabled }, request),
    installDotnet: (instance_id, lifecycle_guard, expected_prefix) =>
      post<DotnetInfo>('/containers/dotnet-install', { instance_id, lifecycle_guard, expected_prefix }, request, noTimeLimit),
    getLauncherLinks: () => request<LauncherLinksInfo>('/settings/launcher-links'),
    claimLauncherLink: (scheme: string) =>
      put<LauncherLinksInfo>('/settings/launcher-links', { scheme }, request, lifecycleTimeoutMs),
    getWebLinks: () => request<WebLinksInfo>('/settings/web-links'),
    // macOS may ask the user to confirm the new link handler.
    claimWebLink: (scheme: string) => put<WebLinksInfo>('/settings/web-links', { scheme }, request, lifecycleTimeoutMs),
    getLauncherCertificates: () => request<LauncherCertificatesInfo>('/settings/launcher-certificates'),
    // macOS asks for the user's password before the trust lands.
    trustLauncherCertificate: (id: string, instance_id?: string) =>
      put<LauncherCertificatesInfo>('/settings/launcher-certificates', { id, instance_id }, request, lifecycleTimeoutMs),
    downloadWindowsRuntimes: () => post('/settings/windows-runtimes/download', {}, request),
    setWindowsRuntimesEnabled: (enabled: boolean) =>
      put<WindowsRuntimesInfo>('/settings/windows-runtimes', { enabled }, request, lifecycleTimeoutMs),
    addWindowsRuntimeUserFile: (path: string) =>
      post<WindowsRuntimesInfo>('/settings/windows-runtimes/user-files', { path }, request),
    removeWindowsRuntimeUserFile: (name: string, arch: 'x86' | 'x64', sha256: string) =>
      post<WindowsRuntimesInfo>('/settings/windows-runtimes/user-files/remove', { name, arch, sha256 }, request),
    setInstanceShareDirOverride: (instance_id, value, expected) =>
      put<BridgeActionResult>('/app/share-dir-override', { instance_id, value, ...expected }, request, lifecycleTimeoutMs),
    openInFinder: (path: string, createIfMissing = true) =>
      post<BridgeActionResult>('/open-in-finder', { path, ...(createIfMissing ? {} : { create_if_missing: false }) }, request),
    getLaunchCandidates: (instance_id: string, scope?: 'library') =>
      request<LaunchCandidatesResponse>(`/instances/${encodeURIComponent(instance_id)}/launch-candidates${scope === 'library' ? '?scope=library' : ''}`),
    listFolderExecutables: (folder_path: string) =>
      post<FolderExecutablesResponse>('/onboarding/folder-executables', { folder_path }, request),
    installerChecksum: (exe_path: string) =>
      post<{sha256:string}>('/exe/inspect', { exe_path, installer_checksum:true }, request, noTimeLimit),
    inspectExe: (exe_path: string) =>
      post<ExeInspectResponse>('/exe/inspect', { exe_path }, request),
    quickLaunchExe: (body: ExeQuickLaunchRequest) =>
      post<OpenAppResult>('/exe/quick-launch', body, request, lifecycleTimeoutMs),
    getPendingOpenFiles: () =>
      request<PendingOpenFilesResponse>('/pending-open-files'),
    getOpenSourceNotices: () =>
      request<OpenSourceNoticesResponse>('/open-source-notices'),
    getLiveDiagnosticLogs: (params?: LiveDiagnosticLogsRequest) => {
      const search = new URLSearchParams();
      if (params?.source) search.set('source', params.source);
      if (typeof params?.tail === 'number') search.set('tail', String(params.tail));
      if (params?.instance_id) search.set('instance_id', params.instance_id);
      const q = search.toString();
      return request<LiveDiagnosticLogsResponse>(`/api/diagnostics/live-logs${q ? `?${q}` : ''}`);
    },
    exportDiagnosticsBundle: (body?: ExportDiagnosticsBundleRequest) =>
      post<ExportDiagnosticsBundleResponse>('/api/diagnostics/export-bundle', body ?? {}, request),
    createSupportBundle: (body: CreateSupportBundleRequest) =>
      post<CreateSupportBundleResponse>('/api/diagnostics/support-bundle', body, request),
    getHostVersions: () => request<{ host?: { runtime?: string; app?: string } }>('/host-versions'),
    openRecipeFile: () => post<{ cancelled: boolean; text: string }>('/recipes/open-file', {}, request, fileDialogTimeoutMs),
    saveRecipeFile: body => post<{ cancelled: boolean }>('/recipes/save-file', body, request, fileDialogTimeoutMs),
    setInstanceLocale: (instance_id: string, locale: string) =>
      put<BridgeActionResult>('/app/locale', { instance_id, locale }, request),
    listSnapshots: (instance_id: string) =>
      request<SnapshotListResponse>(`/instances/${encodeURIComponent(instance_id)}/snapshots`),
    createSnapshot: (instance_id: string, lifecycle_guard) =>
      post<SnapshotActionResponse>(
        `/instances/${encodeURIComponent(instance_id)}/snapshots`,
        { reason: 'manual', lifecycle_guard },
        request,
        lifecycleTimeoutMs
      ),
    restoreSnapshot: (instance_id: string, snapshot_id: string, lifecycle_guard) =>
      post<SnapshotActionResponse>(
        `/instances/${encodeURIComponent(instance_id)}/snapshots/restore`,
        { snapshot_id, lifecycle_guard },
        request,
        lifecycleTimeoutMs
      ),
    deleteSnapshot: (instance_id: string, snapshot_id: string, lifecycle_guard) =>
      post<SnapshotActionResponse>(
        `/instances/${encodeURIComponent(instance_id)}/snapshots/delete`,
        { snapshot_id, lifecycle_guard },
        request,
        lifecycleTimeoutMs
      ),
    setInstanceFont: (instance_id: string, path: string) =>
      put<BridgeActionResult>('/app/font', { instance_id, path }, request),
    changeInstanceExecutable: (instance_id: string, relative_exe_path: string) =>
      post<BridgeActionResult>('/app/change-executable', { instance_id, relative_exe_path }, request),
    getContainerSurface: (instance_id: string) =>
      request<ContainerSurface>(`/containers/config?surface=1&instance_id=${encodeURIComponent(instance_id)}`),
    getInstallationRecipe: (instance_id: string) =>
      request<InstallationRecipeResponse>(`/containers/installation-recipe?instance_id=${encodeURIComponent(instance_id)}`),
    getContainerConfig: (instance_id: string) =>
      request<ContainerConfigResponse>(`/containers/config?instance_id=${encodeURIComponent(instance_id)}`),
    getShaderCache: (instance_id: string) =>
      request<ShaderCacheInfo>(`/containers/shader-cache?instance_id=${encodeURIComponent(instance_id)}`),
    clearShaderCache: (instance_id: string) =>
      post<ShaderCacheInfo>('/containers/shader-cache/clear', { instance_id }, request),
    getContainerCommunityRecommendations: (instance_id: string) =>
      request<ContainerCommunityRecommendationsResponse>(
        `/containers/community-recommendations?instance_id=${encodeURIComponent(instance_id)}`
      ),
    getContainerLastExit: (instance_id: string) =>
      request<ContainerLastExit>(`/containers/last-exit?instance_id=${encodeURIComponent(instance_id)}`),
    ...addedRoutes(request, post),
    getContainerWindows: (instance_id: string) =>
      request<ContainerWindowsResponse>(`/containers/windows?instance_id=${encodeURIComponent(instance_id)}`),
    getSystemUsage: () => request<SystemUsageResponse>('/system/usage'),
    getRuntimePreparation: () => request<RuntimePreparation>('/runtime/preparation'),
    startRuntimePreparation: () => post<RuntimePreparation>('/runtime/preparation', {}, request),
    getRuntimeFiles: () => request<RuntimeFilesResponse>('/runtime/files'),
    addRuntimeFile: () => post<RuntimeFilesResponse>('/runtime/files', {}, request, fileDialogTimeoutMs),
    cancelRuntimePreparation: () => post<RuntimePreparation>('/runtime/preparation/cancel', {}, request),
    getContainerTasks: instance_id =>
      request<WindowsTasks>(`/containers/tasks?instance_id=${encodeURIComponent(instance_id)}`),
    actContainerTask: (instance_id, operation) =>
      post<{ok:boolean; status:string}>('/containers/tasks/act', { instance_id, operation }, request),
    getContainerUsage: (instance_id: string, identifyGames = false) =>
      request<ContainerUsageResponse>(`/containers/usage?instance_id=${encodeURIComponent(instance_id)}${identifyGames ? '&identify_games=1' : ''}`),
    actContainerWindow: (instance_id: string, target: string, action: ContainerWindowAction | ContainerTrayClick, window_guard?: ContainerWindowGuard) =>
      post<ContainerWindowActResponse>('/containers/windows/act', { instance_id, target, action, window_guard }, request),
    setContainerConfig: (body: SetContainerConfigRequest) =>
      post<ContainerConfigResponse>('/containers/config', body, request,
        body.move_prefix_to_library === undefined ? undefined : storageTransferTimeoutMs),
    getDisplays: () => request<DisplaysState>('/displays'),
    setDisplays: (body: DisplayRequest) => post<DisplaysState>('/displays', body, request),
    getControllers: () => request<{ ok: boolean; controllers: ConnectedController[] }>('/controllers'),
    getLibraryArtwork: async (instance_id: string, kind: LibraryArtworkKind, registration_id?: string, size?: 'card') => {
      const response = await request<LibraryArtworkResponse & { picture?: string }>(`/library/artwork?${new URLSearchParams({
        instance_id, kind, pictures: '1', ...(size && { size }), ...(registration_id && { registration_id }) })}`);
      return response.picture ? { ...response, data_url: await pictures.url(response.picture) } : response;
    },
    getLibraryBackground: async (instance_id: string, registration_id?: string) =>
      withPicture(await request<LibraryBackground>(`/library/background?${new URLSearchParams({
        instance_id, ...(registration_id && { registration_id }) })}`)),
    // Choosing a file waits for the dialog, for as long as it is open.
    setLibraryBackground: async (body: LibraryBackgroundChange) =>
      withPicture(await post<LibraryBackground>('/library/background', body, request, body.action === 'choose' ? 0 : undefined)),
    getLibraryVideo: async (instance_id: string, registration_id: string) => {
      const response = await fetchJson(`${baseUrl}/library/artwork?${new URLSearchParams({ instance_id, registration_id, kind: 'video' })}`, {
        headers: { authorization: `Bearer ${token}`, 'x-exevery-bridge-token': token },
      });
      const video = response.ok ? await response.blob() : null;
      return video?.type.startsWith('video/') ? video : null;
    },
    addContainerDrive: (body: ContainerDriveAddRequest) =>
      post<ContainerConfigResponse>('/containers/drives/add', body, request),
    removeContainerDrive: (body: ContainerDriveRemoveRequest) =>
      post<ContainerConfigResponse>('/containers/drives/remove', body, request),
    getStorageImageMaintenance: () =>
      request<StorageImageMaintenanceStatus>('/api/storage/image-maintenance'),
    changeStorageImage: (change) =>
      post<StorageImageChangeResult>('/api/storage/image-maintenance', change, request, lifecycleTimeoutMs),
    revealStorageImage: (path) =>
      post<{ ok: boolean }>('/api/storage/reveal-image', { path }, request),
    getStorageLocations: (refresh) =>
      request<{ locations: StorageLocation[] }>(refresh ? '/api/storage/locations?refresh=1' : '/api/storage/locations', {}, 120_000),
    getStorageVolumes: () =>
      request<{ volumes: StorageVolume[] }>('/api/storage/volumes'),
    storageBundles: (change) => change
      ? post<import('./types').BundleInventory>('/api/storage/bundles', change, request, storageTransferTimeoutMs)
      : request<import('./types').BundleInventory>('/api/storage/bundles', {}, 120_000),
    // Both can open a storage image on an external drive first.
    getExternalDrives: (libraryId?: string) =>
      request<ExternalDrivesResponse>(libraryId ? `/api/drives/external?reconnect=${encodeURIComponent(libraryId)}` : '/api/drives/external', {}, 120_000),
    attachPrefixLibrary: (path: string, createImage?: boolean, host?: import('./types').StorageHost) =>
      post<{ ok: boolean; attachedID?: string; prefixLibraries: NonNullable<ExternalDrivesResponse['prefixLibraries']> }>(
        '/api/drives/prefix-libraries/attach', {
          path, ...(createImage ? {createImage} : {}), ...(host ? {hostID:host.id,hostFormat:host.format} : {}),
        }, request, lifecycleTimeoutMs),
    disconnectPrefixLibrary: (id: string) =>
      post<{ ok: boolean; prefixLibraries: NonNullable<ExternalDrivesResponse['prefixLibraries']> }>(
        '/api/drives/prefix-libraries/disconnect', { id }, request, 120_000),
    connectExternalDrive: (body?: ConnectExternalDriveRequest) => {
      const needsDialog = Boolean(body?.pickFolder || body?.pick_folder || (!body?.hostPath && !body?.host_path));
      return post<ExternalDrivesResponse>(
        '/api/drives/connect',
        body ?? {},
        request,
        needsDialog ? fileDialogTimeoutMs : timeoutMs
      );
    },
    disconnectExternalDrive: (body: DisconnectExternalDriveRequest) =>
      post<ExternalDrivesResponse>('/api/drives/disconnect', body, request),
    scanContainerGames: (instance_id: string, drives?: boolean) =>
      post<ContainerScanGamesResponse>('/containers/scan-games', { instance_id, drives }, request, lifecycleTimeoutMs),
    gameRecipe: (body) => post<GameRecipeResponse>('/containers/game-override', body, request),
    setContainerGameOverride: (body: SetContainerGameOverrideRequest) =>
      post<BridgeActionResult>('/containers/game-override', body, request),
    launchContainerMetal: (body: LaunchContainerMetalRequest) => {
      return post<OpenAppResult>('/containers/launch-metal', body, request, lifecycleTimeoutMs);
    },
    runContainerUtility: (body: ContainerUtilityRequest) =>
      post<BridgeActionResult>(
        '/containers/utility',
        body,
        request,
        // Wine tools start through launch-metal. Aborting this fetch cannot stop Wine.
        body.utility === 'run_installer' ? noTimeLimit :
          isWineTool(body.utility) ? lifecycleTimeoutMs : undefined
      ),
    subscribeEvents: (onEvent, onError) => {
      const EventSourceCtor = globalThis.EventSource;
      if (!EventSourceCtor) {
        return { close() {} };
      }
      const eventUrl = `${baseUrl}/events?token=${encodeURIComponent(token)}`;
      const source = new EventSourceCtor(eventUrl);
      const eventTypes: BridgeEventType[] = [
        'bridge.ready',
        'instances.changed',
        'action.started',
        'action.progress',
        'action.finished',
        'envs.changed',
        'share_dir.changed',
        'shell.open-file'
      ];
      const listeners = eventTypes.map((type) => {
        const listener = (event: MessageEvent<string>) => {
          const parsed = parseBridgeEvent(type, event.data);
          if (parsed) onEvent(parsed);
        };
        source.addEventListener(type, listener);
        return { type, listener };
      });
      source.onerror = (event) => {
        onError?.(event);
      };
      return {
        close() {
          for (const { type, listener } of listeners) {
            source.removeEventListener(type, listener);
          }
          source.close();
        }
      };
    }
  };
}

function parseBridgeEvent(type: string, data: string): BridgeEvent | null {
  try {
    const parsed = JSON.parse(data) as BridgeEvent;
    return {
      ...parsed,
      type: parsed.type ?? type
    };
  } catch {
    return { type, message: data };
  }
}

function post<T>(
  path: string,
  body: unknown,
  request: <ResponseType>(
    path: string,
    init?: RequestInit,
    requestTimeoutMs?: number
  ) => Promise<ResponseType>,
  requestTimeoutMs?: number
): Promise<T> {
  return request<T>(path, {
    method: 'POST',
    body: JSON.stringify(body)
  }, requestTimeoutMs);
}

function put<T>(
  path: string,
  body: unknown,
  request: <ResponseType>(
    path: string,
    init?: RequestInit,
    requestTimeoutMs?: number
  ) => Promise<ResponseType>,
  requestTimeoutMs?: number
): Promise<T> {
  return request<T>(path, {
    method: 'PUT',
    body: JSON.stringify(body)
  }, requestTimeoutMs);
}

function stripLeadingQuestion(value: string): string {
  return value.startsWith('?') ? value.slice(1) : value;
}

function normalizeLocalShellUrl(rawUrl: string | undefined): string {
  if (!rawUrl) {
    throw new Error('shell-http bridge mode requires a local-only base URL');
  }

  const url = new URL(rawUrl);
  if (url.protocol !== 'http:' || !localHostnames.has(url.hostname)) {
    throw new Error(`shell-http bridge URL must be local-only: ${rawUrl}`);
  }

  return url.toString().replace(/\/$/, '');
}

function requireToken(token: string | undefined): string {
  if (!token?.trim()) {
    throw new Error('shell-http bridge mode requires a per-launch token');
  }

  return token;
}

async function safeResponseText(response: Response): Promise<string> {
  try {
    return await response.text();
  } catch {
    return '';
  }
}

function compactShellHttpErrorBody(body: string, retryAfterHeader?: string): string {
  const headerRetry = retryAfterHeader?.trim().match(/^\d+$/)?.[0];
  if (!body.trim()) {
    return headerRetry ? `retry_after_seconds=${headerRetry}` : '';
  }

  try {
    const parsed = JSON.parse(body) as {
      ok?: boolean;
      code?: string;
      retry_after_seconds?: number;
      retry_after?: number;
      cooldown_ends_at?: string;
      cooldown_until?: string;
      deactivation_cooldown_until?: string;
      error?:
        | string
        | {
            code?: string;
            message?: string;
            retry_after_seconds?: number;
            retry_after?: number;
            cooldown_ends_at?: string;
            cooldown_until?: string;
            deactivation_cooldown_until?: string;
            details?: {
              stderr_excerpt?: string;
              error?: string;
              exit_code?: number;
              retry_after_seconds?: number;
              retry_after?: number;
              cooldown_ends_at?: string;
              cooldown_until?: string;
              deactivation_cooldown_until?: string;
              last_deactivated_at?: string;
              cooldown_seconds?: number;
            };
          };
      message?: string;
      details?: {
        stderr_excerpt?: string;
        error?: string;
        exit_code?: number;
        retry_after_seconds?: number;
        retry_after?: number;
        cooldown_ends_at?: string;
        cooldown_until?: string;
        deactivation_cooldown_until?: string;
        last_deactivated_at?: string;
        cooldown_seconds?: number;
      };
    };

    const detailsObj =
      (typeof parsed.error === 'object' && parsed.error ? parsed.error.details : undefined) ??
      parsed.details;

    const retrySecs =
      (typeof parsed.error === 'object' && parsed.error
        ? parsed.error.retry_after_seconds ??
          parsed.error.retry_after ??
          parsed.error.details?.retry_after_seconds ??
          parsed.error.details?.retry_after
        : undefined) ??
      parsed.retry_after_seconds ??
      parsed.retry_after ??
      detailsObj?.retry_after_seconds ??
      detailsObj?.retry_after ??
      (headerRetry ? Number(headerRetry) : undefined);

    let cooldownUntil =
      (typeof parsed.error === 'object' && parsed.error
        ? parsed.error.cooldown_ends_at ??
          parsed.error.cooldown_until ??
          parsed.error.deactivation_cooldown_until
        : undefined) ??
      detailsObj?.cooldown_ends_at ??
      detailsObj?.cooldown_until ??
      detailsObj?.deactivation_cooldown_until ??
      parsed.cooldown_ends_at ??
      parsed.cooldown_until ??
      parsed.deactivation_cooldown_until;
    if (!cooldownUntil && detailsObj?.last_deactivated_at) {
      const lastMs = Date.parse(detailsObj.last_deactivated_at);
      if (Number.isFinite(lastMs)) {
        const cdSecs = detailsObj.cooldown_seconds ?? 259200;
        cooldownUntil = new Date(lastMs + cdSecs * 1000).toISOString().replace('.000Z', 'Z');
      }
    }

    const appendMeta = (base: string): string => {
      let out = base;
      if (retrySecs !== undefined && !out.includes('retry_after_seconds=')) {
        out = `${out}${out ? ' ' : ''}retry_after_seconds=${retrySecs}`;
      }
      if (cooldownUntil && !out.includes('cooldown_until=')) {
        out = `${out}${out ? ' ' : ''}cooldown_until=${cooldownUntil}`;
      }
      return out;
    };

    if (typeof parsed.error === 'string') {
      return appendMeta(parsed.error);
    }

    if (parsed.error && typeof parsed.error === 'object') {
      const code = parsed.error.code?.trim();
      const message = parsed.error.message?.trim();
      const stderr = detailsObj?.stderr_excerpt?.trim();
      const detailError = detailsObj?.error?.trim();
      const joined = [code, message, stderr || detailError].filter(Boolean).join(': ');
      return appendMeta(joined);
    }

    if (typeof parsed.message === 'string') {
      const code = parsed.code?.trim();
      const joined = [code, parsed.message.trim()].filter(Boolean).join(': ');
      return appendMeta(joined);
    }
  } catch {
    // Fall through to compact raw body text.
  }

  const trimmed = body.trim();
  return headerRetry && !trimmed.includes('retry_after_seconds=')
    ? `${trimmed} retry_after_seconds=${headerRetry}`
    : trimmed;
}
