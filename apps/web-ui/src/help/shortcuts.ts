import type { ControllerFamily } from '../bridge/types';
import { familyOfGamepadId } from '../app/padControls';

/** Shortcuts that the Help page names. This app has none that can be changed; one built on it can. */
export interface HelpShortcuts {
  /** As they come, by the name a sentence uses. */
  usual: Record<string, string>;
  /** Each one's name on screen. */
  names: Record<string, string>;
  /** Those that are controller buttons, and of these the ones that are held. */
  chords: readonly string[];
  held: readonly string[];
  /** As they are on this Mac, once it is known. */
  now(): Record<string, string> | undefined;
  family(): ControllerFamily | undefined;
  read(): Promise<void>;
}
let source: HelpShortcuts = {
  usual: {}, names: {}, chords: [], held: [], now: () => undefined, family: () => undefined, read: async () => undefined,
};
export const setHelpShortcuts = (next: HelpShortcuts): void => { source = next; };
export const helpShortcuts = (): HelpShortcuts => source;

/** The controller whose button names are shown. */
export function helpFamily(): ControllerFamily {
  const family = source.family();
  if (family) return family === 'other' ? 'xbox' : family;
  const pad = globalThis.navigator?.getGamepads?.().find((each) => each?.connected);
  return pad ? familyOfGamepadId(pad.id) : 'xbox';
}
