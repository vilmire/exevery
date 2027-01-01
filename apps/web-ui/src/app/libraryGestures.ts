import { afterScrolling } from './scrollRefresh';
import { menuTarget } from './menuTarget';
import type { ShelfItem } from './shelfItems';

const items = new WeakMap<Element, ShelfItem>();

export function bindShelfPress(node: HTMLElement, item: ShelfItem): void {
  items.set(node, item);
}

// A sibling can change the list revision without changing the pressed program.
// The launch itself still checks the revision with the bridge and the core.
function pressOn(target: Element) {
  const node = target.closest('.library-tile, .library-feature');
  if (!node) return;
  const item = items.get(node);
  if (!item?.entry) return;
  const entry = item.entry;
  const id = item.regId;
  const identity = () => {
    const inst = entry.instance;
    return inst && menuTarget({ ...inst, registrations_revision: undefined }, id);
  };
  const initial = identity();
  if (!initial) return;
  return () => node.isConnected && items.get(node) === item && identity() === initial;
}

/** A bridge refresh must not detach an unchanged card between mouse down and click. */
export function installLibraryGestures(root: HTMLElement, redraw: () => void) {
  let current: ReturnType<typeof pressOn>;
  let pending = false;
  let consumed = false;
  let firstButton: WeakRef<Element> | undefined;
  // A control can move or disappear during a multi-click. Its replacement
  // must not inherit the gesture. Tray icons handle their own double action.
  const continuation = (event: MouseEvent, target: Element) =>
    event.detail > 1 && (consumed || (firstButton && target.closest('button') !== firstButton.deref()));

  const release = () => {
    const pressed = current;
    if (!pressed) return;
    // Mouseup precedes click. A drag or loss of focus can also end without a click.
    setTimeout(() => {
      if (current && current !== pressed) return;
      current = undefined;
      if (pending) {
        pending = false;
        afterScrolling(root, repaint);
      }
    }, 0);
  };
  const stop = (event: MouseEvent) => {
    event.preventDefault();
    event.stopImmediatePropagation();
  };
  window.addEventListener('mousedown', event => {
    if (event.button !== 0 || !(event.target instanceof Element)) return;
    if (continuation(event, event.target)) return stop(event);
    current = pressOn(event.target);
  }, true);
  window.addEventListener('mouseup', release, true);
  window.addEventListener('blur', release);
  window.addEventListener('dragend', release, true);
  window.addEventListener('pointercancel', release, true);
  window.addEventListener('click', event => {
    if (!event.detail || !(event.target instanceof Element)) return;
    if (continuation(event, event.target)) return stop(event);
    const button = event.target.closest('button');
    firstButton = button && !button.hasAttribute('data-tray-target') ? new WeakRef(button) : undefined;
    consumed = !!event.target.closest(
      '.library-tile, .library-backdrop, .library-detail-close, [data-feature-open], [data-feature-title], [data-feature-details], .tile-context-menu, .quick-search'
    );
    if (current && !current()) stop(event);
  }, true);

  function repaint() {
    if (current?.()) pending = true;
    else {
      pending = false;
      redraw();
    }
  }
  return repaint;
}
