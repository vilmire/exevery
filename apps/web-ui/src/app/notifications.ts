import './notifications.css';
import { onOtherPopup, takePopupFocus } from '../runtime/popup';
import { actionGlyph } from './iconsHtml';
// Every result the app reports (an error, a warning, a success) goes into one
// list behind the bell in the top bar. A new one also shows briefly as a toast.

import { applyDomLocalization, getLocale, t, trText } from '../i18n';
import { paintAfterPress } from './heldPointer';
import { targetKey } from '../community/recipeDrafts';
import type { AppState } from './state';
import type { AppInstance, BridgeActionResult } from '../bridge/types';

export type NoticeLevel = 'error' | 'warning' | 'success' | 'info';

export type NoticeDestination = 'taskbar' | 'drives' | 'refresh-drives' | 'bundles' | {
  instanceId: string;
  registrationId?: string;
  program?: string;
};

interface NoticeOptions {
  toast?: boolean;
  subject?: string;
  destination?: NoticeDestination;
  action?: { label: string; open(): void };
}

export interface Notice {
  subject?: string;
  destination?: NoticeDestination;
  action?: { label: string; open(): void };
  id: number;
  level: NoticeLevel;
  message: string;
  at: number;
}

const MAX_NOTICES = 100;
const TOAST_VISIBLE_MS = 4500;
/** A screen of its own with less room for toasts, and no bell to close the list with. */
export interface ToastPlace { active(): boolean; visibleMs: Record<NoticeLevel, number> }
let place: ToastPlace | undefined;
export const setToastPlace = (next: ToastPlace): void => { place = next; };
const notices: Notice[] = [];
let nextId = 1;
const unreadIds = new Set<number>();
let panelOpen = false;
let visit: ((destination: NoticeDestination) => void) | undefined;

export function toastEnabled(): boolean {
  try { return localStorage.getItem('exevery.notifications.toast') !== 'off'; }
  catch { return true; }
}

export function setToastEnabled(enabled: boolean): void {
  if (!enabled && typeof document !== 'undefined') document.getElementById('toast-host')?.replaceChildren();
  try {
    if (enabled) localStorage.removeItem('exevery.notifications.toast');
    else localStorage.setItem('exevery.notifications.toast', 'off');
  } catch { /* Notifications still reach the bell. */ }
}

function esc(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}

function sameDestination(a?: NoticeDestination, b?: NoticeDestination): boolean {
  return a === b || (typeof a === 'object' && typeof b === 'object' &&
    a.instanceId === b.instanceId && a.registrationId === b.registrationId && a.program === b.program);
}

function noticeText({ subject, message }: Notice): string {
  return subject ? `${subject} · ${trText(message)}` : trText(message);
}

/**
 * Records a result and, unless `toast` is false (it is already on screen
 * where the user acted), shows it briefly. The same message twice in a row
 * within a few seconds is one notice.
 */
export function notify(message: string, level: NoticeLevel = 'info', options: NoticeOptions = {}): void {
  const { logLabel, seeDiagnostics } = t().failure;
  const logStart = level === 'error' ? message.lastIndexOf(` ${logLabel}: /`) : -1;
  const text = (logStart >= 0 ? `${message.slice(0, logStart)} ${seeDiagnostics}` : message).trim();
  if (!text) return;
  const now = Date.now();
  const { subject, destination, action } = options;
  const last = notices[0];
  const duplicate = last && last.level === level && last.subject === subject &&
    last.action?.label === action?.label && sameDestination(last.destination, destination) && now - last.at < 5000 &&
    (last.message === text || trText(last.message) === trText(text));
  const notice = duplicate ? last : { id: nextId++, level, message: text, at: now, subject, destination, action };
  if (duplicate) {
    notice.at = now;
  } else {
    notices.unshift(notice);
    if (notices.length > MAX_NOTICES) unreadIds.delete(notices.pop()!.id);
  }
  unreadIds.add(notice.id);
  if (options.toast !== false && !panelOpen) showToastNow(notice);
  paintBell();
  if (panelOpen) paintPanel?.();
}

export function notifyContainerUtilityResult(utility: string, result: BridgeActionResult, subject: string, state?: AppState, origin?: AppInstance): void {
  if (result.status === 'cancelled' || utility.startsWith('open_')) return;
  const copy = {
    stop: 'Windows apps in this environment were stopped.',
    run_installer: 'Windows installer opened.',
    add_program: result.added === false ? 'This program is already in the library.' : 'Program added to the library.',
    reboot_wine: 'Windows environment restart requested.',
  }[utility] ?? 'Windows program opened.';
  let destination: NoticeDestination | undefined;
  if (utility === 'add_program' && result.registration_id && state && origin) {
    const instance = state.entries.find(e => e.instance?.instance_id === origin.instance_id)?.instance;
    const reg = instance?.registrations?.find(r => r.id === result.registration_id);
    if (instance && reg && instance.created_at === origin.created_at) {
      subject = [subject, reg.label].filter(Boolean).join(' · ');
      destination = { instanceId: instance.instance_id, registrationId: reg.id, program: targetKey(state, { instance, reg }) };
    }
  }
  notify(copy, result.added === false ? 'info' : 'success', { subject, destination });
}

/** The level a feedback class (`is-error`, `is-success`, ...) stands for. */
export function levelOfClass(cls: string | undefined): NoticeLevel {
  if (!cls) return 'info';
  if (cls.includes('error')) return 'error';
  if (cls.includes('warn')) return 'warning';
  if (cls.includes('success')) return 'success';
  return 'info';
}

// A toast lives outside the scroll view. Send only wheel movement to the
// nearest scrollable ancestor of the content underneath, never a click.
function scrollBelowToast(event: WheelEvent): void {
  if (event.ctrlKey || event.defaultPrevented) return;
  const host = event.currentTarget as HTMLElement;
  const hit = document.elementsFromPoint(event.clientX, event.clientY).find(el => !host.contains(el));
  if (!hit) return;
  // The topmost banner often covers a fixed header above the actual list.
  const page = hit.closest('.page-header')?.parentElement;
  let target: Element | null = page?.querySelector('.page-body, .containers-detail-col, .library-grid')
    ?? hit.closest('.exe-prompt-overlay')?.querySelector('.drive-pane-content') ?? hit;
  if (target.closest('[inert]')) return;
  const horizontal = Math.abs(event.deltaX) > Math.abs(event.deltaY);
  while (target) {
    const css = getComputedStyle(target);
    const overflow = horizontal ? css.overflowX : css.overflowY;
    const range = horizontal ? target.scrollWidth - target.clientWidth : target.scrollHeight - target.clientHeight;
    if ((overflow === 'auto' || overflow === 'scroll') && range > 0) {
      if (event.cancelable) event.preventDefault();
      const unit = event.deltaMode === WheelEvent.DOM_DELTA_LINE ? parseFloat(css.lineHeight) || 16
        : event.deltaMode === WheelEvent.DOM_DELTA_PAGE ? (horizontal ? target.clientWidth : target.clientHeight) : 1;
      target.scrollBy({ left: event.deltaX * unit, top: event.deltaY * unit, behavior: 'instant' });
      return;
    }
    target = target.parentElement;
  }
}

function fitToasts(host: HTMLElement): void {
  // Hover labels extend the scrollable area without occupying a banner slot.
  const overflows = () => {
    const last = host.lastElementChild as HTMLElement;
    return last.offsetTop + last.offsetHeight > host.clientHeight + 1;
  };
  while (host.childElementCount > 1 && (host.childElementCount > 3 || overflows())) {
    (host.querySelector('.toast[inert]') ?? host.querySelector('.toast:not(.is-error)') ?? host.firstElementChild!).remove();
  }
}

const toastDraws = new WeakMap<HTMLElement, ReturnType<typeof paintAfterPress>>();

function toastPainter(host: HTMLElement) {
  const draw = paintAfterPress(host);
  if (typeof ResizeObserver !== 'undefined') {
    const fit = () => fitToasts(host);
    new ResizeObserver(() => draw(fit)).observe(host);
  }
  toastDraws.set(host, draw);
  return draw;
}

function showToastNow(notice: Notice): void {
  if (typeof document === 'undefined' || !toastEnabled()) return;
  let host = document.getElementById('toast-host');
  if (!host) {
    host = document.createElement('div');
    host.id = 'toast-host';
    host.className = 'toast-host';
    host.setAttribute('aria-live', 'polite');
    host.addEventListener('wheel', scrollBelowToast, { passive: false });
    document.body.append(host);
  }
  const draw = toastDraws.get(host) ?? toastPainter(host);
  draw(() => {
    if (host.isConnected && !panelOpen && toastEnabled() && notices.includes(notice)) {
      appendToast(host, notice, draw);
    }
  });
}

const noticeSymbols = { error: '!', warning: '⚠︎', success: '✓', info: 'i' };

function appendToast(host: HTMLElement, notice: Notice, draw: ReturnType<typeof paintAfterPress>): void {
  const { level, id } = notice;
  if (host.querySelector(`[data-toast-id="${id}"]`)) return;
  const toast = document.createElement('div');
  toast.className = `toast is-${level}`;
  toast.dataset.testid = 'toast';
  toast.dataset.level = level;
  toast.dataset.toastId = String(id);
  toast.setAttribute('role', level === 'error' ? 'alert' : 'status');
  const text = document.createElement('div');
  text.className = 'toast-text';
  text.textContent = noticeText(notice);
  const close = document.createElement('button');
  close.type = 'button';
  close.className = 'action-icon panel-close toast-close';
  close.setAttribute('aria-label', trText('닫기'));
  close.innerHTML = actionGlyph('close', trText('닫기'));
  const symbol = document.createElement('span');
  symbol.className = 'notice-symbol';
  symbol.setAttribute('aria-hidden', 'true');
  symbol.textContent = noticeSymbols[level];
  toast.append(symbol, text, close);
  host.append(toast);
  fitToasts(host);
  if (!toast.isConnected) return;
  requestAnimationFrame(() => { if (!toast.inert) toast.classList.add('is-visible'); });
  const visibleMs = place?.active() ? place.visibleMs[level] : TOAST_VISIBLE_MS;
  const needsAttention = !!notice.destination && (level === 'warning' || level === 'error');
  let timer = needsAttention ? 0 : window.setTimeout(dismiss, visibleMs);
  function dismiss(): void {
    if (toast.inert) return;
    window.clearTimeout(timer);
    toast.inert = true;
    toast.classList.remove('is-visible');
    window.setTimeout(() => draw(() => toast.remove()), 280);
  }
  close.addEventListener('click', dismiss);
  // Reading it should not race the timer; a click opens the list.
  toast.addEventListener('mouseenter', () => window.clearTimeout(timer));
  toast.addEventListener('mouseleave', () => {
    if (!toast.inert && !needsAttention) timer = window.setTimeout(dismiss, visibleMs);
  });
  text.addEventListener('click', () => {
    dismiss();
    if (!place?.active()) openNoticePanel();
  });
}

let displayedLocale = getLocale();

function refreshNoticeLanguage(): void {
  if (displayedLocale === getLocale()) return;
  displayedLocale = getLocale();
  const host = document.getElementById('toast-host');
  if (host) {
    for (const toast of host.querySelectorAll<HTMLElement>('[data-toast-id]')) {
      const notice = notices.find(item => item.id === Number(toast.dataset.toastId));
      if (notice) toast.querySelector('.toast-text')!.textContent = noticeText(notice);
      const close = toast.querySelector('.toast-close')!;
      close.setAttribute('aria-label', trText('닫기'));
      close.innerHTML = actionGlyph('close', trText('닫기'));
    }
    fitToasts(host);
  }
  const panel = document.querySelector('[data-notice-panel]');
  if (panel) {
    panel.setAttribute('aria-label', trText('알림'));
    panel.replaceChildren();
    paintPanel?.();
  }
}

/** The bell for the top bar: its badge counts what is unread. */
export function noticeBellHtml(): string {
  const unread = unreadIds.size;
  return `<button type="button" class="notice-bell" data-notice-bell data-testid="notice-bell" aria-haspopup="dialog" aria-expanded="${panelOpen}" aria-controls="notifications-panel" title="${esc(trText('알림'))}" ${unread ? 'aria-describedby="unread-notifications"' : ''}>
    <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/></svg>
    <span class="notice-bell-label">알림</span>
    <span class="notice-badge" data-notice-badge${unread ? '' : ' hidden'} aria-hidden="true" translate="no">${unread > 99 ? '99+' : unread}</span>
  </button>`;
}

/** Wires the bell rendered in `scope`. */
export function wireNoticeBell(scope: ParentNode, navigate?: typeof visit): void {
  visit = navigate;
  refreshNoticeLanguage();
  const bell = scope.querySelector<HTMLButtonElement>('[data-notice-bell]');
  bell?.insertAdjacentHTML('afterend', `<span class="sr-only" id="unread-notifications" translate="no">${esc(unreadDescription())}</span>`);
  bell?.addEventListener('click', (ev) => {
    ev.stopPropagation();
    if (panelOpen) closeNoticePanel(true);
    else openNoticePanel();
  });
}

function unreadDescription(): string {
  return `${trText('Unread notifications')} ${new Intl.NumberFormat(getLocale()).format(unreadIds.size)}`;
}

function paintBell(): void {
  const unread = unreadIds.size;
  if (typeof document === 'undefined') return;
  document.querySelectorAll<HTMLElement>('[data-notice-badge]').forEach((badge) => {
    badge.textContent = unread > 99 ? '99+' : String(unread);
    badge.hidden = unread === 0;
  });
  const description = document.getElementById('unread-notifications');
  if (description) description.textContent = unreadDescription();
  const button = document.querySelector('[data-notice-bell]');
  if (button) {
    button.setAttribute('aria-expanded', String(panelOpen));
    if (unread) button.setAttribute('aria-describedby', 'unread-notifications');
    else button.removeAttribute('aria-describedby');
  }
}

function timeText(at: number): string {
  const d = new Date(at);
  return d.toLocaleTimeString(getLocale(), { hour: '2-digit', minute: '2-digit' });
}

function linkFor({ destination, id, action }: Notice): string {
  if (!action && (!destination || !visit)) return '';
  const text = action ? action.label : typeof destination === 'object' ? 'App Details'
    : destination === 'refresh-drives' ? '새로고침'
    : destination === 'taskbar' ? 'Notification settings' : destination === 'drives' ? '드라이브 및 폴더' : 'Storage locations';
  return `<button type="button" class="btn-text" data-notice-open="${id}">${esc(trText(text))} ›</button>`;
}

function panelHtml(): string {
  const priority = (n: Notice) => Number(!!n.destination && (n.level === 'warning' || n.level === 'error'));
  const items = [...notices].sort((a, b) => priority(b) - priority(a))
    .map(
      (n) => `<li class="notice-item is-${n.level}" data-testid="notice-item" data-notice-id="${n.id}">
        <span class="notice-symbol" aria-hidden="true">${noticeSymbols[n.level]}</span>
        <span class="notice-text" translate="no">${esc(noticeText(n))}${linkFor(n)}</span>
        <time class="notice-time" title="${esc(new Date(n.at).toLocaleString(getLocale()))}" translate="no">${unreadIds.has(n.id) ? '<span class="notice-unread" aria-hidden="true"></span>' : ''}${esc(timeText(n.at))}</time>
      </li>`,
    )
    .join('');
  return `<div class="notice-panel-head">
      <span class="notice-panel-title">알림</span>
      <div class="notice-panel-actions">
        ${unreadIds.size ? `<button type="button" class="btn-text" data-notice-read>${esc(trText('Mark all as read'))}</button>` : ''}
        <button type="button" class="action-icon panel-close" data-notice-close>${actionGlyph('close', trText('닫기'))}</button>
      </div>
    </div>
    ${items ? `<ul class="notice-list">${items}</ul>` : '<div class="notice-empty">알림이 없습니다.</div>'}
    <div class="notice-panel-foot">
      ${visit ? `<button type="button" class="btn-text" data-notice-settings>${esc(trText('Notification settings'))}</button>` : ''}
      <button type="button" class="btn-text" data-notice-clear${notices.length ? '' : ' disabled'}>모두 지우기</button>
    </div>`;
}

let paintPanel: (() => void) | undefined;

function updatePanel(panel: HTMLElement): void {
  // Keep live buttons, including the one that owns keyboard focus.
  const next = document.createElement('div');
  next.innerHTML = panelHtml();
  applyDomLocalization(next, getLocale());
  if (!panel.childElementCount) {
    panel.append(...next.children);
    return;
  }
  const active = panel.contains(document.activeElement);
  const read = panel.querySelector('[data-notice-read]');
  const incoming = next.querySelector('[data-notice-read]');
  if (read && !incoming) read.remove();
  if (incoming && !read) panel.querySelector('.notice-panel-actions')!.prepend(incoming);
  panel.querySelector<HTMLButtonElement>('[data-notice-clear]')!.disabled = !notices.length;
  const list = panel.querySelector('.notice-list');
  const fresh = next.querySelector('.notice-list');
  if (list && fresh) {
    const old = new Map([...list.querySelectorAll<HTMLElement>('[data-notice-id]')].map(item => [item.dataset.noticeId, item]));
    let cursor = list.firstElementChild;
    for (const item of fresh.querySelectorAll<HTMLElement>('[data-notice-id]')) {
      const kept = old.get(item.dataset.noticeId);
      if (!kept) {
        list.insertBefore(item, cursor);
        continue;
      }
      old.delete(item.dataset.noticeId);
      cursor = kept.nextElementSibling;
      const time = kept.querySelector('time')!;
      const replacement = item.querySelector('time')!;
      if (!time.isEqualNode(replacement)) time.replaceWith(replacement);
    }
    for (const stale of old.values()) stale.remove();
  } else {
    panel.querySelector('.notice-list, .notice-empty')!.replaceWith(next.querySelector('.notice-list, .notice-empty')!);
  }
  if (active && !panel.contains(document.activeElement)) panel.querySelector<HTMLElement>('[data-notice-close]')?.focus();
}

function wirePanel(panel: HTMLElement): void {
  const paint = paintAfterPress(panel);
  const draw = () => { if (panel.isConnected) updatePanel(panel); };
  paintPanel = () => paint(draw);
  panel.addEventListener('click', event => {
    const button = event.target instanceof Element ? event.target.closest('button') : null;
    if (!button || event.detail > 1) return;
    if (button.hasAttribute('data-notice-close')) return closeNoticePanel(true);
    if (button.hasAttribute('data-notice-settings')) {
      closeNoticePanel();
      return visit?.('taskbar');
    }
    if (button.dataset.noticeOpen) {
      const id = Number(button.dataset.noticeOpen);
      const notice = notices.find(n => n.id === id);
      if (!notice) return;
      unreadIds.delete(id);
      closeNoticePanel();
      if (notice.action) return notice.action.open();
      if (notice.destination) visit?.(notice.destination);
      return;
    }
    const clear = button.hasAttribute('data-notice-clear');
    if (!clear && !button.hasAttribute('data-notice-read')) return;
    // Notices that arrived during this press were never shown to the user.
    const visible = new Set([...panel.querySelectorAll<HTMLElement>('[data-notice-id]')].map(item => Number(item.dataset.noticeId)));
    for (const id of visible) unreadIds.delete(id);
    if (clear) {
      for (let i = notices.length - 1; i >= 0; i--) {
        if (visible.has(notices[i].id)) notices.splice(i, 1);
      }
    }
    paintPanel?.();
    paintBell();
    panel.querySelector<HTMLButtonElement>('[data-notice-close]')?.focus();
  });
}

export function openNoticePanel(): void {
  if (typeof document === 'undefined') return;
  takePopupFocus('notice');
  panelOpen = true;
  document.getElementById('toast-host')?.replaceChildren();
  document.querySelector('[data-notice-panel]')?.remove();
  const panel = document.createElement('div');
  panel.className = 'notice-panel';
  panel.id = 'notifications-panel';
  panel.dataset.noticePanel = '';
  panel.dataset.testid = 'notice-panel';
  panel.setAttribute('role', 'dialog');
  panel.setAttribute('aria-label', trText('알림'));
  panel.tabIndex = -1;
  document.body.append(panel);
  wirePanel(panel);
  paintPanel?.();
  paintBell();
  panel.focus();
}

onOtherPopup('notice', () => { if (panelOpen) closeNoticePanel(); });

export function closeNoticePanel(restoreFocus = false): void {
  panelOpen = false;
  paintPanel = undefined;
  document.querySelector('[data-notice-panel]')?.remove();
  paintBell();
  if (restoreFocus) document.querySelector<HTMLButtonElement>('[data-notice-bell]')?.focus();
}

if (typeof document !== 'undefined') {
  document.addEventListener('mousedown', (ev) => {
    if (!panelOpen) return;
    const t = ev.target as HTMLElement | null;
    if (t?.closest?.('[data-notice-panel]') || t?.closest?.('[data-notice-bell]')) return;
    closeNoticePanel();
  });
  document.addEventListener('keydown', (ev) => {
    if (panelOpen && ev.key === 'Escape') {
      ev.preventDefault();
      ev.stopPropagation();
      closeNoticePanel(true);
    }
  });
}
