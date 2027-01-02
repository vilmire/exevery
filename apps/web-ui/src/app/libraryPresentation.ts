import { actionHint } from './iconsHtml';
import { trText } from '../i18n';
import { bindShelfPress } from './libraryGestures';
import { artWall, dressIcon } from './libraryArt';
import { gameShelf } from './gameShelf';
import { compareDisplayNames } from './libraryItems';
import type { ShelfItem } from './shelfItems';
import type { AppState } from './state';
import { esc } from './uiKit';

function preference<T extends string>(key: string, options: readonly T[]) {
  let fallback: T | undefined;
  const name = 'exevery.library.' + key;
  return {
    read(): T {
      if (fallback !== undefined) return fallback;
      try {
        const stored = localStorage.getItem(name);
        return options.find(value => value === stored) ?? options[0];
      } catch { return options[0]; }
    },
    set(value: T) {
      try { localStorage.setItem(name, value); fallback = undefined; } catch { fallback = value; }
    },
  };
}

const banner = preference('banner', ['on', 'off']);
export const readRecentBanner = () => banner.read() === 'on';
export const setRecentBanner = (shown: boolean) => banner.set(shown ? 'on' : 'off');
const mode = preference('view', ['grid', 'list']);
export const libraryOrder = preference('order', ['type', 'recent', 'name']);

const symbols = {
  grid: 'M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z',
  list: 'M4 5h1m4 0h11M4 12h1m4 0h11M4 19h1m4 0h11',
  heart: 'M12 21 3 12C-3 5 7-1 12 6 17-1 27 5 21 12Z',
  prev: 'm15 5-7 7 7 7', next: 'm9 5 7 7-7 7',
  time: 'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M12 6v6l4 2',
  openWindow: 'M10 5H5a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-5M3 10h6M14 3h7v7m0-7L11 13',
  play: 'M6 4v16l13-8z',
  settings: 'M3 6h4m4 0h10M3 12h11m4 0h3M3 18h4m4 0h10M7 4h4v4H7zM14 10h4v4h-4zM7 16h4v4H7z',
  community: 'M15 20v-2a5 5 0 0 0-5-5H7a5 5 0 0 0-5 5v2M12.5 7a4 4 0 1 1-8 0 4 4 0 1 1 8 0M16 4a3.5 3.5 0 0 1 0 7M18 14a5 5 0 0 1 4 5v1',
  file: 'M5 2h9l5 5v15H5zM13 2v6h6M12 11v7m-3-3 3 3 3-3',
  environment: 'M12 2 3 7v10l9 5 9-5V7zM3 7l9 5 9-5M12 12v10',
  path: 'M4 5h16v14H4zM8 9l3 3-3 3m5 0h4',
  folder: 'M2 5h7l2 2h11v13H2zM2 10h20',
};

export function librarySymbol(key: keyof typeof symbols) {
  return `<svg viewBox="0 0 24 24" width="17" height="17" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" fill="${key === 'play' ? 'currentColor' : 'none'}" aria-hidden="true"><path d="${symbols[key]}"/></svg>`;
}

export function libraryViewControls(grid: HTMLElement, changeOrder: () => void, recentOnly: boolean): HTMLElement {
  const controls = document.createElement('div');
  controls.className = 'library-presentation';
  const orders = [['type', 'By type'], ['recent', 'Last opened'], ['name', 'By name']] as const;
  controls.innerHTML = `
    <select class="detail-inline-select" data-library-order aria-label="${esc(trText('Library order'))}"${recentOnly ? ' hidden' : ''}>
      ${orders.map(([value, text]) => `<option value="${value}"${value === libraryOrder.read() ? ' selected' : ''}>${esc(trText(text))}</option>`).join('')}
    </select>
    <div class="library-layout-selector">
      ${(['grid', 'list'] as const).map(key => {
        const text = esc(trText(key === 'grid' ? 'Grid view' : 'List view'));
        return `<button type="button" data-library-view="${key}" aria-label="${text}" title="${text}">${librarySymbol(key)}</button>`;
      }).join('')}
    </div>`;
  const order = controls.querySelector('select')!;
  order.addEventListener('change', () => {
    libraryOrder.set(orders.find(([value]) => value === order.value)?.[0] ?? 'type');
    changeOrder();
  });
  const buttons = controls.querySelectorAll<HTMLButtonElement>('[data-library-view]');
  const draw = () => {
    grid.dataset.layout = mode.read();
    buttons.forEach(button => button.setAttribute('aria-pressed', String(button.dataset.libraryView === grid.dataset.layout)));
  };
  buttons.forEach(button => {
    button.addEventListener('click', () => { mode.set(button.dataset.libraryView === 'list' ? 'list' : 'grid'); draw(); });
  });
  draw();
  return controls;
}

export function orderTiles(tiles: HTMLElement[], order: 'recent' | 'name'): HTMLElement[] {
  return tiles.sort((a, b) => {
    const recent = (tile: HTMLElement) => Number(tile.dataset.recent ?? Infinity);
    if (order === 'recent' && recent(a) !== recent(b)) return recent(a) - recent(b);
    return compareDisplayNames(a.querySelector('.library-tile-name')?.textContent ?? '', b.querySelector('.library-tile-name')?.textContent ?? '');
  });
}

export interface ShelfCard { tile: HTMLElement; item: ShelfItem }

export function decorateTile(root: HTMLElement, state: AppState, { tile, item }: ShelfCard, refresh: () => void) {
  const shelf = gameShelf(state);
  bindShelfPress(tile, item);
  tile.dataset.shelfKey = JSON.stringify([item.key, item.stamp]);
  if (item.kind !== 'games') dressIcon(state, item, tile);
  const pinned = shelf.isPinned(item.key);
  const launch = tile.querySelector<HTMLButtonElement>('.library-tile-action');
  if (launch && launch.dataset.primary !== 'install') {
    const launcher = item.kind === 'launchers';
    const label = launch.getAttribute('aria-label') || trText('Open');
    launch.setAttribute('aria-label', launcher ? openLabel(item) : label);
    if (!launch.disabled) launch.removeAttribute('title');
    launch.innerHTML = librarySymbol(item.kind === 'games' ? 'play' : 'openWindow') + actionHint(label);
    launch.classList.add('tile-open');
  }
  const heart = document.createElement('button');
  heart.type = 'button';
  heart.className = 'library-favorite';
  heart.title = trText(pinned ? '고정 해제' : '상단에 고정');
  const title = tile.querySelector<HTMLElement>('.library-tile-name');
  if (title) title.id = 'shelf-title-' + encodeURIComponent(item.key);
  heart.setAttribute('aria-label', heart.title);
  heart.setAttribute('aria-pressed', String(pinned));
  heart.innerHTML = librarySymbol('heart');
  heart.addEventListener('click', event => {
    event.stopPropagation();
    const keyboard = event.detail === 0;
    const key = tile.dataset.shelfKey;
    shelf.togglePin(item.key);
    refresh();
    if (keyboard && key) {
      const current = root.querySelector<HTMLElement>(`[data-shelf-key="${CSS.escape(key)}"] .library-favorite`);
      const target = current?.getClientRects().length ? current : root.querySelector<HTMLElement>('[data-library-filter=pinned]');
      target?.focus();
    }
  });
  tile.dataset.pinned = String(pinned);
  tile.append(heart);
  const more = tile.querySelector<HTMLButtonElement>('.tile-more-btn');
  if (more) {
    more.setAttribute('aria-label', trText('Details'));
    tile.append(more);
  }
  let description = title?.id;
  if (item.source) tile.dataset.filterName = (tile.dataset.filterName ?? '') + ' ' + item.source;
  const meta = tile.querySelector('.library-tile-meta');
  if (meta && !meta.querySelector('.library-tile-sub, .game-launch-state')) {
    const subtitle = document.createElement('div');
    subtitle.className = 'library-tile-sub';
    subtitle.textContent = tile.dataset.filterRunning === 'true' ? trText('실행 중')
      : item.source || trText(item.kind === 'launchers' ? '런처' : 'App tiles');
    if (item.source && tile.dataset.filterRunning !== 'true') {
      subtitle.translate = false;
      subtitle.title = item.source;
      subtitle.id = 'shelf-source-' + encodeURIComponent(item.key);
      if (title) description = title.id + ' ' + subtitle.id;
    }
    meta.append(subtitle);
  }
  if (description) for (const button of [heart, more, tile.querySelector('.library-tile-action')]) {
    button?.setAttribute('aria-describedby', description);
  }
}

function openLabel(item: ShelfItem): string {
  return [trText('Open'), item.title, item.source].filter(Boolean).join(' · ');
}

const featured = new WeakMap<AppState, { latest: string; selected: string }>();

/** Keep manual browsing stable until the newest launch changes. */
export function recentBanner(state: AppState, cards: ShelfCard[]): HTMLElement | undefined {
  if (!readRecentBanner()) return;
  const recent = cards.filter(({ tile, item }) => tile.dataset.filterInstalled === 'true' && Number.isFinite(item.recent))
    .sort((a, b) => a.item.recent - b.item.recent);
  if (!recent.length) {
    featured.delete(state);
    return;
  }
  const host = document.createElement('section');
  host.className = 'library-feature';
  host.setAttribute('aria-label', trText('Recent app banner'));
  const latest = recent[0].item.key;
  const choice = featured.get(state);
  let index = choice?.latest === latest ? Math.max(0, recent.findIndex(({ item }) => item.key === choice.selected)) : 0;
  if (choice?.latest !== latest) featured.delete(state);
  // Preserve arrow identity across consecutive pointer and keyboard gestures.
  const content = document.createElement('div');
  content.className = 'feature-content';
  host.append(content);
  const paint = () => {
    const { tile, item } = recent[index];
    bindShelfPress(host, item);
    const bannerKey = encodeURIComponent(item.key);
    const primary = tile.querySelector<HTMLButtonElement>('.library-tile-action:not(:disabled):not([data-primary="install"])');
    const running = tile.dataset.filterRunning === 'true';
    const starting = item.entry?.session.phase === 'opening' || !!item.entry?.instance?.launch_phase;
    const label = esc(trText(item.entry?.instance?.launch_phase === 'updating_environment' ? 'Updating Windows environment…'
      : starting ? 'Starting…' : running ? '실행 중' : '최근 실행'));
    content.innerHTML = `
      <div class="feature-label">${librarySymbol('time')}${label}</div>
      <h2 translate="no" aria-live="polite"><button type="button" data-feature-title id="feature-title-${bannerKey}">${esc(item.title)}</button></h2>
      <span class="feature-source" translate="no">${esc(item.source)}</span>
      <div class="feature-actions">
        ${!starting && !running && primary ? `<button type="button" data-feature-open aria-label="${esc(item.kind === 'launchers' ? openLabel(item) : trText('Open'))}">${item.kind === 'launchers' ? librarySymbol('openWindow') + actionHint(trText('Open')) : librarySymbol('play') + esc(trText('Open'))}</button>` : ''}
        <button type="button" data-feature-details id="feature-details-${bannerKey}">${librarySymbol('settings')}${actionHint(trText('앱 설정'))}</button>
      </div>`;
    content.prepend(artWall(state, item, 'banner'));
    content.querySelector('[data-feature-open]')?.addEventListener('click', () => primary?.click());
    content.querySelectorAll<HTMLButtonElement>('[data-feature-title], [data-feature-details]').forEach(opener => {
      opener.addEventListener('click', () => {
        opener.focus({ preventScroll: true });
        tile.querySelector<HTMLButtonElement>('.tile-more-btn')?.click();
      });
    });
  };
  if (recent.length > 1) {
    const arrows = document.createElement('div');
    arrows.className = 'feature-arrows';
    arrows.innerHTML = `
      <button type="button" data-direction="-1" aria-label="${esc(trText('Previous'))}">${librarySymbol('prev')}</button>
      <button type="button" data-direction="1" aria-label="${esc(trText('Next'))}">${librarySymbol('next')}</button>`;
    arrows.querySelectorAll<HTMLButtonElement>('[data-direction]').forEach(button => {
      button.addEventListener('click', () => {
        index = (index + recent.length + Number(button.dataset.direction)) % recent.length;
        featured.set(state, { latest, selected: recent[index].item.key });
        paint();
        button.focus({ preventScroll: true });
      });
    });
    host.append(arrows);
  }
  paint();
  return host;
}
