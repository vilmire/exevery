import type { BundleChange, BundleOperation, PrefixLibraryVolume } from '../bridge/types';
import { trText } from '../i18n';
import { environmentName } from './appModel';
import { belongsToLibrary, errorCode, LIBRARY_ERRORS } from './externalDrives';
import { notify } from './notifications';
import { connectStorageFolder, renderStorageTransfers } from './storageTransfers';
import { refreshStateFromBridge } from './sync';
import { render } from './render';
import type { AppState } from './state';
import { esc, formatVolumeBytes } from './uiKit';

const labels: Record<BundleOperation, string> = {
  create: 'New bundle', rename: 'Rename bundle', copy: '복사', move: 'Move to another drive',
  trash: 'Move to Trash', disconnect: '연결 해제', reconnect: '저장 공간 연결',
};
const errors: Record<string, string> = {
  bundle_name: 'Use a short name without a path or extension.',
  bundle_exists: 'This drive already has a bundle with that name.',
  bundle_referenced: 'Move the linked Windows environments before deleting this bundle.',
  bundle_unavailable: 'Reconnect the drive and refresh Storage.',
  bundle_verify: 'Verification failed. The original was kept.',
  bundle_trash_failed: 'Could not move the bundle to Trash. The original was kept.',
  bundle_space: 'Not enough free space on the destination drive.',
  bundle_confirmation: 'Type the full filename to move the bundle and all its contents to Trash.',
  storage_image_busy: 'Wait for the current Exevery operation to finish.',
};
const txt = (key: string) => esc(trText(key));

export async function refreshBundles(state: AppState, root: HTMLElement, change?: BundleChange): Promise<void> {
  const model = state.bundles ??= {};
  if (!state.bridge.storageBundles) return;
  if (model.busy) {
    render(root, state);
    return;
  }
  model.busy = true;
  model.feedback = change ? 'Keep the drives connected until the operation finishes.' : 'Loading…';
  model.error = false;
  render(root, state);
  try {
    if (!change) await refreshStateFromBridge(state);
    const inventory = await state.bridge.storageBundles(change);
    model.inventory = inventory;
    state.prefixLibraries = inventory.prefixLibraries;
    // Preserve names across a settings visit, never a pending removal or move.
    if (change || !model.draft?.name || !['create', 'copy', 'rename'].includes(model.draft.operation))
      model.draft = undefined;
    model.transfer = undefined;
    model.feedback = inventory.originalKept ? 'Moved. The original could not be sent to Trash.' : undefined;
    model.error = !!inventory.originalKept;
    if (change) state.storageVolumes = undefined;
  } catch (error) {
    const code = errorCode(error);
    model.feedback = LIBRARY_ERRORS[code] ?? errors[code] ?? 'Could not complete the operation. Refresh and check the drives.';
    model.error = true;
  } finally {
    model.busy = false;
    if (state.activePage === 'system') render(root, state);
    // A move can take hours; its outcome must reach someone who went elsewhere.
    else if (change && model.error && model.feedback) notify(trText(model.feedback), 'error', { destination: 'bundles' });
  }
}

export function renderStorageBundles(state: AppState, root: HTMLElement): HTMLElement {
  const section = document.createElement('section');
  section.className = 'system-section storage-bundles';
  if (!state.bridge.storageBundles) {
    section.hidden = true;
    return section;
  }
  const model = state.bundles ??= {};
  const { inventory, draft, busy, transfer } = model;
  const hosts = inventory?.hosts ?? [];
  const rows = inventory?.prefixLibraries.filter(row => row.image && row.hostID
    && row.bundleName?.endsWith('.sparsebundle') && !row.bundleName.startsWith('.') && !row.bundleName.includes('/')) ?? [];
  const drive = (row: PrefixLibraryVolume) => hosts.find(host => host.id === row.hostID);
  const destinations = (op: BundleOperation, row?: PrefixLibraryVolume) =>
    hosts.filter(host => op === 'create' ? host.capacity > 0 : op !== 'move' || host.id !== row?.hostID);
  const action = (op: BundleOperation, disabled = false) => `<button type="button"
    class="btn-sm ${op === 'create' ? 'btn-primary' : ''}" data-bundle-action="${op}" data-testid="bundle-${op}"
    ${disabled || busy || draft || transfer ? 'disabled' : ''}>${txt(labels[op])}</button>`;

  function card(row: PrefixLibraryVolume): string {
    const host = drive(row);
    const linked = state.entries.flatMap(({ app, instance }) =>
      instance && belongsToLibrary(instance.prefix_path_override, row) ? [esc(environmentName(app, instance))] : []);
    const limit = row.connected && row.totalBytes ? ' · ' + txt('Image capacity limit') + ' ' + esc(formatVolumeBytes(row.totalBytes)) : '';
    const free = row.connected && row.freeBytes != null ? ' · ' + esc(formatVolumeBytes(row.freeBytes)) + ' ' + txt('available') : '';
    return `<article class="bundle-card" data-bundle-id="${esc(row.id)}" data-testid="bundle-card">
      <strong translate="no">${esc(row.bundleName!)}</strong>
      <div class="storage-line-note"><span translate="no">${esc(host?.name ?? row.driveName ?? row.name)}${host ? ' · ' + esc(host.format) : ''}</span>
        · ${txt(row.connected ? '연결됨' : 'Disconnected')}${free}${limit}</div>
      ${linked.length ? `<div>${txt('Windows 환경')} · <span translate="no">${linked.join(', ')}</span></div>` : ''}
      <div class="settings-row-actions">
        ${row.connected ? action('copy', !host) + action('rename', !host) + action('move', !host || !destinations('move', row).length)
          + action('disconnect') + action('trash', !host || !!linked.length) : action('reconnect', !host)}
      </div>
      ${!host ? `<p class="storage-line-note">${txt('드라이브를 Mac에 연결한 뒤 새로고침을 누르세요.')}</p>`
        : linked.length ? `<p class="storage-line-note">${txt(errors.bundle_referenced)}</p>` : ''}
    </article>`;
  }

  function editor(change: BundleChange): string {
    const op = change.operation;
    const deleting = op === 'trash';
    const targets = destinations(op, rows.find(row => row.id === change.id));
    const note = deleting ? errors.bundle_confirmation : op === 'copy'
      ? 'Files are copied into a separate bundle. Existing apps stay linked to the original.'
      : op === 'move' ? 'After verification, apps use the new drive and the original goes to Trash.' : '';
    return `<form class="bundle-editor" data-testid="bundle-editor">
      <strong>${txt(labels[op])}</strong>
      ${change.expectedName ? `<div translate="no">${esc(change.expectedName)}</div>` : ''}
      ${note ? `<div class="storage-line-note">${txt(note)}</div>` : ''}
      ${op !== 'rename' && !deleting ? `<label>${txt('Destination drive')}
        <select data-testid="bundle-destination" ${busy ? 'disabled' : ''}>
          ${change.destination && !targets.some(host => host.id === change.destination)
            ? `<option value="" selected disabled>${txt('Destination drive')}</option>` : ''}
          ${targets.map(host =>
          `<option translate="no" value="${esc(host.id)}" ${host.id === change.destination ? 'selected' : ''}>${esc(host.path)} · ${esc(host.format)} · ${esc(formatVolumeBytes(host.freeBytes))} ${txt('available')}</option>`).join('')}</select></label>` : ''}
      ${op === 'create' ? `<div class="storage-line-note">${txt('Image capacity limit')} <strong data-capacity></strong></div>` : ''}
      ${op !== 'move' ? `<label>${txt(deleting ? 'Full filename' : 'Bundle name')}
        <span><input data-testid="bundle-input" autocomplete="off" spellcheck="false" required ${busy ? 'disabled' : ''}
          value="${esc(change.confirmation ?? change.name ?? '')}">${deleting ? '' : ' .sparsebundle'}</span></label>` : ''}
      <div class="settings-row-actions"><button type="button" class="btn-sm" data-testid="bundle-cancel" ${busy ? 'disabled' : ''}>${txt('취소')}</button>
        <button type="submit" class="btn-sm ${deleting ? 'btn-destructive' : 'btn-primary'}" data-testid="bundle-apply" disabled>${txt(labels[op])}</button></div>
    </form>`;
  }

  section.innerHTML = `<div class="system-section-head bundle-intro">
    <h2 class="system-section-title">${txt('Storage locations')}</h2>
    <p class="storage-line-note">${txt('Connect a folder on an APFS drive or create a bundle on an exFAT drive.')}</p></div>
    <div class="settings-row-actions">
      ${state.bridge.attachPrefixLibrary && state.bridge.selectFolder ? `<button type="button" class="btn-sm" data-testid="storage-connect-folder"
        ${busy || draft || transfer || !inventory ? 'disabled' : ''}>${txt('Connect APFS folder…')}</button>` : ''}
      ${action('create', !destinations('create').length)}
      <button type="button" class="btn-sm" data-testid="bundle-refresh" ${busy || draft || transfer ? 'disabled' : ''}>${txt('새로고침')}</button>
    </div>
    ${!busy && inventory && !destinations('create').length && !inventory.prefixLibraries.some(row => row.connected) ? `<p class="storage-line-note">${txt(hosts.length ? LIBRARY_ERRORS.library_image_no_space : '드라이브를 Mac에 연결한 뒤 새로고침을 누르세요.')}</p>` : ''}
    ${model.feedback ? `<div class="storage-line-note ${model.error ? 'is-error' : ''}" role="${model.error ? 'alert' : 'status'}">${txt(model.feedback)}</div>` : ''}
    ${draft ? editor(draft) : ''}
    <div data-transfer-panel></div>
    ${rows.length ? `<h3 class="section-label">${txt('Storage bundles')}</h3>` : ''}
    ${!rows.length && !draft && !busy ? hosts.filter(host => host.format !== 'APFS').map(host => `<div class="bundle-host">
      <strong translate="no">${esc(host.name)}</strong><span>${esc(host.format)} · ${esc(formatVolumeBytes(host.freeBytes))} ${txt('available')}</span>
    </div>`).join('') : ''}
    ${rows.map(card).join('')}`;
  section.querySelector('[data-transfer-panel]')?.append(renderStorageTransfers(state, root));
  section.querySelector('[data-testid="storage-connect-folder"]')?.addEventListener('click', () => void connectStorageFolder(state, root));
  section.querySelector('[data-testid="bundle-refresh"]')?.addEventListener('click', () => void refreshBundles(state, root));
  section.querySelectorAll<HTMLButtonElement>('[data-bundle-action]').forEach(button => {
    button.addEventListener('click', () => {
      const operation = button.dataset.bundleAction as BundleOperation;
      const id = button.closest<HTMLElement>('[data-bundle-id]')?.dataset.bundleId;
      const row = rows.find(item => item.id === id);
      const change: BundleChange = { operation, id, expectedName: row?.bundleName, expectedHost: row?.hostID };
      if (operation === 'disconnect' || operation === 'reconnect') {
        void refreshBundles(state, root, change);
        return;
      }
      if (operation === 'rename') change.name = row?.bundleName?.replace(/\.sparsebundle$/, '');
      if (['copy', 'create', 'move'].includes(operation)) {
        change.destination = operation === 'copy' ? row?.hostID : destinations(operation, row)[0]?.id;
      }
      model.draft = change;
      model.feedback = undefined;
      render(root, state);
      const form = root.querySelector<HTMLFormElement>('.bundle-editor');
      form?.scrollIntoView({ block: 'nearest' });
      form?.querySelector('input')?.focus();
      form?.querySelector('input')?.select();
      if (!form?.querySelector('input')) form?.querySelector('select')?.focus();
    });
  });
  const form = section.querySelector('form');
  if (form && draft) {
    const input = form.querySelector('input');
    const target = form.querySelector('select');
    const submit = form.querySelector<HTMLButtonElement>('[type="submit"]')!;
    const sync = () => {
      if (target?.value) draft.destination = target.value;
      const capacity = form.querySelector('[data-capacity]');
      if (capacity) capacity.textContent = formatVolumeBytes(hosts.find(host => host.id === draft.destination)?.capacity ?? 0);
      if (input && draft.operation === 'trash') draft.confirmation = input.value.normalize();
      else if (input) draft.name = input.value.trim().normalize();
      const stale = draft.id && !rows.some(row => row.id === draft.id &&
        row.hostID === draft.expectedHost && row.bundleName === draft.expectedName);
      submit.disabled = !!busy || !!stale || !!(target && !target.value) || (draft.operation === 'trash'
        ? draft.confirmation !== draft.expectedName?.normalize()
        : !!input && (!draft.name || draft.name + '.sparsebundle' === draft.expectedName?.normalize() && draft.operation === 'rename'));
    };
    sync();
    input?.addEventListener('input', sync);
    target?.addEventListener('change', sync);
    form.addEventListener('submit', event => {
      event.preventDefault();
      sync();
      if (form.isConnected && model.draft === draft && !submit.disabled) void refreshBundles(state, root, { ...draft });
    });
    form.querySelector('[type="button"]')?.addEventListener('click', () => {
      model.draft = undefined;
      model.feedback = undefined;
      render(root, state);
    });
  }
  return section;
}
