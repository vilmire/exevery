import type { ConnectedController, ContainerConfig, ControllerControl, ControllerFamily } from '../bridge/types';
import { trText } from '../i18n';
import { helpLink } from './helpLink';
import { padArt } from './inputArt';
import { controlLabel, familyOfGamepadId, pressedControls } from './padControls';
import type { SettingsPanel } from './parts';
import { esc } from './uiKit';

/** The controller settings of an environment: the connected controller, drawn
 * with what is pressed on it, and how controllers appear to Windows programs. */

/** What the drawing knows of the controller. */
export interface PadView {
  controllers?: ConnectedController[];
  /** From the last controller a button was pressed on. */
  family: ControllerFamily;
}

/** What the mouse preset does (`launcher_mouse_layout` in the core), in the controller's own names. */
const launcherMouseHelp = (family: ControllerFamily): string =>
  trText('Left stick: pointer. Right stick: scroll. {a}: click. {x}: right-click. {b}: Esc. {y}: Enter.')
    .replace(/\{([abxy])\}/g, (_, control: ControllerControl) => controlLabel(control, family));

function drawing(family: ControllerFamily): string {
  return `<div class="cp-stage"><svg class="cp-pad" viewBox="-.2 -.2 15.4 11" data-testid="controller-drawing" translate="no">
    ${padArt({
      id: 'cp-from', family, label: (control) => controlLabel(control, family),
      wrap: (control, shapes) => {
        const name = esc(controlLabel(control, family));
        return `<g class="cp-control" data-cp-control="${control}" role="img" aria-label="${name}"><title>${name}</title>${shapes}</g>`;
      },
    })}
  </svg></div>`;
}

/** How PlayStation and Nintendo controllers appear; the same choice wherever controllers are set up. */
export function identityChoice(config: ContainerConfig, note: string): string {
  const identity = config.controller_identity ?? 'xbox';
  return `<h3 class="section-label">${esc(trText('PlayStation and Nintendo controllers'))}</h3>
    <select class="detail-inline-select cp-identity" data-cp-identity data-testid="controller-identity" aria-label="${esc(trText('PlayStation and Nintendo controllers'))}">
      <option value="xbox"${identity === 'xbox' ? ' selected' : ''}>${esc(trText('Appear as an Xbox controller (works in most games)'))}</option>
      <option value="native"${identity === 'native' ? ' selected' : ''}>${esc(trText('Appear as they are (for games that support them directly)'))}</option>
    </select>
    <p class="environment-settings-hint">${esc(trText(note))}</p>`;
}
export const mappingNotice = (config: ContainerConfig, note: string): string => config.map_controllers !== false ? ''
  : `<div class="cp-notice" data-testid="controller-mapping-off"><span>${esc(trText(note))}</span>
      <button type="button" class="btn-sm" data-cp-map-on>${esc(trText('Present them as Xbox controllers'))}</button></div>`;
export function launcherMouseChoice(config: ContainerConfig, help: string, topic: string): string {
  return `<div class="cp-launcher">
    <label class="container-toggle-label cp-check"><input type="checkbox" role="switch" data-cp-launcher-mouse data-testid="controller-launcher-mouse"${config.launcher_controller_mouse ? ' checked' : ''}><span>${esc(trText('Use the controller as a mouse in the launcher'))}</span></label>
    <p class="environment-settings-hint">${esc(help)} ${esc(trText('Games started from the launcher keep the controller.'))} ${helpLink(topic)}</p>
  </div>`;
}

/** What identityChoice, mappingNotice and launcherMouseChoice save. */
type Save = (patch: { controller_identity?: 'xbox' | 'native'; map_controllers?: boolean; launcher_controller_mouse?: boolean }, message: string) => Promise<void>;
export function attachChoices(controls: HTMLElement, save: Save): void {
  controls.querySelector<HTMLSelectElement>('[data-cp-identity]')?.addEventListener('change', (event) =>
    void save({ controller_identity: (event.currentTarget as HTMLSelectElement).value as 'xbox' | 'native' }, 'Controller appearance saved'));
  controls.querySelector<HTMLInputElement>('[data-cp-launcher-mouse]')?.addEventListener('change', (event) =>
    void save({ launcher_controller_mouse: (event.currentTarget as HTMLInputElement).checked }, 'Controller settings saved'));
  controls.querySelector('[data-cp-map-on]')?.addEventListener('click', () => void save({ map_controllers: true }, 'Controller appearance saved'));
}

export const controllerPanel: SettingsPanel = (host) => {
  const view: PadView = { family: 'xbox' };
  const { controls } = host;
  return {
    draw: () => {
      controls.innerHTML = `
        <div class="cp-device" role="status" data-cp-device data-testid="controller-device"></div>
        ${mappingNotice(host.config(), 'Controllers are not presented as Xbox controllers in this environment.')}
        ${host.list ? '' : drawing(view.family)}
        ${host.launcher ? launcherMouseChoice(host.config(), launcherMouseHelp(view.family), 'controller') : ''}
        ${identityChoice(host.config(), 'This applies the next time the Windows environment starts.')}`;
      attachChoices(controls, host.save);
    },
    watch: (repaint) => watchController(controls, view, host.state.bridge.getControllers?.bind(host.state.bridge), repaint),
  };
};

/** The controller in use: one with a button down, or else the last connected. */
export function activeGamepad(): Gamepad | undefined {
  const pads = [...(navigator.getGamepads?.() ?? [])].filter((pad): pad is Gamepad => !!pad?.connected && pad.mapping === 'standard');
  return pads.find((pad) => pad.buttons.some((button) => button.pressed)) ?? pads.at(-1);
}

function deviceText(view: PadView, live: Gamepad | undefined): string {
  const listed = view.controllers ?? [];
  if (!listed.length && !live) {
    return view.controllers ? trText("No controller connected. Connect one by USB or in the Mac's Bluetooth settings.") : '';
  }
  const names = listed.length
    ? listed.map(({ name, battery_percent, charging }) =>
      battery_percent === undefined ? name : `${name} · ${trText(charging ? 'Charging' : 'Battery')} ${battery_percent}%`)
    : [live!.id.replace(/\s*\(.*\)$/, '')];
  return live ? names.join(', ') : `${names.join(', ')} — ${trText('Press any button to see it here.')}`;
}

/** How far a stick is pushed, inside its round well. */
function stickPush(pad: Gamepad | undefined, axis: number): [number, number] {
  const x = pad?.axes[axis] ?? 0;
  const y = pad?.axes[axis + 1] ?? 0;
  const far = Math.max(1, Math.hypot(x, y));
  return [x / far, y / far];
}

/** Shows the controller's state on the drawing until the returned function is
 * called. `pressed` hears of each button that goes down, and answers whether
 * it changed what is drawn. */
export function watchController(
  controls: HTMLElement, view: PadView, list: (() => Promise<{ controllers: ConnectedController[] }>) | undefined, repaint: () => void,
  pressedNow?: (control: ControllerControl) => boolean, drawn?: (control: ControllerControl) => void, elsewhere?: () => boolean,
): () => void {
  let frame = 0;
  let before = new Set<ControllerControl>();
  let stopped = false;
  const refresh = async (): Promise<void> => {
    try {
      view.controllers = (await list?.())?.controllers ?? [];
    } catch {
      view.controllers ??= [];
    }
  };
  const tick = (): void => {
    if (stopped) return;
    const pad = elsewhere?.() ? undefined : activeGamepad();
    const pressed = new Set(pad ? pressedControls(pad) : []);
    const fresh = [...pressed].find((control) => !before.has(control));
    before = pressed;
    const family = pad ? view.controllers?.length === 1 && view.controllers[0].family !== 'other'
      ? view.controllers[0].family : familyOfGamepadId(pad.id) : view.family;
    // A menu or slider in use is not taken away by a press.
    const busy = document.activeElement?.matches('select, input') && controls.contains(document.activeElement);
    const changes = !!fresh && !busy && !!pressedNow?.(fresh);
    if (changes || family !== view.family) {
      view.family = family;
      repaint();
      if (changes) drawn?.(fresh);
    }
    controls.querySelectorAll<SVGGElement>('[data-cp-control]').forEach((group) =>
      group.classList.toggle('is-pressed', pressed.has(group.dataset.cpControl as ControllerControl)));
    controls.querySelectorAll<SVGCircleElement>('[data-cp-stick]').forEach((dot) => {
      const axis = dot.dataset.cpStick === 'left' ? 0 : 2;
      const [x, y] = stickPush(pad, axis);
      const travel = Number(dot.dataset.cpTravel ?? 0.42);
      dot.style.transform = `translate(${x * travel}px, ${y * travel}px)`;
    });
    controls.querySelectorAll<SVGPathElement>('[data-ia-push]').forEach((rim) => {
      const [x, y] = stickPush(pad, rim.dataset.iaPush === 'left' ? 0 : 2);
      const push = Math.hypot(x, y);
      rim.style.opacity = push > 0.08 ? String(0.35 + 0.65 * push) : '0';
      rim.style.transform = `rotate(${Math.atan2(y, x)}rad)`;
    });
    const device = controls.querySelector('[data-cp-device]');
    const text = deviceText(view, pad);
    if (device && device.textContent !== text) device.textContent = text;
    const rumble = controls.querySelector<HTMLButtonElement>('[data-cp-rumble]');
    if (rumble) rumble.disabled = !pad?.vibrationActuator;
    frame = requestAnimationFrame(tick);
  };
  void refresh();
  const timer = setInterval(() => void refresh(), 2000);
  frame = requestAnimationFrame(tick);
  return () => {
    stopped = true;
    cancelAnimationFrame(frame);
    clearInterval(timer);
  };
}
