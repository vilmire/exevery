/**
 * Where keyboard focus goes when the view changes.
 *
 * Every render replaces the page's nodes, which would leave focus on `<body>`.
 * Focus moves to the new view's heading or to the sheet, and back to the control
 * that opened a sheet when the sheet closes.
 *
 * The headings and the sheet carry `tabindex="-1"`: they take focus from
 * script but are not stops in the Tab order.
 */

export interface ViewId {
  /** The page shown: a tab, or the Add Windows app flow inside the library. */
  page: string;
  /** The app (and game) whose sheet is open over the library, or null. */
  sheet: string | null;
}

export type ViewFocusTarget = 'heading' | 'sheet' | 'opener';

/** What to focus after going from `previous` to `next`; null leaves focus where it is. */
export function pickViewFocus(previous: ViewId | undefined, next: ViewId): ViewFocusTarget | null {
  // The first render is the app starting, not the user going somewhere.
  if (!previous) return null;
  if (previous.page !== next.page) return next.sheet ? 'sheet' : 'heading';
  if (previous.sheet === next.sheet) return null;
  return next.sheet ? 'sheet' : 'opener';
}

export const VIEW_HEADING_SELECTOR = '[data-view-heading]';
export const VIEW_SHEET_SELECTOR = '[data-view-sheet]';

/**
 * A selector that finds `el` again after a re-render, or null when it has
 * nothing stable to be found by. Only ids and test ids qualify: a class would
 * match the first of several look-alikes.
 */
export function focusKeyOf(el: Element | null, root: ParentNode): string | null {
  if (!el) return null;
  const id = el.getAttribute('id');
  const testid = el.getAttribute('data-testid');
  const selector = id ? `[id="${id}"]` : testid ? `[data-testid="${testid}"]` : null;
  if (!selector && el.matches('details > summary')) {
    const parent = focusKeyOf(el.parentElement, root);
    return parent ? parent + ' > summary' : null;
  }
  if (!selector) return null;
  try {
    return root.querySelector(selector) === el ? selector : null;
  } catch {
    return null;
  }
}

/** Focus `el` from script. Returns false when there was nothing to focus. */
export function focusForView(el: HTMLElement | null | undefined): boolean {
  if (!el) return false;
  if (!el.hasAttribute('tabindex') && el.tabIndex < 0) el.setAttribute('tabindex', '-1');
  el.focus({ preventScroll: true });
  return true;
}
