import { checkPanel } from './panelTarget';
import { targetFields } from '../community/recipeTarget';
import type { AppInstance } from '../bridge/types';
import { notify } from './notifications';
import { observer } from './observers';
import { gameHistory } from './gameHistory';
import { gameShelf } from './gameShelf';
import { reconcileLaunches } from './launchedGame';
import { friendlyErrorMessage } from '../runtime/errorCopy';
import { type AppState } from './state';
import {
  chooseBestInstanceForApp,
  customRawAppEntry,
  initSession,
  isVisibleCustomRawInstance,
} from './appModel';
import { refreshView } from './render';

/** Every poll runs `ps` and `du` in the shell, so it is infrequent. */
export const METRICS_POLL_INTERVAL_MS = 5_000;

/**
 * A polling tick that does nothing while the window is hidden: each one runs
 * exevery-core, which walks every app's folders. Visibility and focus handlers
 * sync at once when the window comes back. The Finder open-files poll is not
 * gated: it must work while the window is hidden.
 */
export function whenVisible(tick: () => void): () => void {
  return () => {
    if (typeof document !== 'undefined' && document.visibilityState === 'hidden') return;
    tick();
  };
}

export async function refreshEnvs(state: AppState): Promise<void> {
  try {
    const response = await state.bridge.getEnvs();
    state.envs = response.envs;
    state.envsError = undefined;
  } catch (error: unknown) {
    state.envsError = friendlyErrorMessage(error);
  }
}

export async function refreshLauncherCertificates(state: AppState): Promise<void> {
  if (!state.bridge.getLauncherCertificates) return;
  try {
    const info = await state.bridge.getLauncherCertificates();
    if (Array.isArray(info.certificates)) state.launcherCertificates = info;
  } catch {
    // Keep the last answer.
  }
}

export async function refreshWebLinks(state: AppState): Promise<void> {
  if (!state.bridge.getWebLinks) return;
  try {
    const info = await state.bridge.getWebLinks();
    if (Array.isArray(info.links)) state.webLinks = info;
  } catch {
    // Keep the last answer.
  }
}

export async function refreshLauncherLinks(state: AppState): Promise<void> {
  if (!state.bridge.getLauncherLinks) return;
  try {
    const info = await state.bridge.getLauncherLinks();
    if (Array.isArray(info.links)) state.launcherLinks = info;
  } catch {
    // Keep the last answer; a failed read must not hide the section's state.
  }
}


// ── External drives ──────────────────────────────────────────────────────────

// A lookup never opts a detached library back in. Coalesce reads, but
// serialize distinct requests to reconnect a single library.
const scans = new WeakMap<AppState, { libraryId?: string; done: Promise<void> }>();
export async function refreshExternalDrives(state: AppState, root?: HTMLElement, libraryId?: string): Promise<void> {
  let scan = scans.get(state);
  while (scan && libraryId && libraryId !== scan.libraryId) {
    await scan.done;
    scan = scans.get(state);
  }
  if (!scan) {
    const done = readExternalDrives(state, libraryId).finally(() => scans.delete(state));
    scan = { libraryId, done };
    scans.set(state, scan);
  }
  await scan.done;
  if (root) refreshView(root, state);
}

async function readExternalDrives(state: AppState, libraryId?: string): Promise<void> {
  if (!state.bridge.getExternalDrives) return;
  const drives = state.externalDrives;
  const libraries = state.prefixLibraries;
  if (libraryId && !libraries?.some(library => library.id === libraryId && !library.connected)) return;
  try {
    const res = await state.bridge.getExternalDrives(libraryId);
    if (!Array.isArray(res?.drives) || res.ok === false) throw new Error('Could not read or save the drive settings.');
    // A mutation may have supplied a newer snapshot while this read was pending.
    if (state.externalDrives === drives) {
      state.externalDrives = res.drives;
      state.storageHosts = res.storageHosts;
    }
    state.macStorage = res.macStorage;
    if (state.prefixLibraries === libraries && Array.isArray(res.prefixLibraries)) {
      state.prefixLibraries = res.prefixLibraries;
    }
    if (libraryId && !state.prefixLibraries?.some(library => library.id === libraryId && library.connected)) {
      notify('The disk image is unavailable. Reconnect the drive and refresh storage.', 'error', { destination: 'drives' });
    }
  } catch (err) {
    if (libraryId || state.externalDrivesModal?.open || (state.activePage === 'system' && state.settingsCategory === 'drives')) {
      notify(friendlyErrorMessage(err), 'error', { destination: 'refresh-drives' });
    }
  }
}

export async function refreshWindowsRuntimes(state: AppState): Promise<void> {
  if (!state.bridge.getWindowsRuntimes) return;
  try {
    const previous = state.windowsRuntimes;
    const info = await state.bridge.getWindowsRuntimes();
    if (!Array.isArray(info.packs) || typeof info.enabled !== 'boolean') throw new Error('invalid_windows_runtimes');
    if (state.windowsRuntimes === previous) state.windowsRuntimes = info;
    state.windowsRuntimesError = false;
  } catch {
    // Keep the last value; a failed read must not flip the checkbox.
    state.windowsRuntimesError = true;
  }
}

export async function refreshDotnet(state: AppState, instanceId?: string): Promise<void> {
  if (!state.bridge.getDotnet) return;
  try {
    const info = await state.bridge.getDotnet(instanceId);
    if (instanceId) state.dotnetByInstance = { ...(state.dotnetByInstance ?? {}), [instanceId]: info };
    else state.dotnet = info;
  } catch {
    // Keep the last value.
  }
}

const latestShareDir = new WeakMap<AppState, symbol>();
export async function refreshShareDir(state: AppState): Promise<void> {
  const ticket = Symbol();
  latestShareDir.set(state, ticket);
  state.shareDirLoaded = true;
  if (!state.bridge.getShareDir) {
    state.shareDir = undefined;
    state.shareDirError = 'This bridge does not report the shared folder.';
    return;
  }
  try {
    const result = await state.bridge.getShareDir();
    if (latestShareDir.get(state) !== ticket) return;
    state.shareDir = result;
    state.shareDirError = undefined;
  } catch (error: unknown) {
    if (latestShareDir.get(state) !== ticket) return;
    state.shareDir = undefined;
    state.shareDirError = friendlyErrorMessage(error);
  }
}

/**
 * Re-reads the resource metrics into state; a failure goes to
 * `runtimeMetricsError`. For the background poll, and after a write that
 * changes what the metrics report.
 */
const latestRuntimeMetrics = new WeakMap<AppState, symbol>();
export async function refreshRuntimeMetrics(state: AppState): Promise<void> {
  const ticket = Symbol();
  latestRuntimeMetrics.set(state, ticket);
  try {
    const result = await state.bridge.getRuntimeMetrics();
    if (latestRuntimeMetrics.get(state) !== ticket) return;
    state.runtimeMetrics = result;
    state.runtimeMetricsError = undefined;
  } catch (error: unknown) {
    if (latestRuntimeMetrics.get(state) !== ticket) return;
    state.runtimeMetricsError = error instanceof Error ? error.message : String(error);
  }
}

export async function refreshStorageVolumes(state: AppState): Promise<void> {
  if (state.storageVolumesLoading) return;
  state.storageVolumesLoading = true;
  state.storageVolumesError = false;
  try {
    const result = await state.bridge.getStorageVolumes?.();
    state.storageVolumes = result?.volumes;
    state.storageVolumesError = !result?.volumes.length;
  } catch {
    state.storageVolumes = undefined;
    state.storageVolumesError = true;
  } finally {
    state.storageVolumesLoading = false;
  }
}

export async function refreshStorageImageMaintenance(state: AppState): Promise<void> {
  try {
    state.storageImageMaintenance = await state.bridge.getStorageImageMaintenance?.();
  } catch {
    state.storageImageMaintenance = undefined;
  }
}

export async function refreshStorageLocations(state: AppState, refresh = false): Promise<void> {
  if (state.storageLocationsLoading || state.storageImageAction) return;
  state.storageLocationsLoading = true;
  state.storageLocationsError = false;
  try {
    const [result] = await Promise.all([
      state.bridge.getStorageLocations?.(refresh),
      refreshStorageImageMaintenance(state),
    ]);
    state.storageLocations = result?.locations;
    state.storageLocationsError = !result;
  } catch {
    state.storageLocations = undefined;
    state.storageLocationsError = true;
  } finally {
    state.storageLocationsLoading = false;
  }
}

// A sheet must not follow a reused registration id, even when the title is identical.
function sheetTarget(instance: AppInstance, id?: string) {
  const reg = instance.registrations?.find(r => r.id === (id ?? instance.primary_registration_id ?? 'main'));
  return JSON.stringify([instance.instance_id, instance.env_id, instance.created_at ?? instance.installed_at,
    reg ? targetFields({ instance, reg }) : instance.relative_executable_path]);
}

export async function refreshStateFromBridge(state: AppState): Promise<void> {
  // A launcher certificate the user agreed to trust on its install form,
  // trusted as soon as the launcher has made it (no request while none waits).
  if (!state.launcherCertificates) await refreshLauncherCertificates(state);
  void import('./launcherTrust').then((m) => m.trustConsentedLauncherCertificates(state));
  const instances = await state.bridge.getInstances();
  observer().polled(state, instances.instances);
  reconcileLaunches(instances.instances, state.entries.map(entry => entry.instance));
  gameShelf(state).observe(instances.instances);
  gameHistory(state).observe(instances.instances);
  for (const instance of instances.instances) {
    if (!isVisibleCustomRawInstance(instance)) continue;
    const slug = `raw-onboarding:${instance.instance_id}`;
    if (!state.entries.some((entry) => entry.app.slug === slug)) {
      state.entries.splice(Math.max(0, state.entries.length - 1), 0, {
        app: customRawAppEntry(instance),
        instance,
        session: initSession(instance.instance_id, instance),
        actionFeedback: undefined,
      });
    }
  }
  const vanishedCustomSlugs = new Set<string>();
  for (const entry of state.entries) {
    const previous = entry.instance;
    const next = chooseBestInstanceForApp(entry.app, instances.instances);
    if (previous && state.libraryDetailOpen && state.selectedSlug === entry.app.slug &&
        (!next || sheetTarget(previous, state.selectedRegId) !== sheetTarget(next, state.selectedRegId))) {
      state.libraryDetailOpen = false;
      state.selectedRegId = undefined;
      state.sheetTargetChanged = true;
      notify('The selected app changed. Reopen its settings.', 'warning');
    }
    entry.instance = next;
    if (!next) {
      // A custom install has no catalog entry to install again from, so its card
      // goes with its instance. A card that never had one (the install wizard has
      // not filled it yet) stays.
      if (previous && entry.app.slug.startsWith('raw-onboarding:')) {
        vanishedCustomSlugs.add(entry.app.slug);
        continue;
      }
      entry.session = initSession(previous?.instance_id ?? `${entry.app.slug}.default`);
      continue;
    }
    entry.session = initSession(next.instance_id, next);
  }
  if (vanishedCustomSlugs.size > 0) {
    state.entries = state.entries.filter((entry) => !vanishedCustomSlugs.has(entry.app.slug));
    if (state.selectedSlug && vanishedCustomSlugs.has(state.selectedSlug)) {
      state.selectedSlug = state.entries[0]?.app.slug ?? null;
      state.selectedRegId = undefined;
    }
  }
  checkPanel(state);
}
