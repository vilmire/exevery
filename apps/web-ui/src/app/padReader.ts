import { familyOfGamepadId, pressedControls } from './padControls';
import type { ControllerControl, ControllerFamily } from '../bridge/types';

export type PadAction = 'up' | 'down' | 'left' | 'right' | 'confirm' | 'back' | 'menu' | 'stop' | 'settings' | 'previous' | 'next' | 'display';

const STICK_PRESS = 0.55;
const STICK_RELEASE = 0.35;
export const REPEAT_DELAY_MS = 380;
export const REPEAT_EVERY_MS = 110;
const DIRECTIONS = ['up', 'down', 'left', 'right'] as const;
type Direction = (typeof DIRECTIONS)[number];

/**
 * The button each family uses to confirm and to go back. Buttons are named by
 * place, and Nintendo confirms on the right, where its A is.
 */
export function confirmControl(family: ControllerFamily): ControllerControl {
  return family === 'nintendo' ? 'b' : 'a';
}
export function backControl(family: ControllerFamily): ControllerControl {
  return family === 'nintendo' ? 'a' : 'b';
}

type Pad = Pick<Gamepad, 'buttons' | 'axes' | 'id' | 'index' | 'mapping' | 'connected'>;

/**
 * Turns controller state into actions: one per press, repeated while a
 * direction is held. A button already down when the page starts listening (the
 * press that closed a game, or the game's own play) does nothing until every
 * control was let go once. A browser shows a controller only from its first press
 * on, so a controller that turns up later with one button down was just pressed.
 */
export class PadReader {
  private armed = new Set<number>();
  /** Controllers seen before, and whether the page has already been listening without one. */
  private known = new Set<number>();
  private listening = false;
  private held = new Map<number, Set<ControllerControl>>();
  private repeat?: { pad: number; direction: Direction; at: number };
  /** Of the controller used last. */
  family?: ControllerFamily;

  /** Call when the page is not the one being played: nothing pressed now may act later. */
  release(): void {
    this.armed.clear();
    this.held.clear();
    this.repeat = undefined;
    this.listening = false;
  }

  read(pads: readonly (Pad | null)[], now: number): PadAction[] {
    const actions: PadAction[] = [];
    const seen = new Set<number>();
    for (const pad of pads) {
      if (!pad?.connected || pad.mapping !== 'standard') continue;
      seen.add(pad.index);
      const before = this.held.get(pad.index) ?? new Set<ControllerControl>();
      const down = this.controls(pad, before);
      this.held.set(pad.index, down);
      if (!this.armed.has(pad.index)) {
        const first = !this.known.has(pad.index) && this.listening;
        this.known.add(pad.index);
        const [only] = down;
        // Not what is left of the chord that opened this screen.
        const pressed = first && down.size === 1 && !['lb', 'rb', 'start'].includes(only);
        if (down.size === 0 || pressed) this.armed.add(pad.index);
        if (!pressed) continue;
        before.clear();
      }
      const family = familyOfGamepadId(pad.id);
      for (const control of down) {
        if (before.has(control)) continue;
        this.family = family;
        const action = this.action(control, family, down);
        if (action) actions.push(action);
        if ((DIRECTIONS as readonly string[]).includes(control)) {
          this.repeat = { pad: pad.index, direction: control as Direction, at: now + REPEAT_DELAY_MS };
        }
      }
      if (this.repeat?.pad === pad.index) {
        if (!down.has(this.repeat.direction)) this.repeat = undefined;
        else if (now >= this.repeat.at) {
          this.repeat.at = now + REPEAT_EVERY_MS;
          actions.push(this.repeat.direction);
        }
      }
    }
    for (const index of [...this.held.keys()]) {
      if (seen.has(index)) continue;
      this.held.delete(index);
      this.armed.delete(index);
      if (this.repeat?.pad === index) this.repeat = undefined;
    }
    this.listening = true;
    return actions;
  }

  /** The buttons down, with the left stick read as the directional pad. */
  private controls(pad: Pad, before: Set<ControllerControl>): Set<ControllerControl> {
    const down = new Set<ControllerControl>(pressedControls(pad));
    const [x = 0, y = 0] = pad.axes;
    const past = (value: number, direction: Direction): boolean => value > (before.has(direction) ? STICK_RELEASE : STICK_PRESS);
    // The stronger axis only, so a diagonal does not move twice.
    if (Math.abs(x) >= Math.abs(y)) {
      if (past(x, 'right')) down.add('right');
      if (past(-x, 'left')) down.add('left');
    } else {
      if (past(y, 'down')) down.add('down');
      if (past(-y, 'up')) down.add('up');
    }
    return down;
  }

  private action(control: ControllerControl, family: ControllerFamily, down: Set<ControllerControl>): PadAction | undefined {
    if (control === confirmControl(family)) return 'confirm';
    if (control === backControl(family)) return 'back';
    switch (control) {
      case 'up': case 'down': case 'left': case 'right': return control;
      case 'x': return 'stop';
      case 'y': return 'settings';
      case 'back': return down.size === 1 ? 'display' : undefined;
      case 'lb': return 'previous';
      case 'rb': return 'next';
      // With both shoulder buttons it opens the shell's controller panel.
      case 'start': return down.has('lb') && down.has('rb') ? undefined : 'menu';
      default: return undefined;
    }
  }
}

/** Keyboard keys, by place where the letter does not matter; undefined leaves the key to the page. */
export function keyAction(event: Pick<KeyboardEvent, 'key' | 'code' | 'metaKey' | 'ctrlKey' | 'altKey' | 'isComposing'>): PadAction | undefined {
  if (event.metaKey || event.ctrlKey || event.altKey || event.isComposing) return undefined;
  switch (event.key) {
    case 'ArrowUp': return 'up';
    case 'ArrowDown': return 'down';
    case 'ArrowLeft': return 'left';
    case 'ArrowRight': return 'right';
    case 'Enter': case ' ': return 'confirm';
    case 'Escape': return 'back';
    case 'PageUp': return 'previous';
    case 'PageDown': return 'next';
  }
  return event.code === 'KeyX' ? 'stop' : event.code === 'KeyY' ? 'settings' : undefined;
}
