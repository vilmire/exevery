import type { ControllerControl, ControllerFamily } from '../bridge/types';
import { trText } from '../i18n';

/** The browser's "standard" gamepad order. Like the runtime's, it is by place: 0 is the bottom button. */
export const STANDARD_GAMEPAD: readonly ControllerControl[] = [
  'a', 'b', 'x', 'y', 'lb', 'rb', 'lt', 'rt', 'back', 'start', 'ls', 'rs', 'up', 'down', 'left', 'right', 'guide',
];

/** A trigger is pressed from the same travel as in the runtime (30 %). */
export function pressedControls(pad: Pick<Gamepad, 'buttons'>): ControllerControl[] {
  return STANDARD_GAMEPAD.filter((control, index) => {
    const button = pad.buttons[index];
    return button && (control === 'lt' || control === 'rt' ? button.value >= 0.3 : button.pressed);
  });
}

export function familyOfGamepadId(id: string): ControllerFamily {
  if (/dualsense|dualshock|playstation|054c/i.test(id)) return 'playstation';
  if (/nintendo|switch|joy-con|057e/i.test(id)) return 'nintendo';
  return 'xbox';
}

const XBOX_LABELS: Record<ControllerControl, string> = {
  a: 'A', b: 'B', x: 'X', y: 'Y', lb: 'LB', rb: 'RB', lt: 'LT', rt: 'RT', ls: 'LS', rs: 'RS',
  back: 'View', start: 'Menu', guide: 'Xbox', up: 'D-pad up', down: 'D-pad down', left: 'D-pad left', right: 'D-pad right',
};
const FAMILY_LABELS: Partial<Record<ControllerFamily, Partial<Record<ControllerControl, string>>>> = {
  playstation: {
    a: '✕', b: '○', x: '□', y: '△', lb: 'L1', rb: 'R1', lt: 'L2', rt: 'R2', ls: 'L3', rs: 'R3',
    back: 'Create', start: 'Options', guide: 'PS',
  },
  nintendo: { a: 'B', b: 'A', x: 'Y', y: 'X', lb: 'L', rb: 'R', lt: 'ZL', rt: 'ZR', back: '−', start: '+', guide: 'Home' },
};
export function controlLabel(control: ControllerControl, family: ControllerFamily = 'xbox'): string {
  const label = FAMILY_LABELS[family]?.[control] ?? XBOX_LABELS[control];
  return label.startsWith('D-pad') ? trText(label) : label;
}
/** Buttons that belong together, by their names on the controller. */
export function chordLabel(chord: string, family: ControllerFamily): string {
  if (!chord) return trText('Off');
  return chord.split('+').map((button) => controlLabel(button as ControllerControl, family === 'other' ? 'xbox' : family)).join(' + ');
}
