import type { AppState } from './state';
import { trText } from '../i18n';
import { gameShelf } from './gameShelf';
import { appParts } from './parts';
import { notify } from './notifications';
import { esc } from './uiKit';

/**
 * What to know once a game is on screen. Shown once, on the library page, when
 * the first game is started: the page is behind the game, never over it.
 */
const KEY = 'exevery.ui.play-tips';

type Program = 'game' | 'app';

function mark(value: 'show' | 'show-app' | 'seen'): void {
  try { localStorage.setItem(KEY, value); } catch { /* private window: not shown there */ }
}
function stored(): string | null {
  try { return localStorage.getItem(KEY); } catch { return 'seen'; }
}

export const markPlayTipsSeen = (): void => mark('seen');

const firstStart = (kind: Program) => kind === 'app'
  ? 'An app may take longer to open the first time.'
  : 'The first start of a game can take longer than later ones.';

function rowsHtml(kind: Program): string {
  const row = (title: string, note: string, value = ''): string => `
    <div class="storage-line web-link-line">
      <div class="storage-line-label"><span>${esc(trText(title))}</span><span class="storage-line-note">${esc(trText(note))}</span></div>
      ${value ? `<div class="storage-line-value"><kbd class="shortcut-key" translate="no">${esc(value)}</kbd></div>` : ''}
    </div>`;
  return `
    <p>${esc(trText(firstStart(kind)))}</p>
    <div class="storage-split">
      ${appParts().map((part) => part.playTips?.(row)?.rows ?? '').join('')}
      ${kind === 'app'
        ? row('Stop an unresponsive app', 'This shortcut closes all Windows programs. Save your work first.', '⌥⇧⌘Esc')
        : row('Stop a game that does not answer', 'Otherwise quit from the game’s own menu. The shortcut stops every Windows program.', '⌥⇧⌘Esc')}
    </div>`;
}

export function playTips(kind: Program): HTMLElement {
  const tips = document.createElement('div');
  tips.className = 'play-tips-rows';
  tips.innerHTML = rowsHtml(kind);
  // The shortcuts can have been changed since.
  for (const part of appParts()) void part.playTips?.(() => '').again.then(() => { tips.innerHTML = rowsHtml(kind); });
  return tips;
}

/** A game is being started. A screen without the library page gets a message instead. */
export function noteGameStart(state: AppState, kind: Program = 'game'): void {
  if (stored() !== null) return;
  if (gameShelf(state).hasRecent()) return mark('seen');
  if (!state.ownScreen) return mark(kind === 'app' ? 'show-app' : 'show');
  mark('seen');
  notify(trText(firstStart(kind)), 'info');
}

export function renderPlayTips(closed: () => void): HTMLElement | undefined {
  const pending = stored();
  if (pending !== 'show' && pending !== 'show-app') return undefined;
  const kind = pending === 'show-app' ? 'app' : 'game';
  const section = document.createElement('section');
  section.className = 'play-tips';
  section.dataset.testid = 'play-tips';
  section.innerHTML = `<div class="start-guide-head"><h2>${esc(trText(kind === 'app' ? 'For your first app' : 'For your first game'))}</h2>
    <button type="button" class="btn-sm" data-tips-close>${esc(trText('Got it'))}</button></div>`;
  section.append(playTips(kind));
  section.querySelector('[data-tips-close]')!.addEventListener('click', () => { mark('seen'); closed(); });
  return section;
}
