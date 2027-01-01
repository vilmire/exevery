import { environmentInUse, supportsSnapshots } from './appModel';
import { belongsToLibrary, libraryIssue } from './externalDrives';
import { t, trText } from '../i18n';
import type { SnapshotActionResponse, SnapshotInfo } from '../bridge/types';
import { type AppState } from './state';
import { formatBytes, makeBtn } from './uiKit';
import { friendlyErrorMessage } from '../runtime/errorCopy';
import { lifecycleGuard } from './lifecycleGuard';
import { installationKey } from './panelTarget';
import { registeredPrograms, reviewOperation } from './operationReview';
import { render } from './render';

function snapshotReasonLabel(reason: string): string {
  const m = t().snapshots;
  switch (reason) {
    case 'pre-migration': return m.reasonPreMigration;
    case 'pre-install': return m.reasonPreInstall;
    case 'pre-restore': return m.reasonPreRestore;
    default: return m.reasonManual;
  }
}

function snapshotWhen(snapshot: SnapshotInfo): string {
  const date = new Date(snapshot.created_at_unix * 1000);
  return Number.isNaN(date.getTime()) ? snapshot.created_at : date.toLocaleString();
}

function snapshotErrorText(error: unknown): string {
  const code = (error as { code?: string } | null)?.code;
  if (code === 'prefix_location_unavailable') return trText('이 Windows 환경이 있는 외장 드라이브를 다시 연결한 뒤 새로고침하세요.');
  if (code === 'instance_running') return t().snapshots.runningHint;
  return t().snapshots.failed(friendlyErrorMessage(error));
}

export function snapshotRestoreMessage(result: SnapshotActionResponse) {
  const m = t().snapshots;
  if (!result.ok) return { text: m.failed(m.restore), cls: 'is-error' } as const;
  const trees = result.game_trees ?? [];
  if (trees.some(tree => tree.status !== 'moved_into_restored_prefix')) {
    return { text: m.gamesNotMoved, cls: 'is-error' } as const;
  }
  const text = trees.length ? `${m.restored} ${m.gamesKept(trees.length)}` : m.restored;
  return { text, cls: 'is-success' } as const;
}

async function loadSnapshots(state: AppState, root: HTMLElement, instanceId: string): Promise<void> {
  if (!state.bridge.listSnapshots) return;
  const panel = state.snapshots?.[instanceId];
  if (!panel || panel.busy || panel.loading) return;
  panel.loading = true;
  panel.listError = false;
  panel.data = undefined;
  try {
    const result = await state.bridge.listSnapshots(instanceId);
    if (!result.ok || (result.instance_id && result.instance_id !== instanceId)) throw Error();
    panel.data = result;
  } catch {
    // A successful restore or delete is final even when refreshing the list fails.
    panel.listError = true;
  } finally {
    panel.loading = false;
  }
  if (state.snapshots?.[instanceId] === panel) render(root, state);
}

async function doSnapshotAction(
  state: AppState,
  root: HTMLElement,
  button: HTMLButtonElement,
  instanceId: string,
  action: 'create' | 'restore' | 'delete',
  snapshot?: SnapshotInfo
): Promise<void> {
  const panel = state.snapshots?.[instanceId];
  const entry = state.entries.find(row => row.instance?.instance_id === instanceId);
  if (!entry?.instance || !panel || !button.isConnected || panel.loading || panel.listError || environmentInUse(state, entry)) return;
  const guard = lifecycleGuard(entry.instance, false).lifecycle_guard;
  const m = t().snapshots;
  if (action !== 'create') {
    if (!snapshot || !panel.data?.snapshots.includes(snapshot)) return;
    const when = snapshotWhen(snapshot);
    const warning = action === 'restore'
      ? [m.confirmRestore(when), m.help, registeredPrograms(entry.instance)].filter(Boolean).join('\n\n')
      : m.confirmDelete(when);
    if (!await reviewOperation(state, button, instanceId, m[action], warning, m.title)) return;
    if (state.snapshots?.[instanceId] !== panel || !panel.data?.snapshots.includes(snapshot) || environmentInUse(state, entry)) return;
  }
  panel.busy = snapshot ? `${action}:${snapshot.id}` : action;
  panel.message = undefined;
  render(root, state);
  try {
    if (action === 'create' && state.bridge.createSnapshot) {
      if (!(await state.bridge.createSnapshot(instanceId, guard)).ok) throw Error();
      panel.message = { text: m.created, cls: 'is-success' };
    } else if (action === 'restore' && snapshot && state.bridge.restoreSnapshot) {
      const result = await state.bridge.restoreSnapshot(instanceId, snapshot.id, guard);
      panel.message = snapshotRestoreMessage(result);
    } else if (action === 'delete' && snapshot && state.bridge.deleteSnapshot) {
      if (!(await state.bridge.deleteSnapshot(instanceId, snapshot.id, guard)).ok) throw Error();
      panel.message = { text: m.deleted, cls: 'is-success' };
    }
  } catch (error) {
    panel.message = { text: snapshotErrorText(error), cls: 'is-error' };
  } finally {
    panel.busy = undefined;
  }
  if (state.snapshots?.[instanceId] === panel) await loadSnapshots(state, root, instanceId);
}

/**
 * The app's snapshots with Take / Restore / Delete. Absent when the bridge
 * has no snapshot routes (an older shell).
 */
export function renderSnapshotsSection(
  state: AppState,
  root: HTMLElement,
  instanceId: string,
  isSessionActive: boolean,
  entering?: boolean
): HTMLElement | undefined {
  if (!state.bridge.listSnapshots) return undefined;
  const m = t().snapshots;
  const instance = state.entries.find(entry => entry.instance?.instance_id === instanceId)?.instance;
  const path = instance?.prefix_path_override;
  if (!supportsSnapshots(path)) return undefined;
  const offline = state.prefixLibraries?.find(library => !library.connected && belongsToLibrary(path, library));
  const panels = state.snapshots ??= {};
  const installation = instance && JSON.stringify([installationKey(state, instance), path]);
  const fresh = !panels[instanceId] || panels[instanceId].installation !== installation;
  if (fresh) panels[instanceId] = { installation };
  const panel = panels[instanceId];
  const wrap = document.createElement('div');
  wrap.className = 'snapshots-section';
  wrap.dataset.testid = 'detail-snapshots';
  const label = document.createElement('div');
  label.className = 'section-label';
  label.textContent = m.title;
  const help = document.createElement('div');
  help.className = 'danger-zone-help';
  if (offline) {
    if (state.snapshots) delete state.snapshots[instanceId];
    help.textContent = libraryIssue(offline);
    wrap.append(label, help);
    return wrap;
  }
  wrap.dataset.snapshotView = instanceId;
  const firstVisit = entering ?? (instance && !root.querySelector(`[data-snapshot-view="${CSS.escape(instanceId)}"]`));
  if (fresh || firstVisit) {
    if (!panel.busy) panel.message = undefined;
    void loadSnapshots(state, root, instanceId);
  }
  help.textContent = isSessionActive ? `${m.help} ${m.runningHint}` : m.help;
  const actions = document.createElement('div');
  actions.className = 'product-actions advanced-actions';
  const takeB = makeBtn(panel?.busy === 'create' ? m.taking : m.take, 'btn-sm');
  takeB.dataset.testid = 'snapshot-take';
  takeB.disabled = isSessionActive || !!panel.busy || !!panel.loading || !!panel.listError || !state.bridge.createSnapshot;
  takeB.addEventListener('click', () => void doSnapshotAction(state, root, takeB, instanceId, 'create'));
  actions.append(takeB);
  wrap.append(label, help, actions);

  const lastAuto = panel?.data?.last_auto;
  if (lastAuto?.status === 'skipped') {
    const note = document.createElement('div');
    note.className = 'danger-zone-help';
    note.dataset.testid = 'snapshot-auto-skipped';
    const why = lastAuto.skipped_reason ?? '';
    note.textContent = why.startsWith('snapshot_insufficient_space') ? m.autoSkippedSpace
      : why.startsWith('instance_running') ? m.autoSkippedRunning
      : m.autoSkippedOther;
    wrap.append(note);
  }

  const list = document.createElement('div');
  list.className = 'snapshot-list';
  const snapshots = panel?.data?.snapshots ?? [];
  if (panel.listError) {
    const retry = makeBtn(trText('Try again'), 'btn-sm');
    retry.dataset.testid = 'snapshot-retry';
    retry.onclick = () => {
      void loadSnapshots(state, root, instanceId);
      render(root, state);
    };
    const failure = document.createElement('span');
    failure.textContent = trText('백업을 확인할 수 없습니다. 폴더와 저장 공간을 확인하세요.');
    list.append(failure, retry);
  } else if (panel.loading) {
    list.textContent = m.loading;
  } else if (snapshots.length === 0) {
    list.textContent = m.empty;
  }
  for (const snapshot of snapshots) {
    const row = document.createElement('div');
    row.className = 'info-row snapshot-row';
    row.dataset.testid = `snapshot-row-${snapshot.id}`;
    const key = document.createElement('span');
    key.className = 'info-key';
    key.textContent = snapshotWhen(snapshot);
    const info = document.createElement('div');
    info.className = 'snapshot-info';
    const actions = document.createElement('div');
    actions.className = 'product-actions';
    const meta = document.createElement('span');
    meta.textContent = `${snapshotReasonLabel(snapshot.reason)} · ${formatBytes(snapshot.bytes)}`;
    info.append(key, meta);
    for (const action of ['restore', 'delete'] as const) {
      const busy = panel.busy === `${action}:${snapshot.id}`;
      const text = busy ? (action === 'restore' ? m.restoring : m.deleting) : m[action];
      const b = makeBtn(text, action === 'delete' ? 'btn-sm btn-destructive' : 'btn-sm');
      b.dataset.testid = `snapshot-${action}-${snapshot.id}`;
      b.disabled = !!panel?.busy || isSessionActive;
      b.addEventListener('click', () => void doSnapshotAction(state, root, b, instanceId, action, snapshot));
      actions.append(b);
    }
    row.append(info, actions);
    list.append(row);
  }
  wrap.append(list);
  if (panel?.message) {
    const fb = document.createElement('div');
    fb.className = `action-feedback ${panel.message.cls}`;
    fb.dataset.testid = 'snapshot-feedback';
    fb.textContent = panel.message.text;
    wrap.append(fb);
  }
  return wrap;
}
