// Keep a control under a press until the browser has delivered the click.
const pressed = new WeakMap<HTMLElement, AbortController>();

export const isPressed = (host: HTMLElement) => pressed.has(host);

export function trackPress(host: HTMLElement, afterRelease: () => void): void {
  host.addEventListener('pointerdown', down => {
    if (!down.isPrimary) return;
    pressed.get(host)?.abort();
    const untilRelease = new AbortController();
    pressed.set(host, untilRelease);
    const release = (event: Event) => {
      if ('pointerId' in event && event.pointerId !== down.pointerId) return;
      untilRelease.abort();
      setTimeout(() => {
        if (pressed.get(host) !== untilRelease) return;
        pressed.delete(host);
        afterRelease();
      }, 0);
    };
    for (const name of ['pointerup', 'pointercancel', 'blur']) {
      window.addEventListener(name, release, { capture: name !== 'blur', signal: untilRelease.signal });
    }
  }, true);
}

// Coalesce redraws while any of the affected controls is held.
export function paintAfterPress(...hosts: HTMLElement[]) {
  const pending = new Set<() => void>();
  const flush = () => {
    if (hosts.some(isPressed)) return;
    const draws = [...pending];
    pending.clear();
    for (const draw of draws) draw();
  };
  for (const host of hosts) trackPress(host, flush);
  return (draw: () => void) => {
    pending.add(draw);
    flush();
  };
}

// Full redraws must also protect controls inside overlays added after initial render.
type ControlPress = { repaint?: () => void };
const controls = new WeakMap<HTMLElement, ControlPress | null>();

export function deferDuringPress(root: HTMLElement, repaint: () => void): boolean {
  if (!controls.has(root)) watchControls(root);
  const hold = controls.get(root);
  if (!hold) return false;
  hold.repaint = repaint;
  return true;
}

function watchControls(root: HTMLElement) {
  controls.set(root, null);
  const begin = (event: PointerEvent | KeyboardEvent) => {
    if (!(event.target instanceof Element) || !event.target.closest('button, summary, [role="button"], label')) return;
    const pointer = 'pointerId' in event;
    if (pointer ? event.button !== 0 || !event.isPrimary : event.key !== ' ' || event.repeat) return;
    if (controls.get(root)) return;
    const page = root.firstElementChild;
    const hold: ControlPress = {};
    controls.set(root, hold);
    const stop = new AbortController();
    const finish = () => {
      if (controls.get(root) !== hold) return;
      stop.abort();
      controls.set(root, null);
      if (hold.repaint) setTimeout(() => {
        if (root.isConnected && root.firstElementChild === page) hold.repaint?.();
      }, 0);
    };
    let released = false;
    const up = (end: Event) => {
      if (pointer && 'pointerId' in end && end.pointerId !== event.pointerId) return;
      if (!pointer && 'key' in end && end.key !== ' ') return;
      released = true;
      // A drag may end without a click. Do not synthesize one on a new target.
      setTimeout(finish, 0);
    };
    const options = { capture: true, signal: stop.signal };
    window.addEventListener(pointer ? 'pointerup' : 'keyup', up, options);
    window.addEventListener('pointercancel', up, options);
    window.addEventListener('blur', finish, { signal: stop.signal });
    // Let click handlers draw immediately, including when they move focus.
    window.addEventListener('click', () => { if (released) finish(); }, options);
  };
  root.addEventListener('pointerdown', begin, true);
  root.addEventListener('keydown', begin, true);
}
