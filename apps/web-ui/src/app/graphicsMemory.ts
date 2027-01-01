import type { GraphicsMemory } from '../bridge/types';
import { trText } from '../i18n';
import { esc } from './uiKit';

/** What a choice comes to on this Mac, in whole GB, as in core
 * (`GraphicsMemory::megabytes`). A typed amount is told as it is. */
export function graphicsMemoryGb(choice: GraphicsMemory, macGb: number): number {
  const most = Math.floor((macGb / 4) * 3);
  if (choice === 'less') return Math.floor(macGb / 4);
  if (choice === 'more') return most;
  if (choice === 'auto') return Math.min(Math.max(Math.floor(macGb / 2), macGb - 10), most);
  return Number.parseInt(choice, 10);
}

/** The stored form of a typed amount, or null when it is not a whole one. */
export function graphicsMemoryFromInput(text: string): GraphicsMemory | null {
  return /^[1-9]\d{0,2}$/.test(text.trim()) ? `${Number(text.trim())}gb` : null;
}

/**
 * The choice and the amount field beside it. `inherited` is the environment's
 * choice, for a game that may follow it; without it there is nothing to follow.
 */
export function renderGraphicsMemoryControl(opts: {
  value: GraphicsMemory | undefined;
  inherited?: GraphicsMemory;
  macGb: number | undefined;
  testid: string;
  disabled: string;
}): string {
  const { macGb, inherited } = opts;
  const follows = inherited !== undefined && !opts.value;
  const value = opts.value ?? 'auto';
  const own = !follows && /gb$/.test(value) ? String(Number.parseInt(value, 10)) : '';
  const selected = follows ? '' : own ? 'custom' : value;
  const named = (label: string, choice: GraphicsMemory): string =>
    macGb ? `${trText(label)} (${graphicsMemoryGb(choice, macGb)}GB)` : trText(label);
  const option = (key: string, label: string): string =>
    `<option value="${key}"${key === selected ? ' selected' : ''}>${esc(label)}</option>`;
  const inheritedName = inherited && macGb ? ` (${graphicsMemoryGb(inherited, macGb)}GB)` : '';
  return `<select class="detail-inline-select" data-graphics-memory data-testid="${esc(opts.testid)}"${opts.disabled}>
      ${inherited !== undefined ? option('', `${trText('환경 설정과 같게')}${inheritedName}`) : ''}
      ${option('auto', named('자동', 'auto'))}
      ${option('more', named('많이', 'more'))}
      ${option('less', named('적게', 'less'))}
      ${option('custom', trText('직접 입력'))}
    </select>
    <input class="installer-path-input graphics-memory-amount" type="number" min="1" step="1" inputmode="numeric" data-graphics-memory-gb data-testid="${esc(opts.testid)}-gb" aria-label="${esc(trText('그래픽 메모리 (GB)'))}" value="${esc(own)}"${own ? '' : ' hidden'}${opts.disabled}><span data-graphics-memory-unit${own ? '' : ' hidden'}>GB</span>`;
}

/** Saves a choice at once, and a typed amount once it is a whole number. */
export function wireGraphicsMemoryControl(
  scope: HTMLElement,
  save: (value: GraphicsMemory | '') => void,
): void {
  const select = scope.querySelector<HTMLSelectElement>('[data-graphics-memory]');
  const amount = scope.querySelector<HTMLInputElement>('[data-graphics-memory-gb]');
  const unit = scope.querySelector<HTMLElement>('[data-graphics-memory-unit]');
  if (!select || !amount) return;
  select.addEventListener('change', () => {
    amount.hidden = select.value !== 'custom';
    if (unit) unit.hidden = amount.hidden;
    if (select.value === 'custom') amount.focus();
    else save(select.value as GraphicsMemory | '');
  });
  amount.addEventListener('change', () => {
    const value = graphicsMemoryFromInput(amount.value);
    amount.setCustomValidity(value ? '' : trText('정수(GB)로 입력하세요.'));
    if (value) save(value);
    else amount.reportValidity();
  });
}
