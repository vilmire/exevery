import { refreshExternalDrives } from './sync';
import { trText } from '../i18n';
import type { AppState, AppEntry, CustomInstallWizardState } from './state';
import { esc, formatBytes } from './uiKit';
import { refreshView } from './render';
import { openExternalDrivesModal, libraryLabel, availableStorageHosts } from './externalDrives';

const refreshers = new WeakMap<HTMLSelectElement, () => void>();
const scanning = new WeakSet<AppState>();

// Only the visible installer needs hot-plug updates. Leave text inputs and
// reviewed installer settings alone while replacing changed options.
export async function refreshInstallLocations(state: AppState, root: HTMLElement) {
  const modal = state.externalDrivesModal;
  if (!state.bridge.getExternalDrives || scanning.has(state) || modal?.busy ||
      (!modal?.open && !root.querySelector('#install-drive, #profile-library'))) return;
  scanning.add(state);
  try {
    const layout = () => JSON.stringify([state.storageHosts?.map(h => [h.id,h.path,h.format]),
      state.prefixLibraries?.map(l => [l.id,l.name,l.connected]), state.externalDrives?.map(d => [d.id,d.driveLetter,d.connected])]);
    const before = layout();
    await refreshExternalDrives(state);
    if (state.externalDrivesModal?.busy) return;
    for (const element of root.querySelectorAll<HTMLSelectElement>('#install-drive, #profile-library'))
      refreshers.get(element)?.();
    if (modal?.open && modal === state.externalDrivesModal && before !== layout()) refreshView(root,state);
  } finally { scanning.delete(state); }
}

const choiceLists = new WeakMap<HTMLSelectElement, string>();
function updateChoices(select: HTMLSelectElement, html: string, value: string) {
  if (choiceLists.get(select) !== html) {
    select.innerHTML = html;
    choiceLists.set(select, html);
  }
  if (select.value !== value) select.value = value;
}

export interface ProfileOptions {
  library?: string;
  shortcut?: boolean;
  start?: boolean;
}

/** The Windows folder to give an installer on an external drive. */
export function installFolderOn(letter: string, name: string): string {
  const safe = name.replace(/[\\/:*?"<>|]+/g, ' ').replace(/\s+/g, ' ').trim() || 'App';
  return `${letter.replace(/:?$/, ':')}\\Games\\${safe}`;
}

export function validWindowsFolder(folder: string) {
  const parts = folder.split('\\');
  return (
    folder.length <= 240 &&
    /^[C-Y]:$/.test(parts[0]) &&
    parts.length > 1 &&
    parts
      .slice(1)
      .every(
        (part) =>
          part.length > 0 &&
          !/[<>:"/|?*\x00-\x1f]|[. ]$/.test(part) &&
          !/^(con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)/i.test(part),
      ) &&
    !/^(windows|\$recycle\.bin|system volume information)$/i.test(parts[1])
  );
}

function drives(state: AppState) {
  return state.externalDrives?.filter((d) => d.connected && /^[D-Y]:?$/i.test(d.driveLetter)) ?? [];
}

const driveKey = (letter: string) => letter[0].toUpperCase() + ':';

export function destinationAvailable(state: AppState, w: CustomInstallWizardState) {
  const folder = w.installFolderHint;
  if (folder === undefined) return true;
  return (
    validWindowsFolder(folder) &&
    (folder.startsWith('C:') ||
      drives(state).some((d) => d.id === w.installDriveId && driveKey(d.driveLetter) === folder.slice(0, 2)))
  );
}

function preference(w: CustomInstallWizardState) {
  const id = w.launcherSetup?.id ?? w.launcherCatalogId;
  return id ? 'exevery:destination:1:' + id : undefined;
}
export function readFolder(w: CustomInstallWizardState) {
  const key = preference(w);
  if (!key || w.webStart || w.installType !== 'single-file') return;
  try {
    const saved = JSON.parse(localStorage.getItem(key) ?? 'null');
    if (!saved || typeof saved.folder !== 'string' || !validWindowsFolder(saved.folder)) return;
    if (!saved.folder.startsWith('C:') && typeof saved.id !== 'string') return;
    w.installFolderHint = saved.folder;
    w.installDriveId = saved.id;
    w.rememberFolder = true;
  } catch {}
}
export function rememberFolder(w: CustomInstallWizardState) {
  const key = preference(w);
  if (!key || w.webStart) return;
  try {
    if (w.rememberFolder && w.installFolderHint)
      localStorage.setItem(key, JSON.stringify({ folder: w.installFolderHint, id: w.installDriveId }));
    else localStorage.removeItem(key);
  } catch {}
}

function driveChoices(state: AppState, w: CustomInstallWizardState) {
  const choices = [{id:'local',name:'C:',driveLetter:'C:'}, ...drives(state)];
  const selected = w.installFolderHint === undefined ? '' : (w.installDriveId ?? 'local');
  return `<option value="">${esc(trText('Installer default'))}</option>
    ${choices.map(d => `<option value="${esc(d.id)}" data-drive="${driveKey(d.driveLetter)}" ${selected === d.id ? 'selected' : ''}>${esc(d.id === 'local' ? d.name : driveKey(d.driveLetter) + ' · ' + d.name)}</option>`).join('')}
    ${selected && !choices.some(d=>d.id===selected) ? `<option value="${esc(selected)}" disabled selected>${esc(trText('미연결'))}</option>` : ''}`;
}

export function folderOptions(state: AppState, w: CustomInstallWizardState) {
  if (w.installType !== 'single-file' || w.webStart) return '';
  const folder = w.installFolderHint;
  return `<div class="install-destination">
 <label class="installer-path-label" for="install-drive">${esc(trText('설치 위치'))}</label>
 <div class="path-picker-row">
 <select class="installer-path-input" id="install-drive">
 ${driveChoices(state,w)}
 </select>
 ${state.bridge.getExternalDrives ? `<button type="button" class="btn-sm" data-drives="mappings">${esc(trText('외장 드라이브'))}</button>` : ''}</div>
 <div data-custom-path ${folder === undefined ? 'hidden' : ''}>
 <div class="path-picker-row"><code translate="no">${esc(folder?.slice(0, 3) ?? '')}</code>
 <input class="installer-path-input" data-location aria-label="${esc(trText('설치 위치'))}" value="${esc(folder?.slice(3) ?? '')}" autocomplete="off" spellcheck="false" translate="no"></div>
 <div class="wizard-summary-note">${esc(trText('Check this folder in the installer. Some installers use their own location.'))}</div>
 </div>
 <div class="wizard-summary-note" data-space></div>
 ${preference(w) ? `<label class="installer-consent"><input type="checkbox" role="switch" data-remember-folder ${w.rememberFolder ? 'checked' : ''}>${esc(trText('Remember this folder'))}</label>` : ''}
 </div>`;
}

export function wireFolderOptions(
  state: AppState,
  root: HTMLElement,
  host: HTMLElement,
  w: CustomInstallWizardState,
) {
  const drive = host.querySelector<HTMLSelectElement>('#install-drive');
  if (!drive) return;
  const remember = host.querySelector<HTMLInputElement>('[data-remember-folder]');
  if (remember)
    remember.onchange = () => {
      w.rememberFolder = remember.checked;
    };
  const updateSpace = () => {
    const external = drives(state).find((d) => d.id === w.installDriveId);
    const libraryId = w.installOptions?.library;
    const library = state.prefixLibraries?.find(l => l.id === libraryId && l.connected);
    const bytes = w.installDriveId
      ? (external?.freeBytes ?? external?.availableBytes)
      : libraryId ? library?.freeBytes : state.macStorage?.freeBytes;
    host.querySelector<HTMLElement>('[data-space]')!.textContent =
      bytes == null ? '' : trText('여유 공간') + ' · ' + formatBytes(bytes, 1000);
    if (remember) remember.disabled = w.installFolderHint === undefined;
  };
  updateSpace();
  host.querySelector('#profile-library')?.addEventListener('change', updateSpace);
  refreshers.set(drive, () => {
    updateChoices(drive, driveChoices(state,w), w.installFolderHint === undefined ? '' : w.installDriveId ?? 'local');
    updateSpace();
  });
  if (!state.externalDrives) void refreshExternalDrives(state).then(() => {
    if (drive.isConnected) refreshers.get(drive)?.();
  });
  const section = host.querySelector<HTMLElement>('[data-custom-path]')!;
  const input = host.querySelector<HTMLInputElement>('[data-location]')!;
  const prefix = section.querySelector('code')!;
  const update = () => {
    w.installFolderHint = section.hidden ? undefined : prefix.textContent + input.value.replaceAll('/', '\\');
    input.removeAttribute('aria-invalid');
  };
  drive.onchange = () => {
    const letter = drive.selectedOptions[0]?.dataset.drive;
    section.hidden = !letter;
    prefix.textContent = letter ? letter + '\\' : '';
    w.installDriveId = letter && letter !== 'C:' ? drive.value : undefined;
    if (letter && !input.value)
      input.value = 'Games\\' + (w.displayName.replace(/[\\/:*?"<>|]+/g, ' ').trim() || 'App');
    update();
    updateSpace();
    if (letter) {
      input.focus();
      input.select();
    }
  };
  input.oninput = update;
  host
    .querySelector<HTMLButtonElement>('[data-drives="mappings"]')
    ?.addEventListener('click', () => void openExternalDrivesModal(state, root, 'mappings'));
}

export function installLibraries(state: AppState) {
  const space = (free?:number) => free === undefined ? '' : ' · ' + trText('여유 공간') + ' ' + formatBytes(free,1000);
  const hosts = state.bridge.attachPrefixLibrary ? availableStorageHosts(state) : [];
  return [
    {id:'', label:trText('이 Mac (기본 위치)') + space(state.macStorage?.freeBytes), disabled:false},
    ...(state.prefixLibraries ?? []).map(l => ({id:l.id,disabled:!l.connected,
      label:libraryLabel(l) + (l.connected ? space(l.freeBytes) : ' · ' + trText('미연결'))})),
    ...hosts.map(h => ({id:'host:' + h.id, disabled:false,label:h.name + ' · ' + h.format + space(h.freeBytes)})),
  ];
}

function libraryChoices(state: AppState, options: ProfileOptions) {
  const choices = installLibraries(state);
  if (options.library && !choices.some(l => l.id === options.library))
    choices.push({id:options.library, disabled:true, label:trText('미연결')});
  return choices.map(l => `<option value="${esc(l.id)}"${l.disabled ? ' disabled' : ''}>${esc(l.label)}</option>`).join('');
}

export function addProfileOptions(state: AppState, entry: Pick<AppEntry, 'installOptions'>, root: HTMLElement, host: HTMLElement, locationOnly = false) {
  const options = (entry.installOptions ??= {});
  const panel = document.createElement('div');
  panel.className = 'install-destination';
  panel.innerHTML = `${
    state.bridge.getExternalDrives || state.bridge.setContainerConfig
      ? `
 <label class="installer-path-label" for="profile-library">${esc(trText('Windows 환경 저장 위치'))}</label>
 <div class="path-picker-row"><select class="installer-path-input" id="profile-library">
 </select>${state.bridge.getExternalDrives ? `<button type="button" class="btn-sm" data-drives="storage">${esc(trText('외장 드라이브'))}</button>` : ''}</div>
 <div class="wizard-summary-note" data-move-note ${options.library ? '' : 'hidden'}>${esc(trText('The Windows environment will be created on this drive. The shared runtime, cache and installer files use space on your Mac.'))}</div>`
      : ''
  }
 ${state.bridge.runContainerUtility ? `<label class="installer-consent"><input type="checkbox" role="switch" data-profile-shortcut ${options.shortcut ? 'checked' : ''}>${esc(trText('Mac 응용 프로그램(.app)으로 내보내기'))}</label>` : ''}
 <label class="installer-consent"><input type="checkbox" role="switch" data-profile-open ${options.start ? 'checked' : ''}>${esc(trText('Open after setup'))}</label>`;
  if (locationOnly) panel.querySelectorAll('.installer-consent').forEach(element => element.remove());
  host.append(panel);
  const select = panel.querySelector<HTMLSelectElement>('select');
  const attach = (id: string) => {
    if (entry.installOptions === options) options.library = id;
  };
  if (select) {
    const update = () => {
      updateChoices(select, libraryChoices(state,options), options.library ?? '');
      panel.querySelector<HTMLElement>('[data-move-note]')!.hidden = !options.library;
    };
    refreshers.set(select, update);
    update();
    if (!state.prefixLibraries) void refreshExternalDrives(state).then(() => {
      if (select.isConnected) update();
    });
    select.onchange = () => {
      const host = availableStorageHosts(state).find(h => 'host:' + h.id === select.value);
      if (host) {
        select.value = options.library ?? '';
        void openExternalDrivesModal(state, root, 'storage', attach, host);
      } else {
        if (!select.value.startsWith('host:')) options.library = select.value;
        update();
      }
    };
  }
  panel.querySelector<HTMLButtonElement>('[data-drives="storage"]')
    ?.addEventListener('click', () => void openExternalDrivesModal(state, root, 'storage', attach));
  if (locationOnly) return;
  const shortcut = panel.querySelector<HTMLInputElement>('[data-profile-shortcut]');
  if (shortcut)
    shortcut.onchange = () => {
      options.shortcut = shortcut.checked;
    };
  const open = panel.querySelector<HTMLInputElement>('[data-profile-open]')!;
  open.onchange = () => {
    options.start = open.checked;
  };
}
