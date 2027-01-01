import launcherSettings from '../app/launcherSettings.json';
import storeSlugs from '../app/storeSlugs.json';
import { sameWindowOwner } from './windowGuard';
import { MAC_READINGS, STATS_OVERLAY_ITEMS } from './types';
import { gameConfigKey } from '../app/gameExe';
import { addedMockRoutes, applyMockSettings } from './extend';
import catalogReady from '../fixtures/catalog-ready.json';
import instancesInstalledVerified from '../fixtures/instances-installed-verified.json';
import { normalizeShaderMemoryLimit } from '../runtime/shaderMemoryLimit';
import { sanitizeDiagnosticText } from '../runtime/diagnosticLog';
import type {
      SnapshotActionResponse,
  SnapshotInfo,
  SnapshotListResponse,
  BridgeActionResult,
  BridgeEvent,
  BridgeEventSubscription,
  BridgeMode,
      CatalogResponse,
    ConnectExternalDriveRequest,
  ContainerConfig,
  ContainerConfigResponse,
  ContainerTrayClick,
  ContainerTrayIcon,
  ContainerWindow,
  ContainerWindowAction,
  ContainerWindowGuard,
  ContainerWindowActResponse,
  ContainerUsageResponse,
  SystemUsageResponse,
  ContainerWindowsResponse,
  ContainerDriveAddRequest,
  ContainerDriveRemoveRequest,
  ContainerScanGamesResponse,
  ContainerUtilityRequest,
  CreateEnvRequest,
  CustomInstallRequest,
  CustomLaunchTargetRequest,
    DeleteEnvRequest,
      DisconnectExternalDriveRequest,
        EnvRecord,
  EnvsResponse,
  ExecutableRegistration,
  ExeInspectResponse,
  ExeQuickLaunchRequest,
  ExportDiagnosticsBundleRequest,
  CreateSupportBundleRequest,
  CreateSupportBundleResponse,
  ExportDiagnosticsBundleResponse,
  ExternalDriveItem,
  ExternalDrivesResponse,
  InstallAppRequest,
  InstallProgressStage,
  InstanceActionRequest,
  InstancesResponse,
  LaunchContainerMetalRequest,
  LiveDiagnosticLogEntry,
  LiveDiagnosticLogsRequest,
  LiveDiagnosticLogsResponse,
  MockActionRecord,
  MockActionType,
  OpenAppResult,
  OpenSourceNoticesResponse,
  ExeveryBridge,
            RuntimeMetrics,
      SetContainerConfigRequest,
  SetContainerGameOverrideRequest,
  ContainerCommunityRecommendationsResponse,
  CommunityRecommendation,
  ShareDirInfo,
  StopAppRequest,
      WindowsRuntimesInfo,
  DotnetInfo,
  WindowsRuntimeUserFile,
  LauncherLinksInfo,
  LauncherCertificatesInfo,
  WebLinksInfo,
  WebLinkRow,
} from './types';

const clone = <T>(value: T): T => structuredClone(value);

export interface MockBridgeOptions {
  mode?: Exclude<BridgeMode, 'shell-http'>;
  label?: string;
}

type EventListener = (event: BridgeEvent) => void;

const installProgressStages: Array<{ stage: InstallProgressStage; message: string; percent: number }> = [
  { stage: 'preparing', message: 'Preparing instance directory…', percent: 10 },
  { stage: 'staging', message: 'Staging profile…', percent: 30 },
  { stage: 'running_installer', message: 'Running Windows installer in Wine…', percent: 60 },
  { stage: 'verifying', message: 'Verifying installation…', percent: 85 },
  { stage: 'finalizing', message: 'Finalizing instance state…', percent: 95 }
];

const mockWindows = new Map<string, { windows: ContainerWindow[]; tray: ContainerTrayIcon[] }>();
function getOrInitMockWindows(instance_id: string): { windows: ContainerWindow[]; tray: ContainerTrayIcon[] } {
  let st = mockWindows.get(instance_id);
  if (!st) {
    st = {
      windows: [
        { hwnd: '10058', pid: 32, exe: 'Launcher.exe', title: 'Launcher', class: 'MockMain', visible: true,
          minimized: false, maximized: false, foreground: true, width: 1280, height: 800, zoom: 100 },
        { hwnd: '2007a', pid: 32, exe: 'Launcher.exe', title: 'Friends', class: 'MockFriends', visible: false,
          minimized: false, maximized: false, foreground: false, width: 360, height: 640 },
      ],
      tray: [{ owner: '10058', id: 1, pid: 32, exe: 'Launcher.exe', tip: 'Launcher', hidden: false }],
    };
    mockWindows.set(instance_id, st);
  }
  return st;
}

export function createMockBridge(options: MockBridgeOptions = {}): ExeveryBridge {
  const mode = options.mode ?? 'mock';
  const label = options.label ?? `${mode} fixture bridge`;
  let checkOpening: (target: string, slug?: string) => void = () => undefined;
  const actions: MockActionRecord[] = [];
  const listeners = new Set<EventListener>();
  const mockSnapshots = new Map<string, SnapshotInfo[]>();
  const appearanceNames = new Map<string, { app_name_override?: string; environment_name?: string }>();
  let mockImageCapacity = 24e9;
  let mockImageBytes = 14e9;
  const mockPrefixLibraries: NonNullable<ExternalDrivesResponse['prefixLibraries']> = [];
  let mockExternalDrives: ExternalDriveItem[] = [
    {
      id: 'ext-drive-ssd1',
      name: 'SamsungT7',
      hostPath: '/Volumes/SamsungT7',
      driveLetter: 'E:',
      connected: false,
      mounted: true,
      autoMount: true,
      totalBytes: 1_000_204_886_016,
      availableBytes: 642_118_426_624,
      mountedContainerCount: 0
    },
    {
      id: 'ext-drive-ssd2',
      name: 'GameVault',
      hostPath: '/Volumes/GameVault',
      driveLetter: 'F:',
      connected: false,
      mounted: true,
      autoMount: true,
      totalBytes: 2_000_398_934_016,
      availableBytes: 1_450_000_000_000,
      mountedContainerCount: 0
    }
  ];
  // `default` and `kr-default`, as `exevery-core env init` makes them. Instance ids
  // come from the instances fixture, so the counts match the catalog.
  const envs: EnvRecord[] = [
    {
      id: 'default',
      label: 'Default',
      description: 'No extras.',
      runtime_lock: {
        manifest_id: 'exevery-macos-arm64-fex-wine-v1',
        manifest_revision: 'mock-revision',
        translation_engine: 'fex'
      }
    },
    {
      id: 'kr-default',
      label: 'Korean default',
      description: 'For Korean apps.',
      runtime_lock: {
        manifest_id: 'exevery-macos-arm64-fex-wine-v1',
        manifest_revision: 'mock-revision',
        translation_engine: 'fex'
      }
    }
  ];

  const computeEnvInstanceIds = (envID: string): string[] => {
    const fixture = clone(instancesInstalledVerified) as InstancesResponse;
    return fixture.instances
      .filter((inst) => (inst.env_id ?? 'default') === envID)
      .map((inst) => inst.instance_id)
      .sort();
  };
  const completedCustomApps = new Map<string, InstancesResponse['instances'][number]>();
  const shortcuts = new Set<string>();
  const instanceFor = (id: string) => completedCustomApps.get(id)
    ?? (instancesInstalledVerified as InstancesResponse).instances.find(i => i.instance_id === id);

  const emit = (event: BridgeEvent): void => {
    for (const listener of listeners) {
      try {
        listener(event);
      } catch {
        // Listener exceptions should not propagate into bridge actions.
      }
    }
  };

  const emitInstallProgress = (target: string): void => {
    const at = new Date().toISOString();
    emit({ type: 'action.started', action: 'install', target, at });
    for (const step of installProgressStages) {
      emit({
        type: 'action.progress',
        action: 'install',
        target,
        stage: step.stage,
        percent: step.percent,
        message: step.message,
        at
      });
    }
    emit({ type: 'action.finished', action: 'install', target, ok: true, at });
  };

  const record = (type: MockActionType, target: string): BridgeActionResult => {
    actions.push({
      type,
      mode,
      target,
      at: new Date().toISOString()
    });

    return {
      ok: true,
      mode,
      message: `${mode} ${type} requested for ${target}`
    };
  };

  return {
    actions,
    mode,
    label,
    async health() {
      return { ok: true, mode: mode === 'test' ? 'test' : 'mock-fixture' };
    },
    async getCatalog(): Promise<CatalogResponse> {
      return clone(catalogReady) as CatalogResponse;
    },
    async getInstances(): Promise<InstancesResponse> {
      const base = clone(instancesInstalledVerified) as InstancesResponse;
      base.instances.push(...completedCustomApps.values());
      base.instances = base.instances.map((inst) => {
        const cfg = getOrInitContainerState(inst.instance_id, inst.profile_slug);
        return {
          ...inst,
          ...appearanceNames.get(inst.instance_id),
          engine_backend: cfg.container_config.engine_backend,
          container_config: clone(cfg.container_config),
          prefix_path_override: cfg.prefix_path_override,
          registrations: clone(cfg.registrations),
          primary_registration_id: cfg.primary_registration_id,
          ...(cfg.locale ? { locale: cfg.locale } : {}),
          ...(cfg.font_override ? { font_override: cfg.font_override } : {})
        };
      });
      return base;
    },
    async setAppAppearance({ instance_id, registration_id, name, environment_name, icon_action }) {
      if (icon_action === 'choose') return { ok: true, cancelled: true };
      const names = appearanceNames.get(instance_id) ?? {};
      if (environment_name !== undefined) names.environment_name = environment_name;
      if (name !== undefined && registration_id) {
        const program = getOrInitContainerState(instance_id).registrations.find((entry) => entry.id === registration_id);
        if (program) program.label = name;
      } else if (name !== undefined) {
        names.app_name_override = name;
      }
      appearanceNames.set(instance_id, names);
      return { ok: true };
    },
    async setInstanceLocale(instanceID: string, locale: string): Promise<BridgeActionResult> {
      getOrInitContainerState(instanceID).locale = locale === 'auto' ? undefined : locale;
      return { ok: true, mode: 'mock', message: 'Locale saved.' };
    },
    async listSnapshots(instanceID: string): Promise<SnapshotListResponse> {
      return {
        ok: true,
        instance_id: instanceID,
        snapshots: clone(mockSnapshots.get(instanceID) ?? []),
        retention: { keep: 5, keeps_oldest_pre_migration: true },
        last_auto: null
      };
    },
    async createSnapshot(instanceID: string): Promise<SnapshotActionResponse> {
      const list = mockSnapshots.get(instanceID) ?? [];
      const now = Math.max(Math.floor(Date.now() / 1000), (list[0]?.created_at_unix ?? 0) + 1);
      const at = new Date(now * 1000).toISOString().replace(/\.\d{3}Z$/, 'Z');
      const snapshot: SnapshotInfo = {
        id: `${at.replace(/[-:]/g, '')}-manual`,
        instance_id: instanceID,
        reason: 'manual',
        created_at: at,
        created_at_unix: now,
        runtime_revision: null,
        file_count: 1200,
        bytes: 512 * 1024 * 1024,
        exclusions: [{ path: '.exevery-runtime-links', kind: 'runtime_links' }],
        method: 'clone'
      };
      mockSnapshots.set(instanceID, [snapshot, ...list].slice(0, 5));
      return { ok: true, instance_id: instanceID, snapshot: clone(snapshot) };
    },
    async restoreSnapshot(instanceID: string, snapshotID: string): Promise<SnapshotActionResponse> {
      const list = mockSnapshots.get(instanceID) ?? [];
      if (!list.some((s) => s.id === snapshotID)) throw new Error('That snapshot no longer exists.');
      const now = Math.floor(Date.now() / 1000);
      const at = new Date(now * 1000).toISOString().replace(/\.\d{3}Z$/, 'Z');
      const pre: SnapshotInfo = {
        ...list[0],
        id: `${at.replace(/[-:]/g, '')}-pre-restore`,
        reason: 'pre-restore',
        created_at: at,
        created_at_unix: now,
        method: 'move'
      };
      mockSnapshots.set(instanceID, [pre, ...list].slice(0, 5));
      return { ok: true, instance_id: instanceID, restored: snapshotID, pre_restore: pre.id, game_trees: [] };
    },
    async deleteSnapshot(instanceID: string, snapshotID: string): Promise<SnapshotActionResponse> {
      mockSnapshots.set(instanceID, (mockSnapshots.get(instanceID) ?? []).filter((s) => s.id !== snapshotID));
      return { ok: true, instance_id: instanceID, deleted: snapshotID };
    },
    async setInstanceFont(instanceID: string, path: string): Promise<BridgeActionResult> {
      getOrInitContainerState(instanceID).font_override = path || undefined;
      return { ok: true, mode: 'mock', message: 'Font saved.' };
    },
    async getShareDir(): Promise<ShareDirInfo> {
      const fallback = '/Users/me/Library/Application Support/Exevery/share';
      return {
        share_dir: mockShareDir,
        effective: mockShareDir || fallback,
        source: mockShareDir ? 'settings' : 'default',
        fallback
      };
    },
    async getRuntimeMetrics(): Promise<RuntimeMetrics> {
      const metrics = mockRuntimeMetrics();
      // Report the quota that was saved.
      metrics.settings.disk_quota_bytes = mockDiskQuotaBytes;
      metrics.disk.quota_bytes = mockDiskQuotaBytes;
      metrics.disk.quota_ratio_permille = mockDiskQuotaBytes > 0
        ? Math.round((metrics.disk.total_bytes / mockDiskQuotaBytes) * 1000)
        : null;
      return metrics;
    },
    // No action record: MockActionType covers app lifecycle actions only.
    async setDiskQuotaGB(gb: number): Promise<BridgeActionResult> {
      mockDiskQuotaBytes = Math.max(0, Math.trunc(gb)) * 1024 ** 3;
      return { ok: true, mode: 'mock', message: gb === 0 ? 'quota cleared' : `quota set to ${gb} GB` };
    },
    async getLauncherLinks(): Promise<LauncherLinksInfo> {
      return {
        ok: true,
        can_claim: true,
        links: mockLauncherSchemes.map(([scheme, launcher]) => ({
          scheme,
          launcher,
          handled_by_exevery: mockClaimedLauncherSchemes.has(scheme),
          ...(scheme === 'steam' && !mockClaimedLauncherSchemes.has(scheme) ? { handler_name: 'Steam' } : {})
        }))
      };
    },
    async claimLauncherLink(scheme: string): Promise<LauncherLinksInfo> {
      const launcher = mockLauncherSchemes.find(([s]) => s === scheme)?.[1];
      for (const [s, l] of mockLauncherSchemes) if (l === launcher) mockClaimedLauncherSchemes.add(s);
      return this.getLauncherLinks!();
    },
    async getWebLinks(): Promise<WebLinksInfo> {
      return {
        ok: true,
        launcher_schemes: mockLauncherSchemes.map(([scheme]) => scheme),
        links: mockWebLinks.map((l) => ({ ...l, handled_by_exevery: mockClaimedWebLinks.has(l.scheme) })),
      };
    },
    async claimWebLink(scheme: string): Promise<WebLinksInfo> {
      mockClaimedWebLinks.add(scheme);
      return this.getWebLinks!();
    },
    async getLauncherCertificates(): Promise<LauncherCertificatesInfo> {
      return {
        ok: true,
        certificates: launcherSettings.flatMap(({id, name, certificate}) => certificate ? [{
          id, launcher:name, hostname:certificate.hostname, status:mockTrustedCertificates.has(id) ? 'trusted' as const : 'untrusted' as const
        }] : [])
      };
    },
    async trustLauncherCertificate(id: string): Promise<LauncherCertificatesInfo> {
      if (launcherSettings.some(entry => entry.id === id && entry.certificate)) mockTrustedCertificates.add(id);
      return this.getLauncherCertificates!();
    },
    async getDotnet(instanceId?: string): Promise<DotnetInfo> {
      return {
        enabled: mockDotnetEnabled,
        downloads_ready: true,
        base_ready: mockDotnetEnabled,
        ...(instanceId ? { instance_id: instanceId, installed: mockDotnetInstalled.has(instanceId) } : {}),
      };
    },
    async setDotnetEnabled(enabled: boolean): Promise<DotnetInfo> {
      mockDotnetEnabled = enabled;
      return this.getDotnet!();
    },
    async installDotnet(instanceId: string): Promise<DotnetInfo> {
      mockDotnetInstalled.add(instanceId);
      return this.getDotnet!(instanceId);
    },
    async getWindowsRuntimes(): Promise<WindowsRuntimesInfo> {
      return {
        ok: true,
        enabled: mockWindowsRuntimesEnabled,
        packs: [{ pack_id: 'vcrun6', ready: mockWindowsRuntimesEnabled, cache_dir: '/mock/redist/vcrun6' }],
        user_files: [...mockWindowsRuntimeUserFiles]
      };
    },
    async addWindowsRuntimeUserFile(path: string): Promise<WindowsRuntimesInfo> {
      const name = (path.split('/').pop() ?? '').toLowerCase();
      if (!name.endsWith('.dll')) throw new Error('not_a_windows_dll: only .dll files can be added');
      mockWindowsRuntimeUserFiles = mockWindowsRuntimeUserFiles.filter((f) => f.name !== name || f.arch !== 'x86');
      mockWindowsRuntimeUserFiles.push({ name, arch: 'x86', size_bytes: 49152, sha256: '0'.repeat(64) });
      return this.getWindowsRuntimes!();
    },
    async removeWindowsRuntimeUserFile(name: string, arch: 'x86' | 'x64', sha256: string): Promise<WindowsRuntimesInfo> {
      const index = mockWindowsRuntimeUserFiles.findIndex(f => f.name === name && f.arch === arch && f.sha256 === sha256);
      if (index < 0) throw new Error('runtime_file_changed');
      mockWindowsRuntimeUserFiles.splice(index, 1);
      return this.getWindowsRuntimes!();
    },
    async setWindowsRuntimesEnabled(enabled: boolean): Promise<WindowsRuntimesInfo> {
      mockWindowsRuntimesEnabled = enabled;
      return this.getWindowsRuntimes!();
    },
    async installApp(request: InstallAppRequest) {
      const target = request.instance_id || request.profile_slug;
      checkOpening(target, request.profile_slug);
      emitInstallProgress(target);
      return record('install', target);
    },
    async customInstallApp(request: CustomInstallRequest) {
      checkOpening(request.instance_id, 'raw-onboarding');
      if (request.game_launcher) getOrInitContainerState(request.instance_id).container_config.game_launcher = true;
      emitInstallProgress(request.instance_id);
      return record('install', request.instance_id);
    },
    async customRegisterLaunchTarget(request: CustomLaunchTargetRequest) {
      const config = getOrInitContainerState(request.instance_id, 'raw-onboarding');
      config.primary_registration_id = 'main';
      config.registrations = [{
        id: 'main', label: request.label || request.instance_id, path: request.target_path, args: request.arguments,
      }];
      completedCustomApps.set(request.instance_id, {
        instance_id: request.instance_id, profile_slug: 'raw-onboarding',
        display_name: request.label || request.instance_id, status: 'installed',
      });
      return record('verify', request.instance_id);
    },
    async getLaunchCandidates(_instance_id: string) {
      return {
        candidates: [
          {
            name: 'SampleApp.exe',
            windows_path: 'C:/Program Files/Sample/SampleApp.exe',
            host_path: '/tmp/mock/SampleApp.exe',
            kind: 'exe' as const,
            directory: 'Sample'
          },
          {
            name: 'Sample App.lnk',
            windows_path:
              'C:/users/Public/Desktop/Sample App.lnk',
            host_path: '/tmp/mock/Sample App.lnk',
            kind: 'lnk' as const,
            shortcut_origin: 'desktop' as const,
            directory: 'Desktop'
          }
        ]
      };
    },
    async selectFile() {
      return { ok: true, cancelled: true, path: '' };
    },
    // Answers with a path, so the shared folder can be changed here too.
    async selectFolder() {
      return { ok: true, cancelled: false, path: '/Volumes/WorkSSD/ExeveryShared' };
    },
    async setShareDir(value: string): Promise<BridgeActionResult> {
      mockShareDir = value;
      return { ok: true, mode: 'mock', message: value ? `share dir set to ${value}` : 'share dir reset' };
    },
    async openApp(request: InstanceActionRequest): Promise<OpenAppResult> {
      checkOpening(request.instance_id);
      return record('open', request.instance_id);
    },
    async stopApp(request: StopAppRequest) {
      return record('stop', request.session_id);
    },
    async verifyApp(request: InstanceActionRequest) {
      return record('verify', request.instance_id);
    },
    async repairApp(request: InstanceActionRequest) {
      return record('repair', request.instance_id);
    },
    async cleanupApp(request: InstanceActionRequest) {
      return record('cleanup', request.instance_id);
    },
    async reinstallApp(request: InstanceActionRequest) {
      return record('reinstall', request.instance_id);
    },
    async uninstallApp(request: InstanceActionRequest) {
      completedCustomApps.delete(request.instance_id);
      return record('uninstall', request.instance_id);
    },
    async createWindowsEnvironment(name: string) {
      const id = 'windows-environment.' + crypto.randomUUID();
      const cfg = getOrInitContainerState(id, 'windows-environment');
      cfg.registrations = [];
      completedCustomApps.set(id, {
        instance_id: id, profile_slug: 'windows-environment', display_name: name, status: 'installed',
        runtime_ready: true,
      });
      return { ok: true, instance_id: id };
    },
    async getEnvs(): Promise<EnvsResponse> {
      const enriched = envs.map((env) => ({
        ...clone(env),
        instance_ids: computeEnvInstanceIds(env.id)
      }));
      return { envs: enriched };
    },
    async createEnv(request: CreateEnvRequest): Promise<BridgeActionResult> {
      const id = request.id.trim();
      if (!id) {
        throw new Error('env id is required');
      }
      if (envs.some((e) => e.id === id)) {
        throw new Error(`env ${id} already exists`);
      }
      envs.push({
        id,
        label: request.label?.trim() || id,
        runtime_lock: {
          manifest_id: 'exevery-macos-arm64-fex-wine-v1',
          manifest_revision: 'mock-revision',
          translation_engine: 'fex'
        }
      });
      emit({
        type: 'envs.changed',
        reason: 'create',
        target: id,
        at: new Date().toISOString()
      });
      return { ok: true, mode, message: `${mode} env.create requested for ${id}` };
    },
    async deleteEnv(request: DeleteEnvRequest): Promise<BridgeActionResult> {
      const id = request.id.trim();
      if (id === 'default') {
        throw new Error('refusing to delete the default env');
      }
      const referencing = computeEnvInstanceIds(id);
      if (referencing.length > 0) {
        throw new Error(
          `env ${id} is still referenced by ${referencing.length} instance(s): ${referencing.join(', ')}`
        );
      }
      const index = envs.findIndex((e) => e.id === id);
      if (index < 0) {
        throw new Error(`env ${id} does not exist`);
      }
      envs.splice(index, 1);
      emit({
        type: 'envs.changed',
        reason: 'delete',
        target: id,
        at: new Date().toISOString()
      });
      return { ok: true, mode, message: `${mode} env.delete requested for ${id}` };
    },
    ...addedMockRoutes({
      config: (instance_id) => getOrInitContainerState(instance_id).container_config,
      options,
      emit,
      beforeOpening: (check) => { checkOpening = check; },
      configs: () => [...mockContainerMap].map(([instance_id, { container_config }]) => ({ instance_id, config: container_config })),
    }),
    async getContainerWindows(instance_id: string): Promise<ContainerWindowsResponse> {
      const st = getOrInitMockWindows(instance_id);
      return { ok: true, status: 'running', session_revision: instance_id, instance_id, can_recover: true, windows: clone(st.windows), tray: clone(st.tray) };
    },
    async getContainerUsage(instance_id: string): Promise<ContainerUsageResponse> {
      return { ok: true, instance_id, process_count: 12, memory_bytes: 1_610_612_736, cpu_percent_x10: 184,
        cpu_cores: 10, memory_total_bytes: 17_179_869_184 };
    },
    async getSystemUsage(): Promise<SystemUsageResponse> {
      return { ok: true, process_count: 31, memory_bytes: 4_294_967_296, cpu_percent_x10: 2500, gpu_percent: 23,
        cpu_cores: 10, memory_total_bytes: 17_179_869_184 };
    },
    async actContainerWindow(
      instance_id: string,
      target: string,
      action: ContainerWindowAction | ContainerTrayClick,
      window_guard?: ContainerWindowGuard,
    ): Promise<ContainerWindowActResponse> {
      const st = getOrInitMockWindows(instance_id);
      const done = (ok: boolean): ContainerWindowActResponse => ({
        ok,
        status: ok ? 'done' : 'not_found',
        instance_id,
        target,
        action,
      });
      if (target.startsWith('tray:')) {
        const [, owner, id] = target.split(':');
        return done(st.tray.some((t) => t.owner === owner && String(t.id) === id));
      }
      const w = st.windows.find((x) => `window:${x.hwnd}` === target);
      if (!w || !sameWindowOwner(window_guard, { ...w, session_revision: instance_id })) return done(false);
      if (action === 'zoom-100' || action === 'zoom-150' || action === 'zoom-200') {
        if (!w.zoom || !w.visible || w.minimized || w.maximized) return done(false);
        w.zoom = ({ 'zoom-100': 100, 'zoom-150': 150, 'zoom-200': 200 } as const)[action];
        return done(true);
      }
      if (action === 'minimize') w.minimized = true;
      else if (action === 'maximize') { w.maximized = true; w.minimized = false; }
      else if (action === 'restore') { w.maximized = false; w.minimized = false; }
      else if (action === 'recover') { w.visible = true; w.minimized = false; w.maximized = false; }
      else if (action === 'show' || action === 'focus') { w.visible = true; w.minimized = false; }
      else if (action === 'close') st.windows = st.windows.filter((x) => x !== w);
      for (const x of st.windows) x.foreground = x === w && action !== 'minimize' && action !== 'close';
      return done(true);
    },
    async getContainerConfig(instance_id: string): Promise<ContainerConfigResponse> {
      const st = getOrInitContainerState(instance_id);
      return {
        ok: true,
        instance_id,
        engine_backend: st.container_config.engine_backend,
        container_config: clone(st.container_config),
        games_declare_dpi: { 'cs2.exe': true },
        prefix_path_override: st.prefix_path_override,
        registrations: clone(st.registrations),
        primary_registration_id: st.primary_registration_id
      };
    },
    async getControllers() {
      return { ok: true, controllers: [{ name: 'Xbox Wireless Controller', family: 'xbox' as const, battery_percent: 80 }] };
    },
    async setContainerConfig(request: SetContainerConfigRequest): Promise<ContainerConfigResponse> {
      const st = getOrInitContainerState(request.instance_id);
      const cfg = st.container_config;
      const edits = request.stats_overlay_item_changes;
      const current = cfg.stats_overlay_items ?? STATS_OVERLAY_ITEMS;
      const updated = edits && STATS_OVERLAY_ITEMS.filter((item) =>
        edits[item] === undefined ? current.includes(item) : edits[item] === 'on');
      if (updated && (request.stats_overlay_items || (!updated.length && !request.stats_overlay_allow_empty)))
        throw new Error('Invalid overlay rows');
      if (request.engine_backend) cfg.engine_backend = request.engine_backend;
      if (request.graphics_backend) cfg.graphics_backend = request.graphics_backend;
      if (typeof request.fex_avx === 'boolean') cfg.fex_avx = request.fex_avx;
      if (request.fex_tso_mode) cfg.fex_tso_mode = request.fex_tso_mode;
      if (request.sync_mode) cfg.sync_mode = request.sync_mode;
      if (typeof request.game_mode === 'boolean') cfg.game_mode = request.game_mode;
      if (typeof request.metal_hud === 'boolean') cfg.metal_hud = request.metal_hud;
      if (typeof request.game_launcher === 'boolean') cfg.game_launcher = request.game_launcher;
      if (typeof request.close_launcher_after === 'number') cfg.close_launcher_after = request.close_launcher_after;
      if (request.link_browser !== undefined) cfg.link_browser = request.link_browser;
      if (typeof request.metalfx === 'boolean') cfg.metalfx = request.metalfx;
      if (request.display_guard?.inherit_temporal) {
        delete cfg.metalfx_temporal;
        cfg.metalfx_temporal_inherited = true;
      } else if (typeof request.metalfx_temporal === 'boolean') {
        cfg.metalfx_temporal = request.metalfx_temporal;
        cfg.metalfx_temporal_inherited = false;
      }
      if (request.metalfx_scale !== undefined) cfg.metalfx_scale = request.metalfx_scale;
      if (request.metalfx_sharpening !== undefined) cfg.metalfx_sharpening = request.metalfx_sharpening;
      if (typeof request.retina_mode === 'boolean') cfg.retina_mode = request.retina_mode;
      if (typeof request.high_dpi === 'boolean') cfg.high_dpi = request.high_dpi;
      if (typeof request.launcher_controller_mouse === 'boolean') cfg.launcher_controller_mouse = request.launcher_controller_mouse;
      if (request.controller_identity) cfg.controller_identity = request.controller_identity;
      if (typeof request.app_vcruntime === 'boolean') cfg.app_vcruntime = request.app_vcruntime;
      if (request.cpu_cores) cfg.cpu_cores = request.cpu_cores;
      if (request.cpu_clock) cfg.cpu_clock = request.cpu_clock;
      if (typeof request.map_controllers === 'boolean') cfg.map_controllers = request.map_controllers;
      if (request.shader_memory_limit !== undefined) {
        // Refuse what the shell bridge refuses, so the mock never saves it either.
        const limit = normalizeShaderMemoryLimit(request.shader_memory_limit);
        if (limit === null) {
          throw new Error('invalid_shader_memory_limit: shader_memory_limit must be "all", "first", or a whole number of MiB from 1 to 9999999.');
        }
        cfg.shader_memory_limit = limit;
      }
      // Old-game display settings, so the mock keeps what was chosen like the real core does.
      if (request.classic_aspect_ratio) cfg.classic_aspect_ratio = request.classic_aspect_ratio;
      if (request.classic_window_mode) cfg.classic_window_mode = request.classic_window_mode;
      if (request.classic_screen_filter) cfg.classic_screen_filter = request.classic_screen_filter;
      if (request.ddraw_wrapper) cfg.ddraw_wrapper = request.ddraw_wrapper;
      // The Mac modifier keys, kept like core keeps them.
      if (typeof request.mac_option_is_alt === 'boolean') cfg.mac_option_is_alt = request.mac_option_is_alt;
      if (typeof request.mac_command_is_ctrl === 'boolean') cfg.mac_command_is_ctrl = request.mac_command_is_ctrl;
      for (const key of ['mac_left_option_key', 'mac_right_option_key', 'mac_left_command_key', 'mac_right_command_key'] as const) {
        const v = request[key];
        if (v) cfg[key] = v;
      }
      applyMockSettings(cfg, request);
      if (request.max_frame_rate !== undefined) cfg.max_frame_rate = request.max_frame_rate === 1000 ? 1000 : Math.min(360, request.max_frame_rate);
      if (request.game_performance && request.game_performance_game) {
        const name = request.game_performance_game;
        const key = gameConfigKey(name);
        if (!key) throw new Error('Choose a game executable.');
        const profiles = cfg.game_performance_profiles ??= {};
        const profile = profiles[key] ??= {executable: name, enabled: false};
        profile.executable = name;
        const action = request.game_performance;
        const displays = cfg.game_display_limits ??= {};
        const scales = cfg.game_render_scales ??= {};
        const queues = cfg.game_d3d11_frame_latencies ??= {};
        if (action === 'reset' || action === 'off') {
          profile.enabled = false;
          profile.parked_display = displays[key] ?? profile.parked_display;
          profile.parked_scale = scales[key] ?? profile.parked_scale;
          profile.parked_queue = queues[key] ?? profile.parked_queue;
          delete displays[key];
          delete scales[key];
          delete queues[key];
          if (action === 'reset') delete profiles[key];
        } else {
          if (profile.parked_display) displays[key] ??= profile.parked_display;
          if (profile.parked_scale) scales[key] ??= profile.parked_scale;
          if (profile.parked_queue) queues[key] ??= profile.parked_queue;
          delete profile.parked_display;
          delete profile.parked_scale;
          delete profile.parked_queue;
          profile.enabled = true;
          if (action !== 'on') profile.fps = action === 'default' ? null : Number(action);
        }
      }
      if (request.game_d3d11_frame_latency !== undefined) {
        const exe = gameConfigKey(request.game_d3d11_frame_latency_game ?? '');
        const depth = request.game_d3d11_frame_latency;
        if (!exe || (depth !== 1 && depth !== 2)) throw new Error('D3D11 frame queue depth must be 1 or 2.');
        const depths = { ...(cfg.game_d3d11_frame_latencies ?? {}) };
        if (depth === 1) delete depths[exe];
        else depths[exe] = depth;
        cfg.game_d3d11_frame_latencies = depths;
      }
      if (request.low_latency_fullscreen !== undefined) {
        cfg.low_latency_fullscreen_inherited = request.low_latency_fullscreen === 'default';
        cfg.low_latency_fullscreen = request.low_latency_fullscreen !== false;
      }
      if (request.game_low_latency_fullscreen !== undefined) {
        const exe = gameConfigKey(request.game_low_latency_fullscreen_game ?? '');
        if (!exe) throw new Error('Choose a game for low-latency full screen.');
        const games = { ...(cfg.low_latency_fullscreen_games ?? {}) };
        if (request.game_low_latency_fullscreen === 'default') delete games[exe];
        else games[exe] = request.game_low_latency_fullscreen === 'on';
        cfg.low_latency_fullscreen_games = games;
      }
      if (request.game_picture_scaling !== undefined) {
        const exe = gameConfigKey(request.game_picture_scaling_game ?? '');
        if (!exe) throw new Error('Choose a game for its picture scaling.');
        const games = { ...(cfg.picture_scaling_games ?? {}) };
        if (request.game_picture_scaling === 'default') delete games[exe];
        else games[exe] = request.game_picture_scaling;
        cfg.picture_scaling_games = games;
      }
      if (typeof request.mouselook_enabled === 'boolean') cfg.mouselook_enabled = request.mouselook_enabled;
      if (request.graphics_memory) cfg.graphics_memory = request.graphics_memory;
      if (typeof request.mouselook_always === 'boolean') cfg.mouselook_always = request.mouselook_always;
      if (request.display_modes !== undefined) cfg.display_modes = [...request.display_modes];
      if (request.display_resolution_limit !== undefined) {
        cfg.display_resolution_limit = request.display_resolution_limit;
      }
      if (request.game_display_limit_game && request.game_display_limit) {
        const limits = { ...(cfg.game_display_limits ?? {}) };
        const exe = gameConfigKey(request.game_display_limit_game);
        if (!exe) throw new Error('Choose a game executable.');
        if (request.game_display_limit === 'default') delete limits[exe];
        else limits[exe] = request.game_display_limit;
        cfg.game_display_limits = limits;
      }
      if (request.game_render_scale_game && request.game_render_scale !== undefined) {
        if (!['default', 100, 75, 67, 50].includes(request.game_render_scale)) {
          throw new Error(`a game's render resolution is default, 100, 75, 67 or 50 percent, not ${request.game_render_scale}`);
        }
        const scales = { ...(cfg.game_render_scales ?? {}) };
        const exe = gameConfigKey(request.game_render_scale_game);
        if (!exe) throw new Error('Choose a game executable.');
        if (request.game_render_scale === 'default') delete scales[exe];
        else scales[exe] = request.game_render_scale;
        cfg.game_render_scales = scales;
      }
      // The stats overlay, kept like core keeps it.
      if (typeof request.frame_generation === 'number') cfg.frame_generation = request.frame_generation;
      if (request.stats_overlay) cfg.stats_overlay = request.stats_overlay;
      if (request.stats_overlay_shortcut) cfg.stats_overlay_shortcut = request.stats_overlay_shortcut;
      if (request.stats_overlay_position) cfg.stats_overlay_position = request.stats_overlay_position;
      if (request.stats_overlay_size) cfg.stats_overlay_size = request.stats_overlay_size;
      if (typeof request.stats_overlay_background === 'number') cfg.stats_overlay_background = request.stats_overlay_background;
      if (request.stats_overlay_mac_readings !== undefined) cfg.stats_overlay_mac_readings = request.stats_overlay_mac_readings;
      if (edits) MAC_READINGS.forEach((key, i) => {
        if (!edits[key]) return;
        const previous = cfg.stats_overlay_mac_readings ?? 0;
        cfg.stats_overlay_mac_readings = edits[key] === 'on' ? previous | (1 << i) : previous & ~(1 << i);
      });
      if (updated) cfg.stats_overlay_items = updated;
      if (request.stats_overlay_items) cfg.stats_overlay_items = [...request.stats_overlay_items];
      if (request.prefix_path_override !== undefined) {
        st.prefix_path_override = request.prefix_path_override.trim() || undefined;
      }
      if (request.move_prefix_to_library !== undefined) {
        st.prefix_path_override = request.move_prefix_to_library
          ? `/mock/prefix-libraries/${request.move_prefix_to_library}/library/${request.instance_id}`
          : undefined;
      }
      if (request.custom_env) {
        cfg.custom_env = clone(request.custom_env);
      }
      return {
        ok: true,
        instance_id: request.instance_id,
        engine_backend: cfg.engine_backend,
        container_config: clone(cfg),
        prefix_path_override: st.prefix_path_override,
        registrations: clone(st.registrations),
        primary_registration_id: st.primary_registration_id
      };
    },
    async addContainerDrive(request: ContainerDriveAddRequest): Promise<ContainerConfigResponse> {
      const st = getOrInitContainerState(request.instance_id);
      const letter = request.letter.trim().replace(/:$/, '').toUpperCase();
      st.container_config.drive_mounts = st.container_config.drive_mounts.filter((d) => d.letter !== letter);
      st.container_config.drive_mounts.push({
        letter,
        host_path: request.host_path.trim(),
        label: request.label?.trim() || undefined
      });
      return {
        ok: true,
        instance_id: request.instance_id,
        engine_backend: st.container_config.engine_backend,
        container_config: clone(st.container_config),
        prefix_path_override: st.prefix_path_override,
        registrations: clone(st.registrations),
        primary_registration_id: st.primary_registration_id
      };
    },
    async removeContainerDrive(request: ContainerDriveRemoveRequest): Promise<ContainerConfigResponse> {
      const st = getOrInitContainerState(request.instance_id);
      const letter = request.letter.trim().replace(/:$/, '').toUpperCase();
      const mounts = st.container_config.drive_mounts;
      const matching = mounts.filter(d => d.letter === letter);
      if (matching.length !== 1 || matching[0].host_path !== request.expected_path ||
          request.expected_created_at !== instanceFor(request.instance_id)?.created_at) throw new Error('Drive mapping changed.');
      st.container_config.drive_mounts = mounts.filter(d => d.letter !== letter);
      return {
        ok: true,
        instance_id: request.instance_id,
        engine_backend: st.container_config.engine_backend,
        container_config: clone(st.container_config),
        prefix_path_override: st.prefix_path_override,
        registrations: clone(st.registrations),
        primary_registration_id: st.primary_registration_id
      };
    },
    async getStorageImageMaintenance() {
      return { busy: false, canResize: true };
    },
    async changeStorageImage(change) {
      if (change.operation === 'plan') {
        return { ok: true, mountedImages: [{ path: change.path, mountPath: '/Volumes/Exevery Storage', identity: 'mock-image' }] };
      }
      if (change.operation === 'resize') {
        mockImageCapacity = change.sizeBytes;
        return { ok: true, reclaimedBytes: 0 };
      }
      const reclaimedBytes = change.operation === 'compact' && mockImageBytes > 13e9 ? 1e9 : 0;
      mockImageBytes -= reclaimedBytes;
      return { ok: true, reclaimedBytes };
    },
    async revealStorageImage() {
      return { ok: true };
    },
    async getStorageLocations() {
      return {
        locations: [
          { category: 'runtime', path: '/Users/you/Library/Application Support/Exevery/runtimes', mount_path: '/System/Volumes/Data', bytes: 6.4e9 },
          { category: 'environments', path: '/Volumes/SamsungT7/Exevery Library', mount_path: '/Volumes/SamsungT7', bytes: 24.5e9 },
          { category: 'games', path: '/Volumes/SamsungT7/SteamLibrary/steamapps/common/Example Game', mount_path: '/Volumes/SamsungT7', bytes: 7.5e9 },
          { category: 'disk-image', path: '/Volumes/SamsungT7/Exevery Storage.sparsebundle', mount_path: '/Volumes/SamsungT7', bytes: mockImageBytes,
            image_volumes: [{ mount_path: '/Volumes/Exevery Storage', total_bytes: mockImageCapacity, free_bytes: Math.max(0, mockImageCapacity - 13e9) }] },
          { category: 'environments', path: '/Volumes/Exevery Storage/Exevery Library', mount_path: '/Volumes/Exevery Storage', bytes: 10e9 },
        ],
      };
    },
    async getStorageVolumes() {
      return {
        volumes: [
          { id: 'mac', name: 'Mac', mountPath: '/System/Volumes/Data', totalBytes: 512e9, freeBytes: 176e9 },
          { id: '/Volumes/SamsungT7', name: 'SamsungT7', mountPath: '/Volumes/SamsungT7', totalBytes: 1e12, freeBytes: 284e9 },
        ],
      };
    },
    async storageBundles(change) {
      const hosts = ['SamsungT7', 'GameSSD'].map(name => ({
        name, id: name, path: '/Volumes/' + name, freeBytes: 284e9, format: 'exFAT', capacity: 128e9,
      }));
      if (change) {
        const { operation, name, destination, id } = change;
        const current = mockPrefixLibraries.find(row => row.id === id);
        const bundleName = name ? name + '.sparsebundle' : current?.bundleName;
        const hostID = destination ?? current?.hostID;
        if (operation === 'trash' && current && current.bundleName === change.confirmation) {
          mockPrefixLibraries.splice(mockPrefixLibraries.indexOf(current), 1);
        } else if (current && (operation === 'disconnect' || operation === 'reconnect')) {
          current.connected = operation === 'reconnect';
        } else {
          if (mockPrefixLibraries.some(row => row.hostID === hostID && row.bundleName === bundleName)) {
            throw Object.assign(new Error('Duplicate name'), { code: 'bundle_exists' });
          }
          const next = { name: name ?? current?.name ?? '', hostID, driveName: hostID, bundleName };
          if (operation === 'copy' || operation === 'create') {
            mockPrefixLibraries.push({ ...next, id: crypto.randomUUID(), image: true, connected: true,
              totalBytes: 128e9, freeBytes: 122e9 });
          } else if (current) Object.assign(current, next);
        }
      }
      return { ok: true, hosts, localFreeBytes: 176e9, prefixLibraries: clone(mockPrefixLibraries) };
    },
    async getExternalDrives(): Promise<ExternalDrivesResponse> {
      return {
        ok: true,
        drives: clone(mockExternalDrives),
        prefixLibraries: clone(mockPrefixLibraries),
        mounted_container_count: 3
      };
    },
    async attachPrefixLibrary(path) {
      if (!mockPrefixLibraries.some((library) => library.path === path)) {
        mockPrefixLibraries.push({
          id: crypto.randomUUID(),
          name: path.split('/').filter(Boolean).at(-1) ?? path,
          driveName: 'WorkSSD', hostID: 'WorkSSD', freeBytes: 64e9, path,
          connected: true,
        });
      }
      return { ok: true, prefixLibraries: clone(mockPrefixLibraries) };
    },
    async connectExternalDrive(request?: ConnectExternalDriveRequest): Promise<ExternalDrivesResponse> {
      const isPick = Boolean(request?.pickFolder ?? request?.pick_folder);
      const rawPath =
        (request?.hostPath ?? request?.host_path ?? '').trim() ||
        (isPick ? '/Volumes/GameVault' : '/Volumes/SamsungT7');
      const rawLetter = (request?.driveLetter ?? request?.drive_letter ?? '').trim();
      const normLetter = rawLetter
        ? `${rawLetter.replace(/:$/, '').toUpperCase()}:`
        : undefined;
      let existing = mockExternalDrives.find((d) => d.hostPath === rawPath);
      if (existing) {
        existing.connected = true;
        existing.mounted = true;
        existing.mountedContainerCount = 3;
        if (normLetter) existing.driveLetter = normLetter;
      } else {
        const usedLetters = new Set(mockExternalDrives.filter((d) => d.connected).map((d) => d.driveLetter));
        const nextLetter = normLetter ?? (['E:', 'F:', 'G:', 'H:'].find((l) => !usedLetters.has(l)) ?? 'E:');
        const name = request?.name?.trim() || rawPath.split('/').filter(Boolean).pop() || 'ExternalDrive';
        existing = {
          id: `ext-drive-${name.toLowerCase().replace(/[^a-z0-9]+/g, '-')}`,
          name,
          hostPath: rawPath,
          isCustomFolder: !/^\/Volumes\/[^/]+\/?$/.test(rawPath),
          driveLetter: nextLetter,
          connected: true,
          mounted: true,
          autoMount: true,
          totalBytes: 1_000_204_886_016,
          availableBytes: 642_118_426_624,
          mountedContainerCount: 3
        };
        mockExternalDrives.push(existing);
      }
      return {
        ok: true,
        connected_drive: clone(existing),
        drives: clone(mockExternalDrives),
        mounted_container_count: 3
      };
    },
    async disconnectExternalDrive(request: DisconnectExternalDriveRequest): Promise<ExternalDrivesResponse> {
      const targetId = request.id?.trim();
      const targetPath = (request.hostPath ?? request.host_path)?.trim();
      const targetLetter = (request.driveLetter ?? request.drive_letter)?.trim().replace(/:$/, '').toUpperCase();
      mockExternalDrives = mockExternalDrives.map((d) => {
        const letterMatch = targetLetter && d.driveLetter.replace(/:$/, '').toUpperCase() === targetLetter;
        if ((targetId || targetPath || targetLetter) && (!targetId || d.id === targetId) && (!targetPath || d.hostPath === targetPath) && (!targetLetter || letterMatch)) {
          return { ...d, connected: false, mountedContainerCount: 0 };
        }
        return d;
      }).filter(d => !d.isCustomFolder || d.connected);
      return {
        ok: true,
        disconnected: targetId || targetPath || targetLetter || 'drive',
        drives: clone(mockExternalDrives),
        mounted_container_count: 3
      };
    },
    async scanContainerGames(instance_id: string): Promise<ContainerScanGamesResponse> {
      const st = getOrInitContainerState(instance_id);
      if (!st.registrations.some((r) => r.id === 'epic-fortnite')) {
        st.registrations.push({
          id: 'epic-fortnite',
          label: 'Fortnite',
          path: 'C:/Program Files/Epic Games/Fortnite/FortniteGame/Binaries/Win64/FortniteClient-Win64-Shipping.exe',
          args: [],
          launch_override: {
            launch_uri: 'com.epicgames.launcher://apps/Fortnite?action=launch&silent=true',
            store_app_id: 'Fortnite'
          }
        });
      }
      if (!st.registrations.some((r) => r.id === 'steam-app-730')) {
        st.registrations.push({
          id: 'steam-app-730',
          label: 'Counter-Strike 2',
          path: 'C:/Program Files (x86)/Steam/steam.exe',
          args: ['-applaunch', '730'],
          launch_override: {
            graphics_backend: 'dxmt',
            launch_uri: 'steam://rungameid/730',
            store_app_id: '730'
          }
        });
      }
      return {
        ok: true,
        instance_id,
        discovered_count: 1,
        registrations: clone(st.registrations)
      };
    },
    async getContainerCommunityRecommendations(instance_id: string): Promise<ContainerCommunityRecommendationsResponse> {
      const st = getOrInitContainerState(instance_id);
      const recommendations: Record<string, CommunityRecommendation> = {};
      for (const reg of st.registrations) {
        const appid = reg.launch_override?.store_app_id ?? '';
        const rec = MOCK_COMMUNITY_RECOMMENDATIONS[appid];
        if (rec) recommendations[reg.id] = clone(rec);
      }
      return { ok: true, instance_id, source: clone(MOCK_COMMUNITY_SOURCE), recommendations };
    },
    async setContainerGameOverride(request: SetContainerGameOverrideRequest): Promise<BridgeActionResult> {
      const st = getOrInitContainerState(request.instance_id);
      const reg = st.registrations.find((r) => r.id === request.registration_id);
      if (reg) {
        // Like core: only the fields a request names change.
        const next = { ...(reg.launch_override ?? {}) };
        if ('graphics_backend' in request) next.graphics_backend = request.graphics_backend || undefined;
        if ('launch_uri' in request) next.launch_uri = request.launch_uri || undefined;
        if ('store_app_id' in request) next.store_app_id = request.store_app_id || undefined;
        if ('graphics_memory' in request) next.graphics_memory = request.graphics_memory || undefined;
        if ('prefer_direct_exe' in request) next.prefer_direct_exe = request.prefer_direct_exe;
        reg.launch_override = next;
        if (request.args) reg.args = request.args.map((a) => a.trim()).filter(Boolean);
      }
      return { ok: true, mode, message: `Updated game override for ${request.registration_id}` };
    },
    async launchContainerMetal(request: LaunchContainerMetalRequest): Promise<OpenAppResult> {
      checkOpening(request.instance_id);
      return record('open', request.instance_id);
    },
    async runContainerUtility(request: ContainerUtilityRequest): Promise<BridgeActionResult> {
      const normalizedUtility = request.utility.trim().toLowerCase();
      if (normalizedUtility === 'remove_program') {
        const st = getOrInitContainerState(request.instance_id);
        const instance = instanceFor(request.instance_id);
        const reg = st.registrations.find(r => r.id === request.registration_id);
        const guard = request.override_guard;
        const expected = guard?.expected;
        if (!reg || !guard || !instance || reg.id === st.primary_registration_id || reg.id !== guard.registration_id ||
            instance.created_at !== guard.created_at || instance.registrations_revision !== guard.registrations_revision ||
            (!guard.registrations_revision && (expected?.path !== reg.path || JSON.stringify(expected?.args) !== JSON.stringify(reg.args ?? []) ||
              JSON.stringify(expected?.launch_override) !== JSON.stringify(reg.launch_override ?? {})))) throw new Error('Registration changed.');
        st.registrations = st.registrations.filter(r => r !== reg);
        return { ok: true, mode, message: 'Removed from library.' };
      }
      if (/^(create|remove)_mac_shortcut:/.test(request.utility)) {
        const key = JSON.stringify([request.instance_id, request.utility.slice(request.utility.indexOf(':') + 1)]);
        if (request.utility.startsWith('remove_')) {
          const removed = shortcuts.delete(key);
          return { ok: true, mode, removed, message: removed ? 'Mac shortcut removed.' : 'No Mac shortcut found.' };
        }
        shortcuts.add(key);
        return { ok: true, mode, message: 'Mac shortcut created.' };
      }
      if (
        normalizedUtility === 'run_installer' ||
        normalizedUtility === 'add_program' ||
        normalizedUtility.startsWith('exe:') ||
        normalizedUtility.startsWith('url:')
      ) {
        checkOpening(request.instance_id, 'custom-exe-utility');
      } else {
        checkOpening(request.instance_id);
      }
      return { ok: true, mode, message: `Executed ${request.utility} for ${request.instance_id}` };
    },
    async inspectExe(exe_path: string): Promise<ExeInspectResponse> {
      const cleaned = exe_path.trim();
      const parts = cleaned.split('/').filter(Boolean);
      const exeName = parts[parts.length - 1] || 'App.exe';
      const folderName = parts.length > 1 ? parts[parts.length - 2] : 'Downloads';
      const folderPath = parts.length > 1 ? `/${parts.slice(0, -1).join('/')}` : '/Users/<redacted>/Downloads';
      const looksLikeInstaller = /setup|install|\.msi$/i.test(exeName);
      return {
        ok: true,
        is_directory: false,
        exe_path: cleaned,
        exe_name: exeName,
        folder_path: folderPath,
        folder_name: folderName,
        relative_exe_path: exeName,
        already_registered: false,
        looks_like_installer: looksLikeInstaller,
        is_loose_in_common_dir: folderName.toLowerCase() === 'downloads',
        architecture: 'x86_64',
        is_64bit: true,
        imported_graphics_dlls: ['gdi32.dll', 'user32.dll']
      };
    },
    async quickLaunchExe(request: ExeQuickLaunchRequest): Promise<OpenAppResult> {
      const targetName = request.display_name || request.exe_path.split('/').pop() || 'custom-exe';
      const instanceId = `quick-${targetName.toLowerCase().replace(/[^a-z0-9]+/g, '-')}.default`;
      checkOpening(instanceId, 'quick-run');
      return record('open', instanceId);
    },
    async getLiveDiagnosticLogs(request?: LiveDiagnosticLogsRequest): Promise<LiveDiagnosticLogsResponse> {
      const rawSource = (request?.source ?? 'all').toLowerCase();
      const tail = Math.min(Math.max(request?.tail ?? 200, 1), 1000);
      const mockEntries: LiveDiagnosticLogEntry[] = [
        {
          source: 'dxmt',
          file: 'steam.default/metal-launch.log',
          line: sanitizeDiagnosticText(
            '[DXMT] Metal device initialized: Apple M-series GPU (DirectX 11 -> Metal, prefix=/Users/alice/Library/Application Support/Exevery/instances/steam.default)'
          )
        },
        {
          source: 'fex',
          file: 'steam.default/fex.log',
          line: sanitizeDiagnosticText(
            '[wow64fex] FEX-Emu translation cache warm (TSO=relaxed, AVX=enabled, user=/Users/alice/Games)'
          )
        },
        {
          source: 'wine',
          file: 'steam.default/wine.log',
          line: sanitizeDiagnosticText(
            '[wine] wineboot --init completed (msync=1)'
          )
        },
        {
          source: 'shell',
          file: 'shell.log',
          line: sanitizeDiagnosticText(
            '[shell] Request sent (Authorization: Bearer secret_jwt_token)'
          )
        }
      ];
      const filtered =
        rawSource === 'all'
          ? mockEntries
          : mockEntries.filter((e) => e.source === rawSource);
      const sliced = filtered.slice(-tail);
      return {
        ok: true,
        source: rawSource,
        tail,
        sanitized: true,
        privacy_notice: '인증 토큰·개인 파일 경로는 자동 마스킹됩니다',
        entries: sliced,
        lines: sliced.map((e) => `[${e.source.toUpperCase()}] (${e.file}) ${e.line}`)
      };
    },
    async createSupportBundle(request: CreateSupportBundleRequest): Promise<CreateSupportBundleResponse> {
      const instanceId = request.instance_id?.trim();
      if (!instanceId || !/^[a-z0-9._-]+$/.test(instanceId) || instanceId === '..') {
        throw new Error('instance_id may only contain lowercase letters, numbers, dots, underscores and hyphens.');
      }
      return {
        ok: true,
        status: 'created',
        instance_id: instanceId,
        zip_path: `/Users/<redacted>/Downloads/Exevery-support-${instanceId}.zip`,
        zip_bytes: 184_320,
        files: 4,
        removed: { mac_user_name: 3, secret: 1 },
        removed_total: 4,
        within_limit: true,
        revealed: request.reveal_in_finder !== false,
      };
    },
    async exportDiagnosticsBundle(request?: ExportDiagnosticsBundleRequest): Promise<ExportDiagnosticsBundleResponse> {
      const targetId = request?.instance_id || 'active-session';
      const bundleDir = `/Users/<redacted>/Library/Application Support/Exevery/diagnostics/exevery-diagnostics-bundle-${targetId}`;
      const archivePath = `${bundleDir}.tar.gz`;
      const manifestPath = `${bundleDir}/BUNDLE_MANIFEST.txt`;
      const includedFiles = [
        'BUNDLE_MANIFEST.txt',
        'system-metadata.json',
        'session.json',
        'status.json',
        'metal-launch.log',
        'runner.log',
        'display.log'
      ];
      const excludedItems = [
        'Authorization Bearer tokens & X-Amz-Signature presigned URLs',
        '/Users/<username> -> /Users/<redacted>',
        'drive_c/users/*/Documents & Desktop personal files'
      ];
      return {
        ok: true,
        bundle_dir: bundleDir,
        archive_path: archivePath,
        manifest_path: manifestPath,
        manifest_summary: [
          'Exevery Sanitized Diagnostics Bundle Manifest',
          `session_id: ${targetId}`,
          'sanitized: true',
          'included_files: BUNDLE_MANIFEST.txt, system-metadata.json, session.json, status.json, metal-launch.log, runner.log, display.log',
          'strictly_excluded: tokens, presigned URLs, /Users/<username>, personal Documents/Desktop'
        ].join('\n'),
        included_files: includedFiles,
        excluded_items: excludedItems,
        sanitized: true,
        privacy_notice: '인증 토큰·개인 파일 경로는 자동 마스킹됩니다'
      };
    },
    async getOpenSourceNotices(): Promise<OpenSourceNoticesResponse> {
      return {
        ok: true,
        title: 'Open Source License Notices (THIRD_PARTY_NOTICES.md)',
        path: '/Applications/Exevery.app/Contents/Resources/THIRD_PARTY_NOTICES.md',
        markdown: [
          '# Third-Party Open Source License Notices',
          '',
          '- **FEX-Emu**: MIT License',
          '- **Wine**: GNU Lesser General Public License v2.1 or later (`LGPL-2.1+`)',
          '- **DXMT**: MIT / LGPL-2.1+',
          '- **DXVK**: Zlib License',
          '- **MoltenVK**: Apache License 2.0',
          '- **Rust Dependencies (`exevery-core`)**: MIT / Apache-2.0',
          '- **cnc-ddraw**: MIT License'
        ].join('\n')
      };
    },
    subscribeEvents(onEvent: EventListener): BridgeEventSubscription {
      listeners.add(onEvent);
      return {
        close() {
          listeners.delete(onEvent);
        }
      };
    }
  };
}

interface MockContainerRecord {
  locale?: string;
  font_override?: string;
  container_config: ContainerConfig;
  prefix_path_override?: string;
  registrations: ExecutableRegistration[];
  primary_registration_id?: string;
}

const mockContainerMap = new Map<string, MockContainerRecord>();

// Shaped like `exevery-core container community-recommendations` output for
// the pinned highball-db snapshot (trimmed provenance).
const MOCK_COMMUNITY_SOURCE = {
  name: 'highball-db',
  url: 'https://github.com/gauthierpiarrette/highball-db',
  commit: '037b550537c09bc448562a98e20320d5c9f92b18',
  license: 'CC0-1.0',
  anticheat_source: 'https://github.com/AreWeAntiCheatYet/AreWeAntiCheatYet',
  anticheat_license: 'MIT'
};

const MOCK_COMMUNITY_RECOMMENDATIONS: Record<string, CommunityRecommendation> = {
  '730': {
    steam_appid: '730',
    entry: {
      id: 'counter-strike-2',
      title: 'Counter-Strike 2',
      status: 'verified-local',
      provenance_kind: 'maintainer_verified',
      provenance: 'verified locally on Apple Silicon (M1 Pro), engine x64-sikarugir10.0_6-r2, macOS 26.6.2, Highball 0.9.3',
      last_verified: '2026-10-05',
      renderer: { upstream: 'dxmt', backend: 'dxmt', available: true },
      launch_args: [],
      dropped_settings: 1,
      known_issues: [
        {
          symptom: "Legacy CS:GO freezes at 'Initializing game data' during map load",
          cause: 'DXVK async shader compilation wedging the first big compile burst (issue #21)',
          fix: 'the dxvkconfig settings in this recipe (async off for csgo.exe)'
        }
      ]
    },
    anticheat: {
      names: ['VAC'],
      verdict: 'warning',
      note: 'VAC is userspace and runs under Wine; Counter-Strike 2 plays online under it here'
    }
  }
};

function getOrInitContainerState(instanceId: string, profileSlug?: string): MockContainerRecord {
  const existing = mockContainerMap.get(instanceId);
  if (existing) return existing;
  const slug = profileSlug || instanceId.split('.')[0] || 'general';
  const isMetalStore = storeSlugs.includes(slug);
  const record: MockContainerRecord = {
    container_config: {
      engine_backend: 'host-metal-v1',
      host_engine: 'arm64-fex',
      graphics_backend: isMetalStore ? 'dxmt' : 'auto',
      fex_avx: true,
      fex_tso_mode: 'relaxed',
      sync_mode: 'msync',
      game_mode: true,
      metal_hud: false,
      metalfx: true,
      low_latency_fullscreen: true,
      retina_mode: false,
      map_controllers: true,
      drive_mounts: []
    },
    registrations: [
      {
        id: 'primary',
        label: instanceId,
        path: 'C:/Program Files/App/app.exe',
        args: []
      }
    ],
    primary_registration_id: 'primary'
  };
  mockContainerMap.set(instanceId, record);
  return record;
}

/** The quota, kept for this session. */
let mockDiskQuotaBytes = 0;
let mockWindowsRuntimesEnabled = true;
let mockDotnetEnabled = true;
const mockDotnetInstalled = new Set<string>();
let mockWindowsRuntimeUserFiles: WindowsRuntimeUserFile[] = [];
const mockClaimedLauncherSchemes = new Set<string>();
const mockClaimedWebLinks = new Set<string>();
const mockWebLinks: Array<Omit<WebLinkRow, 'handled_by_exevery'>> = [];
const mockTrustedCertificates = new Set<string>();
const mockLauncherSchemes = launcherSettings.flatMap(({name,schemes}) =>
  schemes.map(scheme => [scheme, name] as const)
);

/** The shared folder, kept for this session. */
let mockShareDir = '';

function mockRuntimeMetrics(): RuntimeMetrics {
  // Placeholder numbers for one running app.
  return {
    schema_version: 1,
    captured_at_unix_seconds: Math.floor(Date.now() / 1000),
    data_dir: '/tmp/exevery-mock/data',
    settings: { disk_quota_bytes: 0 },
    disk: {
      total_bytes: 12 * 1024 * 1024 * 1024,
      windows_base_bytes: 1536 * 1024 * 1024,
      quota_bytes: 0,
      quota_ratio_permille: null,
      layers: [
        { label: 'instances', path: '/tmp/exevery-mock/data/instances', bytes: 4 * 1024 * 1024 * 1024, state: 'ready' },
        { label: 'envs', path: '/tmp/exevery-mock/data/envs', bytes: 1 * 1024 * 1024 * 1024, state: 'ready' },
        { label: 'runtimes', path: '/tmp/exevery-mock/runtimes', bytes: 6 * 1024 * 1024 * 1024, state: 'ready' },
        { label: 'share', path: '/tmp/exevery-mock/share', bytes: 768 * 1024 * 1024, state: 'ready' },
        { label: 'logs', path: '/tmp/exevery-mock/data/logs', bytes: 64 * 1024 * 1024, state: 'ready' }
      ],
      // Adds up to the instances layer above.
      instances: [
        { instance_id: 'steam.default', bytes: 2 * 1024 * 1024 * 1024,
          exclusive_bytes: 960 * 1024 * 1024, windows_files_bytes: 810 * 1024 * 1024,
          installer_bytes: 10 * 1024 * 1024,
          prefix_bytes: 1900 * 1024 * 1024, reclaimable_bytes: 2 * 1024 * 1024 * 1024, share_bytes: 0 },
        { instance_id: 'notes-editor.default', bytes: 1536 * 1024 * 1024,
          prefix_bytes: 1400 * 1024 * 1024, reclaimable_bytes: 1536 * 1024 * 1024 , share_bytes: 0 },
        { instance_id: 'text-viewer.default', bytes: 512 * 1024 * 1024,
          prefix_bytes: 480 * 1024 * 1024, reclaimable_bytes: 512 * 1024 * 1024 , share_bytes: 0 }
      ]
    },
    processes: {
      host_processes: [
        { pid: 4242, command: 'ExeveryMacShell', rss_bytes: 96 * 1024 * 1024, cpu_percent_x10: 18 },
        { pid: 4243, command: 'exevery-metal-runner', rss_bytes: 2048 * 1024 * 1024, cpu_percent_x10: 124 }
      ]
    },
    warnings: []
  };
}
