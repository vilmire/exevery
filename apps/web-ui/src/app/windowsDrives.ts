import { reviewOperation } from './operationReview';
import { lifecycleGuard } from './lifecycleGuard';
import { t, trText } from '../i18n';
import { environmentInUse, environmentName, supportsSnapshots } from './appModel';
import { forgetGameData } from './gameHistory';
import { friendlyErrorMessage } from '../runtime/errorCopy';
import { render } from './render';
import { renderSnapshotsSection } from './snapshots';
import type { AppEntry, AppState } from './state';
import { refreshRuntimeMetrics, refreshStateFromBridge } from './sync';
import { deleteConfirmMessage } from './systemPage';
import { esc, formatBytes } from './uiKit';
import { notify } from './notifications';

export function sharedSetupSize(state: AppState): string {
  const disk = state.runtimeMetrics?.disk;
  const runtime = disk?.layers?.find(layer => layer.label === 'runtimes')?.bytes;
  const base = disk?.windows_base_bytes;
  return [
    runtime ? `${trText('Windows runtime')} ${formatBytes(runtime)}` : '',
    base ? `${trText('Shared Windows setup')} (.NET 4.8) ${formatBytes(base)}` : '',
  ].filter(Boolean).join('  ·  ');
}

export function driveSize(state: AppState, id: string, expanded = false): string {
  const usage = state.runtimeMetrics?.disk.instances?.find(row => row.instance_id === id);
  const current = state.entries.find(entry => entry.instance?.instance_id === id);
  const sameName = current && state.entries.some(entry => entry !== current && entry.instance &&
    environmentName(entry.app, entry.instance) === environmentName(current.app, current.instance));
  const suffix = sameName ? `<span translate="no" class="drive-size"> · ${esc(id.slice(-8))}</span>` : '';
  if (!usage || (usage.has_external_prefix && usage.additional_bytes === null)) return suffix;
  const size = formatBytes(usage.bytes);
  const details = [`${trText('Folder size')} · ${size}`];
  let visible = size;
  if (usage.additional_bytes != null && usage.windows_folder_bytes != null) {
    const base = `${trText('Windows files')} ${formatBytes(usage.windows_folder_bytes)}`;
    const added = '+' + formatBytes(usage.additional_bytes);
    const extra = `${trText('Additional files')} ${added}`;
    visible = expanded ? `${base} · ${extra}` : added;
    details.unshift(base, extra, trText('Files outside the Windows folder, including shared copies.'));
  }
  if (usage.exclusive_bytes != null && usage.exclusive_bytes !== usage.bytes) {
    details.push(`${trText('Space used only by this app')} · ${formatBytes(usage.exclusive_bytes)}`);
  }
  return `<div class="drive-size" title="${esc(details.join('\n'))}">${esc(visible)}${suffix}</div>`;
}

export function driveCreator(state: AppState, root: HTMLElement): HTMLElement {
  const form = document.createElement('form');
  form.className = 'drive-creator';
  const busy = state.containerBusy || state.driveDeleting ? ' disabled' : '';
  if (state.newDriveName === undefined) {
    form.innerHTML = `<button class="btn-sm" type="button" data-testid="drive-new"${busy}>＋ ${esc(trText('New Windows environment'))}</button>`;
    form.querySelector('button')!.onclick = () => {
      state.newDriveName = '';
      render(root, state);
      root.querySelector<HTMLInputElement>('[data-testid="drive-name"]')?.focus();
    };
    return form;
  }
  form.innerHTML = `
    <label>${esc(trText('New Windows environment'))}
      <input class="installer-path-input" placeholder="${esc(trText('Windows 환경 이름'))}" data-testid="drive-name" maxlength="80" required autocomplete="off" spellcheck="false"${busy}>
    </label>
    <div class="storage-line-note">${esc(trText('Start with an empty C: drive. Windows files are set up on first use.'))}</div>
    ${state.driveCreateError ? `<div role="alert" class="action-feedback is-error">${esc(state.driveCreateError)}</div>` : ''}
    <div class="drive-buttons">
      <button class="btn-sm" type="button"${busy}>${esc(trText('Cancel'))}</button>
      <button class="btn-sm btn-primary" type="submit" data-testid="drive-create"${busy}>${esc(trText('Create C: drive'))}</button>
    </div>`;
  const input = form.querySelector('input')!;
  const submit = form.querySelector<HTMLButtonElement>('[type="submit"]')!;
  input.value = state.newDriveName;
  input.oninput = () => {
    state.newDriveName = input.value;
    submit.disabled = !input.value.trim() || !!busy;
  };
  submit.disabled = !input.value.trim() || !!busy;
  form.querySelector('button')!.onclick = () => {
    state.newDriveName = state.driveCreateError = undefined;
    render(root, state);
  };
  form.onsubmit = async event => {
    event.preventDefault();
    const name = input.value.trim();
    if (!name || !state.bridge.createWindowsEnvironment || state.containerBusy || state.driveDeleting) return;
    state.containerBusy = true;
    state.driveCreateError = undefined;
    render(root, state);
    try {
      const created = await state.bridge.createWindowsEnvironment(name);
      if (!created.ok || !created.instance_id) throw new Error(trText('Could not create the C: drive.'));
      state.newDriveName = undefined;
      state.containerActionFeedback = undefined;
      await Promise.all([refreshStateFromBridge(state), refreshRuntimeMetrics(state)]);
      state.selectedContainerInstanceId = created.instance_id;
    } catch (error) {
      if (state.newDriveName === undefined) notify(friendlyErrorMessage(error), 'error');
      else state.driveCreateError = friendlyErrorMessage(error);
    } finally {
      state.containerBusy = false;
      render(root, state);
    }
  };
  return form;
}

export function driveManagement(state: AppState, root: HTMLElement, entry: AppEntry, offline: boolean, empty: boolean): HTMLElement {
  const instance = entry.instance!;
  const id = instance.instance_id;
  const name = environmentName(entry.app, instance);
  const blocked = () => !!state.containerBusy || environmentInUse(state, entry);
  const section = document.createElement('section');
  section.className = 'drive-management';
  const driveDisabled = state.containerBusy || state.driveDeleting || offline ? ' disabled' : '';
  section.innerHTML = `
    <div class="drive-buttons">
      <button type="button" class="btn-sm" data-container-utility="open_drive_c" data-testid="drive-open"${driveDisabled}>${esc(trText('C: 드라이브'))}</button>
      <button type="button" class="btn-sm" data-container-utility="run_installer" data-testid="drive-install"${driveDisabled}>${esc(trText('설치 파일 실행…'))}</button>
      <button type="button" class="btn-sm" data-container-utility="add_program" data-testid="drive-register"${driveDisabled}>${esc(trText('실행 파일 등록…'))}</button>
      <button type="button" class="btn-text" data-testid="drive-delete"${blocked() ? ' disabled' : ''}>${esc(trText('Delete environment'))}</button>
    </div>
    ${empty ? `<div class="storage-line-note">${esc(trText('Run an installer or register an existing .exe to add a program.'))}</div>` : ''}
  `;
  const remove = section.querySelector<HTMLButtonElement>('[data-testid="drive-delete"]')!;
  remove.onclick = async () => {
    if (blocked() || !await reviewOperation(state, remove, id, t().confirm.deleteCompletely, deleteConfirmMessage(state, id, name), id)) return;
    if (blocked() || state.selectedContainerInstanceId !== id) return;
    state.driveDeleting = id;
    render(root, state);
    try {
      await state.bridge.uninstallApp({ instance_id: id, ...lifecycleGuard(instance, false) });
      forgetGameData(state, id);
      state.containerActionFeedback = undefined;
      await Promise.all([refreshStateFromBridge(state), refreshRuntimeMetrics(state)]);
    } catch (error) {
      notify(friendlyErrorMessage(error), 'error');
    } finally {
      state.driveDeleting = undefined;
      render(root, state);
    }
  };
  if (supportsSnapshots(instance.prefix_path_override) && state.bridge.listSnapshots) {
    const details = document.createElement('details');
    details.className = 'advanced-disclosure';
    details.dataset.testid = 'drive-snapshots';
    const summary = document.createElement('summary');
    summary.textContent = t().snapshots.title;
    details.append(summary);
    // Listing snapshots calls the core. Wait until the user opens this section.
    details.dataset.snapshotOwner = id;
    const populate = (entering: boolean) => {
      const snapshots = renderSnapshotsSection(state, root, id, blocked(), entering);
      if (!snapshots) return;
      snapshots.querySelector('.section-label')?.remove();
      snapshots.classList.add('advanced-disclosure-body');
      details.append(snapshots);
    };
    // A redraw preserves the current view. A new visit always gets a fresh list.
    const previous = root.querySelector<HTMLDetailsElement>(`details[data-snapshot-owner="${CSS.escape(id)}"]`);
    if (previous?.open && state.snapshots?.[id]) populate(false);
    details.addEventListener('toggle', () => {
      if (!details.isConnected) return;
      const existing = details.querySelector('.snapshots-section');
      if (!details.open) existing?.remove();
      else if (!existing) populate(true);
    });
    section.append(details);
  }
  return section;
}
