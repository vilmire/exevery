import { levelOfClass, notify } from './notifications';
import { getLocale, t, trText } from '../i18n';
import { toFriendlyError } from '../runtime/errorCopy';
import { type AppState } from './state';

export function esc(str: string): string {
  return str.replace(/[&<>"]/g, (c) =>
    ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c] ?? c));
}

export function formatInstalledAt(value: string): string {
  const parsed = Date.parse(value);
  if (Number.isNaN(parsed)) return value;
  // Compact ISO date (YYYY-MM-DD) keeps the detail pane the same in every language and time zone.
  return new Date(parsed).toISOString().slice(0, 10);
}

export function makeBtn(label: string, cls = ''): HTMLButtonElement {
  const b = document.createElement('button');
  b.textContent = label;
  if (cls) b.className = cls;
  return b;
}

/**
 * A short-lived notice in the corner, for things that happened rather than
 * things that are true; it is also kept in the notification list
 * (notifications.ts).
 */
export function showToast(message: string, kind: 'success' | 'error' = 'success'): void {
  notify(message, kind);
}

/**
 * Record feedback for a System-page settings control so it survives the
 * re-render that follows a save. Pass an empty message to clear it.
 */
export function setSettingsFeedback(state: AppState, scope: string, message: string, cls = ''): void {
  // Shown beside the control that was changed; the list keeps a record.
  if (message && (cls.includes('error') || cls.includes('success') || cls.includes('warn'))) {
    notify(message, levelOfClass(cls), { toast: false });
  }
  const next = { ...(state.settingsFeedback ?? {}) };
  if (message) {
    next[scope] = { message, cls };
  } else {
    delete next[scope];
  }
  state.settingsFeedback = next;
}

export function settingsFeedbackHTML(state: AppState, scope: string, testid: string): string {
  const entry = state.settingsFeedback?.[scope];
  const cls = entry?.cls ? ` ${entry.cls}` : '';
  return `<div class="action-feedback${cls}" data-testid="${testid}">${esc(entry?.message ?? '')}</div>`;
}

export interface FeedbackElementWithLogHandler extends HTMLElement {
  __onViewLog?: () => void;
  /** What an app built on this one adds behind the message. */
  __addReport?: (el: HTMLElement) => void;
}

export function setFeedback(el: HTMLElement, msg: string, cls = '', { recordNotice = true } = {}): void {
  // Shown where the user acted; the list keeps a record of results.
  if (recordNotice && msg && (cls.includes('error') || cls.includes('success') || cls.includes('warn'))) {
    notify(msg, levelOfClass(cls), { toast: false });
  }
  el.className = 'action-feedback' + (cls ? ' ' + cls : '');
  const fbEl = el as FeedbackElementWithLogHandler;
  const onViewLog = fbEl.__onViewLog;
  if (cls === 'is-error' && msg && onViewLog) {
    el.innerHTML = `<span class="feedback-message">${esc(trText(msg))}</span> `;
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'btn-sm btn-view-log';
    btn.dataset.action = 'view-diagnostic-log';
    btn.dataset.testid = 'view-log-btn';
    btn.textContent = trText('로그 보기');
    btn.addEventListener('click', () => onViewLog());
    el.append(btn);
    fbEl.__addReport?.(el);
  } else {
    // Progress updates land here between renders, so nothing else localizes them.
    el.textContent = trText(msg);
  }
}

/**
 * Compose a lifecycle failure the user can act on: what failed, what to do, and
 * where the log is.
 */
export function actionFailedMessage(action: string, error: unknown, { showLogPath = true } = {}): string {
  const { summary, action: next, logPath } = toFriendlyError(error);
  // "<Action> failed." is English. Where no translation exists the prefix is
  // left out rather than shown in English beside a translated explanation; the
  // message sits on the panel of the action that failed.
  const head = `${getLocale() === 'en' ? trText(action).replace(/…$/, '') : action} failed.`;
  const localizedHead = trText(head);
  const parts = [getLocale() === 'en' || localizedHead !== head ? `${localizedHead} ${summary}` : summary];
  if (next) parts.push(next);
  parts.push(showLogPath && logPath ? `${t().failure.logLabel}: ${logPath}` : t().failure.seeDiagnostics);
  return parts.join(' ');
}

export function productSessionError(error: { operation: string; message: string }): string {
  if (/missing_required_field|session_file/i.test(error.message)) return 'No active session yet.';
  switch (error.operation) {
    case 'open': return 'Open failed. Repair or reinstall this app.';
    case 'refresh-status': return 'Status refresh failed. Try again or open diagnostics.';
    case 'stop-session': return 'Stop failed. Try again or open diagnostics.';
    default: return 'Action failed. Open diagnostics for details.';
  }
}

// ── Resource metrics formatting ──────────────────────────────────────────────

export function formatGiB(bytes: number): string {
  // Binary GiB, as in the disk panel.
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(1)}`;
}

/** Decimal units match the capacity shown by Finder. */
export function formatVolumeBytes(bytes: number): string {
  const units = ['byte', 'kilobyte', 'megabyte', 'gigabyte', 'terabyte'];
  const rank = Math.min(Math.floor(Math.log10(Math.max(1, bytes)) / 3), units.length - 1);
  const unit = units[rank];
  return new Intl.NumberFormat(getLocale(), {
    style: 'unit',
    unit,
    maximumFractionDigits: unit === 'terabyte' ? 3 : 2,
  }).format(bytes / 1000 ** rank);
}

export function formatBytes(bytes: number, base: 1000 | 1024 = 1024): string {
  if (bytes >= base ** 3) return `${(bytes / base ** 3).toFixed(2)} GB`;
  if (bytes >= base ** 2) return `${Math.round(bytes / base ** 2)} MB`;
  if (bytes >= base) return `${Math.round(bytes / base)} KB`;
  return `${bytes} B`;
}

/** A program's path as a person reads it: one copied in from a portable folder
 *  is recorded at an internal address, and only its place in that folder means
 *  anything on screen. */
export function programPathLabel(path: string): string {
  return path.replace(/^\/mnt\/exevery\/instances\/[^/]+\/(?:shared\/primary-asset\/)?/, '');
}
