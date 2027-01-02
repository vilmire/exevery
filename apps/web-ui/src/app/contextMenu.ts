import { onOtherPopup, takePopupFocus } from '../runtime/popup';
import { installActions } from './installControls';
import { trText } from '../i18n';
import { focusableIn, topModal } from '../runtime/dialogFocus';
import { type AppEntry, type AppState } from './state';
import { actionFailedMessage, esc } from './uiKit';
import { canScanLibrary, scanGames } from './gameScan';
import { environmentInUse, isStandaloneApp, resolveAppArchetype, isInstallInProgress, isRunningEntry, isRuntimeReady, localizedAppName } from './appModel';
import { gameShelf } from './gameShelf';
import { doOpen, doUninstall } from './lifecycle';
import { libraryKind } from './libraryKind';
import { launchedGame, launchStage } from './launchedGame';
import { appParts } from './parts';
import { menuTarget } from './menuTarget';
import { runtimeMissing } from './runtimePreparation';
import './commandMenu.css';
import { askAndStop } from './quitPrompt';
import { render } from './render';
import { notify } from './notifications';
import { FOLDER_ICON_HTML, actionHint } from './iconsHtml';

const appFileActions = {
  shortcut: 'Mac 응용 프로그램(.app)으로 내보내기',
  folder: '설치 폴더 열기',
  saves: '세이브 폴더',
} as const;

type AppFileAction = keyof typeof appFileActions;
type ProgramTarget = { regId: string; regLabel: string };

function renderAppFileActions(actions: AppFileAction[], className: string): string {
  return actions.map((action) => `<button type="button" class="${className}" data-app-file-action="${action}">${esc(trText(appFileActions[action]))}</button>`).join('');
}

export function renderAppFileMenu(state: AppState): string {
  if (!state.bridge.runContainerUtility) return '';
  const files = renderAppFileActions(['folder', 'saves'], 'quick-menu-item');
  return `<details class="quick-menu" data-testid="detail-folders-menu">
    <summary class="action-icon">${FOLDER_ICON_HTML}${actionHint(trText('폴더'))}</summary>
    <div class="quick-menu-list">${files}</div>
  </details>`;
}

export function renderAppShortcutButton(state: AppState): string {
  if (!state.bridge.runContainerUtility) return '';
  const icon = '<svg viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2.8H4.3a1.5 1.5 0 0 0-1.5 1.5v7.4a1.5 1.5 0 0 0 1.5 1.5h7.4a1.5 1.5 0 0 0 1.5-1.5V8M9.3 2.8h3.9v3.9m0-3.9L7.4 8.6"/></svg>';
  return `<button type="button" class="action-icon" data-app-file-action="shortcut" data-testid="detail-mac-shortcut">${icon}${actionHint(trText('Mac 바로가기'))}</button>`;
}

export function wireAppFileActions(
  host: HTMLElement, state: AppState, entry: AppEntry, root: HTMLElement, target?: ProgramTarget,
  onSelect?: () => void,
): void {
  const instance = entry.instance;
  const run = state.bridge.runContainerUtility;
  if (!instance || !run) return;
  const original = menuTarget(instance, target?.regId);
  const label = target?.regLabel ?? localizedAppName(entry.app, instance);
  const shortcut = host.querySelector('[data-app-file-action="shortcut"]');
  if (shortcut) for (const part of appParts()) {
    const button = part.fileAction?.(state, root, instance, target?.regId, label);
    if (!button) continue;
    button.addEventListener('click', event => {
      const current = state.entries.find(item => item.app.slug === entry.app.slug);
      if (!original || original !== menuTarget(current?.instance, target?.regId)) event.stopImmediatePropagation();
      onSelect?.();
    }, true);
    if (shortcut.classList.contains('tile-context-item')) {
      button.className = 'tile-context-item';
      button.textContent = button.getAttribute('aria-label');
    }
    shortcut.after(button);
  }
  const utilities: Record<AppFileAction, string> = {
    shortcut: `create_mac_shortcut:${target?.regId ?? ''}:${label}`,
    folder: 'open_app_dir',
    saves: 'open_saves',
  };
  host.querySelectorAll<HTMLButtonElement>('[data-app-file-action]').forEach((button) => {
    button.addEventListener('click', async () => {
      const action = button.dataset.appFileAction as AppFileAction;
      onSelect?.();
      const current = state.entries.find(item => item.app.slug === entry.app.slug);
      if (!original || original !== menuTarget(current?.instance, target?.regId)) return;
      button.disabled = true;
      try {
        await run({
          instance_id: instance.instance_id,
          utility: utilities[action],
          ...(action === 'folder' && target ? { registration_id: target.regId } : {}),
        });
        if (action === 'shortcut') notify('Mac shortcut created.', 'success', { subject: label });
      } catch (error) {
        notify(actionFailedMessage(appFileActions[action], error, { showLogPath: false }), 'error');
      } finally {
        button.disabled = false;
        render(root, state);
      }
    });
  });
}

export function openAppEnvironment(state: AppState, root: HTMLElement, instanceId: string, registrationId?: string): void {
  if (state.entries.find(row => row.app.slug === state.selectedSlug)?.instance?.instance_id !== instanceId)
    state.libraryDetailOpen = false;
  state.selectedContainerInstanceId = instanceId;
  state.activePage = 'containers';
  state.containerActionFeedback = undefined;
  render(root, state);
  const detail = root.querySelector<HTMLElement>('[data-environment-id]');
  if (!detail || detail.dataset.environmentId !== instanceId) return;
  detail.querySelector<HTMLButtonElement>('[data-area=apps]')?.click();
  const row = registrationId && detail.querySelector<HTMLElement>(`[data-testid="container-game-row-${CSS.escape(registrationId)}"]`);
  if (!row) return;
  row.tabIndex = -1;
  row.focus({ preventScroll: true });
  row.scrollIntoView({ block: 'center' });
}

let activeMenu: { close(): void; current(): boolean } | undefined;

export function dismissStaleMenu(): void {
  if (activeMenu && !activeMenu.current()) activeMenu.close();
}

export function showTileContextMenu(
  x: number,
  y: number,
  state: AppState,
  entry: AppEntry,
  root: HTMLElement,
  opener: HTMLElement,
  openDetail: () => void,
  subGame?: ProgramTarget & { onLaunch?: () => void }
): void {
  takePopupFocus('context');
  activeMenu?.close();
  const inst = entry.instance;
  if (!inst) return;

  const reg = subGame && inst.registrations?.find(r => r.id === subGame.regId);
  const original = menuTarget(inst, subGame?.regId);
  if (!original) return;
  const current = () => {
    const app = state.entries.find(item => item.app.slug === entry.app.slug);
    return original === menuTarget(app?.instance, subGame?.regId);
  };
  const category = libraryKind(state, entry, reg);
  const menu = document.createElement('div');
  menu.className = 'tile-context-menu';
  const isRunning = isRunningEntry(entry);
  // A game's own menu quits only when it is the game that runs.
  const active = launchedGame(inst);
  const quits = isRunning && (!subGame || active?.registration.id === subGame.regId);
  const canLaunch = !quits && !runtimeMissing(state) && isRuntimeReady(inst) && !inst.launch_phase && !isInstallInProgress(entry)
    && entry.session.phase !== 'opening' && (subGame
      ? state.bridge.launchContainerMetal && subGame.onLaunch && !active && !launchStage(inst.instance_id, subGame.regId)
      : entry.app.launchable);
  const showScan = !subGame && resolveAppArchetype(entry.app, inst) === 'game-launcher'
    && !isInstallInProgress(entry) && ['installed', 'running', 'stopped'].includes(inst.status)
    && canScanLibrary(state, inst);
  const standalone = !subGame && isStandaloneApp(entry) && !environmentInUse(state, entry);
  const blockedBy = !quits && subGame && active?.registration;
  menu.innerHTML = `
    ${canLaunch ? `<button type="button" class="tile-context-item" data-ctx-action="launch">${esc(trText('실행'))}</button>
    <div class="tile-context-sep"></div>` : ''}
    ${blockedBy ? `<span class="tile-context-status"><b translate="no">${esc(blockedBy.label || blockedBy.id)}</b> · ${esc(trText(active?.state === 'starting' ? 'Starting…' : '실행 중'))}</span>` : ''}
    ${state.bridge.runContainerUtility ? renderAppFileActions(['shortcut', 'folder'], 'tile-context-item') : ''}
    ${showScan ? `<button type="button" class="tile-context-item" data-ctx-action="scan-games"${state.containerBusy || state.driveDeleting ? ' disabled' : ''}>${esc(trText('게임 스캔'))}</button>` : ''}
    <button type="button" class="tile-context-item" data-ctx-action="container">${esc(trText('App list'))}</button>
    <div class="tile-context-sep"></div>
    ${category?.toggle ? `<button type="button" class="tile-context-item" data-ctx-action="category">${esc(trText(category.kind === 'apps' ? 'Show as game' : 'Show as app'))}</button>` : ''}
    <button type="button" class="tile-context-item" data-ctx-action="details">${esc(trText('앱 상세 정보'))}</button>
    ${standalone ? `<div class="tile-context-sep"></div>
    <button type="button" class="tile-context-item" data-ctx-action="hide">${esc(trText('Hide and keep files'))}</button>
    <button type="button" class="tile-context-item is-destructive" data-ctx-action="uninstall">${esc(trText('Delete app and data'))}…</button>` : ''}
    ${quits ? `<div class="tile-context-sep"></div>
    <button type="button" class="tile-context-item" data-ctx-action="stop">${esc(trText('Quit'))}</button>` : ''}
  `;

  // Include every file action in keyboard navigation and the measured menu size.
  wireAppFileActions(menu, state, entry, root, subGame, () => closeMenu());
  menu.setAttribute('role', 'menu');
  menu.setAttribute('aria-label', subGame?.regLabel || localizedAppName(entry.app, inst));
  const buttons = [...menu.querySelectorAll<HTMLButtonElement>('button:not(:disabled)')];
  for (const button of buttons) {
    button.setAttribute('role', 'menuitem');
    button.tabIndex = -1;
  }
  document.body.append(menu);
  const { width, height } = menu.getBoundingClientRect();
  menu.style.left = `${Math.max(8, Math.min(x, window.innerWidth - width - 8))}px`;
  menu.style.top = `${Math.max(8, Math.min(y, window.innerHeight - height - 8))}px`;

  const closeMenu = (): void => {
    activeMenu = undefined;
    menu.remove();
    window.removeEventListener('click', closeMenu);
    window.removeEventListener('keydown', onKey, true);
  };
  const onKey = (ev: KeyboardEvent): void => {
    if (ev.key === 'Escape') {
      ev.preventDefault();
      ev.stopImmediatePropagation();
      closeMenu();
      if (opener.isConnected && current()) opener.focus({ preventScroll: true });
      return;
    }
    const index = buttons.findIndex(button => button === document.activeElement);
    if (ev.key === 'Enter' || ev.key === ' ') {
      // Focus can be lost during a background refresh. Never activate the page underneath.
      if (index < 0 || ev.repeat) {
        ev.preventDefault();
        ev.stopImmediatePropagation();
        buttons[0].focus();
      }
      return;
    }
    if (!['ArrowDown', 'ArrowUp', 'Home', 'End', 'Tab'].includes(ev.key)) return;
    ev.preventDefault();
    ev.stopImmediatePropagation();
    const backwards = ev.key === 'ArrowUp' || (ev.key === 'Tab' && ev.shiftKey);
    const next = ev.key === 'Home' ? 0 : ev.key === 'End' ? buttons.length - 1
      : (Math.max(0, index) + (backwards ? -1 : 1) + buttons.length) % buttons.length;
    buttons[next].focus();
  };
  activeMenu = { close: closeMenu, current };
  window.addEventListener('click', closeMenu);
  window.addEventListener('keydown', onKey, true);
  buttons[0].focus({ preventScroll: true });
  menu.addEventListener('click', event => {
    if (current()) return;
    event.preventDefault();
    event.stopPropagation();
    closeMenu();
  }, true);

  menu.querySelector<HTMLButtonElement>('[data-ctx-action="launch"]')?.addEventListener('click', () => {
    closeMenu();
    if (subGame) {
      subGame.onLaunch?.();
    } else {
      void doOpen(state, entry, root, document.createElement('button'));
    }
  });
  menu.querySelector<HTMLButtonElement>('[data-ctx-action="stop"]')?.addEventListener('click', () => {
    closeMenu();
    void askAndStop(state, entry, root);
  });
  menu.querySelector('[data-ctx-action="category"]')?.addEventListener('click', () => {
    closeMenu();
    category?.toggle?.();
    render(root, state);
  });
  const standaloneEntry = () => {
    const live = state.entries.find(item => item.instance?.instance_id === inst.instance_id);
    return live && isStandaloneApp(live) && !environmentInUse(state, live) ? live : undefined;
  };
  menu.querySelector('[data-ctx-action="hide"]')?.addEventListener('click', () => {
    closeMenu();
    if (!standaloneEntry()) return;
    gameShelf(state).setHidden(inst.instance_id, true);
    state.libraryDetailOpen = false;
    render(root, state);
  });
  const remove = menu.querySelector<HTMLButtonElement>('[data-ctx-action="uninstall"]');
  remove?.addEventListener('click', () => {
    const rect = remove.getBoundingClientRect();
    closeMenu();
    const live = standaloneEntry();
    if (live && opener instanceof HTMLButtonElement) void doUninstall(state, live, root, {button: opener, rect});
  });
  menu.querySelector('[data-ctx-action="scan-games"]')?.addEventListener('click', () => {
    closeMenu();
    if (opener.isConnected) opener.focus({preventScroll:true});
    void scanGames(state, root, inst, {subject:localizedAppName(entry.app, inst)});
  });
  menu.querySelector<HTMLButtonElement>('[data-ctx-action="container"]')?.addEventListener('click', () => {
    closeMenu();
    openAppEnvironment(state, root, inst.instance_id, subGame?.regId);
  });
  menu.querySelector<HTMLButtonElement>('[data-ctx-action="details"]')?.addEventListener('click', () => {
    closeMenu();
    openDetail();
  });
}

// Dismissing a popup may navigate, but must not also change a setting.
// Include the whole label so its synthetic click never toggles the input.
const consequential = [
  'input:not([type=text]):not([type=search])', 'select', '[role=switch]', '[role=checkbox]', '[role=radio]',
  'label:has(input:is([type=checkbox],[type=radio],[type=range]),select)', 'button[type=submit]',
  installActions, '[data-consequential]', '[data-game-shortcut]', '[data-app-file-action]',
  '.library-tile-action', '[data-feature-open]', '[data-game-launch]',
  '[data-action=quick-run-exe]', '[data-container-action=launch-primary]', '[data-container-action=stop-container]',
  '[data-container-utility]', '[data-sidebar-action=clean-metal-tray]', '[data-taskbar-quit]', '[data-win-action=close]',
  '[data-reg-sheet-action]', '[data-remove-shortcut]', '[data-drive-remove]', '[data-action=windows-runtime-user-file-remove]', '.btn-destructive',
].join(',');

const popupSelector = '[data-notice-panel], [data-taskbar-popover], details.quick-menu[open]';

// A refresh can drop focus back on the page even when the panel is still open.
function popupKey(event: KeyboardEvent) {
  if (activeMenu || !['Tab', 'Enter', ' '].includes(event.key)) return;
  const panel = document.querySelector<HTMLElement>(popupSelector);
  if (!panel) return;
  const modal = topModal();
  if (modal && !modal.contains(panel)) return;
  const active = document.activeElement as HTMLElement | null;
  if (event.key !== 'Tab' && panel.contains(active)) return;
  event.preventDefault();
  event.stopImmediatePropagation();
  const controls = focusableIn(panel);
  const index = active ? controls.indexOf(active) : -1;
  const backwards = event.key === 'Tab' && event.shiftKey;
  const next = backwards ? (index <= 0 ? controls.length - 1 : index - 1) : index + 1;
  (controls[next] ?? controls[0] ?? panel).focus();
}

export function installQuickMenuDismissal(): void {
  onOtherPopup('context', () => activeMenu?.close());
  document.addEventListener('toggle', event => {
    const menu = event.target;
    if (menu instanceof HTMLDetailsElement && menu.open && menu.matches('details.quick-menu')) takePopupFocus(menu);
  }, true);
  let dismissed = false;
  window.addEventListener('mousedown', event => {
    if (event.button !== 0 || !(event.target instanceof Element)) return;
    if (event.detail > 1 && dismissed) {
      event.preventDefault();
      return;
    }
    const overlay = document.querySelector('.tile-context-menu, ' + popupSelector);
    dismissed = !!overlay && !overlay.contains(event.target) && !!event.target.closest(consequential);
    if (dismissed) event.preventDefault();
    if (activeMenu && !event.target.closest('.tile-context-menu')) activeMenu.close();
    // A suppressed click will not reach the usual click-to-dismiss handler.
    if (dismissed && overlay instanceof HTMLDetailsElement) overlay.open = false;
  }, true);
  window.addEventListener('click', event => {
    if (event.detail === 0 || !dismissed) return;
    event.preventDefault();
    event.stopImmediatePropagation();
  }, true);
  document.addEventListener('click', (ev) => {
    const target = ev.target as Element | null;
    document.querySelectorAll<HTMLDetailsElement>('details.quick-menu[open]').forEach((menu) => {
      const insideSummary = menu.querySelector('summary')?.contains(target);
      const editing = menu.contains(target) && target?.closest('select, option, label, input');
      if (!insideSummary && !editing) menu.open = false;
    });
  });
  window.addEventListener('keydown', popupKey, true);
  // Capture, so Escape closes the menu alone and not the panel behind it.
  window.addEventListener('keydown', (ev) => {
    if (ev.key !== 'Escape') return;
    const open = document.querySelectorAll<HTMLDetailsElement>('details.quick-menu[open]');
    if (open.length === 0) return;
    open.forEach((menu) => {
      menu.open = false;
      menu.querySelector('summary')?.focus({ preventScroll: true });
    });
    ev.stopImmediatePropagation();
  }, { capture: true });
}
