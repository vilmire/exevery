import { deferredProfile } from './launcherPolicy';
import { reviewOperation, type ReviewSource } from './operationReview';
import { lifecycleGuard, lifecycleKey } from './lifecycleGuard';
import { observer } from './observers';
import { access } from './access';
import { chooseDisplay } from './displays';
import { gameKey } from './gameShelf';
import { forgetGameData, gameHistory } from './gameHistory';
import { t, trText } from '../i18n';
import type { ContainerLastExit, ContainerLastExitVerdict, OpenAppResult } from '../bridge/types';
import { withLibrarySessionError } from '../runtime/openSessionState';
import { type AppEntry, type AppState } from './state';
import { actionFailedMessage, formatBytes, setFeedback, showToast } from './uiKit';
import {
  chooseBestInstanceForApp,
  initSession,
  isStoreLauncherTarget,
  isRuntimeReady,
  localizedAppName,
  resolveAppArchetype,
} from './appModel';
import {
  refreshRuntimeMetrics,
  refreshStateFromBridge,
} from './sync';
import { deleteConfirmMessage, reclaimableBytes } from './systemPage';
import { render } from './render';
import { notify } from './notifications';
import { noteGameStart } from './playTips';
import { isLauncherRegistration, launchedGame, launchIntentFor, launchStage, recordLaunchIntent, trackLaunch } from './launchedGame';

const UNEXPECTED_EXIT_COPY: Partial<Record<ContainerLastExitVerdict, string>> = {
  crashed: 'closed unexpectedly.',
  exited_quickly: 'closed right after it started.',
  failed_to_start: 'could not start.'
};

const MEMORY_GUARD_COPY = 'was closed because the Mac was about to run out of memory.';
const MEMORY_GUARD_ADVICE = 'Lower its graphics settings or close other apps, then start it again.';
/** Guard stops already shown, as `instance:at_unix`, so each is said once. */
const reportedMemoryGuardStops = new Set<string>();
/** A stop from before this window opened is an old log, not news. */
const memoryGuardWatchStart = Date.now() / 1000;

/**
 * The runner stops an app's largest process when the Mac is about to run out
 * of memory, while its launcher may keep running. Says so on the app's panel
 * and in the notices, once per stop. True when a message was set.
 */
function reportMemoryGuardStop(entry: AppEntry, exit: ContainerLastExit): boolean {
  const stop = exit.memory_guard;
  const instanceId = entry.instance?.instance_id;
  if (!stop || !instanceId || stop.at_unix < memoryGuardWatchStart) return false;
  const key = `${instanceId}:${stop.at_unix}`;
  if (reportedMemoryGuardStops.has(key)) return false;
  reportedMemoryGuardStops.add(key);
  const name = localizedAppName(entry.app, entry.instance);
  const message = `${name} (${stop.process_name}): ${trText(MEMORY_GUARD_COPY)} ${trText(MEMORY_GUARD_ADVICE)}`;
  entry.actionFeedback = { message, cls: 'is-error', registrationId: exit.registration_id ?? undefined };
  notify(message, 'error');
  return true;
}

/**
 * Asks about each running app's memory-guard stops. True when one was new.
 */
export async function reportMemoryGuardStops(state: AppState, instanceIds: string[]): Promise<boolean> {
  if (!state.bridge.getContainerLastExit) return false;
  let reported = false;
  for (const instanceId of instanceIds) {
    const entry = state.entries.find((e) => e.instance?.instance_id === instanceId);
    if (!entry) continue;
    try {
      reported = reportMemoryGuardStop(entry, await state.bridge.getContainerLastExit(instanceId)) || reported;
    } catch {
      // A transient bridge error: the next round asks again.
    }
  }
  return reported;
}

/**
 * Says on the app's panel, with the log, that it crashed, exited right after
 * starting or never got going. A stop the user asked for and a normal quit say
 * nothing. True when a message was set.
 */
export async function reportUnexpectedExit(state: AppState, instanceId: string): Promise<boolean> {
  if (!state.bridge.getContainerLastExit) return false;
  const entry = state.entries.find((e) => e.instance?.instance_id === instanceId);
  if (!entry) return false;
  let exit: ContainerLastExit;
  try {
    exit = await state.bridge.getContainerLastExit(instanceId);
  } catch {
    return false;
  }
  // The guard stopped the app's own process: that says more than "closed".
  if (reportMemoryGuardStop(entry, exit)) return true;
  if (exit.instance_id===instanceId) observer().exited(state, exit);
  const copy = exit.verdict ? UNEXPECTED_EXIT_COPY[exit.verdict] : undefined;
  // Only a session that just ended; never an old log read after a restart.
  const recent = typeof exit.ended_at_unix === 'number' && Date.now() / 1000 - exit.ended_at_unix < 120;
  if (!copy || !recent) return false;
  const reg = entry.instance?.registrations?.find((r) => r.id === exit.registration_id);
  const name = reg?.label || localizedAppName(entry.app, entry.instance);
  const parts = [`${name}: ${trText(copy)}`, trText('If it keeps happening, create a support report from Help.')];
  if (exit.log_path) parts.push(`${t().failure.logLabel}: ${exit.log_path}`);
  entry.actionFeedback = { message: parts.join(' '), cls: 'is-error', registrationId: exit.registration_id ?? undefined };
  return true;
}

export async function doCleanup(state: AppState, entry: AppEntry, btn: HTMLButtonElement, fb: HTMLElement): Promise<void> {
  if (!entry.instance) return;
  btn.disabled = true;
  btn.textContent = 'Cleaning…';
  setFeedback(fb, 'Cleanup started…');
  try {
    await state.bridge.cleanupApp({ instance_id: entry.instance.instance_id });
    setFeedback(fb, 'Cleanup completed.', 'is-success');
  } catch (error) {
    setFeedback(fb, actionFailedMessage('Cleanup', error), 'is-error');
  } finally {
    btn.disabled = false;
    btn.textContent = 'Cleanup';
  }
}

export async function doUninstall(state: AppState, entry: AppEntry, root: HTMLElement, source: ReviewSource, fb?: HTMLElement): Promise<void> {
  if (!entry.instance) return;
  const instance = entry.instance;
  const instanceId = instance.instance_id;
  const warning = deleteConfirmMessage(state, instanceId, instance.environment_name || instance.display_name || instanceId);
  if (!await reviewOperation(state, source, instanceId, t().confirm.deleteCompletely, warning)) return;
  const btn = source instanceof HTMLButtonElement ? source : source.button;
  btn.disabled = true;
  if (fb) btn.textContent = 'Uninstalling…';
  entry.actionFeedback = { message: 'Uninstall started…', cls: '' };
  if (fb) setFeedback(fb, entry.actionFeedback.message);
  const estimatedRemovedBytes = reclaimableBytes(state, instanceId);
  try {
    state.driveDeleting = instanceId;
    await state.bridge.uninstallApp({ instance_id: instanceId, ...lifecycleGuard(instance, false) });
    void refreshRuntimeMetrics(state);
    const instances = await state.bridge.getInstances();
    const stillInstalled = instances.instances.find((instance) => instance.instance_id === instanceId);
    if (stillInstalled) {
      entry.instance = stillInstalled;
      entry.session = initSession(stillInstalled.instance_id, stillInstalled);
      entry.actionFeedback = {
        message: 'Uninstall completed, but the app still appears installed. Refresh and try again.',
        cls: 'is-error'
      };
      if (!fb) showToast(entry.actionFeedback.message, 'error');
    } else {
      forgetGameData(state, instanceId);
      entry.instance = undefined;
      entry.session = initSession(instanceId);
      // A finished delete is news, not a state of the page: it goes in a toast.
      entry.actionFeedback = undefined;
      showToast(
        estimatedRemovedBytes !== undefined
          ? t().confirm.deletedFreed(formatBytes(estimatedRemovedBytes))
          : 'Uninstall completed. The app is available to install again.'
      );
      // A custom install cannot be installed again from its card, so the card
      // goes with it rather than lingering until the next poll.
      if (entry.app.slug.startsWith('raw-onboarding:')) {
        state.entries = state.entries.filter((e) => e !== entry);
        if (state.selectedSlug === entry.app.slug) {
          state.selectedSlug = state.entries[0]?.app.slug ?? null;
          state.selectedRegId = undefined;
          state.libraryDetailOpen = false;
        }
      }
    }
    state.driveDeleting = undefined;
    render(root, state);
  } catch (error) {
    entry.actionFeedback = { message: actionFailedMessage('Uninstall', error), cls: 'is-error' };
    btn.disabled = false;
    if (fb) {
      btn.textContent = trText('Uninstall');
      setFeedback(fb, entry.actionFeedback.message, entry.actionFeedback.cls);
    } else showToast(entry.actionFeedback.message, 'error');
  } finally {
    state.driveDeleting = undefined;
  }
}

export async function doRepair(state: AppState, entry: AppEntry, btn: HTMLButtonElement, fb: HTMLElement): Promise<void> {
  if (!entry.instance) return;
  btn.disabled = true;
  btn.textContent = 'Repairing…';
  setFeedback(fb, 'Repair started…');
  try {
    await state.bridge.repairApp({ instance_id: entry.instance.instance_id });
    setFeedback(fb, 'Repair completed.', 'is-success');
  } catch (error) {
    setFeedback(fb, actionFailedMessage('Repair', error), 'is-error');
  } finally {
    btn.disabled = false;
    btn.textContent = 'Repair';
  }
}

export async function doReinstall(state: AppState, entry: AppEntry, root: HTMLElement, btn: HTMLButtonElement, fb: HTMLElement): Promise<void> {
  if (!entry.instance) return;
  const instanceId = entry.instance.instance_id;
  btn.disabled = true;
  btn.textContent = 'Reinstalling…';
  entry.actionFeedback = { message: 'Reinstall started…', cls: '' };
  setFeedback(fb, entry.actionFeedback.message);
  try {
    await state.bridge.reinstallApp({ instance_id: instanceId });
    await refreshEntryInstance(state, entry, instanceId);
    entry.actionFeedback = {
      message: 'Reinstall completed. Open is available when runtime files are ready.',
      cls: 'is-success'
    };
    render(root, state);
  } catch (error) {
    entry.actionFeedback = { message: actionFailedMessage('Reinstall', error), cls: 'is-error' };
    btn.disabled = false;
    btn.textContent = entry.instance && isRuntimeReady(entry.instance) ? 'Reinstall' : 'Reinstall required';
    setFeedback(fb, entry.actionFeedback.message, entry.actionFeedback.cls);
  }
}

export async function refreshEntryInstance(state: AppState, entry: AppEntry, fallbackInstanceId: string): Promise<void> {
  const instances = await state.bridge.getInstances();
  const refreshed = instances.instances.find((instance) => instance.instance_id === fallbackInstanceId)
    ?? chooseBestInstanceForApp(entry.app, instances.instances);
  if (refreshed) {
    entry.instance = refreshed;
    entry.session = initSession(refreshed.instance_id, refreshed);
  }
}

export async function doOpen(state: AppState, entry: AppEntry, root: HTMLElement, btn: HTMLButtonElement, accepted?: () => void): Promise<void> {
  if (!entry.instance) return;
  const reviewed = lifecycleKey(entry.instance, false);
  const guard = lifecycleGuard(entry.instance, false);
  const instanceId = entry.instance.instance_id;
  const what = { slug: entry.app.slug, instance: entry.instance };
  btn.disabled = true;
  try {
    await access().ready(state, what);
  } catch (error) {
    notify(actionFailedMessage('Launch executable', error, { showLogPath: false }), 'error');
    return;
  } finally {
    btn.disabled = false;
  }
  if (access().refusal(state, root, what)) return;
  if (!await chooseDisplay(state, root, instanceId, entry.instance.primary_registration_id ?? undefined) || !entry.instance) return;
  if (lifecycleKey(entry.instance, false) !== reviewed) return;
  if (resolveAppArchetype(entry.app, entry.instance) !== 'game-launcher') noteGameStart(state, 'app');
  btn.disabled = true;
  btn.textContent = 'Opening…';
  entry.progressStartedAtMs = Date.now();
  entry.session = {
    ...entry.session,
    phase: 'opening',
    instanceId,
    // The previous session's identity must not survive into this open; the
    // new one is set when the open returns.
    sessionId: undefined,
    sessionFile: undefined,
    error: undefined,
    message: 'Preparing Windows environment…'
  };
  render(root, state);

  const history = gameHistory(state);
  const primary = entry.instance.primary_registration_id ?? 'main';
  state.launchFailure = undefined;
  const target = lifecycleKey(entry.instance,false,primary);
  const track = !isStoreLauncherTarget(entry.app.slug, entry.instance) && history.runs(gameKey(instanceId, primary)) !== undefined;
  const cancel = track ? history.begin(instanceId, primary, performance.now(), false) : history.watchLauncher(entry.instance);
  try {
    const send = () => observer().open(state, entry.instance, primary, () => state.bridge.openApp({
      instance_id: instanceId, ...guard, ...(history.enabledForInstance(instanceId) && { record_fps: true }),
    }));
    const result: OpenAppResult = track
      ? await trackLaunch(instanceId, primary, send, () => render(root, state)) : await send();
    accepted?.();
    const note = access().opened(result);
    state.openNotes ??= new Map();
    if (note) state.openNotes.set(instanceId, note);
    else state.openNotes.delete(instanceId);
    const metalSessionKey = `host-metal:${instanceId}`;
    entry.progressStartedAtMs = undefined;
    entry.session = {
      phase: 'ready',
      instanceId,
      sessionId: metalSessionKey,
      sessionFile: metalSessionKey,
      message: note ?? trText('Running')
    };
    if (entry.instance) {
      entry.instance = {
        ...entry.instance,
        status: 'running',
        active_session_id: metalSessionKey,
      };
    }
    render(root, state);
  } catch (err) {
    if (confirmedFailure(err)) state.launchFailure = target;
    if (track && entry.instance) history.reject(entry.instance, primary, err);
    cancel?.();
    entry.progressStartedAtMs = undefined;
    access().explained(state, root, err);
    entry.session = withLibrarySessionError(entry.session, 'open', err);
    render(root, state);
  }
}

function confirmedFailure(error: unknown) {
  const code = (error as {code?: string})?.code;
  return code === 'launch_failed' || code === 'metal_launch_failed';
}

/** All game entry points share the same lock, feedback and recovery path. */
export async function launchRegistration(state: AppState, entry: AppEntry, root: HTMLElement, regId: string, accepted?: () => void): Promise<void> {
  const instance = entry.instance;
  if (!instance || !regId || !state.bridge.launchContainerMetal) return;
  const id = instance.instance_id;
  const reviewed = lifecycleKey(instance, false, regId);
  const guard = lifecycleGuard(instance, false, regId);
  const busy = () => !entry.instance || lifecycleKey(entry.instance, false, regId) !== reviewed
    || entry.session.phase === 'opening' || launchIntentFor(id) || launchedGame(entry.instance);
  if (busy()) return;
  // A game can appear after the last poll, just as the user presses Retry.
  // Recheck the original request too, in case another click already handled it.
  if (launchStage(id, regId) === 'unconfirmed') {
    try {
      await refreshStateFromBridge(state);
    } catch (err) {
      entry.actionFeedback = { message: actionFailedMessage('Status refresh', err), cls: 'is-error' };
      render(root, state);
      return;
    }
    if (entry.instance?.instance_id !== id || launchStage(id, regId) !== 'unconfirmed' || busy()) {
      render(root, state);
      return;
    }
  }
  if (!await chooseDisplay(state, root, id, regId) || busy()) return;
  entry.actionFeedback = undefined;
  state.launchFailure = undefined;
  if (!isLauncherRegistration(instance, regId)) {
    noteGameStart(state, resolveAppArchetype(entry.app, instance) === 'game-launcher' ? 'game' : 'app');
  }
  try {
    const send = () => observer().open(state, instance, regId, async () => {
      const result = await state.bridge.launchContainerMetal!({
        instance_id: id, registration_id: regId, ...guard,
        ...(gameHistory(state).enabledForInstance(id) && { record_fps: true }),
      });
      if (!result.ok) throw Object.assign(new Error(result.message), { code: 'metal_launch_failed' });
      accepted?.();
    });
    if (isLauncherRegistration(instance, regId)) {
      const cancel = gameHistory(state).watchLauncher(instance);
      try { await send(); } catch (error) { cancel?.(); throw error; }
    }
    else {
      const cancel = gameHistory(state).begin(id, regId, performance.now(), deferredProfile(instance.profile_slug));
      try { await trackLaunch(id, regId, send, () => render(root, state)); }
      catch (error) {
        gameHistory(state).reject(instance, regId, error);
        cancel();
        throw error;
      }
    }
    // Delivery is not evidence that the game has started. A transient read
    // failure must not turn a delivered request into an invitation to retry.
    await refreshStateFromBridge(state).catch(() => undefined);
  } catch (err) {
    if (!access().explained(state, root, err)) {
      if (confirmedFailure(err)) state.launchFailure = reviewed;
      entry.actionFeedback = { message: actionFailedMessage('Launch game', err), cls: 'is-error', registrationId: regId };
      notify(actionFailedMessage('Launch game', err, { showLogPath: false }), 'error');
    }
  }
  render(root, state);
}

export function canStopEnvironment(id: string): boolean {
  return !!id.trim() && !/^(all|\*)$/i.test(id.trim());
}

export async function stopEnvironment(state: AppState, entry: AppEntry): Promise<void> {
  const id = entry.instance?.instance_id ?? entry.session.instanceId;
  if (!canStopEnvironment(id)) throw new Error('The selected app changed. Reopen its settings.');
  const session = `host-metal:${id}`;
  const response = await state.bridge.stopApp({
    session_id: session, session_file: session,
    ...(entry.instance && lifecycleGuard(entry.instance, true)),
  });
  if (!response.ok || response.status === 'cancelled') throw new Error('The selected app changed. Reopen its settings.');
  observer().stopped(state, id);
  recordLaunchIntent(id);
}

export async function doStop(state: AppState, entry: AppEntry, root: HTMLElement, btn: HTMLButtonElement): Promise<void> {
  btn.disabled = true;
  btn.textContent = 'Stopping…';
  const instId = entry.instance?.instance_id ?? entry.session.instanceId;
  const label = localizedAppName(entry.app, entry.instance);
  try {
    await stopEnvironment(state, entry);
    entry.session = {
      phase: 'stopped',
      instanceId: instId,
      message: trText('Windows apps in this environment were stopped.')
    };
    if (entry.instance) {
      entry.instance = {
        ...entry.instance,
        status: 'stopped',
        active_session_id: undefined
      };
    }
    await refreshStateFromBridge(state).catch(() => undefined);
    notify('Windows apps in this environment were stopped.', 'success', { subject: label });
    render(root, state);
  } catch (err) {
    entry.session = withLibrarySessionError(entry.session, 'stop-session', err);
    notify(actionFailedMessage('Stop', err, { showLogPath: false }), 'error', { subject: label, toast: false });
    render(root, state);
  }
}

export async function doRefresh(state: AppState, root: HTMLElement, btn: HTMLButtonElement, fb: HTMLElement): Promise<void> {
  btn.disabled = true;
  btn.textContent = 'Refreshing…';
  try {
    await refreshStateFromBridge(state);
    render(root, state);
  } catch (error) {
    btn.disabled = false;
    btn.textContent = 'Refresh';
    setFeedback(fb, actionFailedMessage('Status refresh', error), 'is-error');
  }
}
