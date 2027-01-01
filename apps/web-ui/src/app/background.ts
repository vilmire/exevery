import type { LibraryBackground, LibraryBackgroundChange } from '../bridge/types';
import { appearanceTarget } from './appearanceTarget';
import { artOf, artworkKey } from './tileArt';
import type { ShelfItem } from './shelfItems';
import type { AppState } from './state';

// What stands behind a game or app: in the head of its sheet and on the wall of
// the window. The user's choice of it is kept by the shell, with the app.

const AUTOMATIC: LibraryBackground = { ok: true, source: 'automatic', dim: 0 };

export interface Wall {
  url: string;
  /** Fills its place; stands at the right with its own title in view; or is box art. */
  shape: 'fill' | 'titled' | 'box';
  /** The part in view, in percent, where the user chose one. */
  x?: number;
  y?: number;
  dim: number;
}

interface Backgrounds {
  known: Map<string, LibraryBackground>;
  asked: Map<string, Promise<LibraryBackground>>;
  watchers: Set<(key: string) => void>;
}
const backgrounds = new WeakMap<AppState, Backgrounds>();
function backgroundsOf(state: AppState): Backgrounds {
  let own = backgrounds.get(state);
  if (!own) backgrounds.set(state, own = { known: new Map(), asked: new Map(), watchers: new Set() });
  return own;
}

/** A shelf source's game has no Windows environment to keep one in. */
export const canChooseBackground = (state: AppState, item: ShelfItem): boolean =>
  !!(state.bridge.setLibraryBackground && !item.external && item.entry?.instance);

/** What is known of it without asking. */
export const peekBackground = (state: AppState, item: ShelfItem): LibraryBackground | undefined =>
  canChooseBackground(state, item) ? backgroundsOf(state).known.get(artworkKey(item)) : AUTOMATIC;

export function backgroundOf(state: AppState, item: ShelfItem): Promise<LibraryBackground> {
  if (!canChooseBackground(state, item) || !state.bridge.getLibraryBackground) return Promise.resolve(AUTOMATIC);
  const { known, asked } = backgroundsOf(state);
  let request = asked.get(artworkKey(item));
  if (!request) {
    request = state.bridge.getLibraryBackground(item.instanceId, item.regId).then((background) => {
      // A choice made meanwhile is newer.
      if (!known.has(artworkKey(item))) known.set(artworkKey(item), background);
      return known.get(artworkKey(item))!;
    }, () => {
      asked.delete(artworkKey(item));
      return AUTOMATIC;
    });
    asked.set(artworkKey(item), request);
  }
  return request;
}

// The library replaces entry.instance in place during background scans.
export function backgroundTarget(state: AppState, item: ShelfItem) {
  const instance = item.entry?.instance;
  if (!instance || item.instanceId !== instance.instance_id) return;
  return appearanceTarget(state, instance, item.regId);
}

/** Saves a change; resolves to false when the user closed the file dialog. */
export async function changeBackground(
  state: AppState, item: ShelfItem, change: Omit<LibraryBackgroundChange, 'instance_id' | 'registration_id'>,
  reviewed = backgroundTarget(state, item),
): Promise<boolean> {
  const expected = reviewed?.guard();
  if (!expected) return false;
  const background = await state.bridge.setLibraryBackground!({
    instance_id: item.instanceId, ...(item.regId && { registration_id: item.regId }), ...change, ...expected,
  });
  if (background.cancelled || !reviewed?.guard()) return false;
  if (!background.ok) throw new Error();
  const own = backgroundsOf(state);
  own.known.set(artworkKey(item), background);
  own.asked.set(artworkKey(item), Promise.resolve(background));
  own.watchers.forEach((watcher) => watcher(item.key));
  return true;
}

/** Tells of every change; returns what stops it. */
export function watchBackgrounds(state: AppState, watcher: (key: string) => void): () => void {
  const { watchers } = backgroundsOf(state);
  watchers.add(watcher);
  return () => watchers.delete(watcher);
}

/** The picture to show behind `item`; null for none. */
export async function wallOf(state: AppState, item: ShelfItem, alternate = false): Promise<Wall | null> {
  const { source, picture, x, y, dim } = await backgroundOf(state, item);
  if (source === 'none') return null;
  if (source === 'own' && picture) return { url: picture, shape: 'fill', x, y, dim };
  const art = artOf(state);
  const wide = source === 'box' || (alternate && source === 'automatic') ? null : await art.get(item, 'hero');
  const url = wide ?? await art.get(item, 'box') ?? (source === 'box' ? await art.get(item, 'hero') : null);
  if (!url) return null;
  const image = new Image();
  image.src = url;
  await image.decode();
  const shape = image.naturalWidth < image.naturalHeight * 1.5 ? 'box' : art.isTitled(item) ? 'titled' : 'fill';
  return { url, shape, x, y, dim };
}

const LIBRARY_ART = 'exevery.library.art';
/** Whether the window shows pictures behind an app's details; on until the user turns it off. */
export function readLibraryArt(): boolean {
  try {
    return globalThis.localStorage?.getItem(LIBRARY_ART) !== 'disabled';
  } catch {
    return true;
  }
}
export function setLibraryArt(shown: boolean): void {
  try {
    if (shown) globalThis.localStorage?.removeItem(LIBRARY_ART);
    else globalThis.localStorage?.setItem(LIBRARY_ART, 'disabled');
  } catch {
    // Without storage the choice cannot outlast this window.
  }
}
