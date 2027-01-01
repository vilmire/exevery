/**
 * Keyboard focus for modal dialogs (`[aria-modal="true"]`), for every dialog
 * at once rather than one by one: focus moves into a dialog when it opens, and
 * Tab / Shift+Tab cycle inside it instead of reaching the page behind.
 */

let dialogSequence = 0;

/** Keep the accessible name in sync with the visible, translated title. */
export function labelDialog(dialog: HTMLElement, title: HTMLElement, note?: HTMLElement): void {
  const id = `dialog-${++dialogSequence}`;
  title.id ||= id + '-title';
  dialog.setAttribute('aria-labelledby', title.id);
  if (note) {
    note.id ||= id + '-note';
    dialog.setAttribute('aria-describedby', note.id);
  }
}

const FOCUSABLE = [
  'a[href]',
  'button:not([disabled])',
  'input:not([disabled]):not([type="hidden"])',
  'select:not([disabled])',
  'textarea:not([disabled])',
  'summary',
  '[tabindex]:not([tabindex="-1"])'
].join(',');

export function focusableIn(root: Element): HTMLElement[] {
  return Array.from(root.querySelectorAll<HTMLElement>(FOCUSABLE)).filter(
    // Closed disclosures may still report layout boxes for hidden buttons.
    (el) => el.tabIndex >= 0 && !el.matches(':disabled') && !el.closest('[inert]')
      && (el.checkVisibility?.({ visibilityProperty: true }) ?? el.getClientRects().length > 0)
  );
}

/** The dialog on top: the last modal in document order. */
export function topModal(doc: Document = document): HTMLElement | null {
  const all = doc.querySelectorAll<HTMLElement>('[aria-modal="true"], dialog[open]');
  return all.length ? all[all.length - 1] : null;
}

/**
 * Where Tab should go among a dialog's focusable `items`, given the focused
 * element and whether it is inside the dialog; null leaves it to the browser.
 */
export function pickNextFocus<T>(items: T[], active: T | null, activeInside: boolean, backwards: boolean): T | null {
  if (items.length === 0) return null;
  const first = items[0];
  const last = items[items.length - 1];
  if (!active || !activeInside) return backwards ? last : first;
  if (backwards && active === first) return last;
  if (!backwards && active === last) return first;
  return null;
}

/** Where Tab should go from `active` inside `dialog`, or null to leave it to the browser. */
export function nextFocusInDialog(dialog: Element, active: Element | null, backwards: boolean): HTMLElement | null {
  return pickNextFocus(
    focusableIn(dialog),
    active as HTMLElement | null,
    !!active && active !== dialog && dialog.contains(active),
    backwards
  );
}

export function installDialogFocus(doc: Document = document): void {
  let lastDialog: HTMLElement | null = null;
  const settle = (): void => {
    const dialog = topModal(doc);
    // Only when a dialog opens: the page re-renders and replaces an open
    // dialog's nodes, and refocusing then would pull focus out of a field
    // the user is typing in.
    if (dialog && !lastDialog && !dialog.contains(doc.activeElement)) {
      focusableIn(dialog)[0]?.focus();
    }
    lastDialog = dialog;
  };
  new MutationObserver(settle).observe(doc.body, { childList: true, subtree: true });
  doc.addEventListener(
    'keydown',
    (ev) => {
      if (ev.key !== 'Tab') return;
      const dialog = topModal(doc);
      if (!dialog) return;
      const target = nextFocusInDialog(dialog, doc.activeElement, ev.shiftKey);
      if (target) {
        ev.preventDefault();
        target.focus();
      }
    },
    { capture: true }
  );
}
