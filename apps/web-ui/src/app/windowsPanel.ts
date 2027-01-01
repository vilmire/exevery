import { installerWindow } from './recipeGuidance';
import { actionGlyph } from './iconsHtml';
// The open windows and tray icons of a running app, with what can be done to
// each: bring to front, minimize, maximize or restore, show a window the app
// hid (one that went to its tray icon), close; click, double-click or open the
// menu of a tray icon. The runtime's window helper answers from inside the
// app's own Wine session (`/containers/windows`), so this is the Windows view
// of the app, including windows macOS does not show.

import { esc } from './uiKit';
import { sameWindowOwner, windowGuard } from '../bridge/windowGuard';
import { runningTarget } from './menuTarget';
import { applyDomLocalization, getLocale, trText } from '../i18n';
import { notify } from './notifications';
import type { AppState } from './state';
import type {
  ContainerTrayClick,
  ContainerTrayIcon,
  ContainerWindow,
  ContainerWindowAction,
  ContainerWindowsResponse,
} from '../bridge/types';

const REFRESH_MS = 3000;

/** The last listing per app, so a re-render shows it at once. */
const cache = new Map<string, ContainerWindowsResponse>();
const inFlight = new Set<string>();
const owners = new Map<string, string | undefined>();
function owner(state: AppState, id: string) {
  return runningTarget(state.entries.find(e => e.instance?.instance_id === id)?.instance);
}
let timer: ReturnType<typeof setInterval> | undefined;

/** A tray icon's image as a data URL, from its bottom-up BGRA pixels. */
export function trayImageUrl(icon: ContainerTrayIcon): string | undefined {
  const side = icon.image_size;
  if (!side || !icon.image_bgra || typeof document === 'undefined') return undefined;
  try {
    const raw = atob(icon.image_bgra);
    if (raw.length !== side * side * 4) return undefined;
    const canvas = document.createElement('canvas');
    canvas.width = side;
    canvas.height = side;
    const ctx = canvas.getContext('2d');
    if (!ctx) return undefined;
    const img = ctx.createImageData(side, side);
    for (let y = 0; y < side; y++) {
      const src = (side - 1 - y) * side * 4; // bottom-up rows
      const dst = y * side * 4;
      for (let x = 0; x < side * 4; x += 4) {
        img.data[dst + x] = raw.charCodeAt(src + x + 2); // R
        img.data[dst + x + 1] = raw.charCodeAt(src + x + 1); // G
        img.data[dst + x + 2] = raw.charCodeAt(src + x); // B
        img.data[dst + x + 3] = raw.charCodeAt(src + x + 3); // A
      }
    }
    ctx.putImageData(img, 0, 0);
    return canvas.toDataURL('image/png');
  } catch {
    return undefined;
  }
}

function windowStateLabel(w: ContainerWindow): string {
  if (!w.visible) return '숨김';
  if (w.minimized) return '최소화';
  if (w.maximized) return '최대화';
  return w.foreground ? '앞' : '';
}

export function windowRowHtml(w: ContainerWindow, canRecover = false): string {
  const target = `window:${w.hwnd}`;
  const btn = (action: Exclude<ContainerWindowAction, `zoom-${number}`>, label: string, extra = ''): string =>
    `<button type="button" class="action-icon" data-win-target="${esc(target)}" data-win-action="${action}"${extra}>${actionGlyph(action === 'close' ? 'closeWindow' : action, trText(label))}</button>`;
  const actions = !w.visible
    ? btn('show', '보이기')
    : [
        btn('focus', '앞으로'),
        w.minimized ? btn('restore', '복원') : btn('minimize', '최소화'),
        w.maximized ? btn('restore', '원래 크기') : btn('maximize', '최대화'),
      ].join('');
  const state = windowStateLabel(w);
  const zoom = w.zoom && w.visible && !w.minimized && !w.maximized
    ? `<label class="window-zoom-control"><span>창 확대</span>
        <select class="btn-sm" data-win-zoom="${esc(target)}">
          <option value="zoom-100"${w.zoom === 100 ? ' selected' : ''}>원래 크기</option>
          <option value="zoom-150"${w.zoom === 150 ? ' selected' : ''} translate="no">150%</option>
          <option value="zoom-200"${w.zoom === 200 ? ' selected' : ''} translate="no">200%</option>
        </select>
      </label>` : '';
  return `<div class="windows-panel-row${w.visible ? '' : ' is-hidden'}" data-testid="window-row-${esc(w.hwnd)}" data-win-pid="${w.pid}" data-win-class="${esc(w.class ?? '')}">
    <div class="windows-panel-main">
      <div class="windows-panel-title" data-win-title="${esc(w.hwnd)}" translate="no"></div>
      <div class="windows-panel-sub"><span translate="no">${esc(w.exe)}</span>${state ? ` · <span>${esc(state)}</span>` : ''}</div>
    </div>
    <div class="windows-panel-actions">${actions}${canRecover ? btn('recover', '화면 안으로') : ''}${btn('close', '창 닫기', ' data-variant="close"')}</div>
    ${zoom}
  </div>`;
}

function trayRowHtml(icon: ContainerTrayIcon): string {
  const target = `tray:${icon.owner}:${icon.id}`;
  const url = trayImageUrl(icon);
  const btn = (click: ContainerTrayClick, label: string): string =>
    `<button type="button" class="btn-sm" data-win-target="${esc(target)}" data-win-action="${click}">${esc(label)}</button>`;
  return `<div class="windows-panel-row" data-testid="tray-row-${esc(icon.owner)}-${icon.id}" data-win-pid="${icon.pid}">
    ${url ? `<img class="windows-panel-tray-icon" src="${url}" alt="" width="20" height="20">` : '<span class="windows-panel-tray-icon" aria-hidden="true"></span>'}
    <div class="windows-panel-main">
      <div class="windows-panel-title">${esc(icon.tip || icon.exe)}</div>
      <div class="windows-panel-sub" translate="no">${esc(icon.exe)}</div>
    </div>
    <div class="windows-panel-actions">${btn('left', '클릭')}${btn('double', '더블클릭')}${btn('right', '메뉴')}</div>
  </div>`;
}

function bodyHtml(listing: ContainerWindowsResponse | undefined): string {
  if (!listing) return '<div class="windows-panel-empty">창 목록을 불러오는 중…</div>';
  if (listing.status === 'unsupported') {
    return '<div class="windows-panel-empty">이 런타임 버전은 창 목록을 지원하지 않습니다. 런타임이 업데이트되면 표시됩니다.</div>';
  }
  if (listing.status === 'failed') return '<div class="windows-panel-empty">창 목록을 불러오지 못했습니다.</div>';
  if (listing.status === 'not_running') return '<div class="windows-panel-empty">실행 중인 창이 없습니다.</div>';
  const windows = listing.windows.map((w) => windowRowHtml(w, listing.can_recover)).join('');
  const tray = listing.tray.filter((t) => !t.hidden).map(trayRowHtml).join('');
  return `
    <div class="windows-panel-group" data-testid="windows-panel-windows">
      ${windows || '<div class="windows-panel-empty">열린 창이 없습니다.</div>'}
    </div>
    ${tray ? `<div class="windows-panel-label">트레이 아이콘</div><div class="windows-panel-group" data-testid="windows-panel-tray">${tray}</div>` : ''}
  `;
}

async function refresh(state: AppState, instanceId: string): Promise<void> {
  const get = state.bridge.getContainerWindows;
  if (!get || inFlight.has(instanceId)) return;
  const expected = owner(state, instanceId);
  inFlight.add(instanceId);
  let listing: ContainerWindowsResponse;
  try {
    listing = await get(instanceId);
  } catch {
    listing = { ok: false, status: 'failed', instance_id: instanceId, windows: [], tray: [] };
  } finally {
    inFlight.delete(instanceId);
  }
  if (owner(state, instanceId) !== expected || listing.instance_id !== instanceId) return;
  owners.set(instanceId, expected);
  cache.set(instanceId, listing);
  installerWindow(state,listing);
  for (const host of document.querySelectorAll<HTMLElement>(`[data-windows-panel="${CSS.escape(instanceId)}"]`)) {
    fill(state, host, instanceId);
  }
}

type WindowAction = ContainerWindowAction | ContainerTrayClick;

export async function runWindowAction(
  state: AppState, instanceId: string, target: string, action: WindowAction, control?: HTMLElement,
  listing?: ContainerWindowsResponse,
): Promise<boolean> {
  const row = control?.closest<HTMLElement>('.windows-panel-row');
  row?.querySelector('[data-win-error]')?.remove();
  let missing = false;
  try {
    const guard = windowGuard(listing, instanceId, target);
    missing = target.startsWith('window:') && !guard;
    if (!missing && action === 'close') {
      const session = owner(state, instanceId);
      const fresh = await state.bridge.getContainerWindows?.(instanceId);
      missing = !control?.isConnected || owner(state, instanceId) !== session ||
        !sameWindowOwner(guard, windowGuard(fresh, instanceId, target));
    }
    if (!missing) {
      const result = await state.bridge.actContainerWindow?.(instanceId, target, action, guard);
      if (result?.ok && (!result.status || result.status === 'done')) return true;
      missing = result?.status === 'not_found' || result?.status === 'not_running';
    }
  } catch {
    // The helper may become unavailable while the user is using the list.
  }
  const reason = missing ? 'This window or tray icon is no longer available.'
    : action === 'recover' ? '창을 화면 안으로 옮기지 못했습니다.'
    : action.startsWith('zoom-') ? '창 확대를 적용하지 못했습니다.'
    : 'Could not perform this action. Check the window and try again.';
  const label = control instanceof HTMLSelectElement ? control.selectedOptions[0]?.textContent : control?.textContent;
  const message = [label, trText(reason)].filter(Boolean).join(' · ');
  if (row?.isConnected) {
    const error = document.createElement('div');
    error.className = 'action-feedback is-error';
    error.dataset.winError = '';
    error.setAttribute('role', 'alert');
    error.textContent = message;
    row.append(error);
  }
  notify(message, 'error', { toast: !row?.isConnected || missing });
  return false;
}

// A title can change between pointerdown and click. Keep it separate from
// control identity, which includes the window handle, process and class.
const painted = new WeakMap<HTMLElement, { markup: string; session?: string; revision?: string | null }>();
export function paintWindowControls(
  host: HTMLElement, state: AppState, id: string, listing: ContainerWindowsResponse | undefined,
  markup: string, reload: () => Promise<void>,
): boolean {
  const previous = painted.get(host);
  const session = owner(state, id);
  const revision = listing?.session_revision;
  const replace = previous?.markup !== markup || previous.session !== session || previous.revision !== revision;
  if (replace) {
    painted.set(host, { markup, session, revision });
    host.innerHTML = markup;
    applyDomLocalization(host, getLocale());
    host.querySelectorAll<HTMLButtonElement | HTMLSelectElement>('[data-win-action], [data-win-zoom]').forEach(control => {
      const zoom = control instanceof HTMLSelectElement;
      control.addEventListener(zoom ? 'change' : 'click', async event => {
        if (!control.isConnected || owner(state, id) !== session || control.disabled ||
            control.getAttribute('aria-disabled') === 'true' || (event instanceof MouseEvent && event.detail > 1)) return;
        const target = control.dataset.winTarget ?? control.dataset.winZoom;
        const action = zoom ? control.value : control.dataset.winAction;
        if (!target || !action || (zoom && !['zoom-100', 'zoom-150', 'zoom-200'].includes(action))) return;
        if (zoom) control.disabled = true;
        else control.setAttribute('aria-disabled', 'true');
        try {
          const ok = await runWindowAction(state, id, target, action as WindowAction, control, listing);
          if (zoom && !ok) control.value = control.querySelector<HTMLOptionElement>('[selected]')?.value ?? 'zoom-100';
          if (owner(state, id) === session) await reload();
        } finally {
          if (zoom) control.disabled = false;
          else control.removeAttribute('aria-disabled');
        }
      });
    });
  }
  const titles = new Map(listing?.windows.map(w => [w.hwnd, w.title || w.exe || w.class]));
  host.querySelectorAll<HTMLElement>('[data-win-title]').forEach(label => {
    const title = titles.get(label.dataset.winTitle!) ?? '';
    if (label.textContent !== title) label.textContent = title;
  });
  return replace;
}

function fill(state: AppState, host: HTMLElement, instanceId: string): void {
  const body = host.querySelector<HTMLElement>('[data-windows-panel-body]');
  if (!body) return;
  const current = owners.get(instanceId) === owner(state, instanceId) ? cache.get(instanceId) : undefined;
  paintWindowControls(body, state, instanceId, current, bodyHtml(current), () => refresh(state, instanceId));
}

/** The panel's markup, for a running app; empty when the bridge cannot list windows. */
export function renderWindowsPanelHtml(state: AppState, instanceId: string, running: boolean): string {
  if (!running || !state.bridge.getContainerWindows) return '';
  return `<section class="windows-panel" data-windows-panel="${esc(instanceId)}" data-testid="windows-panel">
    <div class="windows-panel-header">
      <span class="windows-panel-heading">열린 창</span>
      <button type="button" class="btn-text" data-windows-panel-refresh>새로 고침</button>
    </div>
    <div data-windows-panel-body>${bodyHtml(cache.get(instanceId))}</div>
  </section>`;
}

/** Wires a rendered panel: fills it, refreshes it now and every few seconds while any panel is on screen. */
export function attachWindowsPanel(state: AppState, view: HTMLElement, instanceId: string): void {
  const host = view.querySelector<HTMLElement>(`[data-windows-panel="${CSS.escape(instanceId)}"]`);
  if (!host) return;
  fill(state, host, instanceId);
  host.querySelector('[data-windows-panel-refresh]')?.addEventListener('click', () => void refresh(state, instanceId));
  void refresh(state, instanceId);
  if (!timer) {
    timer = setInterval(() => {
      const panels = document.querySelectorAll<HTMLElement>('[data-windows-panel]');
      if (panels.length === 0) {
        clearInterval(timer);
        timer = undefined;
        return;
      }
      if (document.visibilityState === 'hidden') return;
      const ids = new Set(Array.from(panels, (p) => p.dataset.windowsPanel ?? ''));
      for (const id of ids) if (id) void refresh(state, id);
    }, REFRESH_MS);
  }
}
