import { installerMatches } from '../community/installerMatches';
import { busyRing } from '../runtime/progress';
import { access } from './access';
import { chooseDisplay } from './displays';
import { installFolderOn, validWindowsFolder } from './installOptions';
import type {
  ExeInspectResponse,
  ExeQuickLaunchMode,
  OpenAppResult,
} from '../bridge/types';
import { driveFreeBytes } from '../bridge/types';
import { type AppState, resetCustomInstall } from './state';
import { actionFailedMessage, esc, formatBytes } from './uiKit';
import { refreshExternalDrives, refreshStateFromBridge } from './sync';
import { customInstanceId } from './install';
import { acceptWizardPrimaryPath, deriveDisplayNameFromPath, runWizardInstall } from './wizard';
import { render } from './render';
import { runtimeMissing } from './runtimePreparation';
import { trText } from '../i18n';
import { environmentName } from './appModel';
import { isSourceEntry } from './shelfSources';

const inspections = new WeakMap<AppState, object>();

// ── Opening an .exe or a portable folder ─────────────────────────────────

export async function handleOpenedOrDroppedFile(state: AppState, root: HTMLElement, rawPath: string): Promise<void> {
  const path = rawPath.trim();
  if (!path || /\.evrcp$/i.test(path)) return;
  const request = {};
  inspections.set(state,request);
  if (runtimeMissing(state)) {
    state.recipeAfterSetup = undefined;
    state.fileAwaitingRuntime = path;
    state.activePage = 'library';
    render(root, state);
    return;
  }
  if (!state.bridge.inspectExe) {
    resetCustomInstall(state);
    state.customInstallOpen = true;
    state.activePage = 'library';
    acceptWizardPrimaryPath(state, root, path);
    return;
  }

  try {
    const inspect = await state.bridge.inspectExe(path);
    if (inspections.get(state) !== request) return;
    if (inspect.is_directory) {
      resetCustomInstall(state);
      state.customInstallOpen = true;
      state.activePage = 'library';
      acceptWizardPrimaryPath(state, root, inspect.folder_path || path);
      return;
    }

    // Already in the library: start it.
    if (inspect.already_registered && inspect.matched_instance_id) {
      await executeQuickLaunchExe(state, root, inspect, 'register-and-run');
      return;
    }

    // A new one: ask whether to add it, run it once, or install with it.
    state.exePromptModal = { inspect };
    render(root, state);
    // An installer's dialog offers the external drives to install on.
    if (inspect.looks_like_installer) void refreshExternalDrives(state, root);
  } catch (error) {
    if (inspections.get(state) !== request) return;
    state.sidebarActionFeedback = {
      message: actionFailedMessage('Inspect executable', error),
      cls: 'is-error',
    };
    render(root, state);
  }
}

function openWizardAsInstaller(state: AppState, root: HTMLElement, exePath: string, displayName?: string): void {
  if (access().refusal(state, root, {})) return;
  state.exePromptModal = undefined;
  resetCustomInstall(state);
  const wizard = state.customInstall;
  wizard.primaryPath = exePath;
  wizard.primaryKind = 'installer-file';
  wizard.installType = 'single-file';
  wizard.folderExecutableOverride = '';
  wizard.displayName = displayName?.trim() || deriveDisplayNameFromPath(exePath);
  wizard.instanceId = customInstanceId(wizard.displayName);
  wizard.step = 'confirm';
  state.customInstallOpen = true;
  state.activePage = 'library';
  render(root, state);
}

/** What a program is called until the user names it: its folder, or the file
 * itself where the folder is only where downloads land. */
function programName(inspect: ExeInspectResponse): string {
  return inspect.is_loose_in_common_dir || !inspect.folder_name
    ? deriveDisplayNameFromPath(inspect.exe_path ?? inspect.folder_path)
    : inspect.folder_name;
}

async function executeQuickLaunchExe(
  state: AppState,
  root: HTMLElement,
  inspect: ExeInspectResponse,
  mode: ExeQuickLaunchMode
): Promise<void> {
  if (!state.bridge.quickLaunchExe) return;
  if (access().refusal(state, root, {})) return;
  if (!await chooseDisplay(state, root, inspect.matched_instance_id ?? undefined)) return;
  const exePath = inspect.exe_path ?? '';
  const exeName = inspect.exe_name ?? inspect.folder_name;
  const name = state.exePromptModal?.installName?.trim()
    || inspect.matched_display_name
    || (inspect.looks_like_installer ? undefined : programName(inspect));
  state.exePromptModal = { ...state.exePromptModal, inspect, busy: true, busyMessage: '여는 중…', error: undefined };
  render(root, state);

  try {
    const openResult = await state.bridge.quickLaunchExe({
      exe_path: exePath,
      mode,
      display_name: name,
    });
    const launchedInstanceId = (openResult as OpenAppResult & { instance_id?: string }).instance_id
      ?? inspect.matched_instance_id
      ?? '';
    state.exePromptModal = undefined;
    await refreshStateFromBridge(state);

    if (mode === 'register-and-run' && launchedInstanceId) {
      const slug = `raw-onboarding:${launchedInstanceId}`;
      state.activePage = 'library';
      state.customInstallOpen = false;
      state.selectedSlug = slug;
      state.selectedRegId = undefined;
      state.libraryDetailOpen = true;
      const entry = state.entries.find((e) => e.app.slug === slug || e.instance?.instance_id === launchedInstanceId);
      if (entry) {
        const metalSessionKey = `host-metal:${launchedInstanceId}`;
        entry.progressStartedAtMs = undefined;
        entry.session = {
          phase: 'ready',
          instanceId: launchedInstanceId,
          sessionId: metalSessionKey,
          sessionFile: metalSessionKey,
          message: openResult.message?.trim() ? openResult.message : '실행 중',
        };
        if (entry.instance) {
          entry.instance = {
            ...entry.instance,
            status: 'running',
            active_session_id: metalSessionKey,
          };
        }
      }
    } else {
      state.sidebarActionFeedback = {
        message: `${exeName}: ${trText('실행했습니다.')}`,
        cls: 'is-success',
      };
    }
    render(root, state);
  } catch (error) {
    access().explained(state, root, error);
    if (state.exePromptModal) {
      state.exePromptModal.busy = false;
      state.exePromptModal.error = actionFailedMessage('Launch executable', error);
    } else {
      state.sidebarActionFeedback = {
        message: actionFailedMessage('Launch executable', error),
        cls: 'is-error',
      };
    }
    render(root, state);
  }
}

/** Installed Windows environments an installer can run in (those of a registered shelf excluded). */
function installEnvironments(state: AppState) {
  return state.entries.filter((e) => e.instance && e.instance.status !== 'install_failed' && !isSourceEntry(e));
}

/**
 * What opening a downloaded installer shows: one dialog with the three
 * decisions an install needs, each with what it will do, and one button.
 * The name; where to install (this Mac, or an external drive that every
 * environment sees as its drive letter, with the folder to give the
 * installer); and the Windows environment (a new one unless the user picks
 * one to share). Running it without installing is the one other way, below.
 */
function renderInstallerDialog(state: AppState, root: HTMLElement): HTMLElement {
  const modalState = state.exePromptModal!;
  const { inspect, busy, busyMessage, error } = modalState;
  const exePath = inspect.exe_path ?? inspect.folder_path;
  const exeName = inspect.exe_name ?? inspect.folder_name;
  const name = modalState.installName ?? deriveDisplayNameFromPath(exePath);
  const drives = (state.externalDrives ?? []).filter((d) => d.connected && !d.isCustomFolder);
  const drive = drives.find((d) => d.driveLetter === modalState.installDrive)?.driveLetter ?? '';
  const envs = installEnvironments(state);
  const relative = modalState.installSubfolder ?? (drive ? installFolderOn(drive, name).slice(3) : '');
  const kind = modalState.installKind ?? 'app';
  // A website's game plugin goes into an environment of its own: its game is
  // installed there later, by the plugin.
  const env = kind === 'web' ? 'new' : envs.some((e) => e.instance!.instance_id === modalState.installEnv) ? modalState.installEnv! : 'new';
  const kindChoice = (value: 'app' | 'web', title: string, sub: string) => `
    <label class="installer-choice${kind === value ? ' is-selected' : ''}">
      <input type="radio" name="installer-kind" value="${value}"${kind === value ? ' checked' : ''}>
      <span class="installer-choice-text">
        <span class="installer-choice-title">${esc(title)}</span>
        <span class="installer-choice-sub">${sub}</span>
      </span>
    </label>`;
  const choice = (value: string, title: string, sub: string, translateTitle = true) => `
    <label class="installer-choice${drive === value ? ' is-selected' : ''}">
      <input type="radio" name="installer-drive" value="${esc(value)}"${drive === value ? ' checked' : ''}>
      <span class="installer-choice-text">
        <span class="installer-choice-title"${translateTitle ? '' : ' translate="no"'}>${esc(title)}</span>
        <span class="installer-choice-sub">${sub}</span>
      </span>
    </label>`;
  const overlay = document.createElement('div');
  overlay.className = 'exe-prompt-overlay';
  overlay.dataset.testid = 'exe-prompt-modal';
  overlay.innerHTML = `
    <div class="exe-prompt-dialog installer-dialog" role="dialog" aria-modal="true" aria-labelledby="installer-dialog-title" aria-describedby="installer-subtitle" data-testid="installer-dialog">
      <div class="exe-prompt-header">
        <div>
          <div class="exe-prompt-title" id="installer-dialog-title" translate="no">${esc(exeName)}</div>
          <div class="exe-prompt-subtitle" id="installer-subtitle">Windows 설치 프로그램을 실행합니다. 설치가 끝나면 앱 보관함에 추가됩니다.</div>
        </div>
      </div>
      ${busy ? `
        <div class="exe-prompt-busy" data-testid="exe-prompt-busy" role="status">
          ${busyRing}
          <div>${esc(busyMessage ?? '준비 중…')}</div>
        </div>
      ` : `
        <label class="installer-path-label" for="installer-name">이름</label>
        <input id="installer-name" class="installer-path-input" data-installer-name value="${esc(name)}" autocomplete="off" spellcheck="false">

        <div class="installer-path-label" id="installer-kind-label">설치 종류</div>
        <div class="installer-choices" role="radiogroup" aria-labelledby="installer-kind-label" data-testid="installer-kind-choices">
          ${kindChoice('app', '일반 프로그램', '<span>설치한 뒤 Exevery에서 실행합니다.</span>')}
          ${kindChoice('web', '웹에서 시작하는 게임', '<span>홈페이지의 “게임 시작” 버튼으로 실행하는 게임(던전앤파이터 등)의 플러그인입니다. 설치하면 브라우저에서 “게임 시작”을 누를 때 이 환경에서 게임이 열립니다.</span>')}
        </div>
        ${kind === 'web' ? `<div class="installer-choice-sub" data-testid="installer-web-hint">게임은 처음 “게임 시작”을 누를 때 플러그인이 이 환경에 설치합니다. 그 설치 창에서 위치를 고르면 되고, 외장 드라이브는 E: 같은 드라이브로 보입니다.</div>` : ''}

        ${kind === 'web' ? '' : `<div class="installer-path-label" id="installer-drive-label">설치 위치</div>
        <div class="installer-choices" role="radiogroup" aria-labelledby="installer-drive-label" data-testid="installer-drive-choices">
          ${choice('', '이 Mac', '<span>C:</span>')}
          ${drives.map((d) => choice(d.driveLetter, `${d.name} (${d.driveLetter})`, `<span>외장 드라이브</span> · <span>여유 공간</span> <span translate="no">${esc(formatBytes(driveFreeBytes(d)))}</span>`, false)).join('')}
        </div>
        <div class="path-picker-row installer-subfolder">
          <code translate="no">${esc((drive || 'C:').replace(/:?$/, ':'))}\\</code>
          <input class="installer-path-input" aria-label="${esc(trText('설치 위치'))}" data-subfolder spellcheck="false" autocomplete="off" value="${esc(relative)}" placeholder="${esc(trText('Installer default'))}">
        </div>
        ${!drive ? `<div class="installer-choice-sub">${esc(trText('Check this folder in the installer. Some installers use their own location.'))}</div>` : ''}
        ${drive ? `<div class="installer-folder-hint" data-testid="installer-folder-hint">
          <div>설치 폴더로 아래 폴더를 지정하세요. 지원하는 설치 프로그램은 이 폴더가 미리 들어가 있고, 아니면 폴더 칸이나 “찾아보기” 창에 control+V로 붙여 넣으면 됩니다(시작할 때 클립보드에 복사해 둡니다).</div>
          <div class="installer-choice-sub">외장 드라이브를 연결하지 않으면 이 앱은 실행되지 않습니다.</div>
        </div>` : state.externalDrives === undefined && state.bridge.getExternalDrives
          ? '<div class="installer-choice-sub" data-testid="installer-drives-loading">외장 드라이브를 찾는 중…</div>'
          : drives.length === 0 ? '<div class="installer-choice-sub">외장 드라이브를 연결하면 여기에서 고를 수 있습니다.</div>' : ''}`}

        ${kind === 'app' && env === 'new' && state.bridge.runContainerUtility ? `<label class="installer-consent"><input type="checkbox" role="switch" data-install-shortcut ${modalState.installShortcut ? 'checked' : ''}>${esc(trText('Mac 응용 프로그램(.app)으로 내보내기'))}</label>` : ''}
        <label class="installer-path-label" for="installer-env">Windows 환경</label>
        <select id="installer-env" class="installer-path-input" data-installer-env data-testid="installer-env-select"${kind === 'web' ? ' disabled' : ''}>
          <option value="new"${env === 'new' ? ' selected' : ''}>새 환경 (권장)</option>
          ${envs.map((e) => {
            const label = trText('{name}에 추가').replace('{name}', () => environmentName(e.app, e.instance));
            return `<option translate="no" value="${esc(e.instance!.instance_id)}"${env === e.instance!.instance_id ? ' selected' : ''}>${esc(label)}</option>`;
          }).join('')}
        </select>
        <div class="installer-choice-sub">${kind === 'web'
          ? '웹에서 시작하는 게임은 새 환경에 설치합니다. 게임별 설정은 게임마다 따로 저장됩니다.'
          : env === 'new'
          ? '다른 앱과 설정이나 설치된 구성 요소가 섞이지 않습니다.'
          : '그 환경의 앱과 설정, 설치된 구성 요소를 함께 씁니다. 설치가 끝나면 그 환경의 앱 정보에서 실행 파일을 추가하세요.'}</div>
      `}
      ${error ? `<div class="wizard-error" data-testid="exe-prompt-error">${esc(error)}</div>` : ''}
      <div class="exe-prompt-footer">
        <button type="button" class="btn-text" data-exe-action="quick-run-unregistered" data-testid="exe-action-quick-run"${busy ? ' disabled' : ''}>설치하지 않고 바로 실행</button>
        <span class="exe-prompt-footer-actions">
          <button type="button" class="btn-sm" data-exe-action="cancel"${busy ? ' disabled' : ''}>취소</button>
          <button type="button" class="btn-primary btn-sm" data-installer-start data-testid="installer-start"${busy ? ' disabled' : ''}>설치 시작</button>
        </span>
      </div>
    </div>
  `;
  if (!busy && kind === 'app' && env === 'new' && inspect.exe_path) {
    const match = installerMatches(state,root,modalState,inspect.exe_path,overlay);
    if (match) overlay.querySelector('.exe-prompt-header')!.after(match);
  }
  const nameInput = overlay.querySelector<HTMLInputElement>('[data-installer-name]');
  const folderInput = overlay.querySelector<HTMLInputElement>('[data-subfolder]');
  folderInput?.addEventListener('input', () => { modalState.installSubfolder = folderInput.value; });
  const shortcut = overlay.querySelector<HTMLInputElement>('[data-install-shortcut]');
  if (shortcut) shortcut.onchange = () => { modalState.installShortcut = shortcut.checked; };
  nameInput?.addEventListener('input', () => {
    modalState.installName = nameInput.value;
    if (folderInput && drive && modalState.installSubfolder === undefined) {
      folderInput.value = installFolderOn(drive, nameInput.value).slice(3);
    }
  });
  overlay.querySelectorAll<HTMLInputElement>('input[name="installer-drive"]').forEach((r) =>
    r.addEventListener('change', () => {
      modalState.installName = nameInput?.value ?? modalState.installName;
      modalState.installDrive = r.value;
      modalState.installDriveId = drives.find(d=>d.driveLetter===r.value)?.id;
      modalState.installSubfolder = undefined;
      modalState.error = undefined;
      render(root, state);
    }),
  );
  overlay.querySelectorAll<HTMLInputElement>('input[name="installer-kind"]').forEach((r) =>
    r.addEventListener('change', () => {
      modalState.installName = nameInput?.value ?? modalState.installName;
      modalState.installKind = r.value === 'web' ? 'web' : 'app';
      render(root, state);
    }),
  );
  overlay.querySelector<HTMLSelectElement>('[data-installer-env]')?.addEventListener('change', (ev) => {
    modalState.installName = nameInput?.value ?? modalState.installName;
    modalState.installEnv = (ev.currentTarget as HTMLSelectElement).value;
    render(root, state);
  });
  overlay.querySelector<HTMLButtonElement>('[data-exe-action="cancel"]')?.addEventListener('click', () => {
    if (modalState.busy) return;
    state.exePromptModal = undefined;
    render(root, state);
  });
  overlay.querySelector<HTMLButtonElement>('[data-exe-action="quick-run-unregistered"]')?.addEventListener('click', () => {
    void executeQuickLaunchExe(state, root, inspect, 'quick-run-unregistered');
  });
  overlay.querySelector<HTMLButtonElement>('[data-installer-start]')?.addEventListener('click', () => {
    if (modalState.busy || state.exePromptModal !== modalState) return;
    if (modalState.installDrive && !drives.some(d=>d.driveLetter===modalState.installDrive && d.id===modalState.installDriveId)) {
      modalState.error = trText('Choose a connected drive and a valid folder.');
      render(root,state);
      return;
    }
    const finalName = (nameInput?.value ?? name).trim() || name;
    const path = folderInput?.value.replaceAll('/', '\\') ?? '';
    const folder = kind === 'web' || (!drive && !path) ? undefined
      : (drive || 'C:').replace(/:?$/, ':') + '\\' + path;
    if (folder && !validWindowsFolder(folder)) {
      modalState.error = trText('Choose a connected drive and a valid folder.');
      render(root, state);
      root.querySelector<HTMLInputElement>('[data-subfolder]')?.focus();
      return;
    }
    void startInstall(state, root, exePath, finalName, folder, env, kind);
  });
  return overlay;
}

async function startInstall(state: AppState, root: HTMLElement, exePath: string, name: string, folder: string | undefined, env: string, kind: 'app' | 'web' = 'app'): Promise<void> {
  if (access().refusal(state, root, {})) return;
  const createShortcut = kind === 'app' && !!state.exePromptModal?.installShortcut;
  const destinationDrive = state.externalDrives?.find(d => d.connected && folder?.startsWith(d.driveLetter));
  // The installer asks for the folder in its own window: the path is on the
  // clipboard, ready to paste there.
  if (folder && (env !== 'new' || destinationDrive)) void navigator.clipboard?.writeText(folder).catch(() => undefined);
  if (env !== 'new') {
    const modalState = state.exePromptModal;
    if (!modalState || !state.bridge.runContainerUtility) return;
    modalState.busy = true;
    modalState.busyMessage = '설치 프로그램을 여는 중…';
    modalState.error = undefined;
    render(root, state);
    try {
      await state.bridge.runContainerUtility({ instance_id: env, utility: `exe:${exePath}` });
      state.exePromptModal = undefined;
      state.sidebarActionFeedback = {
        message: folder ? '설치 프로그램을 열었습니다. 설치 폴더는 클립보드에 복사해 두었습니다.' : '설치 프로그램을 열었습니다.',
        cls: 'is-success',
      };
    } catch (error) {
      access().explained(state, root, error);
      modalState.busy = false;
      modalState.error = actionFailedMessage('Launch executable', error);
    }
    render(root, state);
    return;
  }
  state.exePromptModal = undefined;
  resetCustomInstall(state);
  const wizard = state.customInstall;
  wizard.primaryPath = exePath;
  wizard.primaryKind = 'installer-file';
  wizard.installType = 'single-file';
  wizard.folderExecutableOverride = '';
  wizard.displayName = name;
  wizard.instanceId = customInstanceId(name);
  wizard.installFolderHint = folder;
  wizard.installDriveId = destinationDrive?.id;
  wizard.createMacShortcut = createShortcut;
  wizard.webStart = kind === 'web';
  state.customInstallOpen = true;
  state.activePage = 'library';
  await runWizardInstall(state, root);
}

export function renderExePromptModal(state: AppState, root: HTMLElement): HTMLElement {
  if (state.exePromptModal?.inspect.looks_like_installer) return renderInstallerDialog(state, root);
  const modalState = state.exePromptModal!;
  const { inspect, busy, busyMessage, error } = modalState;
  const exeName = inspect.exe_name ?? inspect.folder_name;
  const exePath = inspect.exe_path ?? inspect.folder_path;
  const name = modalState.installName ?? programName(inspect);

  const overlay = document.createElement('div');
  overlay.className = 'exe-prompt-overlay';
  overlay.dataset.testid = 'exe-prompt-modal';
  overlay.innerHTML = `
    <div class="exe-prompt-dialog" role="dialog" aria-modal="true" aria-labelledby="exe-prompt-title" aria-describedby="exe-prompt-location">
      <div class="exe-prompt-header">
        <div>
          <div class="exe-prompt-title" id="exe-prompt-title" translate="no">${esc(exeName)}</div>
          <div class="exe-prompt-subtitle" id="exe-prompt-location" translate="no">${esc(inspect.folder_path)}</div>
        </div>
      </div>
      ${busy ? `
        <div class="exe-prompt-busy" data-testid="exe-prompt-busy" role="status">
          ${busyRing}
          <div>${esc(busyMessage ?? '여는 중…')}</div>
        </div>
      ` : `
        <label class="installer-path-label" for="exe-prompt-name">이름</label>
        <input id="exe-prompt-name" class="installer-path-input" data-exe-name data-testid="exe-prompt-name" value="${esc(name)}" autocomplete="off" spellcheck="false">
        <div class="installer-choice-sub">추가하면 앱 보관함에서 언제든 다시 열 수 있습니다.</div>
      `}
      ${error ? `<div class="wizard-error" data-testid="exe-prompt-error">${esc(error)}</div>` : ''}
      <div class="exe-prompt-footer">
        <button type="button" class="btn-text" data-exe-action="installer" data-testid="exe-action-installer"${busy ? ' disabled' : ''}>설치 프로그램으로 실행</button>
        <span class="exe-prompt-footer-actions">
          <button type="button" class="btn-sm" data-exe-action="cancel"${busy ? ' disabled' : ''}>취소</button>
          <button type="button" class="btn-sm" data-exe-action="quick-run-unregistered" data-testid="exe-action-quick-run"${busy ? ' disabled' : ''}>한 번만 실행</button>
          <button type="button" class="btn-primary btn-sm" data-exe-action="register-and-run" data-testid="exe-action-register-and-run"${busy ? ' disabled' : ''}>추가하고 실행</button>
        </span>
      </div>
    </div>
  `;

  const nameInput = overlay.querySelector<HTMLInputElement>('[data-exe-name]');
  nameInput?.addEventListener('input', () => {
    modalState.installName = nameInput.value;
  });

  overlay.querySelector<HTMLButtonElement>('[data-exe-action="cancel"]')?.addEventListener('click', () => {
    if (modalState.busy) return;
    state.exePromptModal = undefined;
    render(root, state);
  });

  overlay.querySelector<HTMLButtonElement>('[data-exe-action="register-and-run"]')?.addEventListener('click', () => {
    void executeQuickLaunchExe(state, root, inspect, 'register-and-run');
  });
  overlay.querySelector<HTMLButtonElement>('[data-exe-action="quick-run-unregistered"]')?.addEventListener('click', () => {
    void executeQuickLaunchExe(state, root, inspect, 'quick-run-unregistered');
  });
  overlay.querySelector<HTMLButtonElement>('[data-exe-action="installer"]')?.addEventListener('click', () => {
    openWizardAsInstaller(state, root, exePath, modalState.installName);
  });

  return overlay;
}
