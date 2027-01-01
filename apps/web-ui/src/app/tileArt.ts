import { isPictureUrl } from '../bridge/pictures';
import type { LibraryArtworkKind } from '../bridge/types';
import type { ShelfItem } from './shelfItems';
import type { AppState } from './state';
import { esc } from './uiKit';

// Pictures of games and apps. What a game's launcher keeps of it on this Mac, or
// publishes for it, comes from the shell; everything else gets a poster of its
// own: its icon, or the title's initials, in the icon's own light.

/** Three flat tones, dark to light: field, shape, accent. */
type Tone = readonly [string, string, string];
const TONES: readonly { hue: number; tone: Tone }[] = [
  { hue: 245, tone: ['#201f4c', '#302f6e', '#4a4999'] },
  { hue: 212, tone: ['#16304f', '#21476f', '#336595'] },
  { hue: 190, tone: ['#0f3742', '#18525f', '#287686'] },
  { hue: 150, tone: ['#173b2c', '#24573f', '#3a7b5b'] },
  { hue: 85, tone: ['#2a3a1c', '#40592a', '#5f8240'] },
  { hue: 40, tone: ['#48330f', '#6d4d17', '#9a7026'] },
  { hue: 18, tone: ['#4f2413', '#77371e', '#a65232'] },
  { hue: 345, tone: ['#481829', '#6d263e', '#96395a'] },
];
const NEUTRAL: Tone = ['#262b3d', '#3a4158', '#575f7c'];

export function hashOf(text: string): number {
  let hash = 2166136261;
  for (let i = 0; i < text.length; i++) hash = Math.imul(hash ^ text.charCodeAt(i), 16777619);
  return hash >>> 0;
}

export function toneForHue(hue: number): Tone {
  const distance = (a: number, b: number): number => Math.min(Math.abs(a - b), 360 - Math.abs(a - b));
  return TONES.reduce((best, next) => (distance(next.hue, hue) < distance(best.hue, hue) ? next : best)).tone;
}

export function toneForTitle(title: string): Tone {
  return TONES[hashOf(title) % TONES.length].tone;
}

/** The hue most of a picture's coloured pixels share; undefined for a grey one. */
export function dominantHue(rgba: Uint8ClampedArray | number[]): number | undefined {
  const bins = new Array<number>(24).fill(0);
  let coloured = 0;
  let opaque = 0;
  for (let i = 0; i + 3 < rgba.length; i += 4) {
    if (rgba[i + 3] < 128) continue;
    opaque += 1;
    const r = rgba[i] / 255, g = rgba[i + 1] / 255, b = rgba[i + 2] / 255;
    const max = Math.max(r, g, b);
    const chroma = max - Math.min(r, g, b);
    if (chroma < 0.15) continue;
    const h = max === r ? ((g - b) / chroma + 6) % 6 : max === g ? (b - r) / chroma + 2 : (r - g) / chroma + 4;
    bins[Math.floor(h * 4) % 24] += chroma;
    coloured += 1;
  }
  if (!opaque || coloured / opaque < 0.08) return undefined;
  const score = (i: number): number => bins[i] + (bins[(i + 1) % 24] + bins[(i + 23) % 24]) / 2;
  const best = bins.reduce((top, _, i) => (score(i) > score(top) ? i : top), 0);
  return best * 15 + 7.5;
}

const tones = new Map<string, Promise<Tone>>();
/** Its size in pixels, 0 when it does not load. */
export async function pictureWidth(url: string): Promise<number> {
  const image = new Image();
  image.src = url;
  return image.decode().then(() => image.naturalWidth, () => 0);
}

/** The tone an icon asks for. */
export function toneForIcon(icon: string): Promise<Tone> {
  let tone = tones.get(icon);
  if (!tone) {
    tone = (async () => {
      const image = new Image();
      image.src = icon;
      await image.decode();
      const canvas = document.createElement('canvas');
      canvas.width = canvas.height = 32;
      const context = canvas.getContext('2d', { willReadFrequently: true })!;
      context.drawImage(image, 0, 0, 32, 32);
      const hue = dominantHue(context.getImageData(0, 0, 32, 32).data);
      return hue === undefined ? NEUTRAL : toneForHue(hue);
    })().catch(() => NEUTRAL);
    tones.set(icon, tone);
  }
  return tone;
}

/** What stands for a title without any picture: "911", "CS", one letter of a script without spaces. */
export function initials(title: string): string {
  const [word, second] = title.match(/[\p{L}\p{N}]+/gu) ?? [];
  if (!word) return [...title.trim()][0] ?? '';
  if (/^\p{N}+$/u.test(word) && word.length <= 4) return word;
  const first = [...word][0]!;
  const wide = /[\u1100-\u11ff\u2e80-\ua4cf\uac00-\ud7a3\uf900-\ufaff]/;
  if (wide.test(first)) return first;
  return (first + (second && !wide.test(second) ? [...second][0] : '')).toLocaleUpperCase();
}

/**
 * `iconPixels` is the icon's own size: a small one stays small on the wall, not
 * a blur. `light` is the picture's colours without its shapes (`lightOf`).
 */
export function posterHtml(title: string, shape: 'cover' | 'hero', icon?: string, light?: string | null, iconPixels = 256): string {
  const size = Math.max(12, Math.min(24, iconPixels / 12));
  return `<span class="bp-poster" data-shape="${shape}">${light ? `<img class="bp-light" src="${esc(light)}" alt="" draggable="false">` : ''}${icon
    ? `<img class="bp-poster-icon" src="${esc(icon)}" alt="" draggable="false"${shape === 'hero' ? ` style="--size:${size.toFixed(1)}"` : ''}>`
    : `<span class="bp-monogram" translate="no" data-length="${[...initials(title)].length}">${esc(initials(title))}</span>`}</span>`;
}

const lights = new Map<string, Promise<string | null>>();
/**
 * A picture's colours as soft light: drawn down to a few pixels and up again,
 * which costs nothing on screen where a CSS blur would be worked out anew for
 * every frame that moves.
 */
export function lightOf(picture: string, source: 'whole' | 'edges' = 'whole'): Promise<string | null> {
  const key = source === 'edges' ? 'edges:' + picture : picture;
  let light = lights.get(key);
  if (!light) {
    light = (async () => {
      const image = new Image();
      image.src = picture;
      await image.decode();
      let from: CanvasImageSource = image;
      let last!: HTMLCanvasElement;
      const sizes = source === 'edges' ? [64, 6, 32, 64, 128] : [64, 16, 4, 8, 16, 32, 64, 128];
      for (const size of sizes) {
        last = document.createElement('canvas');
        last.width = last.height = size;
        const context = last.getContext('2d')!;
        context.imageSmoothingQuality = 'high';
        if (from === image && source === 'edges') {
          // Continue each side of the cover without repeating its central artwork.
          const { naturalWidth: width, naturalHeight: height } = image;
          const edge = width / 8;
          context.drawImage(image, 0, 0, edge, height, 0, 0, size / 2, size);
          context.drawImage(image, width - edge, 0, edge, height, size / 2, 0, size / 2, size);
        } else {
          // An icon has clear corners: its own colours fill them.
          if (from === image) {
            context.filter = 'saturate(1.25)';
            for (const grow of [40, 24, 8]) context.drawImage(image, -grow, -grow, size + 2 * grow, size + 2 * grow);
          }
          context.drawImage(from, 0, 0, size, size);
        }
        from = last;
      }
      return last.toDataURL('image/png');
    })().catch(() => null);
    lights.set(key, light);
  }
  return light;
}

export function toneStyle(tone: Tone): string {
  return `--tone-0:${tone[0]};--tone-1:${tone[1]};--tone-2:${tone[2]}`;
}

/** A static poster for a named item. Public lists only need the title. */
export function titlePoster(title: string, icon?: string): HTMLElement {
  const poster = document.createElement('span');
  poster.className = 'title-poster';
  poster.setAttribute('aria-hidden', 'true');
  poster.dataset.initials = initials(title);
  poster.dataset.length = String([...poster.dataset.initials].length);
  poster.setAttribute('style', toneStyle(toneForTitle(title)));
  if (isPictureUrl(icon)) {
    void toneForIcon(icon).then(tone => poster.setAttribute('style', toneStyle(tone)));
  }
  return poster;
}

/** While the shell fetches a picture; after that, once `ASK_AGAIN_MS` have passed. */
const PENDING_WAITS_MS = [300, 500, 900, 1500, 2500, 4000, 7000, 12_000];

/** What was not there may be by now: a game's launcher ran, or the network is back. */
const ASK_AGAIN_MS = 10 * 60_000;

/** `cover` is as large as a card; `box` is the same picture as large as a screen needs. */
export type ArtKind = LibraryArtworkKind | 'box';

const caches = new WeakMap<AppState, ArtworkCache>();
/** The library's pictures, the same wherever they are shown. */
export function artOf(state: AppState): ArtworkCache {
  let art = caches.get(state);
  if (!art) caches.set(state, art = new ArtworkCache(state));
  return art;
}

/** Artwork by item and kind, asked for once. */
// A storefront may reuse a registration for another program after a rescan.
export function artworkKey(item: ShelfItem): string {
  const instance = item.entry?.instance;
  const reg = item.registration ?? instance?.registrations?.find(r => r.id === instance.primary_registration_id);
  const art = reg?.launch_override?.artwork;
  if (instance?.background_revision) return JSON.stringify([item.key, item.stamp, art, instance.background_revision]);
  return JSON.stringify(art ? [item.key, item.stamp, art] : [item.key, item.stamp]);
}

export class ArtworkCache {
  private known = new Map<string, string | null>();
  private asked = new Map<string, Promise<string | null>>();
  private titled = new Set<string>();
  private squares = new Map<string, string | null>();
  private missedAt = new Map<string, number>();

  constructor(private state: AppState) {}

  /** What is already here: a picture, null for none, undefined when it was not asked for yet. */
  peek(item: ShelfItem, kind: ArtKind): string | null | undefined {
    return this.known.get(`${kind}:${artworkKey(item)}`);
  }

  /** Whether the wide picture already says the game's name. */
  isTitled(item: ShelfItem): boolean { return this.titled.has(artworkKey(item)); }

  /** The light around a cover that is a square: a card shows it whole. */
  squareLight(item: ShelfItem): string | null | undefined { return this.squares.get(artworkKey(item)); }

  get(item: ShelfItem, kind: ArtKind): Promise<string | null> {
    const key = `${kind}:${artworkKey(item)}`;
    let request = this.asked.get(key);
    if (!request || Date.now() - (this.missedAt.get(key) ?? Infinity) > ASK_AGAIN_MS) {
      this.missedAt.delete(key);
      request = this.read(item, kind).then((url) => {
        this.known.set(key, url);
        if (!url) this.missedAt.set(key, Date.now());
        return url;
      });
      this.asked.set(key, request);
    }
    return request;
  }

  private async read(item: ShelfItem, kind: ArtKind): Promise<string | null> {
    const ask = () => this.state.bridge.getLibraryArtwork?.(item.instanceId, kind === 'box' ? 'cover' : kind, item.regId, kind === 'cover' ? 'card' : undefined);
    try {
      let result = await ask();
      for (const wait of PENDING_WAITS_MS) {
        if (!result?.pending) break;
        await new Promise((resolve) => setTimeout(resolve, wait));
        result = await ask();
      }
      if (!isPictureUrl(result?.data_url)) return null;
      if (result.titled) this.titled.add(artworkKey(item));
      // Decoded before it is shown, so it fades in whole.
      const image = new Image();
      image.src = result.data_url;
      await image.decode();
      if (kind === 'cover' && image.naturalWidth > image.naturalHeight * 0.85) this.squares.set(artworkKey(item), await lightOf(result.data_url));
      return result.data_url;
    } catch {
      return null;
    }
  }
}
