import { controlLabel } from './padControls';
import type { ControllerControl, ControllerFamily } from '../bridge/types';
import type { HelpPicture } from '../help/topics';
import { padArt } from './inputArt';

/** A Help topic's picture. It repeats what the text says, so it is hidden from screen readers. */
export function helpPicture(picture: HelpPicture, family: ControllerFamily, chords: Record<string, string>): string {
  if ('pad' in picture) {
    const lit = typeof picture.pad === 'string' ? (chords[picture.pad] ?? '').split('+') : picture.pad;
    return `<div class="cp-stage help-picture" aria-hidden="true" translate="no"><svg class="cp-pad" viewBox="-.2 -.2 15.4 11">${padArt({
      id: 'help-pad', family, label: (control) => controlLabel(control, family),
      wrap: (control: ControllerControl, shapes) => `<g class="cp-target${lit.includes(control) ? ' is-on' : ''}">${shapes}</g>`,
    })}</svg></div>`;
  }
  return `<div class="cp-stage help-picture" aria-hidden="true" translate="no"><svg class="help-drawing" viewBox="0 0 320 170">${DRAWINGS[picture.drawing]}</svg></div>`;
}

// Line drawings of the app's own screens. Classes: `f` a filled surface, `s` a stronger one, `p` one that hides what is behind,
// `c` cream, `a` the one accent; everything else is a line.
export const box = (x: number, y: number, w: number, h: number, kind = '', r = 4): string =>
  `<rect class="${kind}" x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}"/>`;
export const line = (d: string, kind = ''): string => `<path class="${kind}" d="${d}"/>`;
export const dot = (x: number, y: number, r: number, kind = 'f'): string => `<circle class="${kind}" cx="${x}" cy="${y}" r="${r}"/>`;
export const frame = (x: number, y: number, w: number, h: number, lit = -1): string =>
  box(x, y, w, h, 'f', 8) + [0, 1, 2].map((i) => dot(x + 11 + i * 9, y + 10, 2.6, i === lit ? 'c' : 's')).join('');
const screen = (x: number, y: number, w: number, h: number): string =>
  box(x, y, w, h, 'f', 6) + line(`M ${x + w / 2 - 18} ${y + h + 12} h 36 M ${x + w / 2} ${y + h} v 12`);
/** A stand-in for a game: hills and a sun. */
export const game = (x: number, y: number, w: number, h: number, sun = 0.76): string =>
  box(x, y, w, h, 's', 4) + dot(x + w * sun, y + h * 0.3, h * 0.11, 'c')
  + line(`M ${x + 3} ${y + h - 3} L ${x + w * 0.3} ${y + h * 0.45} L ${x + w * 0.48} ${y + h * 0.72} L ${x + w * 0.62} ${y + h * 0.55} L ${x + w - 3} ${y + h - 3} Z`, 'f');
const key = (x: number, y: number, w: number, label: string, kind = 'f'): string =>
  `${box(x, y, w, 34, kind, 6)}<text class="${kind === 'c' ? 'on' : ''}" x="${x + w / 2}" y="${y + 18}">${label}</text>`;
const tiles = [0, 1, 2, 3].map((i) => box(84 + i * 40, 62, 32, 44, i === 0 ? 'c' : 's', 5)).join('');

const DRAWINGS: Record<string, string> = {
  library: frame(66, 18, 188, 130) + box(84, 40, 54, 8, 's', 4) + tiles + line('M 96 78 l 9 6 l -9 6 z', 'on') + [0, 1, 2, 3].map((i) => box(84 + i * 40, 114, 24, 5, 's', 2.5)).join(''),
  launchers: [0, 1, 2].map((i) => box(54 + i * 54, 58, 42, 42, 'f', 10)).join('') + dot(75, 79, 9, 's') + box(120, 70, 18, 18, 's', 4) + line('M 173 88 l 10 -18 l 10 18 z', 's')
    + `<rect class="dash" x="224" y="58" width="42" height="42" rx="10"/>` + line('M 245 70 v 18 M 236 79 h 18', 'accent'),
  drive: frame(48, 34, 112, 84) + box(62, 58, 28, 38, 's', 5) + box(98, 58, 28, 38, 's', 5) + line('M 172 76 h 30 m -8 -7 l 8 7 l -8 7', 'accent') + box(214, 50, 58, 54, 'f', 8) + dot(243, 73, 13, 's') + dot(243, 73, 3, 'c') + line('M 224 95 h 12'),
  window: frame(34, 48, 104, 76, 2) + game(42, 66, 88, 50) + line('M 150 78 h 24 m -7 -6 l 7 6 l -7 6 M 174 96 h -24 m 7 -6 l -7 6 l 7 6', 'accent') + game(186, 30, 104, 98) + line('M 214 140 h 48'),
  displays: screen(34, 74, 70, 46) + line('M 118 92 h 26 m -7 -7 l 7 7 l -7 7', 'accent') + game(160, 28, 128, 88) + line('M 200 130 h 48 M 224 116 v 14'),
  keys: key(46, 42, 62, 'option', 'c') + key(114, 42, 74, 'command') + line('M 77 82 v 14 m -5 -5 l 5 5 l 5 -5 M 151 82 v 14 m -5 -5 l 5 5 l 5 -5', 'accent') + key(46, 102, 62, 'Alt', 'c') + key(114, 102, 74, 'Ctrl') + key(212, 42, 62, 'return') + key(212, 102, 62, 'Enter') + line('M 243 82 v 14 m -5 -5 l 5 5 l 5 -5', 'accent'),
  speed: frame(40, 26, 150, 118) + [0, 1, 2, 3].map((i) => line(`M 58 ${56 + i * 22} h 50`) + line(`M 122 ${56 + i * 22} h 50`) + dot([140, 158, 132, 150][i], 56 + i * 22, 5, i === 1 ? 'a' : 'c')).join('')
    + line('M 212 112 a 36 36 0 1 1 62 0') + line('M 243 94 l 17 -20', 'accent') + dot(243, 94, 4, 'c'),
  background: frame(66, 18, 188, 134) + game(74, 36, 172, 62) + line('M 84 116 h 70 M 84 132 h 46') + box(200, 110, 44, 14, 'c', 5) + line('M 96 58 h 20 m -5 -5 l 5 5 l -5 5 M 96 58 m 5 -5 l -5 5 l 5 5', 'accent'),
  recipe: box(62, 24, 88, 122, 'f', 8) + box(76, 40, 44, 8, 'c', 4) + [0, 1, 2, 3].map((i) => line(`M 77 ${66 + i * 18} l 4 4 l 7 -8 M 96 ${66 + i * 18} h 40`)).join('') + line('M 164 84 h 28 m -8 -7 l 8 7 l -8 7', 'accent') + frame(206, 50, 64, 68) + box(222, 74, 32, 32, 's', 6),
  repair: frame(50, 28, 128, 104) + line('M 98 74 a 18 18 0 1 1 -2 14 M 98 62 v 13 h 13', 'accent') + [0, 1, 2].map((i) => dot(206, 52 + i * 28, 9, i === 0 ? 'c' : 's') + line(`M 226 ${52 + i * 28} h 48`)).join(''),
  privacy: screen(62, 32, 128, 84) + box(108, 68, 36, 28, 'c', 5) + line('M 115 68 v -8 a 11 11 0 0 1 22 0 v 8') + `<path class="dash" d="M 204 74 h 56"/>` + line('M 226 64 l 12 20 M 238 64 l -12 20', 'accent'),
};
export const addDrawings = (more: Record<string, string>): void => void Object.assign(DRAWINGS, more);
