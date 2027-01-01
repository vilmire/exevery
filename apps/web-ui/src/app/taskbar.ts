import { onOtherPopup, takePopupFocus } from '../runtime/popup';
import { actionGlyph } from './iconsHtml';
import { isPressed, trackPress } from './heldPointer';
import { taskbarVisible } from './taskbarPreferences';
import { gameLayoutKey } from './gameExe';
import { gameHistory, sampleGameHistory } from './gameHistory';
// The status bar as a taskbar: a running app's chip opens a list of its
// windows above it (bring to front, minimize, maximize or restore, show one
// the app hid, close, or quit the app), and the tray icons of every running app sit at the
// right, as Windows keeps them (click, right-click for the app's menu,
// double-click). The runtime's window helper answers from inside each app's
// Wine session (`/containers/windows`), refreshed every few seconds while
// anything runs. Everything filled in after a render is localized itself.

import { esc } from './uiKit';
import type { AppState } from './state';
import type { ContainerTrayIcon, ContainerTrayClick, ContainerUsageResponse, ContainerWindowAction, ContainerWindowsResponse, SystemUsageResponse } from '../bridge/types';
import { environmentName, isRunningEntry, localizedAppName } from './appModel';
import { paintWindowControls, runWindowAction, trayImageUrl, windowRowHtml } from './windowsPanel';
import { applyDomLocalization, getLocale, trText } from '../i18n';
import { usageMeters, type UsageKind, type UsageMeter } from '../runtime/resourceUsage';
import { checkReturnWindow, openEnvironmentSettings, renderEnvironmentSettingsButtons, type EnvironmentSettingsKind } from './environmentSettings';
import { launchedGame } from './launchedGame';
import { runningTarget } from './menuTarget';
import { askAndStop } from './quitPrompt';
import { taskManager } from './taskManager';

const REFRESH_MS = 3000;
const listings = new Map<string, ContainerWindowsResponse>();
const latest = new Map<string, symbol>();
/** The popover and opt-in history share the same environment usage read. */
let usageRead = 0;
let openUsage: ContainerUsageResponse | undefined;
/** Everything running, with the Mac's GPU load, for the meters beside the tray. */
let systemUsage: SystemUsageResponse | undefined;
let timer: ReturnType<typeof setInterval> | undefined;
let openFor: string | undefined;
let openedTarget: string | undefined;
const listingTargets = new Map<string, string>();
let currentState: AppState | undefined;
let currentBar: HTMLElement | undefined;
let currentRoot: HTMLElement | undefined;
const trayButtons = new WeakMap<HTMLElement, Map<string, HTMLButtonElement>>();
const trayImages = new WeakMap<HTMLButtonElement, string>();

function runningInstances(state: AppState): { slug: string; instanceId: string }[] {
  return state.entries
    .filter((e) => isRunningEntry(e) && e.instance?.instance_id)
    .map((e) => ({ slug: e.app.slug, instanceId: e.instance!.instance_id }));
}

export function taskbarAvailable(state: AppState): boolean {
  return Boolean(state.bridge.getContainerWindows && state.bridge.actContainerWindow);
}

async function refreshAll(): Promise<void> {
  const state = currentState;
  if (!state?.bridge.getContainerWindows) return;
  const running = runningInstances(state);
  for (const id of [...listings.keys()]) {
    if (!running.some((r) => r.instanceId === id)) {
      listings.delete(id);
      listingTargets.delete(id);
      latest.delete(id);
    }
  }
  await Promise.all(
    running.map(async ({ instanceId }) => {
      const target = runningTarget(state.entries.find(e => e.instance?.instance_id === instanceId)?.instance);
      if (!target) return;
      const request = Symbol();
      latest.set(instanceId, request);
      let listing: ContainerWindowsResponse;
      try {
        listing = await state.bridge.getContainerWindows!(instanceId);
      } catch {
        listing = { ok: false, status: 'failed', instance_id: instanceId, windows: [], tray: [] };
      }
      if (state !== currentState || target !== runningTarget(state.entries.find(e => e.instance?.instance_id === instanceId)?.instance)) return;
      if (latest.get(instanceId) !== request || listing.instance_id !== instanceId) return;
      listings.set(instanceId, listing);
      checkReturnWindow(listing);
      listingTargets.set(instanceId, target);
      // A window list need not wait for CPU sampling or another environment.
      if (instanceId === openFor) paint();
    }),
  );
  const requests = new Map<string, Promise<ContainerUsageResponse>>();
  const read = (id: string) => {
    const usage = requests.get(id) ?? state.bridge.getContainerUsage!(id, gameHistory(state).needsProducts(id));
    requests.set(id, usage);
    return usage;
  };
  if (state.bridge.getContainerUsage) {
    for (const { instanceId } of running) sampleGameHistory(state, instanceId, () => read(instanceId));
  }
  await Promise.all([refreshOpenUsage(state, state.bridge.getContainerUsage ? read : undefined), refreshSystemUsage(state),
    taskManager.sample(state, state.bridge.getContainerUsage ? read : undefined)]);
  paint();
}

async function refreshOpenUsage(state: AppState, read = state.bridge.getContainerUsage): Promise<void> {
  const instanceId = openFor;
  const request = ++usageRead;
  const target = openedTarget;
  const current = () => request === usageRead && instanceId === openFor && target === openedTarget && state === currentState;
  if (!instanceId || !read) {
    openUsage = undefined;
    return;
  }
  try {
    const usage = await read(instanceId);
    if (current()) openUsage = usage;
  } catch {
    if (current()) openUsage = undefined;
  }
}

async function refreshSystemUsage(state: AppState): Promise<void> {
  if (!taskbarVisible('usage') || !state.bridge.getSystemUsage || !runningInstances(state).length) {
    systemUsage = undefined;
    return;
  }
  try {
    systemUsage = await state.bridge.getSystemUsage();
  } catch {
    systemUsage = undefined;
  }
}

const USAGE_ICONS: Record<UsageKind, string> = {
  // A chip with pins, a memory module, and a chip marked as a display's.
  cpu: '<rect x="4" y="4" width="8" height="8" rx="1.5"/><rect x="6.5" y="6.5" width="3" height="3" rx="0.5"/><path d="M6 2v2M10 2v2M6 12v2M10 12v2M2 6h2M2 10h2M12 6h2M12 10h2"/>',
  memory: '<rect x="1.5" y="4.5" width="13" height="6" rx="1.5"/><path d="M4.5 10.5v2M8 10.5v2M11.5 10.5v2M5 7.5h6"/>',
  gpu: '<rect x="1.5" y="3.5" width="13" height="8" rx="1.5"/><path d="M5.5 14h5M8 11.5V14M4.5 8.5l2-2.5 2 2 1.5-1.5 1.5 2"/>',
};

function meterReading(meter: UsageMeter) {
  const text = `${trText(meter.label)} ${meter.value}`;
  const displayed = meter.kind === 'gpu' ? `GPU ${meter.value}` : text;
  const share = Number((meter.fraction * 100).toFixed(1)) + '%';
  const hint = meter.kind === 'memory' && meter.fraction > 0 ? `${trText(meter.label)} ${share} · ${meter.value}` : text;
  return { text: hint, displayed, height: Math.round(meter.fraction * 100) + '%' };
}

// The bar scrolls horizontally. Anchor outside its clipping rectangle.
function placeReading(node: HTMLElement) {
  const box = node.getBoundingClientRect();
  node.style.setProperty('--meter-x', `${Math.max(112, Math.min(innerWidth - 112, box.left + box.width / 2))}px`);
  node.style.setProperty('--meter-y', `${Math.max(36, box.top - 8)}px`);
}

function meterHtml(meter: UsageMeter): string {
  const { text, displayed, height } = meterReading(meter);
  return `<span class="usage-meter" tabindex="0" role="img" data-usage-meter="${meter.kind}" aria-label="${esc(text)}">
    <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${USAGE_ICONS[meter.kind]}</svg>
    <span class="usage-value" aria-hidden="true" translate="no">${esc(displayed)}</span>
    <span class="usage-meter-bar" aria-hidden="true"><span style="height:${height}"></span></span>
  </span>`;
}

// Keep the hovered or focused meter alive when only the readings change.
function paintMeters(container: HTMLElement, meters: UsageMeter[]): void {
  const nodes = Array.from(container.children) as HTMLElement[];
  if (nodes.length !== meters.length || meters.some((m, i) => nodes[i].dataset.usageMeter !== m.kind)) {
    container.innerHTML = meters.map(meterHtml).join('');
    for (const node of container.querySelectorAll<HTMLElement>('.usage-meter')) {
      node.onpointerenter = node.onfocus = () => placeReading(node);
    }
    return;
  }
  meters.forEach((meter, i) => {
    const node = nodes[i];
    const { text, displayed, height } = meterReading(meter);
    if (node.getAttribute('aria-label') !== text) {
      node.setAttribute('aria-label', text);
      node.querySelector('.usage-value')!.textContent = displayed;
    }
    if (node.matches(':hover, :focus-visible')) placeReading(node);
    const bar = node.querySelector<HTMLElement>('.usage-meter-bar > span')!;
    if (bar.style.height !== height) bar.style.height = height;
  });
}

function trayKey(id: string, icon: ContainerTrayIcon) {
  return JSON.stringify([id, listingTargets.get(id), icon.owner, icon.id, icon.pid, icon.exe]);
}

// The tray grows towards the left. Keep live icons under the pointer and defer
// layout changes across a press or the two clicks of a double-click.
function paintTray(tray: HTMLElement, state: AppState) {
  const buttons = trayButtons.get(tray) ?? new Map<string, HTMLButtonElement>();
  trayButtons.set(tray, buttons);
  const held = isPressed(tray) || [...buttons.keys()].some(key => pendingTrayClicks.has(key));
  const keep = new Set<string>();
  const first = tray.firstElementChild;
  if (taskbarVisible('tray')) for (const [instanceId, listing] of listings) {
    const entry = state.entries.find(e => e.instance?.instance_id === instanceId);
    for (const icon of listing.tray ?? []) {
      if (icon.hidden) continue;
      const key = trayKey(instanceId, icon);
      keep.add(key);
      let button = buttons.get(key);
      if (!button) {
        if (held) continue;
        button = document.createElement('button');
        button.type = 'button';
        button.className = 'taskbar-tray-icon';
        button.dataset.trayInstance = instanceId;
        button.dataset.trayTarget = `tray:${icon.owner}:${icon.id}`;
        wireTrayIcon(button, instanceId, button.dataset.trayTarget, key);
        buttons.set(key, button);
        tray.insertBefore(button, first);
      }
      const title = entry && getLocale() !== 'ko' && /런처$/.test(icon.tip?.trim() ?? '')
        ? localizedAppName(entry.app, entry.instance) : icon.tip || icon.exe;
      if (button.title !== title) {
        button.title = title;
        button.setAttribute('aria-label', title);
      }
      const imageKey = `${icon.image_size}:${icon.image_bgra}`;
      if (trayImages.get(button) !== imageKey) {
        const url = trayImageUrl(icon);
        button.innerHTML = url ? `<img src="${url}" alt="" width="16" height="16">` : '<span aria-hidden="true"></span>';
        trayImages.set(button, imageKey);
      }
    }
  }
  if (!held) for (const [key, button] of buttons) {
    if (keep.has(key)) continue;
    button.remove();
    buttons.delete(key);
  }
}

function windowsHtml(instanceId: string): string {
  const listing = listingTargets.get(instanceId) === openedTarget ? listings.get(instanceId) : undefined;
  let body: string;
  if (!listing) body = '<div class="windows-panel-empty">창 목록을 불러오는 중…</div>';
  else if (listing.status === 'unsupported') body = '<div class="windows-panel-empty">이 런타임 버전은 창 목록을 지원하지 않습니다. 런타임이 업데이트되면 표시됩니다.</div>';
  else if (listing.status === 'failed') body = '<div class="windows-panel-empty">창 목록을 불러오지 못했습니다.</div>';
  else {
    // Windows the app hid (tray helpers, message windows) are rarely what
    // the user wants: they wait behind a disclosure under the visible ones.
    const shown = listing.windows.filter((w) => w.visible);
    const hidden = listing.windows.filter((w) => !w.visible);
    const row = (window: (typeof listing.windows)[number]) => windowRowHtml(window, listing.can_recover);
    body =
      (shown.map(row).join('') || '<div class="windows-panel-empty">열린 창이 없습니다.</div>') +
      (hidden.length
        ? `<details class="taskbar-hidden-windows"><summary>숨긴 창 <span translate="no">(${hidden.length})</span></summary>${hidden.map(row).join('')}</details>`
        : '');
  }
  return body;
}

function popoverHtml(state: AppState, name: string, environment: string): string {
  return `<div class="taskbar-popover-head"><span class="windows-panel-heading">${esc(name)}</span>
      <span class="taskbar-usage" data-testid="taskbar-usage"></span>
      <div class="taskbar-popover-actions">
        ${renderEnvironmentSettingsButtons(state, 'taskbar')}
        <button type="button" class="action-icon" data-taskbar-details>${actionGlyph('details', trText('앱 정보'))}</button>
        <button type="button" class="action-icon panel-close" data-taskbar-close>${actionGlyph('close', trText('닫기'))}</button>
      </div></div>
    <div class="windows-panel-group"></div>
    <div class="taskbar-popover-foot">
      <span class="taskbar-environment" translate="no" data-testid="taskbar-environment">${esc(environment)}</span>
      <button type="button" class="btn-sm" data-taskbar-tasks aria-haspopup="dialog">${esc(trText('작업 관리자'))}</button>
      <button type="button" class="btn-sm" data-taskbar-quit data-testid="taskbar-quit">${esc(trText('Quit all apps in this environment'))}</button></div>`;
}

async function act(instanceId: string, target: string, action: ContainerWindowAction | ContainerTrayClick): Promise<void> {
  const state = currentState;
  if (!state?.bridge.actContainerWindow) return;
  await runWindowAction(state, instanceId, target, action);
  await refreshAll();
}

// The runtime's double action sends the complete gesture, including its first click.
const trayClickDelay = 420;
const pendingTrayClicks = new Map<string, ReturnType<typeof setTimeout>>();
function wireTrayIcon(button: HTMLButtonElement, id: string, target: string, key: string) {
  const owner = listingTargets.get(id);
  const send = (action: ContainerTrayClick) => {
    // A repaint can replace the button between clicks. Only the same live icon may receive them.
    if (!owner || listingTargets.get(id) !== owner || !currentBar?.isConnected ||
        owner !== runningTarget(currentState?.entries.find(e => e.instance?.instance_id === id)?.instance) ||
        !listings.get(id)?.tray?.some(icon => !icon.hidden && trayKey(id, icon) === key)) return;
    void act(id, target, action);
  };
  button.addEventListener('click', event => {
    if (event.detail === 0) return send('left');
    const pending = pendingTrayClicks.get(key);
    clearTimeout(pending);
    if (event.detail > 1) {
      pendingTrayClicks.delete(key);
      if (pending !== undefined) send('double');
      return;
    }
    pendingTrayClicks.set(key, setTimeout(() => {
      pendingTrayClicks.delete(key);
      send('left');
      paint();
    }, trayClickDelay));
  });
  button.addEventListener('contextmenu', ev => {
    ev.preventDefault();
    clearTimeout(pendingTrayClicks.get(key));
    pendingTrayClicks.delete(key);
    send('right');
  });
}

/** Redraws the tray and the open popover in place (no full render). */
function paint(): void {
  const state = currentState;
  const bar = currentBar;
  if (typeof document === 'undefined' || !state || !bar || !bar.isConnected) return;
  taskManager.sync(state);
  const usage = bar.querySelector<HTMLElement>('[data-taskbar-system-usage]');
  if (usage) {
    const meters = taskbarVisible('usage') && runningInstances(state).length > 0
      ? usageMeters(systemUsage, systemUsage?.gpu_percent) : [];
    paintMeters(usage, meters);
    usage.hidden = !meters.length;
  }
  const tray = bar.querySelector<HTMLElement>('[data-taskbar-tray]');
  if (tray) paintTray(tray, state);
  const win = bar.closest('.app-window') ?? document;
  const previous = win.querySelector<HTMLElement>('[data-taskbar-popover]');
  if (!openFor || previous?.dataset.taskbarPopover !== openFor) previous?.remove();
  if (!openFor) return;
  const running = runningInstances(state).find((r) => r.instanceId === openFor);
  const chip = running ? bar.querySelector<HTMLElement>(`#sidebar-running [data-slug="${CSS.escape(running.slug)}"]`) : null;
  if (!running || !chip || openedTarget !== runningTarget(state.entries.find(e => e.instance?.instance_id === openFor)?.instance)) {
    previous?.remove();
    openFor = undefined;
    return;
  }
  const entry = state.entries.find((e) => e.app.slug === running.slug);
  const name = chip.querySelector('.app-list-name')?.textContent ?? entry?.app.name ?? '';
  const pop = previous?.isConnected ? previous : document.createElement('div');
  const fresh = !pop.isConnected;
  if (fresh) {
    pop.className = 'taskbar-popover';
    pop.tabIndex = -1;
    pop.setAttribute('role', 'dialog');
    pop.setAttribute('aria-label', name);
    pop.dataset.taskbarPopover = running.instanceId;
    pop.dataset.testid = 'taskbar-popover';
    pop.innerHTML = popoverHtml(state, name, entry ? environmentName(entry.app, entry.instance) : name);
    (bar.parentElement ?? document.body).append(pop);
    applyDomLocalization(pop, getLocale());
  }
  const rect = chip.getBoundingClientRect();
  pop.style.left = `clamp(8px, ${Math.max(8, rect.left)}px, 100vw - min(480px, 100vw - 16px) - 8px)`;
  const meters = pop.querySelector<HTMLElement>('.taskbar-usage')!;
  paintMeters(meters, usageMeters(openUsage?.instance_id === running.instanceId ? openUsage : undefined));
  const group = pop.querySelector<HTMLElement>('.windows-panel-group')!;
  const windows = windowsHtml(running.instanceId);
  const expanded = group.querySelector<HTMLDetailsElement>('details')?.open;
  const active = document.activeElement as HTMLElement | null;
  const focused = group.contains(active) ? active : null;
  const top = group.scrollTop;
  if (paintWindowControls(group, state, running.instanceId, listings.get(running.instanceId), windows, refreshAll)) {
    const details = group.querySelector<HTMLDetailsElement>('details');
    if (details && expanded) details.open = true;
    if (focused) {
      const same = [...group.querySelectorAll<HTMLElement>('button,select,summary')].find(item =>
        item.closest<HTMLElement>('[data-win-pid]')?.dataset.winPid === focused.closest<HTMLElement>('[data-win-pid]')?.dataset.winPid
          && item.tagName === focused.tagName && item.dataset.winTarget === focused.dataset.winTarget
          && item.dataset.winAction === focused.dataset.winAction && item.dataset.winZoom === focused.dataset.winZoom);
      (same ?? chip).focus({ preventScroll: true });
    }
    group.scrollTop = top;
  }
  if (!fresh) return;
  pop.querySelector<HTMLButtonElement>('[data-taskbar-tasks]')!.onclick = () => {
    chip.focus({ preventScroll: true });
    taskManager.toggle(running.instanceId);
  };
  pop.querySelector<HTMLButtonElement>('[data-taskbar-close]')!.onclick = () => {
    openFor = undefined;
    pop.remove();
    chip.focus({ preventScroll: true });
  };
  pop.querySelector<HTMLButtonElement>('[data-taskbar-details]')?.addEventListener('click', () => {
    openFor = undefined;
    pop.remove();
    const current = state.entries.find(e => e.instance?.instance_id === running.instanceId);
    if (!current || !isRunningEntry(current)) return;
    const registration = launchedGame(current.instance)?.registration;
    if (chip.dataset.gameReg !== registration?.id) return;
    chip.focus({ preventScroll: true });
    openDetails?.(current.app.slug, registration?.id);
  });
  pop.querySelector<HTMLButtonElement>('[data-taskbar-quit]')?.addEventListener('click', () => {
    if (!entry || !currentRoot) return;
    openFor = undefined;
    pop.remove();
    chip.focus({ preventScroll: true });
    const listing = listings.get(running.instanceId);
    const programs = listing?.status === 'running' && listing.session_revision &&
      listing.session_revision === entry.instance?.active_session_revision
      ? [...new Set(listing.windows.filter(w => w.visible || w.minimized).map(w => w.exe).filter(Boolean))]
      : [];
    void askAndStop(state, entry, currentRoot, undefined, programs);
  });
  pop.querySelectorAll<HTMLButtonElement>('[data-environment-settings]').forEach((button) => {
    button.addEventListener('click', () => {
      if (!currentRoot) return;
      const game = launchedGame(entry?.instance)?.registration;
      const windows = (listings.get(running.instanceId)?.windows ?? []).filter((window) => window.visible && !window.minimized);
      const gameExe = game ? gameLayoutKey(game.path) : null;
      const gameWindow = gameExe ? windows.filter((window) => gameLayoutKey(window.exe) === gameExe) : windows;
      const returnWindow = gameWindow.find((window) => window.foreground) ?? gameWindow[0];
      openFor = undefined;
      pop.remove();
      openEnvironmentSettings(state, currentRoot, running.instanceId, button.dataset.environmentSettings as EnvironmentSettingsKind,
        chip, game, returnWindow, listings.get(running.instanceId)?.session_revision);
    });
  });
}

let openDetails: ((slug: string, registrationId?: string) => void) | undefined;

/** A click on a running app's chip: its windows, or none if they were open. */
export function toggleTaskbarWindows(state: AppState, slug: string): boolean {
  if (!taskbarAvailable(state)) return false;
  const running = runningInstances(state).find((r) => r.slug === slug);
  if (!running) return false;
  if (openFor !== running.instanceId) takePopupFocus('windows');
  openFor = openFor === running.instanceId ? undefined : running.instanceId;
  openedTarget = openFor ? runningTarget(state.entries.find(e => e.instance?.instance_id === openFor)?.instance) : undefined;
  openUsage = undefined;
  if (openFor && !listings.get(openFor)?.windows.length) listings.delete(openFor);
  paint();
  if (openFor) {
    currentRoot?.querySelector<HTMLElement>('[data-taskbar-popover]')?.focus({ preventScroll: true });
    void refreshAll();
    // CPU is measured between two readings: take the second one soon rather
    // than leave the figure out until the next regular refresh.
    const opened = openFor;
    setTimeout(() => {
      if (openFor === opened && currentState) void refreshOpenUsage(currentState).then(paint);
    }, 1200);
  }
  return true;
}

/**
 * Turns a freshly rendered status bar into the taskbar: a tray area at the
 * right, and the refresh loop while anything runs.
 */
export function decorateTaskbar(
  state: AppState,
  root: HTMLElement,
  bar: HTMLElement,
  onOpenDetails: (slug: string, registrationId?: string) => void,
): void {
  for (const [id, previous] of listingTargets) {
    if (currentState !== state || previous !== runningTarget(state.entries.find(e => e.instance?.instance_id === id)?.instance)) {
      listingTargets.delete(id);
      listings.delete(id);
    }
  }
  currentState = state;
  currentRoot = root;
  currentBar = bar;
  openDetails = onOpenDetails;
  if (!taskbarAvailable(state)) { taskManager.close(); return; }
  const tray = document.createElement('div');
  tray.className = 'taskbar-tray';
  trackPress(tray, paint);
  tray.dataset.taskbarTray = '';
  tray.dataset.testid = 'taskbar-tray';
  tray.setAttribute('role', 'toolbar');
  tray.setAttribute('aria-label', '트레이 아이콘');
  // What everything running uses, to the left of the tray icons.
  const usage = document.createElement('div');
  usage.className = 'taskbar-system-usage';
  usage.dataset.taskbarSystemUsage = '';
  usage.dataset.testid = 'taskbar-system-usage';
  usage.hidden = true;
  taskManager.attach(state, bar, usage);
  const footer = bar.querySelector('.sidebar-footer');
  if (footer) {
    bar.insertBefore(tray, footer);
    bar.insertBefore(usage, footer);
  } else bar.append(usage, tray);
  // Paint what is known now, after the bar is in the document.
  queueMicrotask(paint);
  const anyRunning = runningInstances(state).length > 0;
  if (anyRunning && !timer) {
    void refreshAll();
    timer = setInterval(() => {
      if (!currentState || runningInstances(currentState).length === 0) {
        clearInterval(timer);
        timer = undefined;
        listings.clear();
        listingTargets.clear();
        openFor = undefined;
        paint();
        return;
      }
      // Behind a full-screen game nobody sees it, and each look runs programs beside the game.
      if (document.visibilityState === 'hidden') return;
      void refreshAll();
    }, REFRESH_MS);
  }
}

onOtherPopup('windows', closeTaskbarWindows);

export function closeTaskbarWindows(): void {
  if (!openFor) return;
  openFor = undefined;
  paint();
}

/** Closes the popover on a click elsewhere. */
if (typeof document !== 'undefined') {
  document.addEventListener('keydown', ev => {
    if (!openFor || ev.key !== 'Escape' || ev.defaultPrevented || document.querySelector('dialog[open], [aria-modal="true"]')) return;
    ev.preventDefault();
    const item = currentState && runningInstances(currentState).find(r => r.instanceId === openFor);
    closeTaskbarWindows();
    if (item) currentBar?.querySelector<HTMLElement>(`#sidebar-running [data-slug="${CSS.escape(item.slug)}"]`)?.focus();
  });
  document.addEventListener('mousedown', (ev) => {
    if (!openFor) return;
    const t = ev.target as HTMLElement | null;
    if (t?.closest('[data-taskbar-popover]') || (ev.button === 0 && t?.closest('#sidebar-running'))) return;
    closeTaskbarWindows();
  });
}
