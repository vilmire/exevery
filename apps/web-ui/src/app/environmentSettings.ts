import { actionGlyph } from './iconsHtml';
import { panelTarget, watchPanel } from './panelTarget';
import { notify } from './notifications';
import { gameLayoutKey, LAUNCHER_EXES } from './gameExe';
import { targetFields } from '../community/recipeTarget';
import { registrationQualifiers } from './shelfItems';
import { displayEdit } from './displayEdits';
import { access } from './access';
import { windowGuard } from '../bridge/windowGuard';
import { runningTarget } from './menuTarget';
import type { ContainerConfig, ContainerWindow, ContainerWindowsResponse, ExecutableRegistration } from '../bridge/types';
import { applyDomLocalization, getLocale, trText } from '../i18n';
import { labelSettingRows } from '../runtime/fieldLabels';
import { focusKeyOf } from '../runtime/viewFocus';
import { environmentName, isRunningEntry, METAL_STORE_SLUGS } from './appModel';
import { resolveAppArchetype } from './appModel';
import { controllerPanel } from './controllerPanel';
import { attachDisplaySettings, type DisplayTab, renderDisplaySettings, watchDisplayStatus } from './displaySettings';
import { helpLink } from './helpLink';
import { keyboardPanel } from './keyboardPanel';
import { appParts, type EnvironmentSettingsKind, type SettingsPatch, settingsPanel } from './parts';
import { render } from './render';
import type { AppEntry, AppState } from './state';
import { actionFailedMessage, esc } from './uiKit';

export type { EnvironmentSettingsKind };

export const environmentSettingsTitles: Record<EnvironmentSettingsKind, string> = {
  display: '화면 설정',
  keyboard: 'Keyboard layout',
  controller: 'Controller settings',
};

export function environmentConfig(entry: AppEntry): ContainerConfig {
  return entry.instance?.container_config ?? {
    engine_backend: 'host-metal-v1',
    graphics_backend: METAL_STORE_SLUGS.has(entry.app.slug) ? 'dxmt' : 'auto',
    fex_avx: true,
    fex_tso_mode: 'relaxed',
    sync_mode: 'msync',
    game_mode: true,
    metal_hud: false,
    metalfx: true,
    metalfx_sharpening: 'low',
    mouselook_enabled: true,
    korean_account_support: false,
    proxy_auto_detect: false,
    high_dpi: true,
    cjk_font_replacements: true,
    map_controllers: true,
    retina_mode: false,
    drive_mounts: [],
  };
}

export const inputSettingsKinds = ['keyboard', 'controller'] as const;

/** A launcher's own executable controls the shared environment. */
export function inputProgram(entry: AppEntry, registration?: ExecutableRegistration) {
  const instance = entry.instance;
  if (!instance) return;
  if (!registration && resolveAppArchetype(entry.app, instance) === 'game-launcher') return;
  const reg = registration ?? instance.registrations?.find(r => r.id === (instance.primary_registration_id ?? 'main'));
  const exe = reg && gameLayoutKey(reg.path);
  return exe && !LAUNCHER_EXES.has(exe) ? reg : undefined;
}

export function renderEnvironmentSettingsButtons(state: AppState, source: 'container' | 'detail' | 'taskbar'): string {
  if (!state.bridge.setContainerConfig) return '';
  const testIdPrefix = source === 'container' ? 'container-open' : source;
  return (['display', ...inputSettingsKinds] as const).map((kind) =>
    `<button type="button" class="${source === 'container' ? 'btn-sm' : 'action-icon'}" aria-haspopup="dialog" data-environment-settings="${kind}" data-testid="${testIdPrefix}-${kind}-settings">${source !== 'container' ? actionGlyph(kind, trText(environmentSettingsTitles[kind])) : esc(trText(environmentSettingsTitles[kind]))}</button>`
  ).join('');
}

export function wireEnvironmentSettingsButtons(
  host: HTMLElement, state: AppState, root: HTMLElement, instanceId: string, registration?: ExecutableRegistration,
): void {
  host.querySelectorAll<HTMLButtonElement>('[data-environment-settings]').forEach((button) => {
    button.addEventListener('click', () => {
      const kind = button.dataset.environmentSettings as EnvironmentSettingsKind;
      openEnvironmentSettings(state, root, instanceId, kind, button, registration);
    });
  });
}

export function sharedDisplayApps(entry: AppEntry): string[] | undefined {
  const apps = entry.instance?.registrations ?? [];
  if (apps.length < 2 && !entry.instance?.container_config?.game_launcher && !METAL_STORE_SLUGS.has(entry.app.slug)) return;
  const files = registrationQualifiers(entry.instance!.instance_id, apps);
  return apps.map(r => [r.label || r.id, files.get(r.id)].filter(Boolean).join(' · '));
}

/** Only these controls edit defaults shared by every app in the environment. */
export const sharedDisplayControl = '[data-container-cfg], [data-container-toggle], [data-detail-classic-cfg], [data-stats-overlay-item]';

function sharedSelection(controls: HTMLElement, patch: SettingsPatch) {
  if (patch.display_modes) return controls.querySelector<HTMLInputElement>('[data-mode-entry]') ?? undefined;
  const item = Object.keys(patch.stats_overlay_item_changes ?? {})[0];
  const field = patch.metalfx !== undefined ? 'metalfx_method'
    : patch.mouselook_enabled !== undefined ? 'mouselook' : Object.keys(patch)[0];
  return [...controls.querySelectorAll<HTMLInputElement | HTMLSelectElement>(sharedDisplayControl)].find(control => {
    const d = control.dataset;
    return item ? d.statsOverlayItem === item : (d.containerCfg ?? d.containerToggle ?? d.detailClassicCfg) === field;
  });
}

export interface PanelFeedback { message: string; ok: boolean }
interface PanelHost {
  controls: HTMLFieldSetElement;
  scroller?: HTMLElement;
  registration?: ExecutableRegistration;
  /** Lists in place of drawings to choose on. */
  list?: boolean;
  isOpen(): boolean;
  /** Something only the window can show comes next. */
  close(): void;
  feedback(feedback: PanelFeedback | undefined): void;
  busy(busy: boolean): void;
  painted?(): void;
}

/** The settings of one kind, drawn into `host.controls` and saved from there. */
export function environmentPanel(
  state: AppState, root: HTMLElement, entry: AppEntry, kind: EnvironmentSettingsKind, host: PanelHost,
): { paint(): void; isBusy(): boolean; hasDraft?(): boolean; discardDraft?(): void; watch?(repaint: () => void): () => void } {
  const { controls, scroller, registration } = host;
  const instance = entry.instance!;
  const instanceId = instance.instance_id;
  const currentTarget = panelTarget(state, instance);
  const setConfig = state.bridge.setContainerConfig!;
  let config = environmentConfig(entry);
  let requested = false;
  let edited = false;
  let displayTab: DisplayTab = 'picture';
  let busy = false;
  let feedback: PanelFeedback | undefined;
  const running = (): boolean => isRunningEntry(state.entries.find((item) => item.instance?.instance_id === instanceId) ?? entry);
  const rememberFocus = (active: Element | null = document.activeElement): string | null => {
    if (!active || !controls.contains(active)) return null;
    const stable = focusKeyOf(active, controls);
    if (stable) return stable;
    const own = [...active.attributes].find(({ name }) => /^data-(container|km|cp|stats-overlay|detail-classic)-/.test(name));
    if (own) return `[${own.name}="${CSS.escape(own.value)}"]`;
    return null;
  };

  const paintFeedback = (): void => host.feedback(feedback);

  type ReviewPosition = { focus: string | null; scroll: number };
  let undo: { patch: SettingsPatch; position: ReviewPosition; tab: DisplayTab } | undefined;
  const save = async (patch: SettingsPatch, message: string, confirmed = false, resume?: ReviewPosition): Promise<void> => {
    if (busy || !host.isOpen()) return;
    if (!currentTarget()) {
      host.close();
      notify('The selected app changed. Reopen its settings.', 'warning');
      return;
    }
    const focus = resume ? resume.focus : rememberFocus();
    edited = true;
    const apps = sharedDisplayApps(state.entries.find(item => item.instance?.instance_id === instanceId) ?? entry);
    const edit = kind === 'display' && !patch.display_guard ? displayEdit(instance, config, patch) : undefined;
    const selected = kind === 'display' && apps && (!host.list || patch.display_modes) && !confirmed
      ? sharedSelection(controls, patch) : undefined;
    // A list host asks from the visible selection before committing the row.
    if (selected && apps) {
      const position = { focus: rememberFocus(selected), scroll: scroller?.scrollTop ?? 0 };
      const confirm = document.createElement('div');
      confirm.className = 'display-confirm';
      confirm.setAttribute('role', 'group');
      confirm.dataset.testid = 'display-confirm';
      const note = document.createElement('p');
      const heading = document.createElement('strong');
      const name = selected.closest('label')?.querySelector('.info-key')?.textContent
        ?? selected.closest('label')?.textContent?.trim() ?? selected.closest('.info-row')?.querySelector('.info-key')?.textContent
        ?? selected.getAttribute('aria-label');
      const value = patch.display_modes ? patch.display_modes.join(', ') || trText('Remove') : selected instanceof HTMLInputElement
        ? trText(selected.checked ? '켬' : '끔') : patch.display_resolution_limit ?? selected.selectedOptions[0]?.text;
      heading.textContent = [name, value].filter(Boolean).join(' · ');
      note.textContent = trText('Applies to all apps in this Windows environment.');
      const names = document.createElement('p');
      names.translate = false;
      names.textContent = apps.join(', ');
      const button = (text: string, accept: boolean) => {
        const b = document.createElement('button');
        b.type = 'button';
        b.className = accept ? 'btn-primary btn-sm' : 'btn-sm';
        b.textContent = trText(text);
        b.onclick = () => {
          confirm.remove();
          controls.disabled = false;
          busy = false;
          host.busy(false);
          if (accept) void save(patch, message, true, position);
          else paint(position.focus, position.scroll);
        };
        return b;
      };
      const cancel = button('Cancel', false);
      confirm.addEventListener('keydown', event => {
        if (event.key !== 'Escape') return;
        event.preventDefault();
        event.stopPropagation();
        cancel.click();
      });
      confirm.append(heading, note, names, cancel, button('Apply', true));
      busy = true;
      controls.disabled = true;
      host.busy(true);
      controls.before(confirm);
      cancel.focus();
      confirm.scrollIntoView?.({ block: 'nearest' });
      return;
    }
    busy = true;
    controls.disabled = true;
    host.busy(true);
    feedback = undefined;
    paintFeedback();
    try {
      const body = edit?.patch ?? patch;
      const guard = body.display_guard ?? (instance.created_at ? {
        created_at: instance.created_at, registration_count: instance.registrations?.length ?? 0,
        registrations_revision: instance.registrations_revision,
      } : undefined);
      const result = await setConfig({ instance_id: instanceId, ...body, ...(guard && { display_guard: guard }) });
      if (!currentTarget()) return;
      undo = edit?.undo ? {
        patch: edit.undo, tab: displayTab, position: resume ?? { focus, scroll: scroller?.scrollTop ?? 0 },
      } : undefined;
      config = result.container_config;
      view?.saved?.(config);
      const current = state.entries.find((item) => item.instance?.instance_id === instanceId);
      if (current?.instance && current.instance.created_at === instance.created_at) current.instance = { ...current.instance, container_config: config };
      feedback = { message, ok: true };
      render(root, state);
    } catch (error) {
      feedback = { message: actionFailedMessage('Save Windows environment settings', error, { showLogPath: false }), ok: false };
      if (host.isOpen()) {
        if (access().explained(state, root, error)) host.close();
      }
    } finally {
      busy = false;
      controls.disabled = false;
      host.busy(false);
      if (host.isOpen()) paint(focus, resume?.scroll);
    }
  };
  const paint = (focus = rememberFocus(), scroll = scroller?.scrollTop ?? 0): void => {
    const shown = new Map([...controls.querySelectorAll<HTMLDetailsElement>('details[data-testid]')].map((part) => [part.dataset.testid, part.open]));
    if (view) {
      view.draw();
    } else {
      controls.innerHTML = renderDisplaySettings(instance, config, displayTab);
      attachDisplaySettings(controls, { ...instance, container_config: config }, save, (tab) => {
        displayTab = tab;
        if (scroller) scroller.scrollTop = 0;
      });
      if (!host.list) for (const part of appParts()) {
        const row = part.programDisplay?.(state, root, instance, registration);
        if (row) controls.querySelector('[data-display-panel="picture"]')?.prepend(row);
      }
      const liveStatus = controls.querySelector<HTMLElement>('[data-testid="container-display-status"]');
      if (liveStatus) watchDisplayStatus(liveStatus, state.bridge, instanceId, running());
    }
    labelSettingRows(controls);
    applyDomLocalization(controls, getLocale());
    controls.querySelectorAll<HTMLDetailsElement>('details[data-testid]').forEach((part) => {
      part.open = shown.get(part.dataset.testid) ?? part.open;
    });
    controls.disabled = false;
    if (scroller) scroller.scrollTop = scroll;
    if (focus) controls.querySelector<HTMLElement>(focus)?.focus({ preventScroll: true });
    paintFeedback();
    if (undo && feedback?.ok) {
      const inverse = undo;
      const button = document.createElement('button');
      button.type = 'button';
      button.className = 'btn-text';
      button.dataset.testid = 'display-undo';
      button.textContent = trText('Undo display change');
      button.onclick = () => {
        if (undo === inverse) void save(inverse.patch, trText('Saved.'), true, inverse.tab === displayTab ? inverse.position : undefined);
      };
      controls.closest('.environment-settings-dialog')?.querySelector('.environment-settings-feedback')?.append(button);
    }
    host.painted?.();
  };
  const make = settingsPanel(kind) ?? (kind === 'controller' ? controllerPanel : kind === 'keyboard' ? keyboardPanel : undefined);
  const view = make?.({
    state, root, instance, controls, registration, list: host.list,
    launcher: resolveAppArchetype(entry.app, instance) === 'game-launcher',
    config: () => config,
    repaint: () => { if (host.isOpen() && !busy) paint(); },
    save,
    say: (message, ok) => {
      feedback = { message, ok };
      paintFeedback();
    },
    close: host.close,
  });
  // Read in-game choices once on opening. Never replace an edit in progress
  // with a slower reply, or repeat the settings read on a status tick.
  const show = () => {
    paint();
    if (requested || kind !== 'display') return;
    requested = true;
    controls.addEventListener('input', () => { edited = true; }, { once: true });
    void state.bridge.getInstances({ currentSettings: true }).then(({ instances }) => {
      if (!host.isOpen() || edited || busy) return;
      const fresh = instances.find((row) => row.instance_id === instanceId && row.created_at === instance.created_at);
      if (fresh?.container_config && JSON.stringify(config) !== JSON.stringify(fresh.container_config)) {
        config = fresh.container_config;
        paint();
      }
    }, () => { /* The last known settings are still usable. */ });
  };
  return { paint: show, isBusy: () => busy, hasDraft: view?.hasDraft, discardDraft: view?.discardDraft, watch: view?.watch };
}

// The shell can reuse a window handle for another process while settings are open.
let watchReturn: ((listing: ContainerWindowsResponse) => void) | undefined;
export function checkReturnWindow(listing: ContainerWindowsResponse) {
  watchReturn?.(listing);
}

export function openEnvironmentSettings(
  state: AppState,
  root: HTMLElement,
  instanceId: string,
  kind: EnvironmentSettingsKind,
  opener: HTMLElement,
  registration?: ExecutableRegistration,
  returnWindow?: ContainerWindow,
  returnSession?: string | null,
): void {
  const entry = state.entries.find((item) => item.instance?.instance_id === instanceId);
  const setConfig = state.bridge.setContainerConfig;
  if (!entry?.instance || !setConfig || document.querySelector('.environment-settings-dialog[open]')) return;
  const instance = entry.instance;
  if (registration && kind !== 'display') {
    const id = registration.id;
    const current = instance.registrations?.find(reg => reg.id === id);
    if (!current || JSON.stringify(targetFields({ instance, reg: registration })) !== JSON.stringify(targetFields({ instance, reg: current }))) {
      notify('The selected app changed. Reopen its settings.', 'warning');
      return;
    }
    registration = inputProgram(entry, current);
  }
  const sharedScope = (kind === 'display' || !settingsPanel(kind)) && sharedDisplayApps(entry);
  const openerKey = focusKeyOf(opener, root);
  const dialog = document.createElement('dialog');
  dialog.className = `environment-settings-dialog is-${kind}`;
  dialog.dataset.testid = `${kind}-settings-dialog`;
  dialog.setAttribute('aria-labelledby', 'environment-settings-heading');
  dialog.setAttribute('aria-describedby', sharedScope ? 'environment-name environment-scope' : 'environment-name');
  dialog.innerHTML = `
    <header class="environment-settings-heading">
      <div>
        <div class="environment-settings-name" id="environment-name" translate="no">${esc(environmentName(entry.app, instance))}</div>
        <h2 id="environment-settings-heading" tabindex="-1" autofocus>${esc(trText(environmentSettingsTitles[kind]))}</h2>${helpLink(({ display: 'picture', keyboard: 'keyboard', controller: 'controller' } as const)[kind])}
      </div>
      ${sharedScope ? `<span class="environment-settings-hint" id="environment-scope" data-shared-scope>${esc(trText('Environment defaults'))} · ${esc(trText('Applies to all apps in this Windows environment.'))}</span>` : ''}
      <div class="environment-settings-actions">
        ${returnWindow ? `<button type="button" class="btn-primary btn-sm" data-environment-settings-return>${esc(trText('Return to Windows window'))}</button>` : ''}
        <button type="button" class="action-icon panel-close" data-environment-settings-close>${actionGlyph('close', trText('닫기'))}</button>
      </div>
    </header>
    <div class="environment-settings-body">
      <fieldset class="environment-settings-controls" data-testid="container-${kind}-settings"></fieldset>
    </div>
    <div class="environment-settings-feedback action-feedback" role="status" data-testid="environment-settings-feedback" hidden></div>
  `;
  const heading = dialog.querySelector<HTMLElement>('#environment-settings-heading')!;
  const controls = dialog.querySelector<HTMLFieldSetElement>('.environment-settings-controls')!;
  const panel = dialog.querySelector<HTMLElement>('.environment-settings-body')!;
  const status = dialog.querySelector<HTMLElement>('.environment-settings-feedback')!;
  const returnButton = dialog.querySelector<HTMLButtonElement>('[data-environment-settings-return]');
  const owner = runningTarget(instance);
  const stillAvailable = (listing: ContainerWindowsResponse) => {
    const current = state.entries.find(item => item.instance?.instance_id === instanceId);
    return returnWindow && returnSession && returnSession === listing.session_revision && listing.ok && listing.status === 'running' && listing.instance_id === instanceId &&
      current && isRunningEntry(current) && runningTarget(current.instance) === owner &&
      listing.windows.some(win => win.hwnd === returnWindow.hwnd && win.pid === returnWindow.pid &&
        win.exe === returnWindow.exe && win.class === returnWindow.class && win.visible);
  };
  const checkReturn = (listing: ContainerWindowsResponse) => {
    if (!returnButton || listing.instance_id !== instanceId || stillAvailable(listing)) return;
    if (document.activeElement === returnButton) heading.focus({ preventScroll: true });
    returnButton.hidden = true;
  };
  if (returnButton) watchReturn = checkReturn;
  const paintFeedback = (feedback: PanelFeedback | undefined): void => {
    status.hidden = !feedback;
    status.textContent = feedback ? trText(feedback.message) : '';
    status.classList.toggle('is-error', feedback?.ok === false);
    status.classList.toggle('is-success', feedback?.ok === true);
  };
  const settings = environmentPanel(state, root, entry, kind, {
    controls, scroller: panel, registration,
    isOpen: () => dialog.open, close: () => dialog.close(), feedback: paintFeedback,
    busy: (busy) => { if (returnButton) returnButton.disabled = busy; },
  });

  const closeButton = dialog.querySelector<HTMLButtonElement>('[data-environment-settings-close]')!;
  let discard: HTMLDivElement | undefined;
  const leave = (done: () => void) => {
    if (!settings.hasDraft?.()) return done();
    if (discard || settings.isBusy()) return;
    const previous = dialog.querySelector<HTMLElement>(':focus');
    discard = document.createElement('div');
    discard.className = 'display-confirm';
    discard.dataset.testid = 'discard-input-drafts';
    const cancel = document.createElement('button');
    cancel.className = 'btn-sm';
    cancel.textContent = trText('Cancel');
    const accept = document.createElement('button');
    accept.className = 'btn-sm';
    accept.textContent = trText('Discard draft');
    const restore = () => {
      discard?.remove();
      discard = undefined;
      controls.disabled = false;
      closeButton.disabled = false;
      if (returnButton) returnButton.disabled = false;
    };
    cancel.onclick = () => { restore(); (previous ?? closeButton).focus(); };
    accept.onclick = () => { restore(); done(); };
    controls.disabled = true;
    closeButton.disabled = true;
    if (returnButton) returnButton.disabled = true;
    discard.append(cancel, accept);
    panel.after(discard);
    cancel.focus();
  };
  const dismiss = () => {
    settings.discardDraft?.();
    dialog.close();
  };
  dialog.addEventListener('cancel', event => {
    // Escape still belongs to the pending review after Tab reaches the help link.
    const cancelReview = panel.querySelector<HTMLButtonElement>('.display-confirm button');
    if (cancelReview) {
      event.preventDefault();
      cancelReview.click();
      return;
    }
    if (!discard && !settings.hasDraft?.()) return;
    event.preventDefault();
    if (discard) discard.querySelector('button')?.click();
    else leave(dismiss);
  });
  closeButton.addEventListener('click', () => leave(dismiss));
  returnButton?.addEventListener('click', event => {
    if (event.detail > 1 || returnButton.hidden || returnButton.disabled) return;
    leave(returnToWindow);
  });
  const returnToWindow = async () => {
    if (!returnWindow || !returnButton || returnButton.hidden || settings.isBusy() || !valid()) return;
    returnButton.disabled = true;
    controls.inert = true;
    try {
      const listing = await state.bridge.getContainerWindows?.(instanceId);
      if (!dialog.open || !valid() || returnButton.hidden) return;
      if (!listing || !stillAvailable(listing)) {
        returnButton.hidden = true;
        paintFeedback({ message: 'This window or tray icon is no longer available.', ok: false });
        heading.focus({ preventScroll: true });
        return;
      }
      const target = `window:${returnWindow.hwnd}`;
      const guard = windowGuard(listing, instanceId, target);
      if (guard && (await state.bridge.actContainerWindow?.(instanceId, target, 'focus', guard))?.ok && dialog.open && valid()) {
        dismiss();
        return;
      }
    } catch {
      // The window can close between opening the dialog and returning to it.
    } finally {
      controls.inert = false;
      returnButton.disabled = false;
    }
    paintFeedback({ message: 'The Windows window could not be brought to the front.', ok: false });
  };
  const valid = panelTarget(state, instance);
  const unwatch = watchPanel(state, () => {
    if (!dialog.open || valid()) return;
    dialog.close();
    if (!state.sheetTargetChanged) notify('The selected app changed. Reopen its settings.', 'warning');
  });
  let stopWatching: (() => void) | undefined;
  dialog.addEventListener('close', () => {
    unwatch();
    if (watchReturn === checkReturn) watchReturn = undefined;
    stopWatching?.();
    dialog.remove();
    const target = opener.isConnected ? opener : openerKey ? root.querySelector<HTMLElement>(openerKey) : null;
    target?.focus({ preventScroll: true });
  });
  settings.paint();
  document.body.append(dialog);
  dialog.showModal();
  stopWatching = settings.watch?.(() => {
    if (dialog.open && !settings.isBusy()) settings.paint();
  });
  heading.focus({ preventScroll: true });
}

export function openMetalFxSettings(state: AppState, root: HTMLElement, instanceId: string, opener: HTMLElement): void {
  if (document.querySelector('.environment-settings-dialog[open]')) return;
  openEnvironmentSettings(state, root, instanceId, 'display', opener);
  const method = document.querySelector<HTMLSelectElement>('.environment-settings-dialog[open] #container-metalfx-method');
  method?.focus({ preventScroll: true });
  method?.scrollIntoView?.({ block: 'center' });
}
