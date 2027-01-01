import { actionGlyph } from './iconsHtml';
import { appParts } from './parts';
import { helpLink } from './helpLink';
import { trText } from '../i18n';
import { isInternalMessage } from '../runtime/errorCopy';
import type { LibraryBackground, LibraryBackgroundChange, LibraryBackgroundSource } from '../bridge/types';
import { artworkKey } from './tileArt';
import { backgroundTarget, backgroundOf, canChooseBackground, changeBackground, peekBackground, readLibraryArt, setLibraryArt } from './background';
import { artWall, placeWall } from './libraryArt';
import { artOf } from './tileArt';
import type { ShelfItem } from './shelfItems';
import type { AppState } from './state';
import { esc } from './uiKit';

// The background of one game or app, chosen by the user: in its sheet, and as
// rows of another page's settings, which read the same controls.

/** Where a picture is cut when nobody chose (library.css). */
const USUAL = { own: [50, 50], art: [60, 28] } as const;
const SOURCES: readonly [LibraryBackgroundSource, string][] = [
  ['automatic', 'Automatic'], ['wide', 'Wide picture'], ['box', 'Box art'], ['own', 'Your picture'], ['none', 'No background'],
];

interface Panel { element: HTMLElement; paint(): Promise<void>; use(path: string): void; wall?: HTMLElement }

function makePanel(state: AppState, item: ShelfItem): Panel {
  const reviewed = backgroundTarget(state, item);
  const element = document.createElement('section');
  element.className = 'game-settings background-panel';
  element.dataset.testid = 'background-panel';
  element.setAttribute('aria-label', trText('Background'));
  element.toggleAttribute('data-wizard-drop', true);
  const slider = (name: 'x' | 'y' | 'dim', label: string, max: number): string => `
    <label class="game-settings-row" data-part="${name}"><span>${esc(trText(label))}</span><span class="cp-slider">
      <input type="range" data-background-${name} data-testid="background-${name}" min="0" max="${max}" step="${name === 'dim' ? 5 : 1}"><output></output></span></label>`;
  element.innerHTML = `
    <label class="game-settings-row"><span>${esc(trText('Background picture'))}</span>
      <select class="detail-inline-select" data-background-source data-testid="background-source"></select></label>
    ${slider('x', 'Left to right', 100)}${slider('y', 'Top to bottom', 100)}${slider('dim', 'Darker', 80)}
    <div class="background-actions">
      <button type="button" class="btn-sm" data-background-choose data-testid="background-choose">${esc(trText('Choose a picture…'))}</button>
      <button type="button" class="btn-text" data-background-reset data-testid="background-reset">${esc(trText('Reset background'))}</button>
    </div>
    <div class="detail-hint">${esc(trText('You can also drop a picture here, or drag the background to move it.'))}</div>
    <p class="action-feedback is-error" role="status" data-testid="background-feedback" hidden></p>`;
  const select = element.querySelector('select')!;
  const range = (name: string): HTMLInputElement => element.querySelector(`[data-background-${name}]`)!;
  const status = element.querySelector<HTMLElement>('[role="status"]')!;
  const panel: Panel = { element, paint, use: (path) => void save({ action: 'use', path }) };
  let now: LibraryBackground = peekBackground(state, item) ?? { ok: true, source: 'automatic', dim: 0 };
  /** Changes are saved one after another; what the last one left is shown. */
  let saving: Promise<unknown> = Promise.resolve();

  function show(): void {
    const [x, y] = now.source === 'own' ? USUAL.own : USUAL.art;
    for (const [name, value] of [['x', now.x ?? x], ['y', now.y ?? y], ['dim', now.dim]] as const) {
      range(name).value = String(value);
      range(name).nextElementSibling!.textContent = `${value}%`;
    }
  }
  async function paint(): Promise<void> {
    now = await backgroundOf(state, item);
    const art = artOf(state);
    const [wide, box] = await Promise.all([art.get(item, 'hero'), art.get(item, 'box')]);
    const there = { automatic: true, wide, box, own: now.picture, none: true };
    select.innerHTML = SOURCES.filter(([source]) => there[source] || source === now.source)
      .map(([source, label]) => `<option value="${source}">${esc(trText(label))}</option>`).join('');
    select.value = now.source;
    show();
    const shown = now.source !== 'none' && (now.source === 'own' || !!(wide || box));
    // Box art and a picture with its title in it are shown whole: there is no part to choose.
    const cut = shown && (now.source === 'own' || (!!wide && now.source !== 'box' && !art.isTitled(item)));
    for (const name of ['x', 'y', 'dim']) element.querySelector<HTMLElement>(`[data-part="${name}"]`)!.hidden = name === 'dim' ? !shown : !cut;
    element.querySelector<HTMLElement>('[data-background-reset]')!.hidden = now.source === 'automatic' && now.x === undefined && now.y === undefined && !now.dim && !now.picture;
    panel.wall?.classList.toggle('is-movable', cut);
  }
  function save(change: Omit<LibraryBackgroundChange, 'instance_id' | 'registration_id'>): Promise<void> {
    const saved = saving.then(async () => {
      status.hidden = true;
      try {
        if (await changeBackground(state, item, change, reviewed)) {
          status.classList.remove('is-error');
          status.textContent = trText('Background saved.');
          status.hidden = false;
        }
      } catch (error) {
        status.classList.add('is-error');
        const said = (error as { serverMessage?: string }).serverMessage;
        status.textContent = trText(said && !isInternalMessage(said) ? said : 'Could not save the background.');
        status.hidden = false;
        // Back to what is saved.
        if (panel.wall) placeWall(panel.wall, now);
      }
      await paint();
    });
    saving = saved.catch(() => undefined);
    return saved;
  }

  select.addEventListener('change', () => void save({ source: select.value as LibraryBackgroundSource }));
  for (const name of ['x', 'y', 'dim'] as const) {
    range(name).addEventListener('input', () => {
      now = { ...now, [name]: Number(range(name).value) };
      show();
      if (panel.wall) placeWall(panel.wall, now);
    });
    range(name).addEventListener('change', () => void save({ [name]: Number(range(name).value) }));
  }
  element.querySelector('[data-background-choose]')!.addEventListener('click', () => void save({ action: 'choose' }));
  element.querySelector('[data-background-reset]')!.addEventListener('click', () => void save({ action: 'reset' }));

  return panel;
}

/** What a file dropped on an element does. The shell says which file it is, and where it fell. */
const drops = new WeakMap<Element, (path: string) => void>();
if (typeof window !== 'undefined') {
  window.addEventListener('exevery:file-drop', (event) => {
    const { path, x, y } = (event as CustomEvent<{ path?: string; x: number; y: number }>).detail ?? {};
    const target = path ? document.elementFromPoint(x!, y!)?.closest('[data-wizard-drop]') : undefined;
    if (target) drops.get(target)?.(path!);
  });
}

/** Moves the picture with the pointer while its panel is open. */
function followPointer(head: HTMLElement, wall: HTMLElement, panelNow: () => HTMLElement | undefined): void {
  head.addEventListener('pointerdown', (event) => {
    const image = wall.querySelector<HTMLImageElement>('.art-layer:last-of-type .art-picture');
    const panel = panelNow();
    if (!panel || !wall.classList.contains('is-movable') || !image || event.button !== 0 || (event.target as Element).closest('button, input, a')) return;
    event.preventDefault();
    const box = wall.getBoundingClientRect();
    const scale = Math.max(box.width / image.naturalWidth, box.height / image.naturalHeight);
    const inputs = { x: panel.querySelector<HTMLInputElement>('[data-background-x]')!, y: panel.querySelector<HTMLInputElement>('[data-background-y]')! };
    const spare = { x: image.naturalWidth * scale - box.width, y: image.naturalHeight * scale - box.height };
    const from = { x: event.clientX, y: event.clientY };
    const start = { x: Number(inputs.x.value), y: Number(inputs.y.value) };
    const moved = new Set<'x' | 'y'>();
    head.setPointerCapture(event.pointerId);
    const move = (next: PointerEvent): void => {
      for (const axis of ['x', 'y'] as const) {
        const by = axis === 'x' ? next.clientX - from.x : next.clientY - from.y;
        if (spare[axis] < 1 || !by) continue;
        const value = String(Math.min(100, Math.max(0, start[axis] - (by / spare[axis]) * 100)));
        const input = inputs[axis];
        const before = input.value;
        input.value = value;
        if (input.value === before) continue;
        moved.add(axis);
        input.dispatchEvent(new Event('input', { bubbles: true }));
      }
    };
    const end = (): void => {
      head.removeEventListener('pointermove', move);
      moved.forEach((axis) => inputs[axis].dispatchEvent(new Event('change', { bubbles: true })));
    };
    head.addEventListener('pointermove', move);
    head.addEventListener('lostpointercapture', end, { once: true });
  });
}

// ── In the window ───────────────────────────────────────────────────────────

/** The panel that is open, by the item it is about; it moves to every new page. */
const open = new WeakMap<AppState, { key: string; panel: Panel; asked: boolean }>();

/** Opens the panel for `item`, for a link from elsewhere. */
export function openBackgroundPanel(state: AppState, item: ShelfItem): void {
  const key = artworkKey(item);
  if (open.get(state)?.key === key) return;
  const panel = makePanel(state, item);
  for (const part of appParts()) {
    const extra = part.backgroundExtra?.(state, item);
    if (extra) panel.element.append(extra);
  }
  open.set(state, { key, panel, asked: true });
}

/** The picture behind an app's sheet, and the button that changes it. */
export function dressSheet(state: AppState, sheet: HTMLElement, item: ShelfItem | '' | undefined): void {
  const head = sheet.querySelector<HTMLElement>('.app-detail-header');
  if (!head || !item) return;
  head.classList.add('has-wall');
  const wall = artWall(state, item);
  head.prepend(wall);
  const actions = sheet.querySelector<HTMLElement>('.detail-quick-actions');
  if (!actions || !canChooseBackground(state, item)) return;

  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'action-icon';
  button.dataset.testid = 'detail-background';
  button.innerHTML = actionGlyph('picture', trText('Background'));
  // Another game's sheet, or this one opened again, starts without the panel.
  const last = open.get(state);
  if (last && (last.key !== artworkKey(item) || (sheet.classList.contains('is-entering') && !last.asked))) open.delete(state);
  else if (last) last.asked = false;
  const paint = (): void => {
    const panel = open.get(state)?.panel;
    button.setAttribute('aria-expanded', String(!!panel));
    wall.classList.remove('is-movable');
    head.toggleAttribute('data-wizard-drop', !!panel);
    if (!panel) return;
    for (const place of [head, panel.element]) drops.set(place, panel.use);
    panel.wall = wall;
    actions.after(panel.element);
    void panel.paint();
  };
  button.addEventListener('click', () => {
    const panel = open.get(state)?.panel;
    if (panel) {
      panel.element.remove();
      open.delete(state);
    } else {
      openBackgroundPanel(state, item);
      open.get(state)!.asked = false;
    }
    paint();
    open.get(state)?.panel.element.scrollIntoView({ block: 'nearest' });
  });
  const editor = head.querySelector<HTMLElement>('.inline-icon-actions');
  if (editor) {
    button.className = 'btn-sm';
    button.textContent = trText('Background');
    button.disabled = !!editor.querySelector('button:disabled');
  }
  (editor ?? actions).append(button);
  paint();
  followPointer(head, wall, () => open.get(state)?.panel.element);
}

/** The same controls for a page of its own; undefined where there is nothing to choose. */
export function backgroundControls(state: AppState, item: ShelfItem): { element: HTMLElement; paint(): Promise<void> } | undefined {
  return canChooseBackground(state, item) ? makePanel(state, item) : undefined;
}

/** Settings: whether the window shows pictures behind an app's details at all. */
export function libraryArtSection(): HTMLElement {
  const section = document.createElement('section');
  section.className = 'system-section';
  section.dataset.testid = 'library-art-settings';
  section.innerHTML = `
    <div class="system-section-head"><h2 class="system-section-title">${esc(trText('Library'))}${helpLink('background')}</h2></div>
    <div class="storage-split">
      <label class="storage-line"><span class="storage-line-label">
        <input type="checkbox" role="switch" data-testid="library-art-toggle" aria-describedby="library-art-help"${readLibraryArt() ? ' checked' : ''}>
        <span>${esc(trText('Show pictures behind the details of games and apps'))}</span>
      </span></label>
      <div id="library-art-help" class="storage-line-note">${esc(trText('Each one’s own background can be changed in its details.'))}</div>
    </div>`;
  const toggle = section.querySelector('input')!;
  toggle.addEventListener('change', () => setLibraryArt(toggle.checked));
  return section;
}
