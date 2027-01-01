import type { PrefixLibraryVolume } from '../bridge/types';
import { trText } from '../i18n';
import { environmentInUse, environmentName } from './appModel';
import { belongsToLibrary, errorCode, libraryIssue, libraryLabel } from './externalDrives';
import { notify } from './notifications';
import { render } from './render';
import type { AppEntry, AppState } from './state';
import { refreshStateFromBridge } from './sync';
import { esc, formatVolumeBytes } from './uiKit';

const txt = (s: string) => esc(trText(s));
const available = (bytes?: number, separator = ' · ') => bytes == null ? '' : separator + formatVolumeBytes(bytes) + ' ' + trText('available');

function locationName(library: PrefixLibraryVolume): string {
  if (!library.image) return 'APFS · ' + (library.path ?? libraryLabel(library));
  return (library.driveName ? library.driveName + ' · ' : '') + (library.bundleName ?? library.name);
}

// The empty string is the core's explicit request to return to this Mac.
// A missing selection must never be interpreted as that request.
function choices(state: AppState, entry: AppEntry) {
  const inventory = state.bundles?.inventory;
  const path = entry.instance?.prefix_path_override;
  const libraries = inventory?.prefixLibraries ?? [];
  const current = libraries.find(row => belongsToLibrary(path, row));
  const missing = path?.includes('/prefix-libraries/') && !current;
  const destinations = libraries.filter(row => row.connected && row.id !== current?.id)
    .map(row => ({ id: row.id, name: locationName(row) + available(row.freeBytes) }));
  const local = trText('이 Mac (기본 위치)');
  if (path) destinations.unshift({ id: '', name: local + available(inventory?.localFreeBytes) });
  const blocked = missing ? trText('Reconnect the drive and refresh Storage.')
    : current && !current.connected ? libraryIssue(current)
      : environmentInUse(state, entry) ? trText('앱을 종료한 뒤 옮기세요. 설치된 앱도 함께 옮겨집니다.') : '';
  return { source: current ? locationName(current) : path || local, destinations, blocked };
}

async function moveEnvironment(state: AppState, root: HTMLElement) {
  const model = state.bundles;
  const plan = model?.transfer;
  if (!model || !plan || model.busy || state.containerBusy || !state.bridge.setContainerConfig) return;
  const entry = state.entries.find(row => row.instance?.instance_id === plan.id);
  if (!entry?.instance) return;
  const { blocked, destinations } = choices(state, entry);
  if (blocked || (entry.instance.prefix_path_override ?? '') !== plan.source ||
      plan.destination === undefined || !destinations.some(choice => choice.id === plan.destination)) return;
  model.busy = state.containerBusy = true;
  model.feedback = 'Windows 환경을 복사하고 검증하는 중입니다…';
  model.error = false;
  render(root, state);
  let moved = false;
  let kept = false;
  try {
    const result = await state.bridge.setContainerConfig({
      instance_id: plan.id, move_prefix_to_library: plan.destination,
    });
    moved = true;
    model.transfer = undefined;
    kept = result.source_removed === false;
    model.feedback = kept
      ? 'Windows 환경을 옮겼습니다. 원본 폴더를 정리하지 못해 기존 위치에 남아 있습니다.'
      : 'Windows 환경을 옮겼습니다.';
    state.storageLocations = undefined;
    state.storageVolumes = undefined;
    if (state.snapshots) delete state.snapshots[plan.id];
    await refreshStateFromBridge(state);
    if (state.bridge.storageBundles) {
      model.inventory = await state.bridge.storageBundles();
      state.prefixLibraries = model.inventory.prefixLibraries;
    }
  } catch (error) {
    model.error = true;
    if (moved) {
      model.inventory = undefined;
      if (!kept) model.feedback = 'Moved. Refresh to see the new location.';
    } else {
      const code = errorCode(error);
      model.feedback = code === 'storage_image_busy' ? 'Wait for the current Exevery operation to finish.'
        : code === 'prefix_location_unavailable' ? 'Reconnect the drive and refresh Storage.'
          : code === 'insufficient_disk_space' ? 'Not enough free space on the destination drive.'
            : 'Move Windows environment failed.';
    }
  } finally {
    model.busy = state.containerBusy = false;
    render(root, state);
    if (state.activePage !== 'system' && (model.error || kept) && model.feedback) {
      notify(trText(model.feedback), model.error ? 'error' : 'info');
    }
  }
}

export async function connectStorageFolder(state: AppState, root: HTMLElement) {
  const model = state.bundles;
  if (!model || model.busy || !state.bridge.selectFolder || !state.bridge.attachPrefixLibrary) return;
  model.busy = true;
  model.error = false;
  model.feedback = undefined;
  render(root, state);
  try {
    const folder = await state.bridge.selectFolder();
    if (folder.cancelled || !folder.path) return;
    const result = await state.bridge.attachPrefixLibrary(folder.path);
    state.prefixLibraries = result.prefixLibraries;
    if (model.inventory) model.inventory.prefixLibraries = result.prefixLibraries;
    model.feedback = 'Library connected.';
  } catch (error) {
    model.error = true;
    model.feedback = errorCode(error) === 'library_image_needed'
      ? 'Use New bundle for an exFAT drive.'
      : errorCode(error) === 'invalid_prefix_library'
        ? 'Select an empty folder or an Exevery library on an external APFS drive.'
        : 'Connect library folder failed.';
  } finally {
    model.busy = false;
    render(root, state);
  }
}

export function renderStorageTransfers(state: AppState, root: HTMLElement): HTMLElement {
  const section = document.createElement('div');
  section.className = 'storage-transfers';
  const model = state.bundles;
  if (!model?.inventory) return section;
  const inventory = model.inventory;
  const local = trText('이 Mac (기본 위치)');
  const plain = inventory.prefixLibraries.filter(row => !row.image);
  const entries = state.entries.filter(entry => entry.instance);
  const plan = model.transfer;
  const busy = model.busy;
  const locked = busy || state.containerBusy || !!model.draft;
  function row(entry: AppEntry) {
    const instance = entry.instance!;
    const { source, destinations, blocked } = choices(state, entry);
    const editing = plan?.id === instance.instance_id;
    const disabled = locked || !!blocked || !destinations.length || !state.bridge.setContainerConfig;
    const name = environmentName(entry.app, instance);
    return `<div class="storage-env" data-testid="storage-env-${esc(instance.instance_id)}">
      <div class="storage-env-line"><div><strong translate="no">${esc(name)}</strong>
        <div class="storage-line-note" translate="no">${esc(source)}</div></div>
        ${!editing ? `<button type="button" class="btn-sm" data-move-env="${esc(instance.instance_id)}"
          ${disabled || plan ? 'disabled' : ''}>${txt('이동…')}</button>` : ''}
      </div>
      ${blocked ? `<div class="storage-line-note">${esc(blocked)}</div>` : ''}
      ${editing ? `<div class="storage-move" data-testid="storage-move">
        <label>${txt('Destination')}<select data-testid="storage-target" ${disabled ? 'disabled' : ''}>
          <option value="?" disabled ${plan.destination === undefined ? 'selected' : ''}>${txt('Choose a location')}</option>
          ${destinations.map(item => `<option translate="no" value="${esc(item.id)}" ${item.id === plan.destination ? 'selected' : ''}>${esc(item.name)}</option>`).join('')}
        </select></label>
        <div class="storage-line-note">${txt('The C: drive moves with its apps and saves. Separate game libraries stay in place.')}</div>
        <div class="storage-line-note" data-snapshot-note>${txt('Snapshots move with this Windows environment.')}</div>
        <div class="settings-row-actions">
          <button type="button" class="btn-sm" data-cancel-move ${busy ? 'disabled' : ''}>${txt('취소')}</button>
          <button type="button" class="btn-sm btn-primary" data-testid="storage-move-apply" ${disabled || plan.destination === undefined ? 'disabled' : ''}>${txt('이동')}</button>
        </div></div>` : ''}
    </div>`;
  }
  section.innerHTML = `${entries.length ? `<h3 class="section-label">${txt('Windows environments')}</h3>
    ${entries.map(row).join('')}` : ''}
    <h3 class="section-label">${txt('This Mac and APFS folders')}</h3>
    <div class="bundle-host"><strong>${esc(local)}</strong><span>${esc(available(inventory.localFreeBytes, ''))}</span></div>
    ${plain.map(library => `<div class="bundle-host" data-testid="apfs-folder"><strong translate="no">${esc(locationName(library))}</strong>
      <span>${txt(library.connected ? '연결됨' : 'Disconnected')}${esc(available(library.freeBytes))}</span></div>`).join('')}`;
  section.querySelectorAll<HTMLButtonElement>('[data-move-env]').forEach(button => button.addEventListener('click', () => {
    const instance = entries.find(entry => entry.instance?.instance_id === button.dataset.moveEnv)?.instance;
    if (!instance) return;
    model.transfer = { id: instance.instance_id, source: instance.prefix_path_override ?? '' };
    model.feedback = undefined;
    render(root, state);
    root.querySelector<HTMLSelectElement>('[data-testid="storage-target"]')?.focus();
  }));
  const select = section.querySelector<HTMLSelectElement>('select');
  const submit = section.querySelector<HTMLButtonElement>('[data-testid="storage-move-apply"]');
  if (plan && select && submit) {
    select.addEventListener('change', () => {
      plan.destination = select.value;
      submit.disabled = select.value === '?';
    });
    section.querySelector('[data-cancel-move]')?.addEventListener('click', () => {
      model.transfer = undefined;
      model.feedback = undefined;
      render(root, state);
    });
    submit.addEventListener('click', () => void moveEnvironment(state, root));
  }
  return section;
}
