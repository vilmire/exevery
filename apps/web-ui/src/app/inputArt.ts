import type { ControllerControl, ControllerFamily } from '../bridge/types';
import { esc } from './uiKit';

/** The drawn controller, mouse and key caps of the input screens. */

/** Numbers alternate x and y after each path command. */
type Path = (string | number)[];
const PAD_WIDTH = 15;
const d = (path: Path, mirrored = false): string => {
  let x = true;
  return path.map((part) => {
    if (typeof part === 'string') { x = true; return part; }
    const value = x && mirrored ? PAD_WIDTH - part : part;
    x = !x;
    return Number(value.toFixed(3));
  }).join(' ');
};

/** The left half from the top middle to the bottom middle, as cubic curves; the right half is its mirror. */
const OUTLINE = {
  xbox: [[7.5, 2.2], [6.4, 2.2, 5.6, 2.05, 4.9, 1.95], [3.6, 1.8, 2.45, 2.1, 1.95, 3.15], [1.1, 5, 0.35, 7.3, 0.5, 8.9],
    [0.65, 10.4, 1.95, 10.6, 2.85, 9.55], [3.6, 8.65, 4.1, 8.05, 5.1, 8.05], [6, 8.05, 6.8, 8.05, 7.5, 8.05]],
  playstation: [[7.5, 2.1], [6.2, 2.1, 5.2, 2.1, 4.5, 2.12], [3.6, 1.9, 2.2, 1.95, 1.75, 3], [1, 4.8, 0.45, 7.2, 0.5, 8.7],
    [0.55, 10.2, 2, 10.55, 2.75, 9.45], [3.3, 8.6, 3.55, 7.95, 4.5, 7.95], [5.4, 7.95, 6.4, 7.95, 7.5, 7.95]],
};
/** A closed shape from its left half. */
function closed([start, ...curves]: number[][], axis = PAD_WIDTH / 2): string {
  const flip = (x: number): number => Number((2 * axis - x).toFixed(3));
  const back = curves.map(([ax, ay, bx, by], i) => {
    const to = i === 0 ? start : curves[i - 1].slice(4);
    return `C ${flip(bx)} ${by} ${flip(ax)} ${ay} ${flip(to[0])} ${to[1]}`;
  }).reverse();
  return `M ${start.join(' ')} ${curves.map((curve) => `C ${curve.join(' ')}`).join(' ')} ${back.join(' ')} Z`;
}
const TRIGGER: Path = ['M', 2.55, 2.2, 'C', 2.5, 1.2, 2.75, 0.45, 3.35, 0.3, 'C', 3.95, 0.15, 4.5, 0.3, 4.65, 0.75, 'L', 4.8, 2.2, 'Z'];
const BUMPER: Path = ['M', 1.95, 2.95, 'C', 2.2, 1.95, 2.9, 1.35, 3.9, 1.32, 'C', 4.7, 1.3, 5.6, 1.3, 5.75, 1.5, 'L', 5.85, 2.45, 'L', 3.2, 2.6, 'Z'];
const GRIP: Path = ['M', 0, 5.6, 'C', 1.9, 6.2, 2.8, 8.2, 3.3, 10.4, 'L', 0, 11, 'Z'];

type Point = readonly [number, number];
const places = (ps: boolean): Record<'left' | 'right' | 'dpad' | 'face', Point> => ps
  ? { left: [5.35, 6.45], right: [9.65, 6.45], dpad: [3.2, 4.35], face: [11.8, 4.35] }
  : { left: [3.75, 4.35], right: [9.45, 6.4], dpad: [5.55, 6.4], face: [11.25, 4.35] };

/** The middle of a control on the drawing. */
export function controlPlace(control: ControllerControl, family: ControllerFamily): Point {
  const ps = family === 'playstation';
  const { left, right, dpad, face } = places(ps);
  const by = ([x, y]: Point, dx: number, dy: number): Point => [x + dx, y + dy];
  return {
    a: by(face, 0, 1), b: by(face, 1, 0), x: by(face, -1, 0), y: by(face, 0, -1),
    up: by(dpad, 0, -0.7), down: by(dpad, 0, 0.7), left: by(dpad, -0.7, 0), right: by(dpad, 0.7, 0),
    ls: left, rs: right, lt: [3.72, 0.86] as Point, rt: [PAD_WIDTH - 3.72, 0.86] as Point,
    lb: [4.35, 1.7] as Point, rb: [PAD_WIDTH - 4.35, 1.7] as Point,
    back: ps ? [4.9, 2.85] as Point : [6.45, 4.3] as Point, start: ps ? [10.1, 2.85] as Point : [8.55, 4.3] as Point,
    guide: ps ? [7.5, 6.35] as Point : [7.5, 3.05] as Point,
  }[control];
}

const circle = ([x, y]: Point, r: number, attributes: string): string => `<circle cx="${x}" cy="${y}" r="${r}" ${attributes}/>`;
const text = ([x, y]: Point, size: number, label: string, attributes = ''): string =>
  `<text class="ia-ink" x="${x}" y="${y}" font-size="${size}" aria-hidden="true" ${attributes}>${esc(label)}</text>`;
const GRADIENTS: Record<string, [string, string]> = {
  body: ['#3e4553', '#171a21'], trigger: ['#4a5160', '#1c2028'], bumper: ['#596173', '#262b35'], rim: ['#0a0c10', '#2a2f3a'],
  well: ['#050608', '#101218'], dwell: ['#12151b', '#2b303b'], touch: ['#2c323d', '#1b1f27'], guide: ['#4b5363', '#242932'],
  dpad: ['#4a5160', '#1a1d25'], cap: ['#5b6375', '#20242d'], dish: ['#1d2129', '#434a59'], face: ['#3a404d', '#0e1015'],
  small: ['#363c48', '#12151b'], thumb: ['#7a8398', '#3a404d'], shell: ['#4a5160', '#171a21'], click: ['#5b6375', '#3a404d'],
  slot: ['#07080b', '#1b1f27'], roll: ['#8a93a6', '#3a404d'],
};
/** Gradients by name. `id` keeps two drawings on one page apart. */
const gradients = (id: string, names: string): string => names.split(' ').map((name) =>
  `<linearGradient id="${id}-${name}" x1="0" y1="0" x2="0" y2="1"><stop stop-color="${GRADIENTS[name][0]}"/><stop offset="1" stop-color="${GRADIENTS[name][1]}"/></linearGradient>`).join('');

/** The plus of the directional pad: round outer corners, sharp inner ones. */
function cross([cx, cy]: Point): string {
  const h = 0.36;
  const r = 0.14;
  const at = (x: number, y: number): string => `${(cx + x).toFixed(3)} ${(cy + y).toFixed(3)}`;
  return `M ${at(-h + r, -1)} L ${at(h - r, -1)} Q ${at(h, -1)} ${at(h, -1 + r)} L ${at(h, -h)} L ${at(1 - r, -h)} Q ${at(1, -h)} ${at(1, -h + r)}
    L ${at(1, h - r)} Q ${at(1, h)} ${at(1 - r, h)} L ${at(h, h)} L ${at(h, 1 - r)} Q ${at(h, 1)} ${at(h - r, 1)} L ${at(-h + r, 1)} Q ${at(-h, 1)} ${at(-h, 1 - r)}
    L ${at(-h, h)} L ${at(-1 + r, h)} Q ${at(-1, h)} ${at(-1, h - r)} L ${at(-1, -h + r)} Q ${at(-1, -h)} ${at(-1 + r, -h)} L ${at(-h, -h)} L ${at(-h, -1 + r)} Q ${at(-h, -1)} ${at(-h + r, -1)} Z`;
}

const XBOX_COLOURS: Partial<Record<ControllerControl, string>> = { a: '#6fd25a', b: '#f2574b', x: '#4fa3ff', y: '#ffc83d' };
const SIGN_COLOURS: Partial<Record<ControllerControl, string>> = { a: '#8db4ff', b: '#ff7a85', x: '#f0a3d8', y: '#5fe0b7' };

function faceSign(control: ControllerControl, [x, y]: Point): string {
  const r = 0.25;
  const line = `class="ia-line" stroke="${SIGN_COLOURS[control]}" stroke-width=".085"`;
  if (control === 'a') return `<path ${line} d="M ${x - r} ${y - r} L ${x + r} ${y + r} M ${x + r} ${y - r} L ${x - r} ${y + r}"/>`;
  if (control === 'b') return circle([x, y], r * 1.1, line);
  if (control === 'x') return `<rect ${line} x="${x - r}" y="${y - r}" width="${2 * r}" height="${2 * r}"/>`;
  return `<path ${line} d="M ${x} ${y - r * 1.2} L ${x + r * 1.15} ${y + r * 0.8} L ${x - r * 1.15} ${y + r * 0.8} Z"/>`;
}

export interface PadArt {
  /** Unique on the page. */
  id: string;
  family: ControllerFamily;
  /** What is printed on a control. */
  label(control: ControllerControl): string;
  /** Wraps one control's shapes in what makes it a button. */
  wrap(control: ControllerControl, shapes: string): string;
  /** Drawn on the body, under the controls. */
  under?: string;
  /** Drawn over one stick, whose middle is given. */
  onStick?(side: 'left' | 'right', at: Point): string;
}

/** A controller seen from the front, as SVG content in a space of 15 × 10.6. The part of a
 * control with class `ia-skin` is what lights up. */
export function padArt({ id, family, label, wrap, under = '', onStick }: PadArt): string {
  const ps = family === 'playstation';
  const at = places(ps);
  const place = (control: ControllerControl): Point => controlPlace(control, family);
  const fill = (name: string): string => `fill="url(#${id}-${name})"`;
  const edge = (alpha: number, width: number): string => `stroke="#fff" stroke-opacity="${alpha}" stroke-width="${width}"`;

  const shoulder = (control: 'lt' | 'rt' | 'lb' | 'rb'): string => {
    const trigger = control.endsWith('t');
    return wrap(control, `<path class="ia-skin" d="${d(trigger ? TRIGGER : BUMPER, control.startsWith('r'))}" ${fill(trigger ? 'trigger' : 'bumper')} ${edge(0.38, 0.07)}/>
      ${text([place(control)[0], place(control)[1] - (trigger ? 0 : 0.07)], trigger ? 0.62 : 0.5, label(control))}`);
  };
  const face = (control: 'a' | 'b' | 'x' | 'y'): string => {
    const c = place(control);
    return wrap(control, circle(c, 0.57, `class="ia-skin" ${fill('face')} ${edge(0.24, 0.05)}`)
      + (ps ? faceSign(control, c) : text(c, 0.78, label(control), `style="--ink:${family === 'nintendo' ? '#fff' : XBOX_COLOURS[control]}"`)));
  };
  const middle = (control: 'back' | 'start'): string => {
    const [x, y] = place(control);
    if (ps) return wrap(control, `<rect x="${x - 0.36}" y="${y - 0.45}" width=".72" height=".9" fill="transparent"/><rect class="ia-skin" x="${x - 0.14}" y="${y - 0.32}" width=".28" height=".64" rx=".14" ${fill('small')} ${edge(0.3, 0.04)}/>`);
    const line = 'class="ia-line" stroke="#fff" stroke-opacity=".85" stroke-width=".045"';
    const sign = family === 'nintendo' ? text([x, y], 0.5, label(control))
      : control === 'start' ? `<path ${line} d="${[-0.1, 0, 0.1].map((dy) => `M ${x - 0.14} ${y + dy} h .28`).join(' ')}"/>`
        : `<path ${line} d="M ${x - 0.15} ${y - 0.13} h .2 v .17 h -.2 Z M ${x - 0.05} ${y - 0.04} h .2 v .17 h -.2 Z"/>`;
    return wrap(control, circle([x, y], 0.33, `class="ia-skin" ${fill('small')} ${edge(0.24, 0.04)}`) + sign);
  };
  const guide = (): string => {
    const [x, y] = place('guide');
    // Exevery's own mark: two squares.
    return wrap('guide', circle([x, y], 0.5, ps ? 'class="ia-skin" fill="transparent"' : `class="ia-skin" ${fill('guide')} ${edge(0.25, 0.04)}`)
      + `<path class="ia-ink" style="--ink:#f4ecdd" fill-rule="evenodd" d="M ${x - 0.16} ${y - 0.12} h .18 q .09 0 .09 .09 v .18 q 0 .09 -.09 .09 h -.18 q -.09 0 -.09 -.09 v -.18 q 0 -.09 .09 -.09 Z M ${x - 0.1} ${y - 0.26} h .35 v .35 h -.35 Z"/>`);
  };
  const [cx, cy] = at.dpad;
  const arm = (control: 'up' | 'down' | 'left' | 'right', dx: number, dy: number): string => {
    const tip = [cx + dx * 0.8, cy + dy * 0.8];
    const box = `x="${dx === 0 ? cx - 0.36 : dx > 0 ? cx + 0.34 : cx - 1}" y="${dy === 0 ? cy - 0.36 : dy > 0 ? cy + 0.34 : cy - 1}" width="${dx ? 0.66 : 0.72}" height="${dy ? 0.66 : 0.72}"`;
    return wrap(control, `<rect class="ia-skin" ${box} rx=".12" fill="transparent"/>
      <path class="ia-ink" fill-opacity=".7" d="M ${tip[0]} ${tip[1]} L ${tip[0] - dx * 0.2 + dy * 0.15} ${tip[1] - dy * 0.2 + dx * 0.15} L ${tip[0] - dx * 0.2 - dy * 0.15} ${tip[1] - dy * 0.2 - dx * 0.15} Z"/>`);
  };
  const stick = (control: 'ls' | 'rs'): string => {
    const side = control === 'ls' ? 'left' : 'right';
    const c = at[side];
    const reach = [1.25 * Math.cos(0.75), 1.25 * Math.sin(0.75)].map((value) => value.toFixed(3));
    return wrap(control, `${circle(c, 1.16, `${fill('well')}`)}
      <g transform="translate(${c[0]} ${c[1]})"><path class="ia-push" data-ia-push="${side}" d="M ${reach[0]} -${reach[1]} A 1.25 1.25 0 0 1 ${reach[0]} ${reach[1]}"/></g>
      <g class="ia-stick" data-cp-stick="${side}">${circle(c, 0.86, `class="ia-shade" ${fill('cap')} ${edge(0.3, 0.05)}`)}
        ${circle(c, 0.62, `class="ia-skin" ${fill('dish')} stroke="#000" stroke-opacity=".5" stroke-width=".04"`)}</g>
      ${onStick?.(side, c) ?? ''}`);
  };
  const outline = closed(OUTLINE[ps ? 'playstation' : 'xbox']);
  return `<defs>${gradients(id, 'body trigger bumper rim well dwell touch guide dpad cap dish face small')}
      <radialGradient id="${id}-light" gradientUnits="userSpaceOnUse" cx="7.5" cy="2.6" r="5.4"><stop stop-color="#fff" stop-opacity=".13"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></radialGradient>
      <clipPath id="${id}-clip"><path d="${outline}"/></clipPath></defs>
    ${shoulder('lt')}${shoulder('rt')}${shoulder('lb')}${shoulder('rb')}
    <g class="ia-body"><path class="ia-shade" d="${outline}" ${fill('body')}/>
      <g clip-path="url(#${id}-clip)"><path d="${outline}" fill="url(#${id}-light)"/>
        ${[false, true].map((flip) => `<path d="${d(GRIP, flip)}" fill="#0d0f14" fill-opacity=".45" ${edge(0.06, 0.05)}/>`).join('')}
        <path d="${outline}" fill="none" ${edge(0.34, 0.16)}/></g>
      <path d="${outline}" fill="none" stroke="#07080b" stroke-opacity=".9" stroke-width=".06"/>
      ${[at.left, at.right].map((c) => circle(c, 1.34, `${fill('rim')} ${edge(0.12, 0.05)}`)).join('')}
      ${circle(at.dpad, 1.22, `${fill('dwell')} ${edge(0.09, 0.05)}`)}
      ${ps ? `<rect x="5.35" y="2.45" width="4.3" height="2.35" rx=".35" ${fill('touch')} ${edge(0.16, 0.05)}/>` : ''}
      <path d="${cross(at.dpad)}" ${fill('dpad')} ${edge(0.28, 0.05)}/></g>${under}
    ${stick('ls')}${stick('rs')}${arm('up', 0, -1)}${arm('left', -1, 0)}${arm('right', 1, 0)}${arm('down', 0, 1)}
    ${middle('back')}${guide()}${middle('start')}${face('y')}${face('x')}${face('b')}${face('a')}`;
}

/** The parts of the drawn mouse, by the key code they send. */
export type MousePart = 'KC_BTN1' | 'KC_BTN2' | 'KC_BTN3' | 'KC_BTN4' | 'KC_BTN5' | 'KC_WH_U' | 'KC_WH_D';

/** A mouse from above in a space of 3.92 × 6.15, its middle at x = 0. A part's label stands beside it at the end of a line. */
export function mouseArt(id: string, wrap: (part: MousePart, shapes: string) => string, label: (part: MousePart) => string): string {
  const fill = (name: string): string => `fill="url(#${id}-${name})"`;
  const edge = (alpha: number, width: number): string => `stroke="#fff" stroke-opacity="${alpha}" stroke-width="${width}"`;
  const shell = closed([[0, 0.3], [1.25, 0.3, 1.78, 0.95, 1.86, 2.2], [1.92, 2.9, 1.96, 3.4, 1.96, 3.95], [1.96, 5.45, 1.15, 6.15, 0, 6.15]], 0);
  const beside = (part: MousePart, from: Point, to: Point): string => {
    const right = to[0] > 0;
    return `<path class="ia-lead" d="M ${from.join(' ')} L ${to.join(' ')}"/>
      <text class="ia-name${right ? '' : ' is-end'}" font-size=".42" x="${to[0] + (right ? 0.15 : -0.15)}" y="${to[1]}">${esc(label(part))}</text>`;
  };
  const button = (part: 'KC_BTN1' | 'KC_BTN2'): string => {
    const right = part === 'KC_BTN2';
    return wrap(part, `<rect class="ia-skin" clip-path="url(#${id}-form)" x="${right ? 0.05 : -2}" y=".2" width="1.95" height="2.53" ${fill('click')} stroke="#07080b" stroke-opacity=".75" stroke-width=".05"/>
      ${beside(part, [right ? 1.5 : -1.5, 1.3], [right ? 2.5 : -2.5, right ? 1.9 : 1.3])}`);
  };
  const thumb = (part: 'KC_BTN4' | 'KC_BTN5', y: number): string => wrap(part, `
    <rect class="ia-skin" x="-2.16" y="${y}" width=".52" height=".88" rx=".2" ${fill('thumb')} ${edge(0.3, 0.04)}/>${beside(part, [-2.16, y + 0.44], [-2.5, y + 0.44])}`);
  const roll = (part: 'KC_WH_U' | 'KC_WH_D', y: number, side: number): string => wrap(part, `
    <rect class="ia-skin" x="-.34" y="${y - 0.33}" width=".68" height=".66" rx=".3" fill="transparent"/>
    <path class="ia-line" stroke="#fff" stroke-opacity=".6" stroke-width=".08" stroke-linecap="round" stroke-linejoin="round" d="M -.15 ${y - side * 0.08} L 0 ${y + side * 0.1} L .15 ${y - side * 0.08}"/>
    ${beside(part, [0.34, y], side < 0 ? [2.5, 0.5] : [2.5, 3.3])}`);
  return `<defs>${gradients(id, 'shell click thumb slot roll')}<clipPath id="${id}-form"><path d="${shell}"/></clipPath></defs>
    ${thumb('KC_BTN5', 2.9)}${thumb('KC_BTN4', 3.9)}
    <path class="ia-shade" d="${shell}" ${fill('shell')}/>
    ${button('KC_BTN1')}${button('KC_BTN2')}
    <path d="${shell}" fill="none" ${edge(0.34, 0.06)} pointer-events="none"/>
    <rect x="-.36" y=".45" width=".72" height="2.25" rx=".36" ${fill('slot')} ${edge(0.14, 0.04)}/>
    ${roll('KC_WH_U', 0.8, -1)}
    ${wrap('KC_BTN3', `<rect class="ia-skin" x="-.22" y="1.13" width=".44" height=".9" rx=".2" ${fill('roll')}/>
      <path d="M -.17 1.3 h .34 M -.17 1.5 h .34 M -.17 1.7 h .34 M -.17 1.9 h .34" stroke="#000" stroke-opacity=".45" stroke-width=".05" pointer-events="none"/>
      ${beside('KC_BTN3', [0.22, 1.58], [2.5, 1.2])}`)}
    ${roll('KC_WH_D', 2.35, 1)}`;
}

/** The place of a key cap on its plate, in key widths. */
export const capBox = (x: number, y: number, w = 1, h = 1): string => `--x:${x};--y:${y};--w:${w};--h:${h}`;

/** Rows of keys as places: each key after the one before it, `{ gap }` leaving room. */
export function placeRows<K extends { w?: number }>(rows: readonly (K | { gap: number })[][]): { key: K; x: number; y: number }[] {
  return rows.flatMap((row, y) => {
    let x = 0;
    return row.flatMap((key) => {
      if ('gap' in key) { x += key.gap; return []; }
      const placed = { key, x: Number(x.toFixed(3)), y };
      x += key.w ?? 1;
      return [placed];
    });
  });
}

/** Arrow keys move between the buttons of a picture by where they are. A `[data-roving]`
 * picture is one stop in the Tab order. */
export function attachPictureKeys(root: ParentNode): void {
  root.querySelectorAll<HTMLElement>('[data-picture]').forEach((picture) => {
    const buttons = [...picture.querySelectorAll<HTMLElement | SVGGElement>('button, [role="button"]')];
    const rove = (to: Element | undefined): void => {
      if (picture.hasAttribute('data-roving') && to) buttons.forEach((button) => button.setAttribute('tabindex', button === to ? '0' : '-1'));
    };
    rove(buttons.find((button) => button.matches('.is-selected, .is-on')) ?? buttons[0]);
    picture.addEventListener('focusin', (event) => {
      if (buttons.includes(event.target as HTMLElement)) rove(event.target as Element);
    });
    picture.addEventListener('keydown', (event) => {
      const turn = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[event.key];
      const from = buttons.find((button) => button === event.target);
      if (!turn || !from) return;
      event.preventDefault();
      const middle = (element: Element): Point => {
        const box = (element.querySelector('.ia-skin') ?? element).getBoundingClientRect();
        return [box.x + box.width / 2, box.y + box.height / 2];
      };
      const [x, y] = middle(from);
      let best: [number, HTMLElement | SVGGElement] | undefined;
      for (const button of buttons) {
        if (button === from || button.matches(':disabled')) continue;
        const [bx, by] = middle(button);
        const along = (bx - x) * turn[0] + (by - y) * turn[1];
        const aside = Math.abs((bx - x) * turn[1]) + Math.abs((by - y) * turn[0]);
        if (along > 4 && (!best || along + 2 * aside < best[0])) best = [along + 2 * aside, button];
      }
      best?.[1].focus();
    });
  });
}

/** Enter and Space press an SVG button as they do an HTML one. */
export function onPress(element: HTMLElement | SVGElement, run: (byKeyboard: boolean) => void): void {
  element.addEventListener('click', (event) => run((event as MouseEvent).detail === 0));
  if (element.tagName.toLowerCase() === 'g') {
    element.addEventListener('keydown', (event) => {
      const { key } = event as KeyboardEvent;
      if (key !== 'Enter' && key !== ' ') return;
      event.preventDefault();
      run(true);
    });
  }
}
