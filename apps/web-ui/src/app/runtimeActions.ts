import { isRunningEntry } from './appModel';
import { lifecycleKey } from './lifecycleGuard';
import { canStopEnvironment, stopEnvironment } from './lifecycle';
import { type AppState } from './state';
import { actionFailedMessage } from './uiKit';
import { refreshEnvs, refreshStateFromBridge } from './sync';
import { render } from './render';
import { notify } from './notifications';

export function quitTargets(state: AppState): string {
  return JSON.stringify(state.entries.filter(isRunningEntry).map(entry => lifecycleKey(entry.instance!, true)).sort());
}

export async function stopReviewedApps(root: HTMLElement, state: AppState, reviewed: string): Promise<void> {
  const changed = 'The selected app changed. Reopen its settings.';
  if (quitTargets(state) !== reviewed) return notify(changed, 'warning');
  state.sidebarActionFeedback = { message: 'Closing Windows apps…', cls: '' };
  render(root, state);
  try {
    // A new session may have started before the next poll. Never send a wildcard stop.
    await refreshStateFromBridge(state);
    const targets = state.entries.filter(isRunningEntry);
    if (quitTargets(state) !== reviewed || targets.some(({ instance }) =>
        !instance?.created_at || !canStopEnvironment(instance.instance_id))) {
      return notify(changed, 'warning');
    }
    const results = await Promise.allSettled(targets.map(entry => stopEnvironment(state, entry)));
    await refreshStateFromBridge(state);
    const failed = results.find(result => result.status === 'rejected');
    if (failed) throw failed.reason;
    if (state.entries.some(isRunningEntry)) return notify(changed, 'warning');
    notify('실행 중인 모든 Windows 앱과 트레이 아이콘을 종료했습니다.', 'success');
  } catch (error: unknown) {
    notify(actionFailedMessage('Stop', error, { showLogPath: false }), 'error');
  } finally {
    state.sidebarActionFeedback = undefined;
    render(root, state);
  }
}

export async function doCreateEnv(root: HTMLElement, state: AppState, id: string, label?: string): Promise<void> {
  if (!id) {
    state.envsActionFeedback = { message: 'Enter an env id before creating.', cls: 'is-error' };
    render(root, state);
    return;
  }
  if (state.envsActionInFlight) return;
  state.envsActionInFlight = 'create';
  state.envsActionFeedback = { message: `Creating env ${id}…`, cls: '' };
  render(root, state);
  try {
    await state.bridge.createEnv({ id, label });
    await refreshEnvs(state);
    state.envsActionFeedback = { message: `Created env ${id}.`, cls: 'is-success' };
  } catch (error: unknown) {
    state.envsActionFeedback = {
      message: actionFailedMessage(`env.create ${id}`, error),
      cls: 'is-error'
    };
  } finally {
    state.envsActionInFlight = undefined;
    render(root, state);
  }
}

export async function doDeleteEnv(root: HTMLElement, state: AppState, id: string): Promise<void> {
  if (state.envsActionInFlight) return;
  state.envsActionInFlight = 'delete';
  state.envsActionFeedback = { message: `Deleting env ${id}…`, cls: '' };
  render(root, state);
  try {
    await state.bridge.deleteEnv({ id });
    await refreshEnvs(state);
    state.envsActionFeedback = { message: `Deleted env ${id}.`, cls: 'is-success' };
  } catch (error: unknown) {
    state.envsActionFeedback = {
      message: actionFailedMessage(`env.delete ${id}`, error),
      cls: 'is-error'
    };
  } finally {
    state.envsActionInFlight = undefined;
    render(root, state);
  }
}
