import { availableSources } from './shelfSources';
import { handleOpenedOrDroppedFile } from './quickLaunch';
import { availableStorageHosts, openExternalDrivesModal } from './externalDrives';
import type { RecipeInstallerSelection } from '../bridge/types';
import { labelDialog } from '../runtime/dialogFocus';
import { beginEvents,installSignal } from './recipeEvents';
import { confirmOperation } from './operationReview';
import { rememberInstall, bindRegistration } from '../community/recipeApplication';
import { installControls } from './installControls';
import { observer } from './observers';
import { access } from './access';
import { chooseDisplay } from './displays';
import { begin, mark, phase as recordPhase, showTrace } from '../community/recording';
import { recipeSignIn, renderLauncherCertConsentHtml, trustAfterSetup } from './launcherTrust';
import { addProfileOptions, installFolderOn, readFolder, rememberFolder, destinationAvailable, folderOptions, wireFolderOptions } from './installOptions';
import { parseRecipe } from '../community/recipe';
import { scanFolderNotice } from '../community/installOptions';
import { localDriveScans, localFlows, localScans } from '../community/own';
import { installationRecipe } from '../community/installationRecipe';
import { installComponent, applyNewSettings, SettingsChanged, pin, settingsSummary } from '../community/installed';
import { LauncherPlan } from '../community/automate';
import { recipeExtension } from '../community/recipeExtension';
import { gamePicker } from '../community/play';
import { setupMessage } from '../community/setupMessage';
import messages from '../community/setupMessages.json';
import { bindGuidance, guidance, recipeOptions, registeredOptions, resetGuidance } from './recipeGuidance';
import { runRules } from '../community/run';
import { workspace } from '../community/settingsCopies';
import { openCommunity } from '../community/page';
import { installerSlot, reviewDigest, portableTarget, readEnvironment, relativeExecutable, shortcutRequest } from '../community/environment';
import { trText } from '../i18n';
import { distinctLaunchCandidates, shortcutToOffer } from '../runtime/shortcutChoice';
import type { AppInstance, CustomInstallPhase, CustomInstallRequest, CustomLaunchTargetRequest } from '../bridge/types';
import { friendlyErrorMessage } from '../runtime/errorCopy';
import { installPhaseCopy, renderRuntimeBytes, runtimeInstallPhaseLabels, syncLoopAnimations } from '../runtime/progress';
import {
  type AppEntry,
  type AppState,
  type CustomInstallStep,
  type CustomInstallWizardState,
  WINDOWS_LOCALE_OPTIONS,
  defaultCustomInstallState,
  resetCustomInstall,
} from './state';
import { actionFailedMessage, esc, programPathLabel, setFeedback } from './uiKit';
import {
  actionGlyph, INSTALLER_ICON_HTML,
  PLUS_ICON_HTML,
  iconLabelContentHtml,
} from './iconsHtml';
import { environmentName, localizedAppName, unfinishedInstallLabel, isWaitingForRegistration } from './appModel';
import { librarySymbol } from './libraryPresentation';
import { findLauncherCatalogEntry } from './launcherCatalog';
import { doUninstall } from './lifecycle';
import { refreshStateFromBridge } from './sync';
import {
  customInstanceId,
  installFailedMessage,
  installProgressMessage,
  looksLikeWindowsInstaller,
  pathFromDragEvent,
  selectNativePath,
  splitInstallerArgs,
  trackInstallProgress,
} from './install';
import { render, refreshView } from './render';
import { notify, notifyContainerUtilityResult } from './notifications';
import { attachWindowsPanel, renderWindowsPanelHtml } from './windowsPanel';

// ─── Custom install wizard ───────────────────────────────────────────────
// Five steps. The pane reads state.customInstall on every render, so a
// transition changes that and calls render().

export function renderCustomInstallPane(state: AppState, root: HTMLElement): HTMLElement {
  const view = document.createElement('div');
  view.className = 'app-detail custom-install-detail';
  const wizard = state.customInstall;
  view.dataset.installStep = wizard.step;
  if (!wizard.recipeDialog && wizard.step !== 'done' && wizard.step !== 'drop') view.innerHTML = `
    <div class="app-detail-header">
      <div class="app-detail-icon" aria-hidden="true">+</div>
      <div>
        <div class="app-detail-name" data-view-heading role="heading" aria-level="1" tabindex="-1">Add Windows app</div>
        <div class="app-detail-sub">Install from an installer or folder you already have.</div>
      </div>
    </div>
    ${renderWizardStepperHtml(wizard.step, wizard.webStart)}
  `;

  const body = document.createElement('div');
  body.className = 'app-detail-body custom-install-body';
  switch (wizard.step) {
    case 'drop':
      body.append(renderWizardStepDrop(state, root));
      break;
    case 'confirm':
      body.append(renderWizardStepConfirm(state, root));
      break;
    case 'installing':
      body.append(renderWizardStepInstalling(state, root));
      break;
    case 'installer-finished':
      body.append(renderWizardStepInstallerFinished(state, root));
      break;
    case 'pick-launch':
      body.append(renderWizardStepPickLaunch(state, root));
      break;
    case 'web-links':
      body.append(renderWizardStepWebLinks(state, root));
      break;
    case 'done':
      body.append(renderWizardStepDone(state, root));
      break;
  }
  view.append(body);
  return view;
}

export function recipeInstallation(state: AppState, root: HTMLElement, dialog: HTMLDialogElement) {
  const wizard = state.customInstall;
  const close = () => {
    if (state.customInstall !== wizard || wizard.registering || wizard.finishingRecipe) return;
    dialog.close();
    state.customInstallOpen = false;
    if (wizard.step !== 'installing') resetCustomInstall(state);
    render(root, state);
  };
  dialog.className = 'recipe-install-dialog';
  dialog.setAttribute('aria-modal', 'true');
  dialog.oncancel = e => { e.preventDefault(); close(); };
  dialog.onkeydown = e => { if (e.key === 'Escape') e.stopPropagation(); };
  const header = document.createElement('header');
  header.innerHTML = `<h2 translate="no">${esc(wizard.communityTemplate?.title || wizard.displayName)}</h2>
    <button type="button" class="action-icon panel-close" aria-label="${esc(trText('닫기'))}">${actionGlyph('close', trText('닫기'))}</button>`;
  header.querySelector('button')!.onclick = close;
  const pane = wizard.step === 'drop' ? document.createElement('div') : renderCustomInstallPane(state,root);
  if (wizard.step === 'drop') {
    pane.className = 'recipe-install-result';
    const message = document.createElement('p');
    message.setAttribute('role','alert');
    message.dataset.testid = 'wizard-install-error';
    message.textContent = wizard.installError ?? '';
    const dismiss = document.createElement('button');
    dismiss.className = 'btn-primary';
    dismiss.textContent = trText('닫기');
    dismiss.onclick = close;
    pane.append(message,dismiss);
  }
  syncLoopAnimations(pane);
  dialog.replaceChildren(header,pane);
  labelDialog(dialog,header.querySelector('h2')!);
}

/** The AppData folders a recipe's library script asks to read, named before installing. */
function declaredFolders(scan?: string) {
  const notice = scanFolderNotice(scan);
  return notice ? `<p class="installer-consent">${esc(notice)}</p>` : '';
}

function renderWizardStepperHtml(current: CustomInstallStep, webStart = false): string {
  const registrationStep = webStart ? 'web-links' : 'pick-launch';
  const order: CustomInstallStep[] = ['drop', 'confirm', 'installing', registrationStep, 'done'];
  const labels: Record<CustomInstallStep, string> = {
    'drop': '1. Drop',
    'confirm': '2. Confirm',
    'installing': '3. Install',
    'installer-finished': '3. Install',
    'pick-launch': '4. Pick app',
    'web-links': '4. 웹 연결',
    'done': '5. Done'
  };
  const currentIdx = order.indexOf(current === 'installer-finished' ? registrationStep : current);
  return `
    <div class="wizard-stepper" aria-label="Wizard progress">
      ${order.map((s, i) => {
        const cls = i < currentIdx ? 'is-done' : i === currentIdx ? 'is-current' : '';
        return `<div class="wizard-step-pill ${cls}"${i === currentIdx ? ' aria-current="step"' : ''}>${esc(labels[s])}</div>`;
      }).join('')}
    </div>
  `;
}

/** Installed Windows environments an app can be added to. */
function existingEnvironmentEntries(state: AppState): AppEntry[] {
  return state.entries.filter((e) => e.instance && (!unfinishedInstallLabel(e.instance) || isWaitingForRegistration(e.instance)));
}

/** "Add to an existing environment": the second way to add an app, next to a new
 * environment. An installer can run there, and a program that is already
 * installed can be registered. */
// Arguments can contain personal information. Keep them only for this wizard.
type ExistingTarget = {
  account: string;
  open: boolean;
  selected?: string;
  args: Map<string, string>;
  pending?: string;
};
const existingTargets = new WeakMap<CustomInstallWizardState, ExistingTarget>();
const targetKey = (app: AppInstance) => JSON.stringify([app.instance_id, app.created_at]);

function existingTarget(state: AppState, envs: AppEntry[]): ExistingTarget {
  const wizard = state.customInstall;
  const account = workspace(state);
  let draft = existingTargets.get(wizard);
  if (!draft || draft.account !== account) {
    const initial = !draft && wizard.existingEnvironmentId
      ? envs.find(e => e.instance!.instance_id === wizard.existingEnvironmentId)?.instance
      : !draft && envs.length === 1 ? envs[0].instance : undefined;
    draft = { account, open: !!wizard.existingEnvironmentId, selected: initial && targetKey(initial), args: new Map() };
    existingTargets.set(wizard, draft);
  }
  return draft;
}

function renderExistingEnvironmentChoiceHtml(state: AppState): string {
  const envs = existingEnvironmentEntries(state);
  const draft = existingTarget(state, envs);
  if (envs.length === 0 || !state.bridge.runContainerUtility) return '';
  if (!envs.some(e => targetKey(e.instance!) === draft.selected)) draft.selected = undefined;
  const options = envs
    .map((e) => `<option value="${esc(e.instance!.instance_id)}"${draft.selected === targetKey(e.instance!) ? ' selected' : ''}>${esc(environmentName(e.app, e.instance))}</option>`)
    .join('');
  return `
    <details class="wizard-existing-env" data-testid="wizard-existing-env"${draft.open ? ' open' : ''}>
      <summary class="wizard-existing-env-title">${librarySymbol('environment')}<span>기존 Windows 환경에 넣기</span>${librarySymbol('next')}</summary>
      <div class="wizard-existing-env-head">
        <div class="wizard-subline">같은 환경을 쓰는 앱끼리는 설치된 구성 요소와 설정을 함께 씁니다.</div>
      </div>
      <div class="wizard-existing-env-row">
        <select class="installer-path-input" data-wizard-existing-env data-testid="wizard-existing-env-select" aria-label="기존 Windows 환경에 넣기">
          <option value="" disabled${draft.selected ? '' : ' selected'}>${esc(trText('컨테이너를 선택하세요.'))}</option>${options}</select>
        <div class="wizard-existing-actions" hidden>
        <input class="installer-path-input" data-wizard-existing-args aria-label="Launch arguments" placeholder="Launch arguments" autocomplete="off" spellcheck="false">
        <button type="button" class="btn-icon-label" data-wizard-existing-util="run_installer" data-testid="wizard-existing-run-installer">${iconLabelContentHtml(INSTALLER_ICON_HTML, '설치 파일 실행…')}</button>
        <button type="button" class="btn-icon-label" data-wizard-existing-util="run_program" data-testid="wizard-existing-run-program">Run program once…</button>
        <button type="button" class="btn-icon-label" data-wizard-existing-util="add_program" data-testid="wizard-existing-add-program">${iconLabelContentHtml(PLUS_ICON_HTML, '실행 파일 등록…')}</button>
        </div>
      </div>
    </details>
  `;
}

function attachExistingEnvironmentChoice(wrap: HTMLElement, state: AppState, root: HTMLElement, fb: HTMLElement): void {
  const select = wrap.querySelector<HTMLSelectElement>('[data-wizard-existing-env]');
  const input = wrap.querySelector<HTMLInputElement>('[data-wizard-existing-args]');
  const details = select?.closest('details');
  const actions = wrap.querySelector<HTMLElement>('.wizard-existing-actions');
  if (!select || !input || !details || !actions) return;
  const wizard = state.customInstall;
  const envs = existingEnvironmentEntries(state);
  const draft = existingTarget(state, envs);
  const buttons = wrap.querySelectorAll<HTMLButtonElement>('[data-wizard-existing-util]');
  const active = () => wizard === state.customInstall && existingTargets.get(wizard) === draft && draft.account === workspace(state);
  const selected = () => envs.find(e => e.instance!.instance_id === select.value)?.instance;
  const paint = () => {
    const key = draft.selected;
    input.value = key ? draft.args.get(key) ?? '' : '';
    actions.hidden = !key;
    input.disabled = !key || !!draft.pending;
    select.disabled = !!draft.pending;
    buttons.forEach(b => b.disabled = input.disabled);
  };
  draft.open = details.open;
  details.ontoggle = () => { if (details.isConnected && active()) draft.open = details.open; };
  select.onchange = () => {
    if (!active() || draft.pending) return;
    const app = selected();
    draft.open = details.open;
    draft.selected = app && targetKey(app);
    paint();
  };
  input.oninput = () => {
    if (active() && draft.selected && !draft.pending) {
      draft.open = details.open;
      draft.args.set(draft.selected, input.value);
    }
  };
  paint();
  buttons.forEach(btn => {
    btn.onclick = async () => {
      const utility = btn.dataset.wizardExistingUtil;
      if (!utility || !active() || !wrap.isConnected || draft.pending || !state.bridge.runContainerUtility) return;
      const key = draft.selected;
      const app = selected();
      if (!app || !key || targetKey(app) !== key ||
          !existingEnvironmentEntries(state).some(e => targetKey(e.instance!) === key)) {
        draft.selected = undefined;
        select.value = '';
        paint();
        return;
      }
      if (access().refusal(state, root, {})) return;
      const label = select.selectedOptions[0]?.textContent?.trim() ?? '';
      const args = splitInstallerArgs(input.value);
      if (!args) {
        setFeedback(fb, trText('Close all quotes and remove empty arguments.'), 'is-error');
        input.focus();
        return;
      }
      draft.pending = key;
      paint();
      try {
        const res = await state.bridge.runContainerUtility({
          instance_id: app.instance_id, expected_created_at: app.created_at, utility, arguments: args,
        });
        if (res.status === 'cancelled' || !active()) return;
        draft.args.delete(key);
        await refreshStateFromBridge(state).catch(() => undefined);
        if (!active()) return;
        setFeedback(fb, '');
        notifyContainerUtilityResult(utility, res, label, state, app);
      } catch (err) {
        if (!active()) return;
        access().explained(state, root, err);
        const changed = (err as { code?: string })?.code === 'environment_changed';
        if (changed) {
          draft.selected = undefined;
          select.value = '';
          await refreshStateFromBridge(state).catch(() => undefined);
          if (!active()) return;
          if (wrap.isConnected) render(root, state);
        }
        const message = changed ? trText('컨테이너를 선택하세요.')
          : actionFailedMessage('Windows environment action', err, { showLogPath: false });
        if (wrap.isConnected) setFeedback(fb, message, 'is-error');
        else notify(message, 'error', { subject: label });
      } finally {
        draft.pending = undefined;
        if (active() && wrap.isConnected) paint();
        else if (active() && state.customInstallOpen && wizard.step === 'drop' && state.activePage === 'library') render(root, state);
      }
    };
  });
}

// ── Step 1: Drop ─────────────────────────────────────────────────────────
function renderWizardStepDrop(state: AppState, root: HTMLElement): HTMLElement {
  const wizard = state.customInstall;
  const advancedOpen = wizard.advancedOpen.drop ? ' open' : '';
  const errorBanner = wizard.installError
    ? `<div class="wizard-error" data-testid="wizard-install-error">${esc(wizard.installError)}</div>`
    : '';
  const wrap = document.createElement('div');
  wrap.className = 'wizard-step';
  wrap.innerHTML = `
    ${errorBanner}
    <div class="wizard-add-links">
      <h1 class="app-detail-name" data-view-heading tabindex="-1">Add Windows app</h1>
      ${wizard.environmentCode || wizard.launcherCatalogId || wizard.webStart ? '' : `
        <button type="button" class="btn-sm" data-testid="wizard-open-recipes">
          ${librarySymbol('community')}${esc(trText('Use a recipe'))}
        </button>`}
    </div>
    ${wizard.environmentCode ? `<p class="wizard-recipe" data-testid="wizard-recipe"><span>${esc(trText('Recipe'))} · <span translate="no" data-template-description>${
      esc(wizard.communityTemplate?.title ?? trText(readEnvironment(wizard.environmentCode)?.slot === 'folder' ? 'App or game in a folder' : 'App with a Windows installer'))}</span></span>
      <button type="button" class="btn-text" data-recipe-clear>${esc(trText('Remove'))}</button></p>` : ''}
    ${wizard.communityTemplate ? `<label class="installer-path-label" for="recipe-name">Display name</label>
      <input id="recipe-name" class="installer-path-input" data-recipe-name maxlength="70" value="${esc(wizard.recipeName ?? recipeOptions(wizard).name ?? wizard.communityTemplate.title)}">` : ''}
    ${wizard.gameLauncher ? '' : access().note(state)}
    <div class="wizard-drop-zone" data-wizard-drop>
      <div id="wizard-choices" class="wizard-headline sr-only">Choose what to install</div>
      <div class="wizard-drop-buttons" role="group" aria-labelledby="wizard-choices">
        <button type="button" class="wizard-choice" data-wizard-action="choose-file">
          ${librarySymbol('file')}<span><b>Choose installer file…</b><small translate="no">.exe · .msi</small></span></button>
        <button type="button" class="wizard-choice" data-wizard-action="choose-folder">
          ${librarySymbol('folder')}<span><b>Choose portable folder…</b><small translate="no">${esc(setupMessage(messages.folder.en).text)}</small></span></button>
      </div>
    </div>
    <div class="wizard-extra-choices">
      ${wizard.environmentCode || wizard.launcherCatalogId || wizard.webStart ? '' : `
        ${state.bridge.selectFile ? `<button type="button" class="wizard-route" data-testid="library-quick-run-exe">
          ${librarySymbol('play')}<span>${esc(trText('Run .exe…'))}</span>${librarySymbol('next')}</button>` : ''}
        ${availableSources(state).map(s => `<button type="button" class="wizard-route" data-testid="library-open-${esc(s.id)}">
          ${librarySymbol('openWindow')}<span>${esc(trText(s.addLabel))}</span>${librarySymbol('next')}</button>`).join('')}`}
      ${renderExistingEnvironmentChoiceHtml(state)}
      <details class="installer-path-advanced"${advancedOpen} data-wizard-advanced="drop">
        <summary>${librarySymbol('path')}<span>Advanced — type a path</span>${librarySymbol('next')}</summary>
        <div class="path-picker-row">
          <input class="installer-path-input" data-wizard-input="primary-path" aria-label="Path to the installer or app folder" placeholder="/Users/you/Downloads/setup.exe" value="${esc(wizard.primaryPath)}" autocomplete="off" spellcheck="false">
          <button type="button" class="btn-sm" data-wizard-action="accept-typed-path">Use</button>
        </div>
      </details>
    </div>
    <div class="wizard-feedback action-feedback"></div>
  `;
  const fb = wrap.querySelector<HTMLElement>('.wizard-feedback')!;
  const quick = wrap.querySelector<HTMLButtonElement>('[data-testid="library-quick-run-exe"]');
  if (quick) quick.onclick = async () => {
    if (quick.disabled || !state.bridge.selectFile) return;
    quick.disabled = true;
    try {
      const result = await state.bridge.selectFile();
      if (quick.isConnected && result && !result.cancelled && result.path)
        await handleOpenedOrDroppedFile(state, root, result.path);
    } catch (error) {
      if (quick.isConnected) fb.textContent = actionFailedMessage('Run .exe…', error);
    } finally { quick.disabled = false; }
  };
  for (const source of availableSources(state)) {
    wrap.querySelector(`[data-testid="library-open-${source.id}"]`)?.addEventListener('click', () => source.openPage(state, root));
  }
  wrap.querySelector('[data-testid="wizard-open-recipes"]')?.addEventListener('click', () => {
    openCommunity(state, root, true);
  });
  const recipeName = wrap.querySelector<HTMLInputElement>('[data-recipe-name]');
  if (recipeName) recipeName.oninput = () => { wizard.recipeName = recipeName.value; };
  const clearRecipe = wrap.querySelector<HTMLButtonElement>('[data-recipe-clear]');
  if (clearRecipe) clearRecipe.onclick = () => {
    wizard.recipeName = undefined;
    wizard.environmentCode = undefined;
    wizard.communityTemplate = undefined;
    wizard.installerComponent = undefined;
    wizard.installDotnetAfter = false;
    wizard.ruleStatus = undefined;
    wizard.locale = 'auto';
    render(root, state);
  };
  attachExistingEnvironmentChoice(wrap, state, root, fb);
  const drop = wrap.querySelector<HTMLElement>('[data-wizard-drop]');
  if (drop) {
    drop.addEventListener('dragover', (event) => {
      event.preventDefault();
      drop.classList.add('is-dragging');
    });
    drop.addEventListener('dragleave', () => {
      drop.classList.remove('is-dragging');
    });
    drop.addEventListener('drop', (event) => {
      event.preventDefault();
      drop.classList.remove('is-dragging');
      const path = pathFromDragEvent(event);
      if (path) {
        acceptWizardPrimaryPath(state, root, path);
      }
      // The `exevery:file-drop` listener below covers the rest.
    });
    const nativeDropHandler = (event: Event) => {
      const detail = (event as CustomEvent<{ path: string; x: number; y: number }>).detail;
      if (!detail?.path) return;
      // The shell's drop event is page-wide: react only when this drop zone is
      // under the pointer.
      const target = document.elementFromPoint(detail.x, detail.y);
      if (target && !drop.contains(target)) return;
      drop.classList.remove('is-dragging');
      acceptWizardPrimaryPath(state, root, detail.path);
    };
    window.addEventListener('exevery:file-drop', nativeDropHandler);
    // Each render adds a listener of its own, removed with its drop zone.
    const cleanup = () => window.removeEventListener('exevery:file-drop', nativeDropHandler);
    drop.addEventListener('drop-cleanup', cleanup, { once: true });
    queueMicrotask(() => {
      const observer = new MutationObserver(() => {
        if (!document.contains(drop)) {
          observer.disconnect();
          cleanup();
        }
      });
      observer.observe(document.body, { childList: true, subtree: true });
    });
  }
  wrap.querySelectorAll<HTMLButtonElement>('[data-wizard-action="choose-file"]').forEach((button) => {
    button.addEventListener('click', async () => {
      if (!state.bridge.selectFile) {
        setFeedback(fb, 'File selection is unavailable in this mode.', 'is-error');
        return;
      }
      const result = await selectNativePath(() => state.bridge.selectFile!(), fb);
      if (!result || result.cancelled || state.customInstall !== wizard || !state.customInstallOpen || wizard.step !== 'drop') return;
      acceptWizardPrimaryPath(state, root, result.path);
    });
  });
  wrap.querySelector<HTMLButtonElement>('[data-wizard-action="choose-folder"]')?.addEventListener('click', async () => {
    if (!state.bridge.selectFolder) {
      setFeedback(fb, 'Folder selection is unavailable in this mode.', 'is-error');
      return;
    }
    const result = await selectNativePath(() => state.bridge.selectFolder!(), fb);
    if (!result || result.cancelled || state.customInstall !== wizard || !state.customInstallOpen || wizard.step !== 'drop') return;
    acceptWizardPrimaryPath(state, root, result.path);
  });
  const typedPath = wrap.querySelector<HTMLInputElement>('[data-wizard-input="primary-path"]');
  if (typedPath) typedPath.oninput = () => {
    if (state.customInstall === wizard && wizard.step === 'drop') wizard.primaryPath = typedPath.value;
  };
  wrap.querySelector<HTMLButtonElement>('[data-wizard-action="accept-typed-path"]')?.addEventListener('click', () => {
    const input = wrap.querySelector<HTMLInputElement>('[data-wizard-input="primary-path"]');
    const path = input?.value.trim() ?? '';
    if (!path) {
      setFeedback(fb, 'Type or paste a path first.', 'is-error');
      return;
    }
    acceptWizardPrimaryPath(state, root, path);
  });
  wrap.querySelector<HTMLDetailsElement>('[data-wizard-advanced="drop"]')?.addEventListener('toggle', (event) => {
    state.customInstall.advancedOpen.drop = (event.currentTarget as HTMLDetailsElement).open;
  });
  if (wizard.installError) showTrace(wrap, wizard);
  return wrap;
}

// The digest identifies only this selection. The shell hashes the staged copy again.
type InstallerCheck = { path: string; pending: boolean; digest?: string };
const installerChecks = new WeakMap<CustomInstallWizardState, InstallerCheck>();

async function inspectSelection(state: AppState, root: HTMLElement, wizard: CustomInstallWizardState, check: InstallerCheck) {
  try {
    const result = await state.bridge.installerChecksum!(check.path);
    if (/^[a-f0-9]{64}$/.test(result.sha256)) check.digest = result.sha256;
  } catch {
    // The shell will request review of the staged file if inspection was unavailable.
  } finally {
    check.pending = false;
    if (state.customInstall === wizard && wizard.step === 'confirm' &&
        wizard.primaryPath === check.path && installerChecks.get(wizard) === check) refreshView(root, state);
  }
}

export function acceptWizardPrimaryPath(state: AppState, root: HTMLElement, path: string, displayName?: string, installer?: AppState['exePromptModal'], downloaded?: RecipeInstallerSelection): void {
  const wizard = state.customInstall;
  const template = readEnvironment(wizard.environmentCode ?? '');
  if (template && template.slot !== (looksLikeWindowsInstaller(path) ? 'installer' : 'folder')) {
    wizard.installError = trText(template.slot === 'folder' ? 'Choose portable folder…' : 'Choose installer file…');
    render(root, state);
    return;
  }
  if (template) wizard.locale = template.locale;
  wizard.installerReview = undefined;
  wizard.createMacShortcut = wizard.launcherSetup?.script ? parseRecipe(wizard.launcherSetup.script).shortcut : false;
  wizard.ruleStatus = undefined;
  wizard.installerComponent = undefined;
  wizard.installDotnetAfter = false;
  wizard.folderScan = (wizard.folderScan ?? 0) + 1;
  observer().chosen(wizard);
  wizard.recording = undefined;
  wizard.primaryPath = path;
  wizard.installError = undefined;
  wizard.folderExecutables = undefined;
  wizard.folderExecutablesError = undefined;
  wizard.folderExecutablesLoading = false;
  let afterRules: (() => void) | undefined;
  if (looksLikeWindowsInstaller(path)) {
    wizard.primaryKind = 'installer-file';
    beginEvents(wizard,wizard.communityTemplate);
    void installSignal(state,wizard,'installer_selected',{format:path.toLowerCase().endsWith('.msi')?'msi':'exe'});
    wizard.installType = 'single-file';
    wizard.folderExecutableOverride = '';
    if (template?.slot === 'installer' && wizard.communityTemplate?.script) {
      const scan = wizard.folderScan;
      wizard.ruleStatus = 'running';
      const current = () => state.customInstall === wizard && wizard.folderScan === scan && wizard.step === 'confirm';
      const script = wizard.communityTemplate.script;
      void runRules(script, [], path.toLowerCase().endsWith('.msi') ? 'msi' : 'exe').then(choice => {
        if (!current()) return;
        if (!downloaded?.selection && choice.locale && wizard.locale === template.locale) wizard.locale = choice.locale;
        if (choice.dotnet && !wizard.existingEnvironmentId && wizard.communityTemplate?.script === script)
          wizard.installerComponent = {script,path};
        wizard.ruleStatus = 'applied';
        if (afterRules) afterRules(); else render(root,state);
      }, () => {
        if (!current()) return;
        wizard.ruleStatus = 'failed';
        render(root,state);
      });
    }
  } else {
    wizard.primaryKind = 'portable-folder';
    wizard.installType = 'folder-manual';
    wizard.folderExecutableOverride = '';
    void loadFolderExecutablesForWizard(state, root, path);
  }
  const launcher = findLauncherCatalogEntry(wizard.launcherCatalogId);
  wizard.displayName = displayName ?? (wizard.recipeName?.trim() || recipeOptions(wizard).name || wizard.communityTemplate?.title) ?? (launcher ? trText(launcher.name) : deriveDisplayNameFromPath(path));
  wizard.instanceId = customInstanceId(wizard.launcherSetup ? 'luau-' + wizard.launcherSetup.id : launcher?.id ?? wizard.displayName);
  if (!wizard.launcherRecipe) readFolder(wizard);
  if (installer?.inspect.exe_path === path && template?.slot === 'installer') {
    wizard.createMacShortcut = !!installer.installShortcut;
    const drive = installer.installDrive;
    const folder = installer.installSubfolder ?? (drive ? installFolderOn(drive,wizard.displayName).slice(3) : '');
    wizard.installDriveId = installer.installDriveId;
    wizard.installFolderHint = drive || folder ? (drive || 'C:').replace(/:?$/,':') + '\\' + folder.replaceAll('/','\\') : undefined;
  }
  wizard.step = 'confirm';
  installerChecks.delete(wizard);
  const choice = downloaded?.selection;
  if (choice && wizard.recipeDialog && downloaded.path === path && wizard.primaryKind === 'installer-file') {
    wizard.displayName = choice.name.trim() || wizard.displayName;
    wizard.openAfterSetup = choice.start && !wizard.webStart;
    wizard.createMacShortcut = choice.shortcut && !wizard.webStart;
    wizard.locale = choice.locale;
    wizard.scanDrivesAllowed = choice.drives ? wizard.communityTemplate : undefined;
    const signIn = wizard.launcherSetup && recipeSignIn(state, wizard.communityTemplate);
    wizard.signInConsent = choice.trustSignIn && choice.signInID === signIn?.id ? signIn?.id : undefined;
    wizard.installOptions = {library:choice.library};
    const digest = downloaded.installerDigest;
    const proceed = () => {
      if (wizard.ruleStatus === 'running') {
        afterRules = () => { if (!proceed()) render(root,state); };
        return true;
      }
      // Older panels do not show the folder scope. Keep the full review in that case.
      const notice = scanFolderNotice(wizard.communityTemplate && localScans.get(wizard.communityTemplate));
      if (notice !== choice.scanFolderNotice || signIn?.id !== choice.signInID) return false;
      if (wizard.ruleStatus === 'failed' || !choice.install || !digest || !/^[a-f0-9]{64}$/.test(digest) ||
          !destinationAvailable(state,wizard) || !wizard.displayName ||
          state.entries.some(e => e.instance?.instance_id === wizard.instanceId)) return false;
      const library = wizard.installOptions?.library;
      if (library && !state.prefixLibraries?.some(l => l.connected && l.id === library)) return false;
      installerChecks.set(wizard,{path,pending:false,digest});
      void runWizardInstall(state,root,undefined,digest);
      return true;
    };
    const host = availableStorageHosts(state).find(h => 'host:' + h.id === choice.library);
    const pickFolder = choice.library === 'pick:';
    if (host || pickFolder) {
      wizard.installOptions.library = undefined;
      void openExternalDrivesModal(state,root,'storage',id => {
        if (state.customInstall !== wizard || !state.customInstallOpen || wizard.step !== 'confirm') return;
        wizard.installOptions = {library:id};
        queueMicrotask(() => {
          if (state.customInstall === wizard && state.customInstallOpen && wizard.step === 'confirm' && !proceed())
            render(root,state);
        });
      },host,pickFolder);
      if (digest && /^[a-f0-9]{64}$/.test(digest)) installerChecks.set(wizard,{path,pending:false,digest});
      return;
    }
    if (proceed()) return;
  }
  if (wizard.primaryKind === 'installer-file' && state.bridge.installerChecksum &&
      (wizard.launcherSetup || (template?.slot === 'installer' && !template.sha256))) {
    const check = { path, pending: true };
    installerChecks.set(wizard, check);
    void inspectSelection(state, root, wizard, check);
  }
  render(root, state);
}

async function loadFolderExecutablesForWizard(state: AppState, root: HTMLElement, folderPath: string): Promise<void> {
  const wizard = state.customInstall;
  const scan = wizard.folderScan;
  const template = wizard.communityTemplate;
  const current = () => wizard.primaryPath === folderPath && wizard.folderScan === scan
    && wizard.communityTemplate === template && state.customInstall === wizard;
  if (!state.bridge.listFolderExecutables) {
    if (template?.script) wizard.ruleStatus = 'failed';
    return;
  }
  wizard.folderExecutablesLoading = true;
  render(root, state);
  try {
    const resp = await state.bridge.listFolderExecutables(folderPath);
    if (!current()) return;
    if (Array.isArray(resp?.executables)) {
      if (template?.script && wizard.step === 'confirm') {
        wizard.ruleStatus = 'running';
        render(root,state);
        const paths = resp.executables.map(e=>e.relative_path);
        try {
          const choice = await runRules(template.script,paths);
          if (!current() || wizard.step !== 'confirm') return;
          if (choice.index !== undefined && !wizard.folderExecutableOverride) wizard.folderExecutableOverride = paths[choice.index];
          if (choice.locale && wizard.locale === readEnvironment(template.code)?.locale) wizard.locale = choice.locale;
          if (choice.shortcut !== undefined && state.bridge.runContainerUtility) wizard.createMacShortcut = choice.shortcut;
          wizard.ruleStatus = 'applied';
        } catch {
          if (!current()) return;
          wizard.ruleStatus = 'failed';
        }
      }
      wizard.folderExecutables = resp.executables;
      // One .exe is not a choice; preselect it (still visible and changeable).
      if (resp.executables.length === 1 && !wizard.folderExecutableOverride.trim()) {
        wizard.folderExecutableOverride = resp.executables[0].relative_path;
      }
      wizard.folderExecutablesError = resp.executables.length === 0
        ? 'No .exe found in this folder. Type the relative executable path below.'
        : undefined;
    } else {
      if (template?.script) wizard.ruleStatus = 'failed';
      wizard.folderExecutables = undefined;
    }
  } catch {
    if (!current()) return;
    if (template?.script) wizard.ruleStatus = 'failed';
    wizard.folderExecutables = undefined;
  } finally {
    if (current()) {
      wizard.folderExecutablesLoading = false;
      render(root, state);
    }
  }
}

export function deriveDisplayNameFromPath(path: string): string {
  const leaf = path.split('/').filter(Boolean).pop() ?? '';
  // "Example_Installer_KR.exe" names the app, not the installer: the words that
  // say "installer" go wherever they stand.
  const stripped = leaf
    .replace(/\.(exe|msi|bat|cmd|zip)$/i, '')
    .split(/[-_\s]+/)
    .filter((w) => !/^(installer|setup|install)$/i.test(w))
    .join(' ')
    .trim();
  return stripped || 'My Windows App';
}

// ── Step 2: Confirm ──────────────────────────────────────────────────────
function renderWizardStepConfirm(state: AppState, root: HTMLElement): HTMLElement {
  const wizard = state.customInstall;
  const check = installerChecks.get(wizard);
  const review = wizard.installerReview;
  const digest = review?.actual ?? check?.digest;
  const changed = review?.changed;
  const advancedOpen = wizard.advancedOpen.confirm ? ' open' : '';
  const summary = wizard.primaryKind === 'installer-file'
    ? 'Installing creates a Windows environment. The installer size covers the download only.'
    : 'Select the executable (.exe) inside the folder to run or register.';
  const duplicateFolder = wizard.environmentCode && wizard.installType === 'folder-manual'
    && state.entries.some(e => e.instance?.source_folder === wizard.primaryPath);
  const folderCandidates = wizard.folderExecutables ?? [];
  const folderCandidatesListHtml = wizard.folderExecutablesLoading
    ? `<div class="candidate-loading" data-testid="wizard-folder-exe-loading">Scanning folder for .exe files…</div>`
    : folderCandidates.length > 0
      ? `<div class="candidate-list folder-exe-list" data-testid="wizard-folder-exe-list">${folderCandidates.map((c) => {
          const isSelected = wizard.folderExecutableOverride === c.relative_path ? ' is-selected' : '';
          return `
            <button type="button" class="candidate-row${isSelected}" data-wizard-folder-exe="${esc(c.relative_path)}">
              <div class="candidate-name">${esc(c.name)}</div>
              <div class="candidate-path">${esc(c.relative_path)}</div>
            </button>
          `;
        }).join('')}</div>`
      : wizard.folderExecutablesError
        ? `<div class="candidate-empty">${esc(wizard.folderExecutablesError)}</div>`
        : '';
  const folderExecSectionHtml = wizard.installType === 'folder-manual' ? `
    <div class="wizard-folder-exe-section">
      <label class="installer-path-label" for="wizard-folder-exe">Executable inside folder (manual selection)</label>
      ${folderCandidatesListHtml}
      <input id="wizard-folder-exe" class="installer-path-input" data-wizard-input="folder-executable" placeholder="Select from list above or type relative path (e.g. game.exe)" value="${esc(wizard.folderExecutableOverride)}" autocomplete="off" spellcheck="false">
    </div>
  ` : '';

  const wrap = document.createElement('div');
  wrap.className = 'wizard-step';
  wrap.innerHTML = `
    ${wizard.communityTemplate ? `<div data-template-description translate="no">${esc(wizard.communityTemplate.title)} · v${Number(wizard.communityTemplate.revision)}</div>` : ''}
    ${wizard.communityTemplate?.script && !wizard.launcherSetup ? `<details><summary>${esc(wizard.ruleStatus === 'failed'
      ? trText('Rules unavailable. Check settings manually.')
      : wizard.ruleStatus === 'applied' ? trText('Luau rules applied · Review settings')
      : trText('Checking Luau rules…'))}</summary><pre data-template-description translate="no">${esc(wizard.communityTemplate.script)}</pre></details>` : ''}
    <div class="wizard-summary-card">
      <div class="wizard-summary-row"><span class="wizard-summary-key">Selected item</span><span class="wizard-summary-val" data-testid="wizard-confirm-source">${esc(wizard.recipeDialog ? wizard.primaryPath.split('/').pop()! : wizard.primaryPath)}</span></div>
      ${wizard.recipeDialog ? '' : `<div class="wizard-summary-row"><span class="wizard-summary-key">Type</span><span class="wizard-summary-val is-text">${esc(wizard.primaryKind === 'installer-file' ? 'Installer file' : 'Portable folder')}</span></div>
      <div class="wizard-summary-note">${esc(summary)}</div>`}
      ${check?.pending ? `<div class="wizard-summary-note" role="status">${esc(trText('Loading…'))}</div>` : ''}
      ${digest ? `<div class="${changed ? 'wizard-error' : 'wizard-summary-note'}" ${changed ? 'role="alert"' : ''} data-installer-review>
        ${esc(trText(changed ? 'The installer has changed.' : 'Only install this file if you trust its source. This recipe has no reference checksum.'))}
        <details${changed ? ' open' : ''}><summary>SHA-256</summary><code style="overflow-wrap:anywhere;user-select:text;-webkit-user-select:text" translate="no">${esc(digest)}</code></details>
        ${changed ? `<label><input type="checkbox" role="switch" data-approve-installer${review?.accepted ? ' checked' : ''}> ${esc(trText('Use this file for this installation'))}</label>` : ''}
      </div>` : ''}
    </div>
    <label class="installer-path-label" for="wizard-display-name">Display name</label>
    <input id="wizard-display-name" class="installer-path-input" data-wizard-input="display-name" value="${esc(wizard.displayName)}" autocomplete="off" spellcheck="false">
    ${wizard.recipeDialog ? '' : `<div class="wizard-instance-hint"><span>Instance ID</span>: <code>${esc(wizard.instanceId)}</code></div>`}
    <label class="installer-path-label" for="wizard-locale">Windows language</label>
    <select id="wizard-locale" class="installer-path-input" data-wizard-input="locale" data-testid="wizard-locale-select">
      ${WINDOWS_LOCALE_OPTIONS.map((o) => `<option value="${esc(o.value)}"${wizard.locale === o.value ? ' selected' : ''}>${esc(o.label)}</option>`).join('')}
    </select>
    <div class="wizard-summary-note">The installer and the app run under this language. You can change it later in the app's settings.</div>
    ${folderExecSectionHtml}
    ${wizard.existingEnvironmentId ? '' : '<div data-launcher-location></div>'}
    ${wizard.launcherSetup ? renderLauncherCertConsentHtml(state, recipeSignIn(state, wizard.communityTemplate)?.id ?? wizard.launcherSetup.id, !!wizard.signInConsent) : ''}
    ${duplicateFolder ? `<label class="installer-path-label"><input type="checkbox" role="switch" data-new-copy> ${esc(trText('Create another copy of this folder?'))}</label>` : ''}
    ${wizard.launcherRecipe ? `<details${wizard.recipeDialog ? '' : ' open'}><summary>Luau</summary><pre translate="no" style="max-height:14rem;overflow:auto;white-space:pre-wrap;overflow-wrap:anywhere">${esc(wizard.launcherRecipe)}</pre></details>` : folderOptions(state, wizard)}
    ${wizard.installError ? `<div class="wizard-error" role="alert">${esc(wizard.installError)}</div>` : ''}
    ${observer().installOptions(state, wizard)}
    ${(wizard.launcherSetup?.script && parseRecipe(wizard.launcherSetup.script).dotnet || installerComponent(wizard)) && state.bridge.installDotnet ?
      `<label class="installer-consent"><input type="checkbox" role="switch" data-install-dotnet ${wizard.installDotnetAfter?'checked':''}>${esc(trText('Microsoft .NET Framework 넣기'))}</label>`:''}
    ${wizard.launcherSetup && state.bridge.setContainerConfig && settingsSummary(wizard.launcherSetup) ?
      `<label class="installer-consent"><input type="checkbox" role="switch" data-apply-settings ${wizard.applyRecipeSettings?'checked':''}>${esc(trText('Use as defaults for all programs in this new Windows environment'))} · ${esc(settingsSummary(wizard.launcherSetup))}</label>`:''}
    ${wizard.communityTemplate && localDriveScans.has(wizard.communityTemplate) ? `<label class="installer-consent"><input type="checkbox" role="switch" data-scan-drives ${wizard.scanDrivesAllowed === wizard.communityTemplate ? 'checked' : ''}>${esc(trText('Let this recipe read connected drives to find installed games'))}</label>` : ''}
    ${declaredFolders(wizard.communityTemplate && localScans.get(wizard.communityTemplate))}
    ${wizard.launcherSetup && !wizard.webStart ? `<label class="installer-consent"><input type="checkbox" role="switch" data-open-after ${wizard.openAfterSetup ? 'checked' : ''}>${esc(trText('Open after setup'))}</label>` : ''}
    ${!wizard.webStart && recipeOptions(wizard).shortcut!=='ask' && state.bridge.runContainerUtility ? `<label class="installer-path-label"><input type="checkbox" role="switch" data-mac-shortcut ${wizard.communityTemplate?.script && wizard.folderExecutablesLoading ? 'disabled' : ''} ${wizard.createMacShortcut ? 'checked' : ''}> ${esc(trText('Mac 응용 프로그램(.app)으로 내보내기'))}</label>` : ''}
    <details class="installer-path-advanced"${advancedOpen} data-wizard-advanced="confirm">
      <summary>Advanced options</summary>
      <div class="wizard-advanced-grid">
        <label class="installer-path-label" for="wizard-install-mode">Install mode</label>
        <select id="wizard-install-mode" class="installer-path-input" data-wizard-input="install-mode">
          <option value="semi-automatic"${wizard.installMode === 'semi-automatic' ? ' selected' : ''}>Semi-automatic (recommended)</option>
          <option value="automatic"${wizard.installMode === 'automatic' ? ' selected' : ''}>Automatic (silent)</option>
        </select>
        ${wizard.launcherRecipe ? '' : `<label class="installer-path-label" for="wizard-installer-args">Installer arguments</label>
        <input id="wizard-installer-args" class="installer-path-input" data-wizard-input="installer-args" placeholder="/S /norestart" value="${esc(wizard.installerArgs)}" autocomplete="off" spellcheck="false">`}
        <label class="installer-path-label" for="wizard-instance-id">Override instance ID</label>
        <input id="wizard-instance-id" class="installer-path-input" data-wizard-input="instance-id" value="${esc(wizard.instanceId)}" autocomplete="off" spellcheck="false">
      </div>
    </details>
    <div class="wizard-actions">
      <button type="button" class="btn-sm" data-wizard-action="back-to-drop">${wizard.recipeDialog ? esc(trText('Cancel')) : 'Back'}</button>
      <button type="button" class="btn-primary" data-wizard-action="start-install"${check?.pending || (wizard.communityTemplate?.script && (wizard.folderExecutablesLoading || wizard.ruleStatus === 'running')) ? ' disabled' : ''}>${digest && !changed ? esc(trText('Install this file')) : 'Install'}</button>
    </div>
    <div class="wizard-feedback action-feedback"></div>
  `;
  const fb = wrap.querySelector<HTMLElement>('.wizard-feedback')!;
  wrap.querySelectorAll<HTMLButtonElement>('[data-wizard-folder-exe]').forEach((btn) => {
    btn.addEventListener('click', () => {
      wizard.folderExecutableOverride = btn.dataset.wizardFolderExe ?? '';
      render(root, state);
    });
  });
  // Keep typed values in state, so re-renders do not lose them.
  wrap.querySelectorAll<HTMLInputElement | HTMLSelectElement>('[data-wizard-input]').forEach((el) => {
    el.addEventListener('change', () => {
      const key = el.dataset.wizardInput!;
      const value = el.value.trim();
      switch (key) {
        case 'display-name':
          wizard.displayName = value;
          if (!wizard.advancedOpen.confirm && !wizard.launcherSetup) wizard.instanceId = customInstanceId(value);
          break;
        case 'folder-executable': wizard.folderExecutableOverride = value; break;
        case 'install-mode': wizard.installMode = value as 'automatic' | 'semi-automatic'; break;
        case 'installer-args': wizard.installerArgs = value; break;
        case 'locale': wizard.locale = value || 'auto'; break;
        case 'instance-id': wizard.instanceId = value; break;
      }
    });
  });
  wrap.querySelector<HTMLDetailsElement>('[data-wizard-advanced="confirm"]')?.addEventListener('toggle', (event) => {
    state.customInstall.advancedOpen.confirm = (event.currentTarget as HTMLDetailsElement).open;
  });
  const locationHost = wrap.querySelector<HTMLElement>('[data-launcher-location]');
  if (locationHost) addProfileOptions(state, wizard, root, locationHost, true);
  wireFolderOptions(state, root, wrap, wizard);
  observer().wireInstall(state, wizard, wrap);
  const dotnet = wrap.querySelector<HTMLInputElement>('[data-install-dotnet]');
  if (dotnet) dotnet.onchange = () => { wizard.installDotnetAfter = dotnet.checked; };
  const settings = wrap.querySelector<HTMLInputElement>('[data-apply-settings]');
  if (settings) settings.onchange = () => { wizard.applyRecipeSettings = settings.checked; };
  const signIn = wrap.querySelector<HTMLInputElement>('[data-launcher-cert-consent]');
  if (signIn) signIn.onchange = () => { wizard.signInConsent = signIn.checked ? signIn.dataset.launcherCertConsent : undefined; };
  const scanDrives = wrap.querySelector<HTMLInputElement>('[data-scan-drives]');
  if (scanDrives) scanDrives.onchange = () => { wizard.scanDrivesAllowed = scanDrives.checked ? wizard.communityTemplate : undefined; };
  const openAfter = wrap.querySelector<HTMLInputElement>('[data-open-after]');
  if (openAfter) openAfter.onchange = () => { wizard.openAfterSetup = openAfter.checked; };
  const shortcut = wrap.querySelector<HTMLInputElement>('[data-mac-shortcut]');
  if (shortcut) shortcut.onchange = () => { wizard.createMacShortcut = shortcut.checked; };
  wrap.querySelector<HTMLButtonElement>('[data-wizard-action="back-to-drop"]')?.addEventListener('click', () => {
    if (wizard.recipeDialog) {
      state.customInstallOpen = false;
      resetCustomInstall(state);
      render(root,state);
      return;
    }
    installerChecks.delete(wizard);
    wizard.installerReview = undefined;
    wizard.folderScan = (wizard.folderScan ?? 0) + 1;
    wizard.installFolderHint = undefined;
    wizard.installDriveId = undefined;
    wizard.openAfterSetup = undefined;
    wizard.installerComponent = undefined;
    wizard.installDotnetAfter = false;
    if (wizard.launcherSetup) {
      wizard.launcherSetup = undefined;
      wizard.launcherRecipe = undefined;
      wizard.installOptions = undefined;
      wizard.launcherCatalogId = undefined;
      wizard.webStart = false;
      wizard.gameLauncher = false;
      wizard.communityTemplate = undefined;
      wizard.applyRecipeSettings = false;
      wizard.rememberFolder = false;
    }
    wizard.step = 'drop';
    render(root, state);
  });
  const consent = wrap.querySelector<HTMLInputElement>('[data-approve-installer]');
  if (consent && review) consent.onchange = () => { review.accepted = consent.checked; };
  wrap.querySelector<HTMLButtonElement>('[data-wizard-action="start-install"]')?.addEventListener('click', () => {
    if (state.customInstall !== wizard || wizard.step !== 'confirm' || wizard.installerReview !== review ||
        installerChecks.get(wizard) !== check || check?.pending || (check && check.path !== wizard.primaryPath)) return;
    // Read the fields once more: `change` may not have fired for the last one.
    wrap.querySelectorAll<HTMLInputElement | HTMLSelectElement>('[data-wizard-input]').forEach((el) => {
      const key = el.dataset.wizardInput!;
      const value = el.value.trim();
      switch (key) {
        case 'display-name': wizard.displayName = value; break;
        case 'folder-executable': wizard.folderExecutableOverride = value; break;
        case 'install-mode': wizard.installMode = value as 'automatic' | 'semi-automatic'; break;
        case 'installer-args': wizard.installerArgs = value; break;
        case 'locale': wizard.locale = value || 'auto'; break;
        case 'instance-id': wizard.instanceId = value; break;
      }
    });
    if (!wizard.displayName) {
      setFeedback(fb, 'Display name is required.', 'is-error');
      return;
    }
    // A portable folder runs the .exe the user picks; nothing is assumed.
    if (wizard.installType === 'folder-manual' && !relativeExecutable(wizard.folderExecutableOverride)) {
      setFeedback(fb, 'Please select an executable (.exe) from the folder list or enter its path.', 'is-error');
      return;
    }
    if (!destinationAvailable(state, wizard)) {
      const field = wrap.querySelector<HTMLInputElement>('[data-location]');
      field?.setAttribute('aria-invalid', 'true');
      field?.focus();
      setFeedback(fb, trText('Choose a connected drive and a valid folder.'), 'is-error');
      return;
    }
    if (changed && !consent?.checked) {
      setFeedback(fb, trText('Use this file for this installation'), 'is-error');
      return;
    }
    if (duplicateFolder && !wrap.querySelector<HTMLInputElement>('[data-new-copy]')?.checked) {
      setFeedback(fb, trText('Create another copy of this folder?'), 'is-error');
      return;
    }
    if ((wizard.environmentCode || wizard.launcherSetup) && state.entries.some(e => e.instance?.instance_id === wizard.instanceId)) {
      setFeedback(fb, trText('Choose another instance ID.'), 'is-error');
      return;
    }
    if (!wizard.instanceId) wizard.instanceId = customInstanceId(wizard.displayName);
    const library = wizard.installOptions?.library;
    if (library && !state.prefixLibraries?.some(l => l.id === library && l.connected)) {
      setFeedback(fb, trText('미연결'), 'is-error');
      return;
    }
    wizard.signInConsent = signIn?.checked ? signIn.dataset.launcherCertConsent : undefined;
    void runWizardInstall(state, root, review, review ? undefined : digest);
  });
  return wrap;
}

// ── Step 3: Installing ───────────────────────────────────────────────────
/** When to press Finish installation: it closes whatever the installer left
 *  open, so pressed too early it cuts a launcher off during its first run. */
const FINISH_INSTALL_WHEN = 'Press it once the program the installer opened has finished setting up. For a launcher, that is when its sign-in screen appears. Pressing it earlier closes that program in the middle of its work.';



function currentInstallPhase(inst: AppInstance): CustomInstallPhase {
  if (inst.install_phase === 'cancelling' || inst.install_phase === 'ready_to_finish' || inst.install_phase === 'finishing') return inst.install_phase;
  if (inst.onboarding_state?.startsWith('install_running')) return 'installing';
  if (inst.onboarding_state === 'discovery_running' || inst.onboarding_state === 'verification_running') return 'finishing';
  return inst.install_phase ?? 'preparing';
}

function renderRuntimePhases(phases: CustomInstallPhase[] | undefined, current: CustomInstallPhase): string {
  if (!phases?.length) return '';
  return `<ol class="install-runtime-phases" data-testid="install-runtime-phases">
    ${phases.map((phase) => `<li${phase === current ? ' aria-current="step"' : ''}>${esc(trText(installPhaseCopy[phase]).replace(/(?:…|\.\.\.)$/, ''))}</li>`).join('')}
  </ol>`;
}

// The wizard, library and taskbar all address the same job.
const pendingControls = new WeakMap<AppState, Set<string>>();
function beginInstallControl(state: AppState, id: string, row: HTMLElement) {
  const busy = pendingControls.get(state) ?? new Set<string>();
  if (!row.isConnected || busy.has(id)) return;
  busy.add(id);
  pendingControls.set(state, busy);
  const controls = row.querySelectorAll<HTMLButtonElement>(installControls);
  controls.forEach(b => b.disabled = true);
  return () => {
    busy.delete(id);
    controls.forEach(b => b.disabled = false);
  };
}

function reviewCancellation(source: HTMLButtonElement, name: string, current: () => boolean) {
  return confirmOperation(source, name, trText('Cancel installation'),
    trText('The installer will close. You may need to start the installation again.'), current);
}

async function cancelWizardInstall(state: AppState, wizard: CustomInstallWizardState, root: HTMLElement): Promise<void> {
  if (!state.bridge.controlCustomInstall || !wizard.instanceId) return;
  await state.bridge.controlCustomInstall(wizard.instanceId, 'cancel');
  if (wizard.step === 'installing') wizard.installPhase = 'cancelling';
  render(root, state);
}

const dismissedInstallActivityKey = 'exevery.dismissed-install-activity';

function dismissedInstallActivity(state: AppState): Set<string> {
  if (state.dismissedInstallActivity) return state.dismissedInstallActivity;
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(dismissedInstallActivityKey) ?? '[]');
    if (Array.isArray(saved)) {
      return state.dismissedInstallActivity = new Set(saved.filter((id): id is string => typeof id === 'string'));
    }
  } catch {
    // The current window still keeps dismissals if its storage is unavailable.
  }
  return state.dismissedInstallActivity = new Set();
}

function saveInstallDismissal(state: AppState, id: string, dismiss: boolean): void {
  const dismissed = dismissedInstallActivity(state);
  if (dismiss) dismissed.add(id);
  else if (!dismissed.delete(id)) return;
  try {
    localStorage.setItem(dismissedInstallActivityKey, JSON.stringify([...dismissed].slice(-100)));
  } catch {
    // Keep the in-memory dismissal.
  }
}

export function resumeInstallation(state:AppState, root:HTMLElement, instanceId:string, displayName:string, wizard?:CustomInstallWizardState) {
  const resumed = wizard && wizard.step !== 'done' ? wizard : {
    ...defaultCustomInstallState(), step: 'installer-finished' as const, instanceId, displayName,
  };
  state.activePage = 'library';
  state.customInstall = resumed;
  state.customInstallOpen = true;
  render(root, state);
  if (resumed.step === 'installer-finished' && !resumed.candidates && !resumed.candidatesLoading)
    void loadLaunchCandidates(state,root,instanceId,resumed);
  return resumed;
}

export function renderInstallActivity(state: AppState, root: HTMLElement, instanceId?: string): HTMLElement | undefined {
  const jobs = state.customInstalls ?? {};
  const entries = new Map(
    state.entries.flatMap((entry) => entry.instance?.profile_slug === 'raw-onboarding'
      ? [[entry.instance.instance_id, entry] as const] : [])
  );
  const ids = instanceId === undefined ? new Set([...Object.keys(jobs), ...entries.keys()]) : new Set([instanceId]);
  const rows = [...ids].flatMap((id) => {
    const entry = entries.get(id);
    const inst = entry?.instance;
    const wizard = jobs[id];
    const status = inst && unfinishedInstallLabel(inst);
    const waitingForRegistration = isWaitingForRegistration(inst);
    const continuing = wizard?.step === 'installer-finished' || wizard?.step === 'pick-launch'
      || wizard?.step === 'web-links' || waitingForRegistration;
    const isActive = wizard?.step === 'installing' || status === 'Installing…';
    const failed = !isActive && !continuing && (wizard?.installError || status);
    if (!isActive && !failed && !continuing) return [];
    if ((failed || waitingForRegistration) && instanceId === undefined && dismissedInstallActivity(state).has(id)) return [];
    const wizardPhase = wizard?.step === 'installing' ? wizard.installPhase : undefined;
    const phase = wizardPhase ?? (inst ? currentInstallPhase(inst) : 'preparing');
    const label = isActive ? installPhaseCopy[phase]
      : failed ? status ?? (wizard?.installCancelled ? 'Installation cancelled.' : 'Install failed')
      : waitingForRegistration ? 'Windows installer finished' : 'Continue setup';
    const runtimePhases = isActive ? inst?.install_runtime_phases ?? wizard?.installRuntimePhases : undefined;
    const runtimeBytes = isActive && phase in runtimeInstallPhaseLabels
      ? wizardPhase ? wizard?.installRuntimeBytes : inst?.install_runtime_bytes : undefined;
    const reason = inst?.last_error?.message ?? inst?.last_error?.category;
    const cancelled = inst?.status === 'cancelled' || wizard?.installCancelled;
    const detail = failed && !cancelled
      ? reason ? friendlyErrorMessage(reason)
        : inst?.status === 'install_cleanup_unresolved'
          ? trText('Windows environment cleanup could not be verified. Open diagnostics for details.')
          : wizard?.installError
      : undefined;
    const retry = failed && (inst ? ['plan_ready', 'failed', 'cancelled'].includes(inst.onboarding_state ?? '')
      && state.bridge.controlCustomInstall : wizard);
    const cancel = state.bridge.controlCustomInstall && (
      isActive && phase !== 'cancelling' && phase !== 'finishing' && (inst || phase === 'downloading')
      || failed && inst?.onboarding_state === 'plan_ready' && inst.status === 'install_failed');
    return [{
      id, inst, wizard, retry, cancel, continuing, isActive, label, detail, phase, runtimePhases, runtimeBytes,
      savedInstaller: failed ? inst?.saved_installer_path : undefined,
      dismissible: Boolean(failed) && instanceId === undefined,
      // The environment's own page is where an unfinished one is deleted: the
      // library row only hides it.
      removable: Boolean(failed) && instanceId !== undefined && entry ? entry : undefined,
      name: entry ? localizedAppName(entry.app, inst) : wizard?.displayName ?? id,
    }];
  });
  if (!rows.length) return undefined;

  const section = document.createElement('section');
  section.className = 'install-activity';
  section.dataset.testid = 'install-activity';
  section.innerHTML = `
    <h2 class="section-label">${esc(trText('Installations'))}</h2>
    ${rows.map((row) => `
      <div class="install-activity-row" data-install-id="${esc(row.id)}">
        <div class="install-activity-main">
          <strong translate="no">${esc(row.name)}</strong>
          <div role="status">${esc(trText(row.label))}</div>
          ${row.phase === 'ready_to_finish' ? '' : renderRuntimeBytes(row.runtimeBytes, trText(row.label), row.isActive && row.phase !== 'installing')}
          ${row.isActive && row.phase === 'installing' ? `<p>${esc(trText('Follow the steps in the Windows installer.'))}</p>` : ''}
          ${row.isActive && row.phase === 'ready_to_finish' ? `<p>${esc(trText(FINISH_INSTALL_WHEN))}</p>` : ''}
          ${renderRuntimePhases(row.runtimePhases, row.phase)}
          ${row.detail ? `<p>${esc(trText(row.detail))}</p>` : ''}
        </div>
        <div class="install-activity-actions">
          ${row.continuing ? '<button type="button" class="btn-sm" data-install-action="details">Continue setup</button>'
            : row.wizard && row.isActive ? '<button type="button" class="btn-sm" data-install-action="details">View install</button>' : ''}
          ${row.phase === 'ready_to_finish' && row.isActive && state.bridge.controlCustomInstall ? '<button type="button" class="btn-sm btn-primary" data-install-action="finish">Finish installation</button>' : ''}
          ${row.retry ? '<button type="button" class="btn-sm btn-primary" data-install-action="retry">Retry installation</button>' : ''}
          ${row.savedInstaller ? '<button type="button" class="btn-sm" data-install-action="manual">Install in a new Windows environment…</button>' : ''}
          ${row.cancel ? '<button type="button" class="btn-sm" data-install-action="cancel">Cancel installation</button>' : ''}
          ${row.dismissible ? '<button type="button" class="btn-sm" data-install-action="dismiss">Dismiss from library</button>' : ''}
          ${row.removable ? `<button type="button" class="btn-sm btn-destructive" data-install-action="delete">${esc(trText('Uninstall'))}</button>` : ''}
        </div>
        <div class="action-feedback ${esc(row.removable?.actionFeedback?.cls ?? '')}" data-install-feedback role="status">${esc(row.removable?.actionFeedback?.message ?? '')}</div>
      </div>`).join('')}
  `;
  section.querySelectorAll<HTMLElement>('[data-install-id]').forEach((element) => {
    const row = rows.find(({ id }) => id === element.dataset.installId);
    if (!row) return;
    element.querySelectorAll<HTMLButtonElement>('[data-install-action]').forEach((button) => {
      button.addEventListener('click', async event => {
        if (event.detail > 1 || !button.isConnected) return;
        const action = button.dataset.installAction;
        if (action === 'dismiss') {
          saveInstallDismissal(state, row.id, true);
          render(root, state);
          return;
        }
        if (action === 'delete' && row.removable) {
          const feedback = element.querySelector<HTMLElement>('[data-install-feedback]');
          if (!feedback) return;
          await doUninstall(state, row.removable, root, button, feedback);
          if (!row.removable.instance) delete jobs[row.id];
          return;
        }
        if (action === 'details' && (row.wizard || row.continuing)) {
          resumeInstallation(state, root, row.id, row.name, row.wizard);
          return;
        }
        if (action === 'manual' && row.savedInstaller) {
          state.activePage = 'library';
          resetCustomInstall(state);
          state.customInstallOpen = true;
          state.customInstall.locale = row.inst?.locale ?? 'auto';
          state.customInstall.gameLauncher = row.inst?.container_config?.game_launcher;
          acceptWizardPrimaryPath(state, root, row.savedInstaller, row.name);
          return;
        }
        if (action === 'retry' && !row.inst && row.wizard) {
          state.customInstall = row.wizard;
          void runWizardInstall(state, root);
          return;
        }
        if (action !== 'retry' && action !== 'cancel' && action !== 'finish' || !state.bridge.controlCustomInstall) return;
        if (action === 'cancel') {
          const step = row.wizard?.step;
          const phase = row.wizard?.installPhase;
          const created = row.inst?.created_at;
          const status = row.inst?.status;
          const stage = row.inst?.onboarding_state;
          const livePhase = row.inst && currentInstallPhase(row.inst);
          const unchanged = () => {
            const job = state.customInstalls?.[row.id];
            if (job !== row.wizard || job?.step !== step || job?.installPhase !== phase) return false;
            const live = state.entries.find(e => e.instance?.instance_id === row.id)?.instance;
            if (!row.inst || !live) return !row.inst && !live;
            return live.created_at === created && live.status === status
              && live.onboarding_state === stage && currentInstallPhase(live) === livePhase;
          };
          if (!await reviewCancellation(button, row.name, unchanged) || !unchanged()) return;
        }
        const current = state.entries.find(e => e.instance?.instance_id === row.id)?.instance;
        if (row.inst && (!current || current.created_at !== row.inst.created_at)) return;
        if (action === 'finish' && (row.wizard?.step === 'installing'
          ? row.wizard.installPhase !== 'ready_to_finish'
          : !current || currentInstallPhase(current) !== 'ready_to_finish')) return;
        const release = beginInstallControl(state, row.id, element);
        if (!release) return;
        try {
          if (action === 'cancel' && row.wizard?.step === 'installing') {
            await cancelWizardInstall(state, row.wizard, root);
            return;
          }
          await state.bridge.controlCustomInstall(row.id, action);
          if (action === 'finish' && row.wizard?.step === 'installing') row.wizard.installPhase = 'finishing';
          if (action === 'retry') saveInstallDismissal(state, row.id, false);
          await refreshStateFromBridge(state);
          if (row.wizard && row.wizard.step !== 'installing') delete jobs[row.id];
          render(root, state);
        } catch (error) {
          if (action === 'cancel' && typeof error === 'object' && error !== null
            && 'code' in error && error.code === 'custom_install_not_active') {
            await refreshStateFromBridge(state).catch(() => undefined);
            render(root, state);
            return;
          }
          const feedback = element.querySelector<HTMLElement>('[data-install-feedback]');
          if (feedback) setFeedback(feedback, actionFailedMessage(action, error), 'is-error');
        } finally {
          release();
        }
      });
    });
  });
  return section;
}

function renderWizardStepInstalling(state: AppState, root: HTMLElement): HTMLElement {
  const wizard = state.customInstall;
  const wrap = document.createElement('div');
  wrap.className = 'wizard-step';
  const stageLabel = wizard.installStage
    ? installProgressMessage(wizard.installStage)
    : wizard.installPhase
      ? trText(installPhaseCopy[wizard.installPhase])
      : trText(installPhaseCopy.preparing);
  const canCancel = state.bridge.controlCustomInstall && wizard.installPhase
    && wizard.installPhase !== 'cancelling' && wizard.installPhase !== 'preparing' && wizard.installPhase !== 'finishing';
  wrap.innerHTML = `
    <div class="wizard-installing">
      <div class="wizard-installing-header">
        <div class="wizard-installing-status">
          <div>
            <div class="wizard-installing-title"><span translate="no">${esc(wizard.displayName)}</span> <span>설치하는 중</span></div>
            <div class="wizard-installing-stage" data-testid="wizard-installing-stage" role="status">${esc(stageLabel)}</div>
          </div>
        </div>
        <div class="wizard-actions">
          ${wizard.installPhase === 'ready_to_finish' && state.bridge.controlCustomInstall ? '<button type="button" class="btn-sm btn-primary" data-wizard-finish-install>Finish installation</button>' : ''}
          ${canCancel ? '<button type="button" class="btn-sm" data-wizard-cancel-install>Cancel installation</button>' : ''}
        </div>
      </div>
      ${renderRuntimePhases(wizard.installRuntimePhases, wizard.installPhase ?? 'preparing')}
      ${renderRuntimeBytes(wizard.installPhase?.startsWith('runtime_') ? wizard.installRuntimeBytes : undefined,
        stageLabel, wizard.installPhase !== 'installing' && wizard.installPhase !== 'ready_to_finish')}
      <div class="wizard-installing-notes">
        <p data-install-guidance role="status" aria-live="polite" translate="no" hidden></p>
        <p>몇 분 걸릴 수 있습니다. 다른 화면으로 가도 설치는 계속됩니다.</p>
        ${wizard.installPhase === 'installing' && wizard.primaryKind !== 'portable-folder' ? '<p>Follow the steps in the Windows installer.</p><p>설치 프로그램이 다른 창(런처 등)을 열었다면, 그 창을 닫을 때까지 이 단계에서 기다립니다.</p>' : ''}
        ${wizard.installPhase === 'ready_to_finish' ? `<p>Finish installation closes the windows left by this installer and continues setup.</p><p data-testid="wizard-finish-when">${esc(trText(FINISH_INSTALL_WHEN))}</p>` : ''}
      </div>
      <div data-wizard-cancel-error class="action-feedback" role="status"></div>
      ${wizard.installFolderHint ? `<div class="installer-folder-hint" data-testid="wizard-install-folder-hint">
        <div>${esc(trText('Check this folder in the installer. Some installers use their own location.'))}</div>
        <button type="button" class="btn-sm" data-copy-folder>${esc(trText('Copy'))}</button>
        <code translate="no">${esc(wizard.installFolderHint)}</code>
      </div>` : ''}
    </div>
    ${renderWindowsPanelHtml(state, wizard.instanceId, true)}
  `;
  bindGuidance(wizard, wrap.querySelector<HTMLElement>('[data-install-guidance]')!);
  const copyPath = wrap.querySelector<HTMLButtonElement>('[data-copy-folder]');
  if (copyPath) copyPath.onclick = async () => {
    if (!wizard.installFolderHint) return;
    try {
      await navigator.clipboard.writeText(wizard.installFolderHint);
      copyPath.textContent = trText('Copied');
    } catch {
      const code = wrap.querySelector('[data-testid="wizard-install-folder-hint"] code');
      if (code) window.getSelection()?.selectAllChildren(code);
    }
  };
  attachWindowsPanel(state, wrap, wizard.instanceId);
  wrap.querySelector<HTMLButtonElement>('[data-wizard-finish-install]')?.addEventListener('click', async (event) => {
    if (event.detail > 1 || wizard.installPhase !== 'ready_to_finish') return;
    const release = beginInstallControl(state, wizard.instanceId, wrap);
    if (!release) return;
    try {
      await state.bridge.controlCustomInstall?.(wizard.instanceId, 'finish');
      if (wizard.step === 'installing') wizard.installPhase = 'finishing';
      render(root, state);
    } catch (error) {
      const feedback = wrap.querySelector<HTMLElement>('[data-wizard-cancel-error]');
      if (feedback) setFeedback(feedback, friendlyErrorMessage(error), 'is-error');
    } finally {
      release();
    }
  });
  const cancel = wrap.querySelector<HTMLButtonElement>('[data-wizard-cancel-install]');
  cancel?.addEventListener('click', async event => {
    if (event.detail > 1) return;
    const id = wizard.instanceId;
    const phase = wizard.installPhase;
    if (!await reviewCancellation(cancel, wizard.displayName, () => state.customInstall === wizard
      && wizard.instanceId === id && wizard.step === 'installing' && wizard.installPhase === phase)) return;
    const release = beginInstallControl(state, wizard.instanceId, wrap);
    if (!release) return;
    try {
      await cancelWizardInstall(state, wizard, root);
    } catch (error) {
      setFeedback(wrap.querySelector('[data-wizard-cancel-error]')!, friendlyErrorMessage(error), 'is-error');
    } finally {
      release();
    }
  });
  return wrap;
}

function finishWithoutProgram(state: AppState, root: HTMLElement): void {
  const wizard = state.customInstall;
  saveInstallDismissal(state, wizard.instanceId, true);
  wizard.finishedWithoutProgram = true;
  wizard.step = 'done';
  render(root, state);
}

function renderWizardStepInstallerFinished(state: AppState, root: HTMLElement): HTMLElement {
  const wizard = state.customInstall;
  const shortcut = shortcutToOffer(wizard.candidates, wizard.displayName);
  const wrap = document.createElement('div');
  wrap.className = 'wizard-step';
  const choices = `
    <button type="button" class="btn-sm" data-wizard-finish-without>Finish without a shortcut</button>
    <button type="button" class="${shortcut ? 'btn-sm' : 'btn-primary'}" data-testid="wizard-install-next">Choose executable…</button>
  `;
  wrap.innerHTML = `
    <div class="wizard-installing" data-testid="wizard-installer-finished">
      <div class="wizard-headline">Windows installer finished</div>
      <div class="wizard-subline">${esc(trText(wizard.candidatesLoading ? 'Scanning for installed apps…' : 'Choose what to open from your library.'))}</div>
      ${shortcut ? '' : `<div class="wizard-actions">${choices}</div>`}
    </div>
    ${shortcut ? `<dialog class="wizard-registration-dialog" aria-labelledby="wizard-shortcut-prompt" data-testid="wizard-shortcut-dialog">
      <h2 id="wizard-shortcut-prompt" tabindex="-1" autofocus>Register this shortcut?</h2>
      <div translate="no"><strong>${esc(shortcut.name.replace(/\.lnk$/i, ''))}</strong><div class="wizard-subline">${esc(shortcut.windows_path)}</div></div>
      ${wizard.registerError ? `<p class="wizard-error">${esc(wizard.registerError)}</p>` : ''}
      <div class="wizard-actions">${choices}<button type="button" class="btn-primary" data-wizard-register-shortcut>Register shortcut</button></div>
    </dialog>` : ''}
  `;
  const choose = (): void => {
    if (wizard.registering) return;
    wizard.step = 'pick-launch';
    render(root, state);
    if (!wizard.candidates && !wizard.candidatesLoading) void loadLaunchCandidates(state, root, wizard.instanceId);
  };
  wrap.querySelector('[data-testid="wizard-install-next"]')?.addEventListener('click', choose);
  wrap.querySelector('[data-wizard-finish-without]')?.addEventListener('click', () => finishWithoutProgram(state, root));
  const register = wrap.querySelector<HTMLButtonElement>('[data-wizard-register-shortcut]');
  register?.addEventListener('click', async () => {
    wizard.selectedCandidate = shortcut;
    await runWizardRegisterLaunch(state, root);
  });
  if (wizard.registering) wrap.querySelectorAll('button').forEach(button => { button.disabled = true; });
  const dialog = wrap.querySelector('dialog');
  dialog?.addEventListener('cancel', (event) => {
    event.preventDefault();
    choose();
  });
  if (dialog) queueMicrotask(() => {
    if (dialog.isConnected) dialog.showModal();
  });
  return wrap;
}

export async function runWizardInstall(state: AppState, root: HTMLElement,
  approved?: CustomInstallWizardState['installerReview'], selectedDigest?: string): Promise<void> {
  const wizard = state.customInstall;
  const launcher = Boolean(wizard.launcherCatalogId || wizard.gameLauncher);
  const refusal = access().refusal(state, root, { launcher });
  if (refusal) {
    wizard.installError = refusal;
    render(root, state);
    return;
  }
  const installerArgs = splitInstallerArgs(wizard.installerArgs);
  if (!installerArgs) {
    wizard.installError = trText('Close all quotes and remove empty arguments.');
    render(root, state);
    return;
  }
  const request: CustomInstallRequest = {
    instance_id: wizard.instanceId,
    display_name: wizard.displayName,
    primary_asset_path: wizard.primaryPath,
    install_mode: wizard.installMode,
    ...(!wizard.existingEnvironmentId && wizard.installOptions?.library ? {prefix_library:wizard.installOptions.library} : {}),
    ...(launcher ? { game_launcher: true } : {}),
    ...(wizard.locale && wizard.locale !== 'auto' ? { locale: wizard.locale } : {}),
    ...(wizard.installType === 'folder-manual'
      ? { folder_executable: wizard.folderExecutableOverride.trim() }
      : {}),
    ...(wizard.installerArgs ? { installer_arguments: installerArgs } : {}),
    ...(wizard.installFolderHint ? { install_folder: wizard.installFolderHint } : {}),
  };
  const recipe = installationRecipe(wizard);
  if (recipe) {
    request.installation_recipe = recipe;
    if (wizard.communityTemplate) request.installation_flow = localFlows.get(wizard.communityTemplate);
  }
  const clientRules = wizard.launcherSetup?.script;
  if (launcher && clientRules && recipe) {
    const address = parseRecipe(clientRules).loopback;
    if (address) request.required_loopback = address;
  }
  if (wizard.launcherSetup && wizard.launcherRecipe) request.launcher_recipe = wizard.launcherRecipe;
  const scan = wizard.communityTemplate && localScans.get(wizard.communityTemplate);
  if (launcher && scan) {
    request.library_scan = scan;
    if (wizard.communityTemplate && localDriveScans.has(wizard.communityTemplate))
      request.library_scan_drives = wizard.scanDrivesAllowed === wizard.communityTemplate;
  }
  const measurement = wizard.installType === 'single-file'
    ? installerSlot(wizard.environmentCode, request, approved, wizard.launcherSetup?.id) : undefined;
  if (measurement) {
    const check = installerChecks.get(wizard);
    if (!measurement.slot.expected && selectedDigest && check && check.path === request.primary_asset_path && check.digest === selectedDigest)
      measurement.slot.approved = selectedDigest;
    request.template_installer = measurement.slot;
  }
  wizard.installerReview = undefined;
  wizard.step = 'installing';
  wizard.installPhase = 'preparing';
  begin(wizard);
  wizard.installRuntimePhases = undefined;
  wizard.installRuntimeBytes = undefined;
  wizard.installStage = undefined;
  wizard.installError = undefined;
  wizard.installCancelled = false;
  saveInstallDismissal(state, request.instance_id, false);
  (state.customInstalls ??= {})[request.instance_id] = wizard;
  render(root, state);
  // Copy the reported stage into state, which this screen is drawn from. The
  // tracker writes to an element of its own, unused here.
  const sink = document.createElement('div');
  const tracker = trackInstallProgress(state, request.instance_id, sink);
  const stagePoll = setInterval(() => {
    const stage = tracker.lastStage();
    if (stage && stage !== wizard.installStage) {
      wizard.installStage = stage;
      refreshView(root, state);
    }
  }, 250);
  try {
    // Drive letters can be reassigned while the wizard is open.
    if (wizard.installDriveId && state.bridge.getExternalDrives) {
      const live = await state.bridge.getExternalDrives();
      state.externalDrives = live.drives;
      if (!destinationAvailable(state, wizard)) {
        wizard.step = 'confirm';
        wizard.installError = trText('Choose a connected drive and a valid folder.');
        if (state.customInstalls?.[request.instance_id] === wizard) delete state.customInstalls[request.instance_id];
        render(root, state);
        return;
      }
    }
    if (wizard.launcherSetup && (!measurement || !request.primary_asset_path ||
        !await new LauncherPlan(wizard.launcherSetup.id, undefined, wizard.launcherSetup.script).install(request.primary_asset_path))) {
      throw Error('Invalid launcher installer');
    }
    resetGuidance(wizard);
    beginEvents(wizard,wizard.communityTemplate,()=>{
      wizard.installPhase='ready_to_finish';
      recordPhase(wizard,'ready_to_finish');
      void guidance(state,wizard,'install_ready');
      void installSignal(state,wizard,'install_check',{readyToFinish:true},wizard);
      refreshView(root,state);
    });
    rememberInstall(state,wizard);
    await state.bridge.customInstallApp(request, (phase, runtimePhases, runtimeBytes) => {
      if (wizard.installPhase === phase && wizard.installRuntimePhases?.length === runtimePhases?.length
        && wizard.installRuntimeBytes?.completed === runtimeBytes?.completed
        && wizard.installRuntimeBytes?.total === runtimeBytes?.total) return;
      recordPhase(wizard, phase);
      wizard.installPhase = phase;
      if (wizard.primaryKind==='installer-file' && (phase==='installing' || phase==='ready_to_finish')) {
        void installSignal(state,wizard,'install_started',{},wizard);
        void installSignal(state,wizard,'install_check',{readyToFinish:phase==='ready_to_finish'},wizard);
        if (phase==='ready_to_finish') void installSignal(state,wizard,'install_ready',{readyToFinish:true},wizard);
      }
      if (phase === 'installing') void guidance(state,wizard,'install_started');
      if (phase === 'ready_to_finish') void guidance(state,wizard,'install_ready');
      if (runtimePhases) wizard.installRuntimePhases = runtimePhases;
      wizard.installRuntimeBytes = runtimeBytes;
      refreshView(root, state);
    });
    void installSignal(state,wizard,'installed');
    mark(wizard, 'installed');
    resetGuidance(wizard);
    await guidance(state,wizard,'installed');
    rememberFolder(wizard);
    state.customLastInstanceId = request.instance_id;
    await refreshStateFromBridge(state);
    rememberInstall(state,wizard,state.entries.find(e=>e.instance?.instance_id===request.instance_id)?.instance);
    const offer = installerComponent(wizard);
    if (offer && wizard.installDotnetAfter) {
      const installed = state.entries.filter(e => e.instance?.instance_id === request.instance_id);
      offer.installed = installed.length === 1 ? installed[0].instance?.created_at : undefined;
    }
    if (wizard.webStart) {
      wizard.step = 'web-links';
      render(root, state);
      if (state.customInstall === wizard && state.customInstallOpen && !wizard.launcherCatalogId && !wizard.gameLauncher) {
        void connectWebLinks(state, root);
      }
      return;
    }
    if (!wizard.launcherSetup) wizard.step = 'installer-finished';
    wizard.candidates = undefined;
    wizard.candidatesError = undefined;
    await loadLaunchCandidates(state, root, request.instance_id, wizard);
    if (wizard.launcherSetup) {
      const plan = new LauncherPlan(wizard.launcherSetup.id, undefined, wizard.launcherSetup.script);
      wizard.selectedCandidate = await plan.bind(wizard.candidates ?? []).catch(() => undefined);
      // The recipe's program was observed: register it without asking.
      if (wizard.selectedCandidate && state.customInstall === wizard && state.customInstallOpen) {
        await registerLaunchTarget(state, root, wizard, wizard.openAfterSetup);
        if (!wizard.registerError) return;
      }
      wizard.step = 'pick-launch';
      render(root, state);
      return;
    }
    // A portable folder's program was picked before the copy: registering it
    // is the rest of the work, not a second question.
    const instance = state.entries.find(e => e.instance?.instance_id === request.instance_id)?.instance;
    const picked = wizard.installType === 'folder-manual'
      ? portableTarget(instance, request.folder_executable ?? '', wizard.candidates ?? []) : undefined;
    if (wizard.installType === 'folder-manual' && !picked) {
      wizard.selectedCandidate = undefined;
      wizard.registerError = trText('Check the executable before continuing.');
      wizard.step = 'pick-launch';
      render(root, state);
    }
    if (picked) {
      wizard.selectedCandidate = picked;
      await registerLaunchTarget(state, root, wizard);
      if (!wizard.registerError) return;
      wizard.step = 'pick-launch';
      render(root, state);
    }
    if (state.customInstall !== wizard || !state.customInstallOpen || (!wizard.recipeDialog && state.activePage !== 'library')) {
      notify(trText('Continue setup'), 'success');
    }
  } catch (error) {
    resetGuidance(wizard);
    access().explained(state, root, error);
    const code = typeof error === 'object' && error !== null && 'code' in error ? error.code : undefined;
    const actual = reviewDigest(error);
    if (actual && measurement) {
      wizard.installerReview = { actual, plan: measurement.plan,
        changed: !!measurement.slot.expected || !!approved?.changed ||
          (!!measurement.slot.approved && measurement.slot.approved !== actual) };
      wizard.step = 'confirm';
      if (state.customInstalls?.[request.instance_id] === wizard) delete state.customInstalls[request.instance_id];
      render(root, state);
      return;
    }
    wizard.installCancelled = code === 'custom_install_cancelled';
    if (wizard.installCancelled) void installSignal(state,wizard,'install_cancelled');
    else if ((error as {terminalInstallFailure?:boolean}|null)?.terminalInstallFailure)
      void installSignal(state,wizard,'install_failed',{reason:'install_failed'});
    if (!wizard.installCancelled && (error as { terminalInstallFailure?: boolean } | null)?.terminalInstallFailure) {
      mark(wizard, 'failed');
      observer().installed(state, wizard, false);
    }
    wizard.installError = wizard.installCancelled ? trText('Installation cancelled.')
      : code === 'launcher_download_failed' ? trText('자동 다운로드에 실패했습니다. 다시 시도하거나 설치 파일을 직접 선택하세요.')
      : installFailedMessage(tracker.lastStage(), error);
    const notice = wizard.installCancelled || code === 'launcher_download_failed' ? wizard.installError
      : `${trText('Install failed')} · ${friendlyErrorMessage(error)}`;
    notify(notice, wizard.installCancelled ? 'info' : 'error', { subject: wizard.displayName });
    if (wizard.recipeDialog) {
      wizard.step = 'drop';
      await refreshStateFromBridge(state).catch(() => undefined);
      render(root,state);
      return;
    }
    if (wizard.launcherSetup) {
      wizard.launcherSetup = undefined;
      wizard.launcherRecipe = undefined;
      wizard.installOptions = undefined;
      wizard.launcherCatalogId = undefined;
      wizard.webStart = false;
      wizard.gameLauncher = false;
      wizard.communityTemplate = undefined;
      wizard.applyRecipeSettings = false;
      wizard.installDotnetAfter = false;
      wizard.rememberFolder = false;
    }
    wizard.installFolderHint = undefined;
    wizard.installDriveId = undefined;
    wizard.step = 'drop';
    await refreshStateFromBridge(state).catch(() => undefined);
    render(root, state);
  } finally {
    clearInterval(stagePoll);
    tracker.close();
  }
}

// ── Step 4: Pick launch target ───────────────────────────────────────────
async function loadLaunchCandidates(
  state: AppState, root: HTMLElement, instanceId: string, wizard: CustomInstallWizardState = state.customInstall,
): Promise<void> {
  if (!state.bridge.getLaunchCandidates) {
    wizard.candidatesError = 'Auto-detect is unavailable in this mode. Browse for the .exe instead.';
    render(root, state);
    return;
  }
  wizard.candidatesLoading = true;
  render(root, state);
  try {
    const response = await state.bridge.getLaunchCandidates(instanceId, wizard.launcherSetup || wizard.installFolderHint ? 'library' : undefined);
    const prefer = wizard.launcherSetup || wizard.installType === 'folder-manual' ? 'executable' : 'shortcut';
    wizard.candidates = distinctLaunchCandidates(response.candidates, wizard.displayName, prefer);
    wizard.candidatesError = response.candidates.length === 0
      ? 'No .exe found yet. Browse to point at the launch target.'
      : undefined;
    // The shell ranks candidates by how likely each is the real app (see
    // handleLaunchCandidates), so the first is preselected and most installs need
    // one click.
    if (!wizard.launcherSetup && !wizard.selectedCandidate && !wizard.manualLaunchTarget && wizard.candidates.length > 0) {
      wizard.selectedCandidate = shortcutToOffer(wizard.candidates, wizard.displayName) ?? wizard.candidates[0];
    }
  } catch (error) {
    wizard.candidatesError = actionFailedMessage('Scan for launch candidates', error);
  } finally {
    wizard.candidatesLoading = false;
    render(root, state);
  }
}

function renderWizardStepPickLaunch(state: AppState, root: HTMLElement): HTMLElement {
  const wizard = state.customInstall;
  const advancedOpen = wizard.advancedOpen['pick-launch'] ? ' open' : '';
  const candidates = wizard.candidates ?? [];
  const candidatesHtml = wizard.candidatesLoading
    ? `<div class="candidate-loading">Scanning for installed apps…</div>`
    : candidates.length === 0
      ? `<div class="candidate-empty">${esc(wizard.candidatesError ?? 'No .exe found yet.')}</div>`
      : candidates.map((c, i) => {
          const selected = wizard.selectedCandidate?.windows_path === c.windows_path ? ' is-selected' : '';
          const kindBadge = c.kind === 'lnk' ? '<span class="candidate-badge">.lnk</span>' : '';
          return `
            <button type="button" class="candidate-row${selected}" data-wizard-candidate="${i}">
              <div class="candidate-name">${esc(c.name)} ${kindBadge}</div>
              <div class="candidate-path">${esc(programPathLabel(c.windows_path))}</div>
            </button>
          `;
        }).join('');
  const manual = wizard.manualLaunchTarget.trim();
  const manualRow = manual ? `
    <div class="candidate-row is-selected" translate="no">
      <div class="candidate-name">${esc(manual.split(/[\\/]/).pop() || manual)}</div>
      <div class="candidate-path">${esc(programPathLabel(manual))}</div>
    </div>` : '';
  const canRegister = Boolean(wizard.selectedCandidate || manual);
  const wrap = document.createElement('div');
  wrap.className = 'wizard-step';
  wrap.innerHTML = `
    <div class="wizard-headline">Pick the app to launch</div>
    <div class="candidate-list" data-testid="candidate-list">${manualRow}${manual && !candidates.length ? '' : candidatesHtml}</div>
    <div class="wizard-actions-row">
      ${state.bridge.getLaunchCandidates ? `<button type="button" class="btn-sm" data-wizard-action="rescan-launch"${wizard.candidatesLoading ? ' disabled' : ''}>Scan again</button>` : ''}
      <button type="button" class="btn-sm" data-wizard-action="browse-launch">Browse instead…</button>
      ${state.bridge.getWebLinks && state.bridge.claimWebLink ? '<button type="button" class="btn-sm" data-wizard-action="connect-web-links">웹 연결</button>' : ''}
    </div>
    <details class="installer-path-advanced"${advancedOpen} data-wizard-advanced="pick-launch">
      <summary>Advanced — type a launch path</summary>
      <label class="installer-path-label" for="wizard-manual-launch">Launch target</label>
      <input id="wizard-manual-launch" class="installer-path-input" data-wizard-input="manual-launch" placeholder="C:/Program Files/Vendor/App.exe" value="${esc(wizard.manualLaunchTarget)}" autocomplete="off" spellcheck="false">
      <div class="wizard-subline">Installer-based apps use a C:/ path. A portable app installed as a folder needs its real path instead — pick it from the list above rather than typing it here.</div>
      <label class="installer-path-label" for="wizard-launch-args">Launch arguments</label>
      <input id="wizard-launch-args" class="installer-path-input" data-wizard-input="launch-args" value="${esc(wizard.launchArgs)}" autocomplete="off" spellcheck="false">
    </details>
    ${wizard.registerError ? `<div class="wizard-error" data-testid="wizard-register-error">${esc(wizard.registerError)}</div>` : ''}
    <div class="wizard-actions">
      <button type="button" class="btn-sm" data-wizard-action="skip-launch">Skip for now</button>
      <button type="button" class="btn-sm" data-wizard-action="register-launch"${canRegister ? '' : ' disabled'}>Register only</button>
      <button type="button" class="btn-primary" data-wizard-action="register-start" data-testid="wizard-register-start"${canRegister ? '' : ' disabled'}>Register and start</button>
    </div>
    <div class="wizard-feedback action-feedback"></div>
  `;
  const fb = wrap.querySelector<HTMLElement>('.wizard-feedback')!;
  wrap.querySelector<HTMLButtonElement>('[data-wizard-action="rescan-launch"]')?.addEventListener('click', () => {
    void loadLaunchCandidates(state, root, wizard.instanceId);
  });
  wrap.querySelector<HTMLButtonElement>('[data-wizard-action="connect-web-links"]')?.addEventListener('click', () => {
    wizard.webStart = true;
    wizard.step = 'web-links';
    void connectWebLinks(state, root);
  });
  wrap.querySelectorAll<HTMLElement>('[data-wizard-candidate]').forEach((el) => {
    el.addEventListener('click', () => {
      const idx = Number(el.dataset.wizardCandidate);
      wizard.selectedCandidate = candidates[idx];
      wizard.manualLaunchTarget = '';
      render(root, state);
    });
  });
  wrap.querySelector<HTMLDetailsElement>('[data-wizard-advanced="pick-launch"]')?.addEventListener('toggle', (event) => {
    state.customInstall.advancedOpen['pick-launch'] = (event.currentTarget as HTMLDetailsElement).open;
  });
  wrap.querySelectorAll<HTMLInputElement>('[data-wizard-input]').forEach((el) => {
    el.addEventListener('change', () => {
      const key = el.dataset.wizardInput!;
      const value = el.value.trim();
      if (key === 'manual-launch') {
        wizard.manualLaunchTarget = value;
        if (value) wizard.selectedCandidate = undefined;
      } else if (key === 'launch-args') {
        wizard.launchArgs = value;
      }
    });
  });
  wrap.querySelector<HTMLButtonElement>('[data-wizard-action="browse-launch"]')?.addEventListener('click', async () => {
    if (!state.bridge.selectFile) {
      setFeedback(fb, 'File selection is unavailable in this mode.', 'is-error');
      return;
    }
    const instanceId = wizard.instanceId;
    const result = await selectNativePath(() => state.bridge.selectFile!(instanceId), fb);
    if (!result?.path || result.cancelled || wizard !== state.customInstall ||
        wizard.instanceId !== instanceId || wizard.step !== 'pick-launch') return;
    wizard.selectedCandidate = wizard.candidates?.find(c => c.windows_path === result.path);
    wizard.manualLaunchTarget = wizard.selectedCandidate ? '' : result.path;
    wizard.registerError = undefined;
    render(root, state);
  });
  wrap.querySelector<HTMLButtonElement>('[data-wizard-action="skip-launch"]')?.addEventListener('click', () => {
    finishWithoutProgram(state, root);
  });
  wrap.querySelector<HTMLButtonElement>('[data-wizard-action="register-launch"]')?.addEventListener('click', () => {
    void runWizardRegisterLaunch(state, root);
  });
  wrap.querySelector<HTMLButtonElement>('[data-wizard-action="register-start"]')?.addEventListener('click', () => {
    void runWizardRegisterLaunch(state, root, true);
  });
  if (wizard.registering) {
    wrap.querySelectorAll<HTMLInputElement | HTMLButtonElement>('button, input').forEach(el => { el.disabled = true; });
  }
  return wrap;
}

/**
 * Registers the chosen program and, with `start`, starts it at once. An
 * installer's own "run when finished" cannot do this: the program it starts
 * belongs to the install session, which is ended with the installer.
 */
function runWizardRegisterLaunch(state: AppState, root: HTMLElement, start = false): Promise<void> {
  return registerLaunchTarget(state, root, state.customInstall, start);
}

function confirmedSetupFailure(error: unknown): boolean {
  const code = (error as {code?:string}|null)?.code;
  return code === 'setup_rejected' || code === 'dotnet_install_failed' || code === 'container_config_failed';
}

function installerComponent(wizard: CustomInstallWizardState) {
  const offer = wizard.installerComponent;
  if (offer && !wizard.launcherSetup && !wizard.existingEnvironmentId && wizard.primaryKind === 'installer-file'
      && wizard.primaryPath === offer.path && wizard.ruleStatus === 'applied'
      && wizard.communityTemplate?.script === offer.script && readEnvironment(wizard.environmentCode ?? '')?.slot === 'installer') return offer;
}

async function registerLaunchTarget(state: AppState, root: HTMLElement, wizard: CustomInstallWizardState, start = false): Promise<void> {
  if (wizard.registering) return;
  const targetPath = wizard.selectedCandidate?.windows_path || wizard.manualLaunchTarget.trim();
  if (!targetPath) {
    wizard.registerError = 'Pick an app or type a Windows path first.';
    render(root, state);
    return;
  }
  const launchArgs = splitInstallerArgs(wizard.launchArgs);
  if (!launchArgs) {
    wizard.registerError = trText('Close all quotes and remove empty arguments.');
    render(root, state);
    return;
  }
  const request: CustomLaunchTargetRequest = {
    instance_id: wizard.instanceId,
    label: wizard.displayName,
    target_path: targetPath,
    ...(wizard.launchArgs ? { arguments: launchArgs } : {})
  };
  wizard.registerError = undefined;
  wizard.registering = true;
  render(root, state);
  let registrationID: string | undefined;
  try {
    const registration = await state.bridge.customRegisterLaunchTarget(request);
    registrationID = registration.registration_id;
    if (!registration.ok) throw Error('registration');
  } catch (error) {
    wizard.registerError = actionFailedMessage('Launch target registration', error);
    return;
  } finally {
    wizard.registering = false;
    if (wizard.registerError) render(root, state);
  }
  mark(wizard, 'registered');
  let failedSetup = false;
  // Registration is complete even if the next library refresh fails.
  state.customLastInstanceId = wizard.instanceId;
  wizard.step = 'done';
  const component = wizard.installDotnetAfter ? installerComponent(wizard) : undefined;
  wizard.finishingRecipe = Boolean(wizard.launcherSetup || component);
  wizard.startedAfterRegister = false;
  const refresh = () => refreshStateFromBridge(state).catch(error => notify(friendlyErrorMessage(error), 'error'));
  await refresh();
  render(root, state);
  if (wizard.launcherSetup || component) {
    const setup = wizard.launcherSetup;
    const app = state.entries.find(e => e.instance?.instance_id === wizard.instanceId)?.instance;
    const failures: string[] = [];
    if (setup && (!app || !pin(app, setup))) failures.push(trText('Rules unavailable. Check settings manually.'));
    if (wizard.installDotnetAfter && (component || setup?.script && parseRecipe(setup.script).dotnet)) {
      try {
        if (!app) throw Error('missing');
        const valid = () => !component || (!!component.installed && component.installed === app.created_at &&
          installerComponent(wizard) === component && wizard.installDotnetAfter === true &&
          app.registrations?.length === 1 && !!app.registrations_revision);
        if (!valid()) throw new SettingsChanged();
        const info = await installComponent(state.bridge, app, valid);
        mark(wizard, 'dotnet');
        state.dotnetByInstance = { ...state.dotnetByInstance, [wizard.instanceId]: info };
      } catch (error) {
        failedSetup = confirmedSetupFailure(error);
        failures.push(actionFailedMessage('Microsoft .NET', error));
      }
    }
    if (setup && wizard.applyRecipeSettings) {
      try {
        if (!app) throw Error('missing');
        await applyNewSettings(state.bridge, app, setup);
        mark(wizard, 'settings');
        await refresh();
      } catch (error) {
        failedSetup ||= confirmedSetupFailure(error);
        failures.push(error instanceof SettingsChanged ? trText('Review the shared defaults again in the app details.') :
          actionFailedMessage('Save Windows environment settings', error));
      }
    }
    wizard.recipeError = failures.join(' ');
    if (failures.length) start = false;
    wizard.finishingRecipe = false;
    render(root, state);
  }
  const registeredApp = state.entries.find(e => e.instance?.instance_id === wizard.instanceId)?.instance;
  if (registeredApp && wizard.launcherSetup && wizard.signInConsent && !failedSetup && !wizard.recipeError) {
    void trustAfterSetup(state, registeredApp, wizard.signInConsent);
    wizard.signInConsent = undefined;
  }
  if (wizard.recording?.steps.includes('installed')) {
    const complete = (!wizard.installDotnetAfter || wizard.recording.steps.includes('dotnet'))
      && (!wizard.applyRecipeSettings || wizard.recording.steps.includes('settings'));
    if (complete || failedSetup) observer().installed(state, wizard, complete, registeredApp);
  }
  if (!failedSetup && !wizard.recipeError) await bindRegistration(state,wizard,registeredApp,registrationID);
  const requestedShortcut = await registeredOptions(state,root,wizard);
  if (recipeOptions(wizard).shortcut==='ask' ? requestedShortcut : wizard.createMacShortcut) {
    wizard.shortcutTarget = targetPath;
    await exportShortcut(state, root, wizard);
  }
  if (wizard.launcherSetup) {
    if (start && state.customInstall === wizard && state.customInstallOpen) {
      void gamePicker(state, root, wizard.launcherSetup, wizard.instanceId, true);
    }
    return;
  }
  if (start && state.bridge.launchContainerMetal && await chooseDisplay(state, root, wizard.instanceId)) {
    try {
      await observer().open(state, registeredApp, registeredApp?.primary_registration_id ?? 'main',
        () => state.bridge.launchContainerMetal!({ instance_id: wizard.instanceId }));
      wizard.startedAfterRegister = true;
      await refresh();
    } catch (error) {
      notify(actionFailedMessage('Launch executable', error), 'error');
    }
    render(root, state);
  }
}

// ── Step 4 (web-start install): allow its links ─────────────────────────
/**
 * A game started from its website: the plugin just installed registered a
 * link scheme in its environment. Its handler becomes the app's program
 * (what the link runs), and macOS is told to open the scheme with Exevery,
 * so "GAME START" on the website reaches this environment.
 */
async function connectWebLinks(state: AppState, root: HTMLElement): Promise<void> {
  const wizard = state.customInstall;
  if (!state.bridge.getWebLinks || !state.bridge.claimWebLink) {
    wizard.webLinksError = '이 모드에서는 웹 연결을 할 수 없습니다.';
    render(root, state);
    return;
  }
  wizard.webLinksBusy = true;
  wizard.webLinksError = undefined;
  render(root, state);
  try {
    const mine = (await state.bridge.getWebLinks()).links.filter((l) =>
      l.instances.some((i) => i.instance_id === wizard.instanceId),
    );
    wizard.webLinks = mine;
    if (mine.length === 0) {
      wizard.webLinksError = '이 설치 파일은 웹에서 실행할 주소를 등록하지 않았습니다. 일반 프로그램이라면 실행할 파일을 직접 지정하세요.';
      return;
    }
    const handler = mine[0].instances.find((i) => i.instance_id === wizard.instanceId)?.handler_path;
    if (handler) {
      await state.bridge.customRegisterLaunchTarget({
        instance_id: wizard.instanceId,
        label: wizard.displayName,
        target_path: handler.replace(/\\/g, '/'),
      });
    }
    let claimed = mine;
    for (const link of mine.filter((l) => !l.handled_by_exevery)) {
      const after = await state.bridge.claimWebLink(link.scheme);
      claimed = after.links.filter((l) => l.instances.some((i) => i.instance_id === wizard.instanceId));
    }
    wizard.webLinks = claimed;
    state.customLastInstanceId = wizard.instanceId;
    await refreshStateFromBridge(state);
  } catch (error) {
    wizard.webLinksError = actionFailedMessage('Connect web links', error);
  } finally {
    wizard.webLinksBusy = false;
    render(root, state);
  }
}

function renderWizardStepWebLinks(state: AppState, root: HTMLElement): HTMLElement {
  const wizard = state.customInstall;
  const links = wizard.webLinks ?? [];
  const connected = !wizard.webLinksError && links.length > 0 && links.every((l) => l.handled_by_exevery);
  const wrap = document.createElement('div');
  wrap.className = 'wizard-step';
  wrap.innerHTML = wizard.webLinksBusy
    ? `<div class="wizard-installing">
        <div class="wizard-installing-title">브라우저와 연결하는 중</div>
        <div class="wizard-installing-sub">macOS가 Exevery Links로 링크를 열지 물으면 허용하세요.</div>
        ${renderRuntimeBytes(undefined, trText('브라우저와 연결하는 중'), true)}
      </div>`
    : `
    <div class="wizard-headline">${connected ? '웹에서 시작할 준비가 끝났습니다' : '웹 연결'}</div>
    ${connected ? `<div class="wizard-subline">브라우저에서 로그인하거나 “게임 시작”을 눌렀을 때 열린 링크를 해당 Windows 환경으로 전달합니다.</div>
    <div class="wizard-subline">macOS가 Exevery Links로 링크를 열지 물으면 허용하세요.</div>
    <div class="wizard-subline">게임 설치 창이 뜨면 설치 위치를 고를 수 있습니다. 외장 드라이브는 E: 같은 드라이브로 보입니다.</div>
    <div class="wizard-subline">연결한 주소: <span translate="no">${links.map((l) => esc(l.scheme) + '://').join(', ')}</span></div>` : ''}
    ${wizard.webLinksError ? `<div class="wizard-error" data-testid="wizard-web-links-error">${esc(wizard.webLinksError)}</div>` : ''}
    ${!connected && wizard.launcherCatalogId && !wizard.webLinksError ? `<div class="wizard-subline">브라우저에서 로그인하거나 “게임 시작”을 눌렀을 때 열린 링크를 해당 Windows 환경으로 전달합니다.</div>` : ''}
    <div class="wizard-actions">
      ${connected ? '' : `<button type="button" class="btn-sm" data-wizard-action="web-links-pick">실행 파일 직접 지정</button>`}
      ${!connected && state.bridge.getWebLinks && state.bridge.claimWebLink ? `<button type="button" class="btn-sm" data-wizard-action="web-links-retry">${links.length ? '다시 연결' : wizard.webLinksError ? 'Scan again' : '웹 연결'}</button>` : ''}
      <button type="button" class="btn-primary" data-wizard-action="web-links-done"${connected ? '' : ' disabled'}>보관함 열기</button>
    </div>`;
  wrap.querySelector<HTMLButtonElement>('[data-wizard-action="web-links-pick"]')?.addEventListener('click', () => {
    wizard.webStart = false;
    wizard.step = 'pick-launch';
    render(root, state);
    void loadLaunchCandidates(state, root, wizard.instanceId);
  });
  wrap.querySelector<HTMLButtonElement>('[data-wizard-action="web-links-retry"]')?.addEventListener('click', () => {
    void connectWebLinks(state, root);
  });
  wrap.querySelector<HTMLButtonElement>('[data-wizard-action="web-links-done"]')?.addEventListener('click', () => {
    openCompletedInstallation(state, root, wizard);
  });
  return wrap;
}

// ── Step 5: Done ─────────────────────────────────────────────────────────
async function exportShortcut(state: AppState, root: HTMLElement, wizard: CustomInstallWizardState) {
  if (wizard.shortcutPending || !wizard.shortcutTarget) return;
  wizard.shortcutPending = true;
  render(root, state);
  try {
    const { instances } = await state.bridge.getInstances();
    const instance = instances.find(item => item.instance_id === wizard.instanceId);
    const request = shortcutRequest(instance, wizard.shortcutTarget, wizard.shortcutLabel ?? wizard.displayName);
    if (!request || !state.bridge.runContainerUtility) {
      wizard.shortcutError = trText('Check the executable before continuing.');
      return;
    }
    const result = await state.bridge.runContainerUtility(request);
    if (!result.ok || result.status === 'cancelled') throw Error('shortcut');
    mark(wizard, 'shortcut');
    wizard.shortcutError = undefined;
    notify(trText('Mac shortcut created.'), 'success');
  } catch (error) {
    wizard.shortcutError = actionFailedMessage('Create Mac shortcut', error);
  } finally {
    wizard.shortcutPending = false;
    render(root, state);
  }
}

function renderWizardStepDone(state: AppState, root: HTMLElement): HTMLElement {
  const wizard = state.customInstall;
  const wrap = document.createElement('div');
  wrap.className = 'wizard-step wizard-result';
  if (wizard.finishingRecipe) {
    wrap.setAttribute('role', 'status');
    wrap.textContent = trText(installPhaseCopy.finishing);
    return wrap;
  }
  wrap.dataset.testid = 'wizard-result';
  const title = wizard.finishedWithoutProgram ? 'Windows installer finished' : `${wizard.displayName} is ready`;
  wrap.innerHTML = `
    <div class="wizard-done">
      <span class="wizard-done-icon" aria-hidden="true">✓</span>
      <div class="wizard-done-copy">
        <h1 class="wizard-done-title" data-view-heading tabindex="-1">${esc(trText(title))}</h1>
        ${wizard.finishedWithoutProgram ? '<p class="wizard-done-sub">You can add programs later from Windows environments.</p>'
          : wizard.startedAfterRegister ? '<p class="wizard-done-sub">Starting it now. Next time, start it from your Library.</p>' : ''}
      </div>
    </div>
    ${wizard.recipeError?`<div role="alert" class="wizard-error">${esc(wizard.recipeError)}</div>`:''}
    ${wizard.shortcutError ? `<div class="wizard-error">${esc(wizard.shortcutError)}</div>
      <div class="path-picker-row">
        <input class="installer-path-input" aria-label="${esc(trText('Mac 바로가기'))}" data-shortcut-name value="${esc(wizard.shortcutLabel ?? wizard.displayName)}">
        <button type="button" class="btn-sm" data-shortcut-retry ${wizard.shortcutPending ? 'disabled' : ''}>${esc(trText('Retry'))}</button>
      </div>` : ''}
    <div class="wizard-result-actions">
      ${wizard.launcherSetup && !wizard.finishedWithoutProgram ? '<button type="button" class="btn-sm" data-luau-games-open>게임 스캔</button>' : ''}
      <button type="button" class="btn-primary" data-wizard-action="open-completed">${wizard.finishedWithoutProgram ? 'Open Windows environment' : 'View app in Library'}</button>
      <button type="button" class="btn-sm" data-wizard-action="add-another">Add to this environment</button>
    </div>
  `;
  wrap.querySelector<HTMLButtonElement>('[data-luau-games-open]')?.addEventListener('click', () => {
    if (wizard.launcherSetup) void gamePicker(state, root, wizard.launcherSetup, wizard.instanceId);
  });
  wrap.querySelector<HTMLButtonElement>('[data-shortcut-retry]')?.addEventListener('click', () => {
    wizard.shortcutLabel = wrap.querySelector<HTMLInputElement>('[data-shortcut-name]')!.value.trim() || wizard.displayName;
    void exportShortcut(state, root, wizard);
  });
  wrap.querySelector<HTMLButtonElement>('[data-wizard-action="add-another"]')?.addEventListener('click', () => {
    resetCustomInstall(state);
    state.activePage = 'library';
    state.shelfPage = undefined;
    state.preparedApps = undefined;
    state.customInstall.existingEnvironmentId = wizard.instanceId;
    render(root, state);
    root.querySelector<HTMLSelectElement>('[data-wizard-existing-env]')?.focus();
  });
  wrap.querySelector<HTMLButtonElement>('[data-wizard-action="open-completed"]')?.addEventListener('click', () => {
    openCompletedInstallation(state, root, wizard);
  });
  if (state.bridge.gameRecipe && !wizard.launcherSetup && !wizard.finishedWithoutProgram) {
    const target = wizard.selectedCandidate?.windows_path || wizard.manualLaunchTarget.trim();
    const recipes = recipeExtension()?.installed(state, root, wizard.instanceId, target, wizard.communityTemplate?.id);
    if (recipes) wrap.append(recipes);
  }
  showTrace(wrap, wizard);
  return wrap;
}

function openCompletedInstallation(state: AppState, root: HTMLElement, wizard: CustomInstallWizardState): void {
  resetCustomInstall(state);
  state.customInstallOpen = false;
  state.shelfPage = undefined;
  state.preparedApps = undefined;
  if (wizard.finishedWithoutProgram) {
    state.activePage = 'containers';
    state.selectedContainerInstanceId = wizard.instanceId;
    state.containerActionFeedback = undefined;
  } else {
    state.activePage = 'library';
    state.selectedSlug = `raw-onboarding:${wizard.instanceId}`;
    state.selectedRegId = undefined;
    state.libraryDetailOpen = true;
  }
  render(root, state);
}
