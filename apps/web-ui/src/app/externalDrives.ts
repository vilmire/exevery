import { confirmOperation } from './operationReview';
import { actionGlyph } from './iconsHtml';
import { driveFreeBytes, type LibraryImageOffer, type StorageHost, type PrefixLibraryVolume } from '../bridge/types';
import { trText } from '../i18n';
import { type AppState } from './state';
import { actionFailedMessage, esc, formatBytes } from './uiKit';
import { refreshExternalDrives, refreshStateFromBridge } from './sync';
import { helpLink } from './helpLink';
import { render } from './render';
import { notify } from './notifications';
import { environmentName, isInstallingEntry, isRunningEntry } from './appModel';
import { openAppEnvironment } from './contextMenu';

export function renderExternalDrivesSection(state: AppState, root: HTMLElement): HTMLElement {
  const section = document.createElement('section');
  section.className = 'system-section';
  section.dataset.testid = 'external-drives-section';
  section.innerHTML = `
    <div class="system-section-head">
      <h2 class="system-section-title">${esc(trText('외장 드라이브'))}${helpLink('drives')}</h2>
      <div class="system-section-sub">${esc(trText('Windows 드라이브 문자와 Exevery 라이브러리는 따로 관리합니다.'))}</div>
    </div>
    <div class="settings-row-actions">
      <button type="button" class="btn-sm" data-action="open-external-drives-modal" data-testid="open-external-drives-modal-btn">${esc(trText('Windows 환경 저장 위치'))}…</button>
      <button type="button" class="btn-sm" data-action="open-drive-mappings">${esc(trText('Windows 드라이브 연결'))}…</button>
      ${state.bridge.storageBundles ? `<button type="button" class="btn-sm" data-open-bundles>${esc(trText('Storage bundles'))}…</button>` : ''}
    </div>
    <p class="storage-line-note">${esc(trText('Windows 환경을 외장 드라이브에 저장하거나 Mac 폴더를 Windows 드라이브로 연결합니다.'))}</p>
  `;
  section.querySelector('[data-action="open-drive-mappings"]')?.addEventListener('click', () => {
    void openExternalDrivesModal(state, root, 'mappings');
  });
  section.querySelector('[data-open-bundles]')?.addEventListener('click', () =>
    root.querySelector<HTMLButtonElement>('[data-settings-category="bundles"]')?.click());
  section.querySelector<HTMLButtonElement>('[data-action="open-external-drives-modal"]')?.addEventListener('click', () => {
    void openExternalDrivesModal(state, root);
  });
  return section;
}

export async function openExternalDrivesModal(state: AppState, root: HTMLElement, pane: 'storage' | 'mappings' = 'storage',
  onAttached?: (id: string) => void, host?: StorageHost, pickFolder = false): Promise<void> {
  if (state.externalDrivesModal?.busy) return;
  state.externalDrivesModal = {
    open: true, pane, onAttached,
    busy: false,
    selectedLetterDraft: state.externalDrivesModal?.selectedLetterDraft,
    customPathDraft: state.externalDrivesModal?.customPathDraft ?? '',
  };
  if (pickFolder) return chooseStorageFolder(state, root);
  if (host) return attachStorage(state, root, async () => host.path, false, host);
  render(root, state);
  await refreshExternalDrives(state, root);
}

function chooseStorageFolder(state: AppState, root: HTMLElement) {
  return attachStorage(state, root, async () => {
    const folder = await state.bridge.selectFolder?.();
    return folder?.cancelled ? undefined : folder?.path;
  }, false);
}

async function attachStorage(state: AppState, root: HTMLElement, pick: () => Promise<string | undefined>,
  createImage: boolean, host?: StorageHost) {
  const modal = state.externalDrivesModal;
  if (!modal || modal.busy || !state.bridge.attachPrefixLibrary) return;
  modal.busy = true;
  modal.feedbackMessage = undefined;
  if (!createImage) modal.libraryImageOffer = undefined;
  render(root, state);
  let path: string | undefined;
  try {
    path = await pick();
    if (!path) return;
    const result = await state.bridge.attachPrefixLibrary(path, createImage, host);
    if (state.externalDrivesModal !== modal) return;
    state.prefixLibraries = result.prefixLibraries;
    if (modal.onAttached && result.attachedID && result.prefixLibraries.some(row => row.connected && row.id === result.attachedID)) {
      modal.onAttached(result.attachedID);
      state.externalDrivesModal = undefined;
    }
    modal.libraryImageOffer = undefined;
    notify('Library connected.', 'success', { destination: 'drives' });
  } catch (error) {
    const offer = libraryImageOffer(error);
    if (offer && path) {
      modal.libraryImageOffer = { ...offer, path, host };
      return;
    }
    modal.feedbackMessage = libraryErrorMessage('Connect library folder', error);
    modal.feedbackIsError = true;
  } finally {
    modal.busy = false;
    render(root, state);
  }
}

export function availableStorageHosts(state: AppState) {
  return (state.storageHosts ?? []).filter(host =>
    !state.prefixLibraries?.some(row => row.hostID === host.id && row.connected));
}

/** Every storage image holds an "Exevery Library", so the drive tells them apart. */
export function libraryLabel(library: PrefixLibraryVolume): string {
  return library.driveName ? `${library.name} (${library.driveName})` : library.name;
}

// An environment points at the library's stable link, including while its
// drive is absent. Never infer membership from the volume's display name.
export function libraryIssue(library: PrefixLibraryVolume): string {
  return trText(library.accessDenied
    ? 'Allow removable volume access in System Settings → Privacy & Security → Files and Folders, then refresh.'
    : '이 Windows 환경이 있는 외장 드라이브를 다시 연결한 뒤 새로고침하세요.');
}

export function belongsToLibrary(prefix: string | undefined, library: PrefixLibraryVolume): boolean {
  return Boolean(prefix?.toLowerCase().includes(`/prefix-libraries/${library.id.toLowerCase()}/`));
}

function libraryEnvironments(state: AppState, library: PrefixLibraryVolume, busyAttr: string): string {
  const links: string[] = [];
  for (const entry of state.entries) {
    const inst = entry.instance;
    if (!inst || !belongsToLibrary(inst.prefix_path_override, library)) continue;
    const status = isInstallingEntry(entry) ? '설치 중' : entry.session.phase === 'opening'
      ? '시작 중…' : isRunningEntry(entry) ? '실행 중' : '';
    links.push(`<button type="button" class="btn-text" data-library-environment="${esc(inst.instance_id)}"${busyAttr}>
      <span translate="no">${esc(environmentName(entry.app, inst))}</span>${status ? ' · ' + esc(trText(status)) : ''} ›</button>`);
  }
  return links.length ? `<div class="external-drive-title-row library-environments">
    <span>${esc(trText('Windows 환경'))}</span>${links.join('')}</div>` : '';
}

function libraryNote(library: PrefixLibraryVolume): string {
  if (library.connected) return library.image ? '드라이브를 뽑기 전에 연결을 해제하세요.' : '';
  return library.image && library.driveName ? '앱을 열면 자동으로 연결됩니다.' : '드라이브를 Mac에 연결한 뒤 새로고침을 누르세요.';
}

export const LIBRARY_ERRORS: Record<string, string> = {
  library_image_no_space: 'Windows 환경을 저장하려면 드라이브에 여유 공간이 20 GB 이상 필요합니다.',
  library_image_create_failed: '이 드라이브에 저장 공간을 만들지 못했습니다. 여유 공간을 확인한 뒤 다시 시도하세요.',
  library_image_open_failed: '저장 공간을 열지 못했습니다. 드라이브를 다시 연결한 뒤 시도하세요.',
  storage_image_in_use: '실행 중인 Windows 앱과 이 저장 공간에서 열어 둔 파일을 닫은 뒤 다시 시도하세요.',
};

export function errorCode(error: unknown): string {
  return error instanceof Error && 'code' in error && typeof error.code === 'string' ? error.code : '';
}

function libraryErrorMessage(action: string, error: unknown): string {
  const known = LIBRARY_ERRORS[errorCode(error)];
  return known ? trText(known) : actionFailedMessage(action, error, { showLogPath: false });
}

function libraryImageOffer(error: unknown): LibraryImageOffer | undefined {
  if (errorCode(error) !== 'library_image_needed' || !(error instanceof Error) || !('details' in error)) return undefined;
  return error.details as LibraryImageOffer;
}

function renderLibraryImageOffer(offer: LibraryImageOffer, busyAttr: string, busy: boolean): string {
  return `
      <div class="external-drive-card library-image-offer" data-testid="library-image-offer">
        <div class="external-drive-title-row">
          <span class="external-drive-name" translate="no">${esc(offer.volumeName)}</span>
          <span class="external-drive-capacity">${esc(offer.format)}</span>
        </div>
        <p>${esc(trText(offer.exists
          ? '이 드라이브에 Exevery 저장 공간이 이미 있습니다.'
          : '드라이브에 Exevery 저장 공간을 만듭니다. 기존 파일은 그대로 유지됩니다.'))}</p>
        ${offer.capacityBytes ? `<p>${esc(trText('최대 용량'))} <strong data-testid="library-image-capacity">${esc(formatBytes(offer.capacityBytes, 1000))}</strong><br>${esc(trText('쓰는 만큼만 차지하며 나중에 바꿀 수 있습니다.'))}</p>` : ''}
        <div class="external-drive-actions">
          <button type="button" class="btn-sm" data-action="library-image-cancel"${busyAttr}>${esc(trText('취소'))}</button>
          <button type="button" class="btn-sm btn-primary" data-action="library-image-create" data-testid="library-image-create"${busyAttr}>${esc(trText(
            busy ? '준비 중…' : offer.exists ? '저장 공간 연결' : '저장 공간 만들기'))}</button>
        </div>
      </div>`;
}

const partialConnection = 'Some Windows environments could not connect this drive. Check their drive letters.';
function driveWarning(failed?: number) {
  return failed ? `<span class="badge badge-partial">${esc(trText(partialConnection))}</span>` : '';
}

export function renderExternalDrivesModal(state: AppState, root: HTMLElement): HTMLElement {
  const modal = state.externalDrivesModal!;
  const overlay = document.createElement('div');
  overlay.className = 'exe-prompt-overlay';
  overlay.dataset.testid = 'external-drives-modal';

  const drives = state.externalDrives ?? [];
  const busyAttr = modal.busy ? ' disabled' : '';
  const mappings = modal.pane === 'mappings';
  const valid = () => state.externalDrivesModal === modal && overlay.isConnected && !modal.busy;
  const drivesHtml =
    drives.length === 0
      ? `<div class="external-drives-empty" data-testid="external-drives-empty">${esc(trText('연결된 추가 드라이브가 없습니다.'))}</div>`
      : drives
          .map((drive) => {
            const letterClean = drive.driveLetter.replace(/:+$/, '').toUpperCase();
            const availStr = formatBytes(driveFreeBytes(drive), 1000);
            const totalStr = formatBytes(drive.totalBytes, 1000);
            const capacityText =
              drive.totalBytes > 0
                ? `여유 ${availStr} / 전체 ${totalStr}`
                : drive.mounted
                  ? '로컬 마운트 경로'
                  : '언마운트됨 (연결 필요)';
            const statusBadge = drive.connected
              ? `<span class="badge badge-installed" data-testid="external-drive-status-${esc(drive.id)}">${esc(trText('연결됨'))}</span>`
              : `<span class="badge badge-partial" data-testid="external-drive-status-${esc(drive.id)}">${esc(trText('미연결'))}</span>`;
            const actionBtn = drive.connected
              ? `<button type="button" class="btn-sm" data-action="external-drive-disconnect" data-drive-id="${esc(drive.id)}" data-host-path="${esc(drive.hostPath)}" data-drive-letter="${esc(drive.driveLetter)}" data-testid="external-drive-disconnect-${esc(drive.id)}"${busyAttr}>${esc(trText('연결 해제'))}</button>`
              : `<button type="button" class="btn-sm btn-primary" data-action="external-drive-connect" data-host-path="${esc(drive.hostPath)}" data-drive-letter="${esc(drive.driveLetter)}" data-testid="external-drive-connect-${esc(drive.id)}"${busyAttr}>${esc(trText('외장 드라이브 연결'))}</button>`;
            return `
              <div class="external-drive-card${drive.connected ? ' is-connected' : ''}" data-testid="external-drive-card-${esc(drive.id)}">
                <div class="external-drive-info">
                  <div class="external-drive-title-row">
                    <span class="external-drive-letter-badge" data-testid="external-drive-letter-${esc(drive.id)}">${esc(letterClean)}:\\</span>
                    <span class="external-drive-name" translate="no">${esc(drive.name)}</span>
                    ${statusBadge}
                    ${driveWarning(drive.failedContainerCount)}
                  </div>
                  <div class="external-drive-meta">
                    <span translate="no">${esc(drive.hostPath)}</span>
                    <span>·</span>
                    <span data-testid="external-drive-capacity-${esc(drive.id)}">${esc(trText(capacityText))}</span>
                  </div>
                </div>
                <div class="external-drive-actions">
                  ${actionBtn}
                </div>
              </div>
            `;
          })
          .join('');

  const feedbackHtml = modal.feedbackMessage
    ? `<div class="action-feedback ${modal.feedbackIsError ? 'is-error' : 'is-success'}" data-testid="external-drives-feedback" style="margin-top:10px">${esc(modal.feedbackMessage)}</div>`
    : '';

  overlay.innerHTML = `
    <div class="exe-prompt-dialog external-drives-dialog" role="dialog" aria-modal="true" aria-labelledby="external-drives-modal-title">
      <div class="drive-section-heading">
        <h2 id="external-drives-modal-title" class="onboarding-wizard-title">${esc(trText('외장 드라이브'))}</h2>
        <button type="button" class="btn-sm" data-action="external-drives-refresh" data-testid="external-drives-refresh-btn"${busyAttr}>${esc(trText('새로고침'))}</button>
        <button type="button" class="action-icon panel-close" data-action="external-drives-modal-close" data-testid="external-drives-modal-close-btn"${busyAttr}>${actionGlyph('close', trText('닫기'))}</button>
      </div>
      <div class="drive-panes" role="group" aria-labelledby="external-drives-modal-title">
        <button type="button" data-drive-pane="storage" aria-pressed="${!mappings}"${busyAttr}>${esc(trText('Windows 환경 저장 위치'))}</button>
        <button type="button" data-drive-pane="mappings" aria-pressed="${mappings}"${busyAttr}>${esc(trText('Windows 드라이브 연결'))}</button>
      </div>
      ${feedbackHtml}
      ${mappings ? `<p class="storage-line-note">${esc(trText('Connect a folder to a drive letter in Windows. This does not move the environment.'))}</p>` : ''}
      <div class="drive-pane-content" data-testid="${mappings ? 'drive-mappings-pane' : 'drive-storage-pane'}">
      ${!mappings ? `
      ${state.macStorage?.totalBytes ? `<div class="external-drive-meta" data-testid="mac-storage-capacity">
        <span>${esc(trText('Mac 저장 공간'))}</span>
        <span>여유 ${esc(formatBytes(state.macStorage.freeBytes, 1000))} / 전체 ${esc(formatBytes(state.macStorage.totalBytes, 1000))}</span>
      </div>` : ''}

      <div class="drive-section-heading">
        <p class="storage-line-note">${esc(trText('Windows 환경과 앱을 외장 드라이브에 저장합니다.'))}</p>
        ${state.bridge.attachPrefixLibrary && state.bridge.selectFolder ? `<button type="button" class="btn-sm" data-action="attach-prefix-library"${busyAttr}>${esc(trText('라이브러리 폴더 연결…'))}</button>` : ''}
      </div>
      ${!state.prefixLibraries?.length && !modal.libraryImageOffer ? `<p class="storage-line-note">${esc(trText('Connect a folder on an APFS drive or create a bundle on an exFAT drive.'))}</p>` : ''}
      ${!modal.libraryImageOffer && state.bridge.attachPrefixLibrary ? availableStorageHosts(state).map(host =>
        `<div class="external-drive-card">
          <div class="external-drive-meta"><span translate="no">${esc(host.name)} · ${esc(host.format)}</span>
          <span>${esc(trText('여유 공간'))} · ${esc(formatBytes(host.freeBytes,1000))}</span></div>
          <button type="button" class="btn-sm" data-storage-host="${esc(host.id)}"${busyAttr}>${esc(trText('저장 공간 연결'))}</button>
        </div>`).join('') : ''}
      ${modal.libraryImageOffer ? renderLibraryImageOffer(modal.libraryImageOffer, busyAttr, Boolean(modal.busy)) : ''}
      ${state.prefixLibraries?.length ? `
        <div class="external-drives-list">${state.prefixLibraries.map((library) =>
          `<div class="external-drive-card${library.connected ? ' is-connected' : ''}">
            <div class="external-drive-meta">
              <span class="external-drive-name" translate="no">${esc(library.name)}</span>
              ${library.driveName ? `<span>${esc(library.driveName)}</span>` : library.path ? `<span>${esc(library.path)}</span>` : ''}
              <span class="external-drive-capacity">${esc(library.connected
                ? `여유 ${formatBytes(library.freeBytes ?? 0, 1000)} / 전체 ${formatBytes(library.totalBytes ?? 0, 1000)}`
                : library.accessDenied ? libraryIssue(library) : trText('미연결'))}</span>
              ${libraryEnvironments(state, library, busyAttr)}
              ${libraryNote(library) ? `<span class="storage-line-note">${esc(trText(libraryNote(library)))}</span>` : ''}
            </div>
            ${library.image && library.connected && state.bridge.disconnectPrefixLibrary
              ? `<button type="button" class="btn-sm" data-action="disconnect-prefix-library" data-library-id="${esc(library.id)}"${busyAttr}>${esc(trText('연결 해제'))}</button>`
              : library.image && library.driveName
                ? `<button type="button" class="btn-sm" data-action="external-drives-refresh" data-reconnect-id="${esc(library.id)}"${busyAttr}>${esc(trText('저장 공간 연결'))}</button>` : ''}
          </div>`
        ).join('')}</div>` : ''}
      ` : `
      ${mappingForm(state, modal, 'external-drive')}
      <div class="external-drives-list" data-testid="external-drives-list">${drivesHtml}</div>
      `}
      </div>
    </div>
  `;

  overlay.querySelectorAll<HTMLButtonElement>('[data-drive-pane]').forEach(button => {
    button.addEventListener('click', () => {
      if (!valid() || button.getAttribute('aria-pressed') === 'true') return;
      const pane = overlay.querySelector<HTMLElement>('.drive-pane-content');
      if (pane) (modal.scroll ??= {})[modal.pane ?? 'storage'] = pane.scrollTop;
      modal.pane = button.dataset.drivePane === 'mappings' ? 'mappings' : 'storage';
      modal.feedbackMessage = undefined;
      render(root, state);
      const next = root.querySelector<HTMLElement>('.drive-pane-content');
      if (next) next.scrollTop = modal.scroll?.[modal.pane] ?? 0;
      root.querySelector<HTMLButtonElement>(`[data-drive-pane="${modal.pane}"]`)?.focus({ preventScroll: true });
    });
  });

  const confirmDisconnect = (button: HTMLButtonElement, target: string, matches: () => boolean) =>
    confirmOperation(button, target, trText('연결 해제'),
      trText('Apps using this location may lose access. Files will stay on disk.'), () => valid() && matches());

  overlay.addEventListener('click', (ev) => {
    if (ev.target === overlay && valid()) {
      state.externalDrivesModal = undefined;
      render(root, state);
    }
  });

  overlay.querySelector<HTMLButtonElement>('[data-action="external-drives-modal-close"]')?.addEventListener('click', () => {
    if (!valid()) return;
    state.externalDrivesModal = undefined;
    render(root, state);
  });

  overlay.querySelectorAll<HTMLButtonElement>('[data-action="external-drives-refresh"]').forEach((button) => button.addEventListener('click', async () => {
    if (!valid()) return;
    modal.busy = true;
    modal.feedbackMessage = undefined;
    render(root, state);
    try {
      await refreshExternalDrives(state, undefined, button.dataset.reconnectId);
    } finally {
      modal.busy = false;
      render(root, state);
    }
  }));

  for (const button of overlay.querySelectorAll<HTMLButtonElement>('[data-storage-host]')) {
    const host = availableStorageHosts(state).find(item => item.id === button.dataset.storageHost);
    button.onclick = () => {
      if (valid() && host) void attachStorage(state, root, async () => host.path, false, host);
    };
  }
  overlay.querySelector('[data-action="attach-prefix-library"]')?.addEventListener('click', () => {
    if (valid()) void chooseStorageFolder(state, root);
  });

  overlay.querySelector('[data-action="library-image-create"]')?.addEventListener('click', () => {
    if (valid()) void attachStorage(state, root, async () => modal.libraryImageOffer?.path, true, modal.libraryImageOffer?.host);
  });

  overlay.querySelector('[data-action="library-image-cancel"]')?.addEventListener('click', () => {
    if (modal.onAttached && modal.libraryImageOffer?.host) state.externalDrivesModal = undefined;
    modal.libraryImageOffer = undefined;
    render(root, state);
  });

  overlay.querySelectorAll<HTMLButtonElement>('[data-library-environment]').forEach(button => {
    button.addEventListener('click', () => {
      const id = button.dataset.libraryEnvironment;
      if (modal.busy || !id) return;
      state.externalDrivesModal = undefined;
      openAppEnvironment(state, root, id);
    });
  });

  overlay.querySelectorAll<HTMLButtonElement>('[data-action="disconnect-prefix-library"]').forEach((button) => {
    button.addEventListener('click', async () => {
      const id = button.dataset.libraryId;
      const library = state.prefixLibraries?.find(row => row.id === id);
      if (!id || !library?.connected || !library.image || !state.bridge.disconnectPrefixLibrary) return;
      const { path, driveName, name } = library;
      const matches = () => state.prefixLibraries?.some(row =>
        row.id === id && row.image && row.connected && row.path === path && row.driveName === driveName && row.name === name) === true;
      if (!await confirmDisconnect(button, libraryLabel(library), matches) || !valid() || !matches()) return;
      modal.busy = true;
      modal.feedbackMessage = undefined;
      render(root, state);
      try {
        state.prefixLibraries = (await state.bridge.disconnectPrefixLibrary(id)).prefixLibraries;
        notify('저장 공간을 닫았습니다. 이제 드라이브를 추출할 수 있습니다.', 'success', { destination: 'drives' });
      } catch (error) {
        notify(libraryErrorMessage('Disconnect library', error), 'error', { destination: 'drives' });
      } finally {
        modal.busy = false;
        render(root, state);
      }
    });
  });

  if (mappings) wireDriveMappings(state, root, overlay, modal, valid, 'external-drive');
  return overlay;
}

type MappingDraft = Pick<NonNullable<AppState['externalDrivesModal']>,
  'customPathDraft' | 'selectedLetterDraft' | 'busy' | 'feedbackMessage' | 'feedbackIsError'>;
type MappingScope = 'shared-folder' | 'external-drive';
const sharedDrafts = new WeakMap<AppState, MappingDraft>();

function freeLetters(state: AppState): string[] {
  const reserved = new Set((state.externalDrives ?? []).map(drive => drive.driveLetter.toUpperCase().replace(/:$/, '') + ':'));
  for (const entry of state.entries) {
    for (const letter of Object.keys(entry.instance?.windows_drive_paths ?? {})) {
      reserved.add(letter.toUpperCase().replace(/:$/, '') + ':');
    }
    for (const mount of entry.instance?.container_config?.drive_mounts ?? []) {
      reserved.add(mount.letter.toUpperCase().replace(/:$/, '') + ':');
    }
  }
  return Array.from('EFGHIJKLMNOPQRSTUVWXY', letter => letter + ':').filter(letter => !reserved.has(letter));
}

function folderIssue(state: AppState, path: string, scope: MappingScope): string | undefined {
  const key = (value: string) => value.normalize('NFC').split('/').filter(part => part && part !== '.').join('/');
  const folder = key(path);
  if (!path.startsWith('/') || !folder || path.split('/').includes('..') || folder === 'Volumes'
      || (scope === 'shared-folder' && /^Volumes\/[^/]+$/.test(folder))) {
    return 'Choose a folder inside the drive.';
  }
  const paths = [state.shareDir?.effective, ...state.entries.map(entry => entry.instance?.share_dir_override),
    ...(state.externalDrives ?? []).map(drive => drive.hostPath)];
  if (paths.some(value => value && key(value) === folder)) return 'This folder is already shared or mapped.';
}

function confirmConnection(button: HTMLButtonElement, letter: string, path: string, valid: () => boolean) {
  return confirmOperation(button, `${letter} → ${path}`, trText('추가'),
    trText('Connect Mac folders as drives in all Windows environments. Files stay where they are.'), valid, false);
}

/** Additional folders use Windows drive letters. The default share and per-environment
 * overrides have their own storage and are never rewritten by these controls. */
export function sharedFolderDrives(state: AppState, root: HTMLElement): HTMLElement {
  const host = document.createElement('div');
  if (!state.bridge.getExternalDrives || !state.bridge.connectExternalDrive) {
    host.hidden = true;
    return host;
  }
  host.className = 'share-dir-card extra-shares';
  host.dataset.testid = 'extra-shares';
  const draft: MappingDraft = sharedDrafts.get(state) ?? {};
  const active = () => state.activePage === 'system' && state.settingsCategory === 'drives';
  if (active() && !sharedDrafts.has(state)) {
    sharedDrafts.set(state, draft);
    if (!state.externalDrives) void refreshExternalDrives(state, root);
  }
  const valid = () => active() && host.isConnected && !draft.busy && !state.externalDrivesModal?.open;
  const folders = (state.externalDrives ?? []).filter(d => d.isCustomFolder === true && (d.connected || d.autoMount));
  const disabled = draft.busy ? ' disabled' : '';
  host.innerHTML = `
    <div class="drive-section-heading">
      <h3>${esc(trText('Additional shared folders'))}</h3>
      <button type="button" class="btn-sm" data-refresh-folders${disabled}>${esc(trText('새로고침'))}</button>
    </div>
    ${state.externalDrives ? mappingForm(state, draft, 'shared-folder') : `<p>${esc(trText('Refresh the drive list and select the exact folder.'))}</p>`}
    ${draft.feedbackMessage ? `<div class="share-dir-feedback ${draft.feedbackIsError ? 'is-error' : 'is-success'}" role="status">${esc(draft.feedbackMessage)}</div>` : ''}
    ${folders.map(d => `
      <div class="shared-drive-row" data-shared-drive="${esc(d.driveLetter)}">
        <code class="external-drive-letter-badge" translate="no">${esc(d.driveLetter)}\\</code>
        <span class="share-dir-value" translate="no">${esc(d.hostPath)}${driveWarning(d.failedContainerCount)}</span>
        ${d.connected ? '' : `<span class="badge badge-partial">${esc(trText('미연결'))}</span>`}
        <div class="share-dir-actions">
          <button type="button" class="btn-sm" data-copy-drive="${esc(d.driveLetter)}"${disabled}>${esc(trText('Windows 경로 복사'))}</button>
          ${state.bridge.disconnectExternalDrive ? `<button type="button" class="btn-sm" data-action="shared-folder-disconnect" data-drive-id="${esc(d.id)}" data-host-path="${esc(d.hostPath)}" data-drive-letter="${esc(d.driveLetter)}"${disabled}>${esc(trText('연결 해제'))}</button>` : ''}
        </div>
      </div>`).join('')}`;
  host.querySelector('[data-refresh-folders]')?.addEventListener('click', async () => {
    if (!valid()) return;
    draft.busy = true;
    draft.feedbackMessage = undefined;
    render(root, state);
    await refreshExternalDrives(state);
    draft.busy = false;
    render(root, state);
  });
  host.querySelectorAll<HTMLButtonElement>('[data-copy-drive]').forEach(button => {
    button.addEventListener('click', async () => {
      if (!valid()) return;
      try {
        await navigator.clipboard.writeText(`${button.dataset.copyDrive}\\`);
        notify(trText('Windows 경로를 복사했습니다.'), 'success');
      } catch {
        notify(trText('Windows 경로를 선택해서 복사해 주세요.'), 'error');
      }
    });
  });
  wireDriveMappings(state, root, host, draft, valid, 'shared-folder');
  return host;
}

function mappingForm(state: AppState, modal: MappingDraft, scope: MappingScope): string {
  const busyAttr = modal.busy ? ' disabled' : '';
  const customPath = modal.customPathDraft ?? '';
  const letterOptions = freeLetters(state);
  const selectedLetter = modal.selectedLetterDraft ?? letterOptions[0];
  const needsLetter = !letterOptions.includes(selectedLetter);
  return `
      <p class="storage-line-note">${esc(trText('Connect Mac folders as drives in all Windows environments. Files stay where they are.'))}</p>
      ${letterOptions.length ? `<div class="path-picker-row drive-add-row">
        <select class="detail-inline-select" data-${scope}-letter-select data-testid="${scope}-letter-select" aria-label="${esc(trText('드라이브 문자'))}"${busyAttr}>
          ${needsLetter ? `<option value="" selected disabled>${esc(trText('선택…'))}</option>` : ''}
          ${letterOptions.map(l => `<option value="${l}"${l === selectedLetter ? ' selected' : ''}>${l}</option>`).join('')}
        </select>
        <input class="installer-path-input" data-${scope}-custom-path data-testid="${scope}-custom-path-input" aria-label="${esc(trText('연결할 Mac 폴더'))}" placeholder="/Volumes/ExternalSSD/Games" value="${esc(customPath)}" autocomplete="off" spellcheck="false"${busyAttr}>
        ${state.bridge.selectFolder ? `<button type="button" class="btn-sm" data-action="${scope}-pick-folder" data-testid="${scope}-pick-folder-btn"${busyAttr}>${esc(trText('선택…'))}</button>` : ''}
        <button type="button" class="btn-sm btn-primary" data-action="${scope}-connect-custom" data-testid="${scope}-connect-custom-btn"${needsLetter || !customPath.trim() ? ' disabled' : busyAttr}>${esc(trText('추가'))}</button>
      </div>` : `<p class="storage-line-note">${esc(trText('No drive letters available.'))}</p>`}
  `;
}

function wireDriveMappings(state: AppState, root: HTMLElement, overlay: HTMLElement, modal: MappingDraft,
  valid: () => boolean, scope: MappingScope) {
  const letterOptions = freeLetters(state);
  const letterSelect = overlay.querySelector<HTMLSelectElement>(`[data-${scope}-letter-select]`);
  const customInput = overlay.querySelector<HTMLInputElement>(`[data-${scope}-custom-path]`);
  const add = overlay.querySelector<HTMLButtonElement>(`[data-action="${scope}-connect-custom"]`);
  const remember = () => {
    if (!valid() || !customInput || !letterSelect || !add) return;
    modal.customPathDraft = customInput.value;
    modal.selectedLetterDraft = letterSelect.value;
    add.disabled = !customInput.value.trim() || !letterOptions.includes(letterSelect.value);
  };
  letterSelect?.addEventListener('change', remember);
  customInput?.addEventListener('input', remember);

  const doConnect = async (req: { hostPath: string; driveLetter: string }, custom = false) => {
    if (!valid() || !state.bridge.connectExternalDrive) return;
    modal.busy = true;
    modal.feedbackMessage = undefined;
    modal.feedbackIsError = false;
    render(root, state);
    try {
      const res = await state.bridge.connectExternalDrive(req);
      if (Array.isArray(res?.drives)) {
        state.externalDrives = res.drives;
      }
      await refreshStateFromBridge(state).catch(() => undefined);
      if (res?.cancelled) return;
      const connectedDrive = res?.drive ?? res?.connected_drive;
      const partial = !!connectedDrive?.failedContainerCount;
      notify(partial ? partialConnection : '외장 드라이브가 연결되었습니다.', partial ? 'warning' : 'success', {
        subject: connectedDrive && `${connectedDrive.name} (${connectedDrive.driveLetter})`, destination: 'drives',
      });
      if (custom) {
        modal.customPathDraft = '';
        modal.selectedLetterDraft = undefined;
      }
    } catch (err) {
      if (errorCode(err) === 'drive_letter_unavailable') {
        modal.selectedLetterDraft = '';
        notify('The drive letter is no longer available. Refresh the list and choose another letter.', 'error', { destination: 'drives' });
        await refreshExternalDrives(state);
      } else {
        notify(actionFailedMessage('Connect external drive', err, { showLogPath: false }), 'error', { destination: 'drives' });
      }
    } finally {
      modal.busy = false;
      render(root, state);
    }
  };

  overlay.querySelector(`[data-action="${scope}-pick-folder"]`)?.addEventListener('click', async () => {
    if (!valid() || !state.bridge.selectFolder) return;
    modal.busy = true;
    modal.feedbackMessage = undefined;
    modal.selectedLetterDraft = letterSelect?.value;
    render(root, state);
    try {
      const folder = await state.bridge.selectFolder();
      if (folder?.path && !folder.cancelled) modal.customPathDraft = folder.path;
    } catch (err) {
      notify(actionFailedMessage('Connect external drive', err, { showLogPath: false }), 'error', { destination: 'drives' });
    } finally {
      modal.busy = false;
      render(root, state);
    }
  });

  add?.addEventListener('click', async () => {
    const hostPath = customInput?.value.trim();
    const driveLetter = letterSelect?.value;
    if (!valid() || !hostPath || !driveLetter || !freeLetters(state).includes(driveLetter)) return;
    const issue = folderIssue(state, hostPath, scope);
    if (issue) {
      modal.feedbackMessage = trText(issue);
      modal.feedbackIsError = true;
      render(root, state);
      return;
    }
    const matches = () => valid() && letterSelect?.value === driveLetter && customInput?.value.trim() === hostPath
      && freeLetters(state).includes(driveLetter) && !folderIssue(state, hostPath, scope);
    if (await confirmConnection(add, driveLetter, hostPath, matches) && matches()) {
      await doConnect({ hostPath, driveLetter }, true);
    }
  });

  overlay.querySelectorAll<HTMLButtonElement>(`[data-action="${scope}-connect"]`).forEach((btn) => {
    btn.addEventListener('click', async () => {
      const hostPath = btn.dataset.hostPath ?? '';
      const driveLetter = btn.dataset.driveLetter ?? undefined;
      if (!hostPath || !driveLetter) return;
      const matches = () => valid() && state.externalDrives?.some(d => !d.connected && d.hostPath === hostPath
        && d.driveLetter === driveLetter) === true;
      if (await confirmConnection(btn, driveLetter, hostPath, matches) && matches()) {
        await doConnect({ hostPath, driveLetter });
      }
    });
  });

  overlay.querySelectorAll<HTMLButtonElement>(`[data-action="${scope}-disconnect"]`).forEach((btn) => {
    btn.addEventListener('click', async () => {
      if (!state.bridge.disconnectExternalDrive) return;
      const id = btn.dataset.driveId || undefined;
      const hostPath = btn.dataset.hostPath || undefined;
      const driveLetter = btn.dataset.driveLetter || undefined;
      if (!id || !hostPath || !driveLetter) return;
      const matches = () => state.externalDrives?.some(d => d.id === id && d.hostPath === hostPath
        && d.driveLetter === driveLetter && (scope === 'shared-folder'
          ? d.isCustomFolder === true && (d.connected || d.autoMount) : d.connected)) === true;
      if (!await confirmOperation(btn, `${driveLetter} → ${hostPath}`, trText('연결 해제'),
        trText('Apps using this location may lose access. Files will stay on disk.'), () => valid() && matches())
        || !valid() || !matches()) return;
      modal.busy = true;
      modal.feedbackMessage = undefined;
      render(root, state);
      try {
        const res = await state.bridge.disconnectExternalDrive({ id, hostPath, driveLetter });
        if (Array.isArray(res?.drives)) {
          state.externalDrives = res.drives;
        }
        await refreshStateFromBridge(state).catch(() => undefined);
        notify('External drive disconnected.', 'success', { subject: driveLetter, destination: 'drives' });
      } catch (err) {
        notify(actionFailedMessage('Disconnect external drive', err, { showLogPath: false }), 'error', { destination: 'drives' });
      } finally {
        modal.busy = false;
        render(root, state);
      }
    });
  });
}
