import { appIconInnerHtml } from './iconsHtml';
import { gameKey } from './gameShelf';
import { type Wall, backgroundOf, peekBackground, readLibraryArt, wallOf, watchBackgrounds } from './background';
import { isPictureUrl } from '../bridge/pictures';
import { artOf, artworkKey, lightOf, titlePoster, toneForIcon, toneForTitle } from './tileArt';
import type { ShelfItem } from './shelfItems';
import type { AppEntry, AppState } from './state';

// Move decoded pictures across page changes. A new icon only changes the
// colours of an existing picture, leaving its artwork and dimensions alone.
type Place = 'cover' | 'icon' | 'sheet' | 'banner';
const bindings = new WeakMap<HTMLElement, { item: ShelfItem; icon?: string; place: Place }>();
const elements = new WeakMap<AppState, Map<string, HTMLElement>>();

/** The element kept for `item` in `place`; made once, filled when `make` is done. */
function kept(state: AppState, place: Place, item: ShelfItem, make: () => HTMLElement): HTMLElement {
  let own = elements.get(state);
  if (!own) elements.set(state, own = new Map());
  const edition = place === 'icon' ? item.stamp : artworkKey(item);
  const key = `${place}:${item.key}:${edition}:${item.title}`;
  let element = own.get(key);
  if (!element) own.set(key, element = make());
  const previous = bindings.get(element);
  if (!previous || previous.icon !== item.icon) paintIcon(element, item, place);
  bindings.set(element, { item, icon: item.icon, place });
  return element;
}

function picture(url: string, className: string): HTMLImageElement {
  const image = document.createElement('img');
  image.className = className;
  image.alt = '';
  image.draggable = false;
  image.src = url;
  return image;
}

/** Fades in once; an element that moves to a new page must not do it again. */
const ARRIVES_MS = 320;
function arrive(element: HTMLElement, then?: () => void): void {
  element.classList.add('is-arriving');
  setTimeout(() => {
    element.classList.remove('is-arriving');
    then?.();
  }, ARRIVES_MS);
}

/** The colour that stands in for a picture: the icon's, or one of the title's own. */
function paintIcon(element: HTMLElement, item: ShelfItem, place: Place) {
  const surface = place === 'banner' ? element.querySelector<HTMLElement>('.title-poster')! : element;
  const icon = item.icon;
  if (place === 'banner') {
    surface.querySelector('.banner-icon')?.remove();
    if (isPictureUrl(icon)) {
      const image = picture(icon, 'banner-icon');
      image.onerror = () => image.remove();
      surface.append(image);
    }
  }
  const apply = (tone: ReturnType<typeof toneForTitle>) => {
    for (const [index, color] of tone.entries()) surface.style.setProperty('--tone-' + index, color);
  };
  if (isPictureUrl(icon)) {
    void toneForIcon(icon).then(tone => {
      if (bindings.get(element)?.icon === icon) apply(tone);
    });
  } else apply(toneForTitle(item.title));
}

// Only changed images should move. Replacing a card between pointerdown and
// pointerup loses the click, even if the card looks identical after the poll.
export function updateIcons(root: HTMLElement, state: AppState, previous: AppEntry['instance'][]) {
  if (state.entries.every(({ instance }, i) => {
    const old = previous[i];
    return instance?.icon_data_url === old?.icon_data_url &&
      !instance?.registrations?.some((reg, j) => reg.icon_data_url !== old?.registrations?.[j]?.icon_data_url);
  })) return;

  const icons = new Map<string, { name: string; url?: string }>();
  for (const { app, instance } of state.entries) {
    if (!instance) continue;
    const id = instance.instance_id;
    icons.set(gameKey(id, ''), { name: app.name, url: instance.icon_data_url });
    for (const reg of instance.registrations ?? []) {
      icons.set(gameKey(id, reg.id), { name: reg.label || reg.id, url: reg.icon_data_url });
    }
  }
  for (const frame of root.querySelectorAll<HTMLElement>('[data-app-icon]')) {
    const [id, reg, slug, fallback] = JSON.parse(frame.dataset.appIcon!);
    const source = icons.get(gameKey(id, reg));
    if (!source) continue;
    const url = source.url ?? (fallback ? icons.get(gameKey(id, ''))?.url : undefined);
    if (frame.querySelector('.app-pe-icon')?.getAttribute('src') === url) continue;
    frame.innerHTML = appIconInnerHtml(source.name, url, slug);
  }
  for (const surface of root.querySelectorAll<HTMLElement>('.title-poster, .art-wall')) {
    const binding = bindings.get(surface);
    if (!binding) continue;
    const source = icons.get(binding.item.key);
    if (!source || binding.icon === source.url) continue;
    // The banner may be showing another item now, then cycle back to this one.
    binding.icon = binding.item.icon = source.url;
    paintIcon(surface, binding.item, binding.place);
  }
}

// ── Behind the head of a sheet ──────────────────────────────────────────────

/** A picture that comes later than this does not make the head taller: what is being read stays where it is. */
const SETTLES_MS = 400;
const openedAt = new WeakMap<HTMLElement, number>();
const drawing = new WeakMap<HTMLElement, object>();

/** Puts the user's choices on a wall, also while they are being made. */
export function placeWall(wall: HTMLElement, { x, y, dim }: Pick<Wall, 'x' | 'y' | 'dim'>): void {
  const set = (name: string, value: string | undefined): void => {
    if (value === undefined) wall.style.removeProperty(name);
    else wall.style.setProperty(name, value);
  };
  set('--x', x === undefined ? undefined : `${x}%`);
  set('--y', y === undefined ? undefined : `${y}%`);
  set('--dim', String(dim / 100));
}

async function layerOf({ url, shape }: Wall): Promise<HTMLElement> {
  const layer = document.createElement('div');
  layer.className = 'art-layer';
  layer.dataset.shape = shape;
  const image = picture(url, 'art-picture');
  await image.decode();
  if (shape !== 'fill') {
    const light = await lightOf(url);
    if (light) layer.append(picture(light, 'art-light'));
  }
  layer.append(image);
  return layer;
}

async function drawWall(state: AppState, item: ShelfItem, wall: HTMLElement, chosen = false): Promise<void> {
  const turn = {};
  drawing.set(wall, turn);
  const next = readLibraryArt() ? await wallOf(state, item).catch(() => null) : null;
  const layer = next && await layerOf(next).catch(() => null);
  // Something newer is being drawn.
  if (drawing.get(wall) !== turn) return;
  wall.toggleAttribute('data-muted', !readLibraryArt() || peekBackground(state, item)?.source === 'none');
  const old = [...wall.querySelectorAll('.art-layer')];
  if (!layer) {
    wall.dataset.look = 'quiet';
    old.forEach((element) => element.remove());
    return;
  }
  // Explicit edits must expose the full crop area even after the sheet has settled.
  if (chosen || Date.now() - (openedAt.get(wall) ?? 0) < SETTLES_MS) wall.dataset.tall = '';
  wall.dataset.look = 'picture';
  placeWall(wall, next);
  wall.append(layer);
  arrive(layer, () => old.forEach((element) => element.remove()));
}

/** Whether a picture will come, as far as is known without asking: the head has its height at once. */
function expectsPicture(state: AppState, item: ShelfItem): boolean {
  const background = peekBackground(state, item);
  if (!readLibraryArt() || background?.source === 'none') return false;
  const art = artOf(state);
  return background?.source === 'own' || !!(art.peek(item, 'hero') || art.peek(item, 'box') || art.peek(item, 'cover'));
}

/** The picture behind `item`, or a little of its colour when it has none. */
export function artWall(state: AppState, item: ShelfItem, place: 'sheet' | 'banner' = 'sheet'): HTMLElement {
  const wall = kept(state, place, item, () => {
    const element = document.createElement('div');
    element.className = 'art-wall';
    element.setAttribute('aria-hidden', 'true');
    if (place === 'banner') element.append(titlePoster(item.title));
    watchBackgrounds(state, (key) => {
      if (key === item.key && element.isConnected) void drawWall(state, item, element, true);
    });
    return element;
  });
  // The page before this one still stands: a wall in it was open already.
  if (!wall.isConnected) {
    openedAt.set(wall, Date.now());
    const expected = expectsPicture(state, item);
    wall.dataset.look = expected ? 'picture' : 'quiet';
    wall.toggleAttribute('data-tall', expected);
    if (!expected || !wall.querySelector('.art-layer')) void drawWall(state, item, wall);
  }
  return wall;
}

export function dressIcon(state: AppState, item: ShelfItem, tile: HTMLElement): void {
  const frame = tile.querySelector<HTMLElement>('.library-tile-icon-wrap');
  if (!frame) return;
  frame.prepend(kept(state, 'icon', item, () => titlePoster(item.title)));
}

// ── The game cards ──────────────────────────────────────────────────────────

let watching: IntersectionObserver | undefined;
const filled = new WeakSet<HTMLElement>();

async function fillCover(state: AppState, item: ShelfItem, cover: HTMLElement): Promise<void> {
  const art = artOf(state);
  const box = await art.get(item, 'cover');
  const url = box ?? await art.get(item, 'hero');
  if (!url || cover.querySelector('.art-picture')) return;
  const image = picture(url, 'art-picture');
  if (box || art.isTitled(item)) {
    await image.decode();
    const portrait = image.naturalWidth < image.naturalHeight;
    const light = await lightOf(url, portrait ? 'edges' : 'whole');
    if (light) {
      cover.append(picture(light, 'art-light'));
      image.classList.add(portrait ? 'is-portrait' : 'is-whole');
      image.style.aspectRatio = `${image.naturalWidth} / ${image.naturalHeight}`;
    }
  }
  cover.append(image);
  arrive(image);
}

/** Box art on the game cards. A card asks for its picture when it comes near the window. */
export function dressCovers(state: AppState, grid: HTMLElement, cards: { tile: HTMLElement; item: ShelfItem }[]): void {
  watching?.disconnect();
  const load = new Map<Element, () => void>();
  const watcher = watching = typeof IntersectionObserver === 'undefined' ? undefined : new IntersectionObserver((seen) => {
    for (const { target, isIntersecting } of seen) {
      if (!isIntersecting) continue;
      watcher?.unobserve(target);
      load.get(target)?.();
    }
  }, { root: grid, rootMargin: '400px 0px' });

  for (const { tile, item } of cards) {
    // Pointed at, it may be opened next: what stands behind it is known by then.
    for (const type of ['pointerenter', 'focusin'] as const) tile.addEventListener(type, () => void backgroundOf(state, item), { once: true });
    const frame = tile.querySelector<HTMLElement>('.library-tile-icon-wrap');
    if (!frame) continue;
    frame.classList.add('library-cover');
    const cover = kept(state, 'cover', item, () => {
      const element = titlePoster(item.title);
      element.classList.add('library-cover-art');
      element.dataset.coverTitle = item.title;
      return element;
    });
    frame.prepend(cover);
    if (filled.has(cover)) continue;
    load.set(tile, () => {
      filled.add(cover);
      void fillCover(state, item, cover).catch(() => undefined);
    });
    if (watcher) watcher.observe(tile);
    else load.get(tile)!();
  }
}

// ── A page drawn anew ───────────────────────────────────────────────────────

/** Moves the pictures `next` shows again out of the page it replaces: they are decoded, new ones would blink. */
export function keepPictures(old: HTMLElement, next: HTMLElement): void {
  const keyOf = (image: HTMLImageElement): string => `${image.className} ${image.getAttribute('src')}`;
  const shown = new Map<string, HTMLImageElement[]>();
  old.querySelectorAll('img').forEach((image) => {
    if (!image.complete || !image.naturalWidth) return;
    const same = shown.get(keyOf(image));
    if (same) same.push(image);
    else shown.set(keyOf(image), [image]);
  });
  next.querySelectorAll('img').forEach((image) => {
    // These moved here by themselves (`kept`).
    if (image.closest('.art-wall, .library-cover-art')) return;
    const same = shown.get(keyOf(image))?.shift();
    if (same) image.replaceWith(same);
  });
}

/** An icon is drawn little larger than it is: a small one in a large place stays sharp. */
if (typeof document !== 'undefined') {
  document.addEventListener('load', ({ target }) => {
    if (target instanceof HTMLImageElement && target.matches('.app-pe-icon') && target.naturalWidth) {
      target.style.setProperty('--own-size', `${Math.round(target.naturalWidth * 1.25)}px`);
    }
  }, true);
}
