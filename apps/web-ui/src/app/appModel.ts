import summaries from './launcherSummaries.json';
import STORE_LAUNCHER_SLUGS from './storeSlugs.json';
import { getLocale, lookupExactPhrase, t, trText } from '../i18n';
import { LAUNCHER_CATALOG } from './launcherCatalog';
import type {
  AppInstance,
  CatalogApp,
  GraphicsBackendType,
} from '../bridge/types';
import { type LibraryOpenSessionState } from '../runtime/openSessionState';
import { runtimeOpeningProgress } from '../runtime/runtimeStatusFormatting';
import { type AppEntry, type AppState } from './state';
import { productSessionError } from './uiKit';

// The core also verifies volume identity and ownership before accessing snapshots.
export function supportsSnapshots(path?: string): boolean {
  return !path || /\/(?:prefix-libraries\/[^/]+\/library|Exevery Prefixes)\/[^/]+\/?$/.test(path);
}

const catalogSummaries = new Map<string, {name:string; text:Record<string,string>}>(Object.entries(summaries));
export const METAL_STORE_SLUGS = new Set<string>(STORE_LAUNCHER_SLUGS);
const GAME_LAUNCHER_SLUGS = new Set<string>(STORE_LAUNCHER_SLUGS);

function matchesLauncher(slugs: readonly string[], raw?: string): boolean {
  if (!raw) return false;
  const trimmed = raw.trim().toLowerCase();
  if (!trimmed) return false;
  return slugs.some((slug) => trimmed === slug || trimmed.startsWith(`${slug}.`));
}

function matchesLauncherTarget(slugs: readonly string[], slug?: string, instance?: AppInstance): boolean {
  return (
    matchesLauncher(slugs, slug) ||
    matchesLauncher(slugs, instance?.profile_slug) ||
    matchesLauncher(slugs, instance?.instance_id)
  );
}

/** A store launcher (Steam, Battle.net, Epic, GOG GALAXY, EA app, Ubisoft Connect). */
export function isStoreLauncherTarget(slug?: string, instance?: AppInstance): boolean {
  return matchesLauncherTarget(STORE_LAUNCHER_SLUGS, slug, instance);
}

// Only game launchers get a kind of their own; every other Windows program is
// a Windows app, whatever its age or bitness.
type AppArchetype = 'game-launcher' | 'general-app';

export function resolveAppArchetype(app: CatalogApp, instance?: AppInstance): AppArchetype {
  if (
    instance?.container_config?.game_launcher ||
    GAME_LAUNCHER_SLUGS.has(app.slug) ||
    (instance?.profile_slug && GAME_LAUNCHER_SLUGS.has(instance.profile_slug))
  ) {
    return 'game-launcher';
  }
  return 'general-app';
}

export function archetypeLabel(arch: AppArchetype): string {
  const a = t().archetypes;
  switch (arch) {
    case 'game-launcher':
      return a.gameLauncher;
    case 'general-app':
      return a.generalApp;
  }
}

export function localizedAppName(app: CatalogApp, instance?: AppInstance): string {
  return instance?.app_name_override ?? catalogSummaries.get(app.slug)?.name ?? app.name;
}

export function environmentName(app: CatalogApp, instance?: AppInstance): string {
  if (instance?.environment_name != null) return instance.environment_name;
  const name = localizedAppName(app);
  // Older records hold the launcher's default name in the language it was installed in.
  // Some views skip DOM translation to keep custom names.
  if (instance?.container_config?.game_launcher) {
    const phrase = lookupExactPhrase(name);
    if (phrase && LAUNCHER_CATALOG.some(item => item.name === phrase.ko || item.name === phrase.en)) {
      return phrase[getLocale()];
    }
  }
  return name;
}

export function localizedAppSummary(app: CatalogApp): string {
  return catalogSummaries.get(app.slug)?.text[getLocale()] ?? trText(app.summary ?? '');
}

/**
 * The renderers the engine ships. A saved value it has none of (D3DMetal,
 * DXVK, D9VK) reads as the automatic choice.
 */
export const OFFERED_GRAPHICS_BACKENDS: readonly GraphicsBackendType[] = ['auto', 'dxmt', 'wined3d'];

/** A saved renderer as the lists show it: one the engine has none of is the automatic choice. */
export function offeredGraphicsBackend(g?: GraphicsBackendType | null): GraphicsBackendType {
  return g && OFFERED_GRAPHICS_BACKENDS.includes(g) ? g : 'auto';
}

/**
 * Automatic already draws Direct3D 10 to 12 with DXMT, so naming DXMT is a
 * choice only against WineD3D for the whole app. A saved one is still shown.
 */
export function offersDxmt(saved?: GraphicsBackendType | null, inherited?: GraphicsBackendType | null): boolean {
  return saved === 'dxmt' || inherited === 'wined3d';
}

export function prettyGraphicsBackend(g?: GraphicsBackendType): string {
  switch (offeredGraphicsBackend(g)) {
    case 'dxmt': return 'DXMT';
    case 'wined3d': return 'WineD3D';
    case 'auto':
    default:
      return trText('자동', getLocale());
  }
}

export function customRawAppEntry(instance: AppInstance): CatalogApp {
  return {
    slug: `raw-onboarding:${instance.instance_id}`,
    name: instance.display_name || instance.instance_id,
    summary: 'Local custom install with a user-selected launch target.',
    support_level: 'experimental',
    risk_level: 'experimental',
    runtime_policy: { mode: 'shared', group: 'custom' },
    launchable: true,
    installer_source: 'user_supplied',
  };
}

export function isVisibleCustomRawInstance(instance: AppInstance): boolean {
  return instance.profile_slug === 'raw-onboarding' || instance.profile_slug === 'windows-environment';
}

function appMatchesInstance(app: CatalogApp, instance: AppInstance): boolean {
  if (app.slug.startsWith('raw-onboarding:')) {
    return app.slug === `raw-onboarding:${instance.instance_id}`;
  }
  return instance.profile_slug === app.slug;
}

export function isWaitingForRegistration(inst?: AppInstance): boolean {
  return (inst?.onboarding_state ?? inst?.status) === 'waiting_for_registration';
}

/**
 * An install drives Wine in the app's own prefix, so anything inferred from
 * process activity reads as "running" mid-install. Installing is its own
 * state and is checked first, wherever running is decided.
 */
function isInstallingInstance(inst: AppInstance | undefined): boolean {
  if (!inst) return false;
  if (isWaitingForRegistration(inst)) return false;
  return Boolean(inst.install_phase) || inst.status === 'installing' || (inst.onboarding_state ?? '').startsWith('install_running');
}

export function unfinishedInstallLabel(inst: AppInstance): string | undefined {
  if (isWaitingForRegistration(inst)) return 'Continue setup';
  if (isInstallingInstance(inst)) return 'Installing…';
  if (inst.status === 'install_failed' || inst.status === 'install_cleanup_unresolved') return 'Install failed';
  if (inst.status === 'cancelled') return 'Installation cancelled.';
  return undefined;
}

export function isInstallingEntry(entry: AppEntry): boolean {
  return isInstallingInstance(entry.instance);
}

/**
 * An install this page started is still running. The core writes the
 * instance record at the start of an install, so for most of it the record
 * alone reads as installed; the stage the bridge reports is the truth.
 */
export function isInstallInProgress(entry: AppEntry): boolean {
  return entry.installStage !== undefined || isInstallingInstance(entry.instance);
}

/** Whether an app belongs on the library shelf: installed, busy, or the one open in the detail pane. */
export function isOnLibraryShelf(state: AppState, entry: AppEntry): boolean {
  if (entry.instance?.profile_slug === 'windows-environment' && !entry.instance.registrations?.length) return false;
  if (entry.instance) return true;
  if (isInstallInProgress(entry)) return true;
  if (entry.session.phase !== 'idle' && entry.session.phase !== 'stopped') return true;
  return !!state.libraryDetailOpen && state.selectedSlug === entry.app.slug && !state.selectedRegId;
}

/** Profile entries offered in the launcher catalog. */
export function catalogTemplateEntries(state: AppState): AppEntry[] {
  return state.entries.filter(
    (e) => e.app.slug !== 'raw-onboarding' && !e.app.slug.startsWith('raw-onboarding:')
  );
}

export function isRunningEntry(entry: AppEntry): boolean {
  if (!entry.instance || unfinishedInstallLabel(entry.instance)) return false;
  if (isInstallingEntry(entry)) return false;
  if (entry.instance.status === 'running') return true;
  const phase = entry.session.phase;
  return phase === 'opening' || phase === 'ready';
}

// Removing a library tile must never remove a launcher or a sibling program.
export function isStandaloneApp(entry: AppEntry): boolean {
  const inst = entry.instance;
  return inst?.profile_slug === 'raw-onboarding' && resolveAppArchetype(entry.app, inst) === 'general-app'
    && inst.registrations?.length === 1 && inst.registrations[0].id === inst.primary_registration_id;
}

export function environmentInUse(state: AppState, entry: AppEntry): boolean {
  const inst = entry.instance;
  return !!state.driveDeleting || isInstallInProgress(entry) || isRunningEntry(entry) ||
    !!inst?.active_session_id || !!inst?.launch_phase ||
    !!(inst && (state.dotnetInstalling === inst.instance_id || state.snapshots?.[inst.instance_id]?.busy));
}

export function phaseClass(s: LibraryOpenSessionState): string {
  if (s.phase === 'ready') return 'is-running';
  if (s.phase === 'opening') return 'is-starting';
  if (s.error) return 'is-error';
  return '';
}

export function stateLabel(s: LibraryOpenSessionState): string {
  switch (s.phase) {
    case 'idle': return 'Available';
    case 'stopped': return 'Stopped';
    case 'opening': return 'Starting…';
    case 'ready': return 'Running';
    case 'failed': return 'Failed';
    case 'stale': return 'Unresponsive';
    default: return 'Unknown';
  }
}

export function subLabel(s: LibraryOpenSessionState): string {
  if (s.error) return productSessionError(s.error);
  if (s.phase === 'ready') return 'Display is ready.';
  // A raw core marker (EXEVERY_…) is machine vocabulary, never a progress line.
  if (s.phase === 'opening') {
    const marker = s.message?.trim();
    const isRawMarker = !marker || /^EXEVERY_[A-Z0-9_]+$/.test(marker);
    return isRawMarker ? runtimeOpeningProgress(s).label : marker;
  }
  if (s.phase === 'idle' || s.phase === 'stopped') return 'No active session yet.';
  if (s.phase === 'stale') return 'This app was installed with an older runtime. Reinstall required.';
  if (s.phase === 'failed') return 'Open failed. Repair or reinstall this app.';
  return '';
}

/** Launched but with no window on screen yet; reads as starting, not running. */
export function pendingLaunchPhase(inst: AppInstance | undefined): AppInstance['launch_phase'] {
  if (inst?.launch_phase === 'updating_environment') return inst.launch_phase;
  if (!inst || isInstallingInstance(inst)) return undefined;
  return inst.launch_phase;
}

export function dotCls(s: LibraryOpenSessionState, inst: AppInstance | undefined, installing = false): string {
  if (!inst) return '';
  if (inst.status === 'install_failed') return 'is-error';
  if (installing || isInstallingInstance(inst)) return 'is-starting';
  if (pendingLaunchPhase(inst)) return 'is-starting';
  if (s.phase === 'ready') return 'is-running';
  if (s.phase === 'failed' || s.phase === 'stale') return 'is-error';
  if (s.phase === 'opening') return 'is-starting';
  return 'is-installed';
}

export function listStatus(s: LibraryOpenSessionState, inst: AppInstance | undefined, installing = false): string {
  if (!inst) return 'Not installed';
  if (inst.launch_phase === 'updating_environment') return 'Updating Windows environment…';
  const installStatus = unfinishedInstallLabel(inst);
  if (installStatus) return installStatus;
  if (installing) return 'Installing…';
  if (pendingLaunchPhase(inst)) return 'Starting…';
  if (s.phase === 'ready') return 'Running';
  if (s.phase === 'opening') return 'Starting…';
  // Otherwise a failed open would read as "Installed".
  if (s.phase === 'failed') return 'Open failed';
  if (s.phase === 'stale') return 'Needs reinstall';
  return 'Installed';
}

export function instanceBadgeLabel(inst: AppInstance | undefined, installing = false): string {
  if (!inst) return '';
  return unfinishedInstallLabel(inst) ?? (installing ? 'Installing…' : 'Installed');
}

export function initSession(instanceId: string, inst?: AppInstance): LibraryOpenSessionState {
  const active = inst?.active_session_id;
  if (active?.startsWith('host-metal:') || inst?.status === 'running') {
    const sessionKey = active?.startsWith('host-metal:') ? active : `host-metal:${instanceId}`;
    const activeLabel = inst?.active_registration_label?.trim();
    return {
      phase: 'ready',
      instanceId,
      sessionId: sessionKey,
      sessionFile: sessionKey,
      message: activeLabel ? `${activeLabel} 실행 중` : '실행 중'
    };
  }
  return { phase: 'idle', instanceId };
}

function instanceUpdatedAtScore(instance: AppInstance): number {
  const raw = instance.installed_at ?? '';
  const parsed = Date.parse(raw);
  return Number.isNaN(parsed) ? 0 : parsed / 1_000_000_000;
}

function instanceSelectionScore(instance: AppInstance): number {
  let score = 0;
  if (instance.active_session_id) score += 5_000;
  switch (instance.status) {
    case 'running': score += 4_000; break;
    case 'installed':
    case 'stopped': score += 3_000; break;
    case 'installing': score += 1_500; break;
    case 'install_failed': score -= 1_000; break;
  }
  if (isRuntimeReady(instance)) score += 100;
  else score -= 100;
  if (instance.instance_id.endsWith('.default')) score += 10;
  return score + instanceUpdatedAtScore(instance);
}

export function chooseBestInstanceForApp(
  app: CatalogApp,
  instances: AppInstance[]
): AppInstance | undefined {
  return instances
    .filter((instance) => appMatchesInstance(app, instance))
    .sort((a, b) => instanceSelectionScore(b) - instanceSelectionScore(a))[0];
}

export function isRuntimeReady(instance: AppInstance): boolean {
  return instance.runtime_ready !== false;
}

/** Why Open is unavailable right now, in words the user can act on; null when it is available. */
export function openBlockedReason(entry: AppEntry): string | null {
  if (entry.instance && !isRuntimeReady(entry.instance)) {
    return 'Install the Windows runtime in the library first.';
  }
  if (!entry.app.launchable) return 'This app has no program to open yet.';
  return null;
}
