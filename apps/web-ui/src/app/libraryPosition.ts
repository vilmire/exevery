import { workspace } from '../community/settingsCopies';
import type { AppState } from './state';

type Position = { owner: string; tile: string; offset: number; focus?: string };
const positions = new WeakMap<AppState, Position>();
const owners = new WeakMap<HTMLElement, string>();
const focused = new WeakMap<HTMLElement, Element>();

// Capture only on leaving the shelf. Ordinary redraws already keep scroll
// offsets, and walking tiles on every scroll would make large libraries slow.
export function libraryPosition(state: AppState, root: HTMLElement, next: HTMLElement) {
  const previous = root.querySelector<HTMLElement>('.library-grid');
  const grid = next.querySelector<HTMLElement>('.library-grid');
  if (!previous && !grid) return;
  const owner = workspace(state);
  if (grid) {
    owners.set(grid, owner);
    grid.addEventListener('focusin', event => {
      if (event.target) focused.set(grid, event.target as Element);
    });
  }
  if (previous) {
    if (grid) return;
    positions.delete(state);
    if (owners.get(previous) !== owner || (!previous.scrollTop && !focused.has(previous))) return;
    const bounds = previous.getBoundingClientRect();
    const active = focused.get(previous);
    const visible = (element: Element) => {
      const rect = element.getBoundingClientRect();
      return rect.height && rect.bottom > bounds.top && rect.top < bounds.bottom;
    };
    const control = active && visible(active) ? active : undefined;
    const tile = control?.closest<HTMLElement>('[data-shelf-key]')
      ?? [...previous.querySelectorAll<HTMLElement>('[data-shelf-key]')].find(visible);
    if (!tile) return;
    const focus = ['.tile-more-btn', '.library-favorite', '.library-tile-action'].find(selector => control?.matches(selector));
    positions.set(state, { owner, tile: tile.dataset.shelfKey!, offset: tile.getBoundingClientRect().top - bounds.top, focus });
    return;
  }
  const place = positions.get(state);
  positions.delete(state);
  if (!grid || place?.owner !== owner) return;
  return () => {
    const tile = [...grid.querySelectorAll<HTMLElement>('[data-shelf-key]')].find(t => t.dataset.shelfKey === place.tile);
    if (!tile || !tile.getBoundingClientRect().height) return;
    grid.scrollTop += tile.getBoundingClientRect().top - grid.getBoundingClientRect().top - place.offset;
    if (place.focus && !next.querySelector('[data-view-sheet], [aria-modal=true]')) {
      tile.querySelector<HTMLElement>(place.focus)?.focus({ preventScroll: true });
    }
  };
}
