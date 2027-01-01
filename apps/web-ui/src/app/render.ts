import { recipeInstallation } from './wizard';
import { afterScrolling, watchScrolling } from './scrollRefresh';
import { installLibraryGestures } from './libraryGestures';
import { libraryPosition } from './libraryPosition';
import { deferDuringReview } from './operationReview';
import { deferDuringPress } from './heldPointer';
import { renderRecipesPage } from '../community/page';
import { decorateTaskbar } from './taskbar';
import { applyDomLocalization, getLocale } from '../i18n';
import { type AppState } from './state';
import { renderExternalDrivesModal } from './externalDrives';
import { refreshInstallProgress } from './installProgress';
import { renderSidebar, takeStatusBar } from './sidebar';
import { renderExePromptModal } from './quickLaunch';
import { renderLiveLogDrawer, } from './diagnostics';
import { renderLibraryPageMain, updateSheet } from './libraryView';
import { elementScrollKey, renderContainersPage } from './containersPage';
import { renderHelpPage } from './helpPage';
import { keepPictures } from './libraryArt';
import { appParts } from './parts';
import { checkStorageReview, renderSystemPage } from './systemPage';
import { levelOfClass, notify } from './notifications';
import { labelSettingRows } from '../runtime/fieldLabels';
import { syncLoopAnimations } from '../runtime/progress';
import {
  VIEW_HEADING_SELECTOR,
  VIEW_SHEET_SELECTOR,
  type ViewId,
  focusForView,
  focusKeyOf,
  pickViewFocus,
} from '../runtime/viewFocus';

/** The view last rendered into a root, and what to refocus when its sheet closes. */
interface RenderedView {
  view: ViewId;
  /** Selector of the control that had focus when the sheet opened, when it can be found again. */
  sheetOpenerKey: string | null;
}
const renderedViews = new WeakMap<HTMLElement, RenderedView>();
const refreshers = new WeakMap<HTMLElement, () => void>();

export function watchRefresh(root: HTMLElement, state: AppState): void {
  if (refreshers.has(root)) return;
  watchScrolling(root);
  refreshers.set(root, installLibraryGestures(root, () => render(root, state)));
}

/** Background reads update state first. Patch isolated values in place, or
 * request a full refresh here. Navigation and explicit actions call render. */
export function refreshView(root: HTMLElement, state: AppState): void {
  afterScrolling(root, refreshers.get(root) ?? (() => render(root, state)));
}

/** The tile button that opens the sheet `sheet` names (`slug` or `slug/registration`). */
function sheetTileButton(root: HTMLElement, sheet: string): HTMLElement | null {
  return (
    Array.from(root.querySelectorAll<HTMLElement>('[data-opens-sheet]')).find(
      (button) => button.dataset.opensSheet === sheet
    ) ?? null
  );
}

/** Feedback objects already recorded in the notification list. */
const recordedFeedback = new WeakSet<object>();

/**
 * Results raised through state go to the notification list. The status bar's
 * message is also shown as a toast; an app panel's message stays on its panel
 * and is recorded once.
 */
function collectNotices(state: AppState): void {
  const bar = state.sidebarActionFeedback;
  if (bar && levelOfClass(bar.cls) !== 'info') {
    state.sidebarActionFeedback = undefined;
    notify(bar.message, levelOfClass(bar.cls));
  }
  const feedback = [state.containerActionFeedback, ...state.entries.map((entry) => entry.actionFeedback)];
  for (const fb of feedback) {
    if (fb && !recordedFeedback.has(fb) && levelOfClass(fb.cls) !== 'info') {
      recordedFeedback.add(fb);
      notify(fb.message, levelOfClass(fb.cls), { toast: false });
    }
  }
}

function deferRedraw(root: HTMLElement, state: AppState): boolean {
  if (state.sheetTargetChanged) return false;
  // A wheel gesture may have started while the press or review held this refresh.
  const repaint = () => refreshView(root, state);
  return deferDuringReview(root, repaint) || deferDuringPress(root, repaint);
}

export function render(root: HTMLElement, state: AppState): void {
  checkStorageReview(state);
  if (deferRedraw(root, state)) return;
  collectNotices(state);
  if (appParts().some((part) => part.draw?.(root, state))) return;
  const winScrollX = typeof window !== 'undefined' ? window.scrollX : 0;
  const winScrollY = typeof window !== 'undefined' ? window.scrollY : 0;
  const docScrollTop = typeof document !== 'undefined' ? document.documentElement.scrollTop : 0;

  const savedScrolls = new Map<string, { top: number; left: number }>();
  const seenPre = new Map<string, number>();
  root.querySelectorAll('*').forEach((el) => {
    const key = elementScrollKey(el, seenPre);
    if (el.scrollTop > 0 || el.scrollLeft > 0) {
      savedScrolls.set(key, { top: el.scrollTop, left: el.scrollLeft });
    }
  });

  const savedDetails = new Map<string, boolean>();
  const seenDetailsPre = new Map<string, number>();
  root.querySelectorAll('details').forEach((det) => {
    const summaryText = det.querySelector('summary')?.textContent?.trim() ?? '';
    const key = `${elementScrollKey(det, seenDetailsPre)}:${summaryText}`;
    savedDetails.set(key, det.open);
  });

  let activeInputKey: string | null = null;
  let activeSelectionStart: number | null = null;
  let activeSelectionEnd: number | null = null;
  if (typeof document !== 'undefined' && document.activeElement && root.contains(document.activeElement)) {
    const act = document.activeElement as HTMLElement;
    const tag = act.tagName.toLowerCase();
    if (tag === 'input' || tag === 'textarea' || tag === 'select') {
      const inp = act as HTMLInputElement;
      activeInputKey =
        act.id
          ? `#${act.id}`
          : act.dataset?.testid
            ? `[data-testid="${act.dataset.testid}"]`
            : inp.name
              ? `${tag}[name="${inp.name}"]`
              : act.className
                ? `${tag}.${act.className.trim().split(/\s+/).join('.')}`
                : null;
      try {
        activeSelectionStart = inp.selectionStart;
        activeSelectionEnd = inp.selectionEnd;
      } catch {
        // Checkbox, number and similar inputs have no selectionStart.
      }
    }
  }

  // Focus sitting on the view's heading or sheet (put there by a view change,
  // below) would be dropped with the old nodes; note it so it can be put back.
  const previous = renderedViews.get(root);
  const activeBefore =
    typeof document !== 'undefined' && document.activeElement && root.contains(document.activeElement)
      ? (document.activeElement as HTMLElement)
      : null;
  const heldViewFocus = activeBefore?.matches(VIEW_SHEET_SELECTOR)
    ? 'sheet'
    : activeBefore?.matches(VIEW_HEADING_SELECTOR)
      ? 'heading'
      : null;
  const activeBeforeKey = focusKeyOf(activeBefore, root);
  const category = activeBefore?.dataset.settingsCategory;
  const area = activeBefore?.dataset.area;
  const environment = area && activeBefore?.closest<HTMLElement>('[data-environment-id]')?.dataset.environmentId;

  const inRecipe = state.customInstallOpen && state.customInstall.recipeDialog;
  const existing = root.querySelector<HTMLDialogElement>(':scope > .recipe-install-dialog');
  let restoreLibrary: (() => void) | undefined;
  if (inRecipe && !state.externalDrivesModal?.open && !state.exePromptModal) {
    if (!existing && root.querySelector('.exe-prompt-overlay')) restoreLibrary = renderWindow(root,state);
    const dialog = existing ?? document.createElement('dialog');
    recipeInstallation(state,root,dialog);
    labelSettingRows(dialog);
    applyDomLocalization(dialog,getLocale());
    if (!existing) {
      const background = root.querySelector<HTMLElement>(':scope > .app-window');
      if (background) background.inert = true;
      root.append(dialog);
    }
    if (!dialog.open) dialog.showModal();
  } else {
    existing?.close();
    existing?.remove();
    restoreLibrary = renderWindow(root,state);
  }

  if (savedDetails.size > 0) {
    const seenDetailsPost = new Map<string, number>();
    root.querySelectorAll('details').forEach((det) => {
      const summaryText = det.querySelector('summary')?.textContent?.trim() ?? '';
      const key = `${elementScrollKey(det, seenDetailsPost)}:${summaryText}`;
      const prevOpen = savedDetails.get(key);
      if (typeof prevOpen === 'boolean') {
        det.open = prevOpen;
      }
    });
  }

  if (savedScrolls.size > 0) {
    const seenPost = new Map<string, number>();
    root.querySelectorAll('*').forEach((el) => {
      const key = elementScrollKey(el, seenPost);
      const pos = savedScrolls.get(key);
      if (pos) {
        el.scrollTop = pos.top;
        el.scrollLeft = pos.left;
      }
    });
  }

  if (typeof window !== 'undefined' && (winScrollX > 0 || winScrollY > 0)) {
    window.scrollTo(winScrollX, winScrollY);
  }
  if (typeof document !== 'undefined' && docScrollTop > 0) {
    document.documentElement.scrollTop = docScrollTop;
  }

  if (activeInputKey) {
    try {
      const target = root.querySelector<HTMLElement>(activeInputKey);
      if (target) {
        target.focus({ preventScroll: true });
        if (
          typeof activeSelectionStart === 'number' &&
          typeof activeSelectionEnd === 'number' &&
          'setSelectionRange' in target
        ) {
          (target as HTMLInputElement).setSelectionRange(activeSelectionStart, activeSelectionEnd);
        }
      }
    } catch {
      // Ignore selector syntax edge cases
    }
  }

  if (!inRecipe) moveViewFocus(root, state, previous, activeBeforeKey, heldViewFocus);
  if (document.activeElement === document.body && (category || environment)) {
    const selector = category
      ? '[data-settings-category][aria-current="page"]'
      : '[data-environment-id] [data-area][aria-pressed="true"]';
    const tab = root.querySelector<HTMLElement>(selector);
    if (tab && (category ? tab.dataset.settingsCategory === category
      : tab.dataset.area === area && tab.closest<HTMLElement>('[data-environment-id]')?.dataset.environmentId === environment))
      focusForView(tab);
  }
  restoreLibrary?.();
  refreshInstallProgress(state);
}

function renderWindow(root: HTMLElement, state: AppState) {
  const win = document.createElement('div');
  win.className = 'app-window';

  const sidebar = renderSidebar(state, root);
  const statusBar = takeStatusBar(sidebar);
  decorateTaskbar(state, root, statusBar, (slug, registrationId) => {
    state.selectedSlug = slug;
    state.selectedRegId = registrationId;
    state.customInstallOpen = false;
    state.activePage = 'library';
    state.preparedApps = undefined;
    state.libraryDetailOpen = true;
    state.shelfPage = undefined;
    render(root, state);
  });

  let main: HTMLElement;
  switch (state.activePage) {
    case 'containers':
      main = renderContainersPage(state, root);
      break;
    case 'recipes':
      main = renderRecipesPage(state, root);
      break;
    case 'system':
      main = renderSystemPage(state, root);
      break;
    case 'help':
      main = renderHelpPage(state, root);
      break;
    case 'library':
    default:
      main = renderLibraryPageMain(state, root);
      break;
  }

  if (state.liveLogDrawerOpen) main.append(renderLiveLogDrawer(state, root));
  win.append(sidebar, main, statusBar);
  if (state.exePromptModal) {
    win.append(renderExePromptModal(state, root));
  }
  if (state.externalDrivesModal?.open) {
    win.append(renderExternalDrivesModal(state, root));
  }
  for (const part of appParts()) part.drawn?.(win, state, root);
  labelSettingRows(win);
  applyDomLocalization(win, getLocale());
  const nextChildren: Node[] = [win];

  const restoreLibrary = libraryPosition(state, root, win);
  keepPictures(root, win);
  syncLoopAnimations(win);
  root.replaceChildren(...nextChildren);
  return restoreLibrary;
}

function moveViewFocus(
  root: HTMLElement, state: AppState, previous: RenderedView | undefined, activeBeforeKey: string | null, heldViewFocus: 'sheet' | 'heading' | null,
): void {
  // Keyboard focus follows the view: to the new page's heading, into a sheet
  // that opened, back to what opened it when it closes.
  const sheetEl = root.querySelector<HTMLElement>(VIEW_SHEET_SELECTOR);
  // The shelf stays mounted. Exclude its controls and both bars from focus,
  // hit testing and accessibility while keeping nested dialogs interactive.
  if (sheetEl || previous?.view.sheet) {
    root.querySelectorAll<HTMLElement>(
      '.app-window > .sidebar, .app-window > .status-bar, .library-page > :not(.library-split, .live-log-drawer), .library-split > .library-grid'
    ).forEach(element => { element.inert = !!sheetEl; });
  }
  const adding = state.activePage === 'library' && state.customInstallOpen;
  const catalogOpen = state.activePage === 'library' && !!state.preparedApps;
  const page = catalogOpen ? 'library:prepared-apps'
    : adding ? state.customInstall.step === 'done' ? 'library:add:done' : 'library:add' : state.activePage;
  const view: ViewId = {
    page,
    sheet: sheetEl?.dataset.viewSheet ?? null,
  };
  const move = state.sheetTargetChanged && !view.sheet ? 'heading' : pickViewFocus(previous?.view, view);
  state.sheetTargetChanged = false;
  let sheetOpenerKey = previous?.sheetOpenerKey ?? null;
  if (move === 'sheet') {
    // Opened from a closed state: remember the control that had focus. Switching
    // from one app's sheet to another's has no such control; its tile stands in.
    sheetOpenerKey = previous?.view.sheet ? null : activeBeforeKey;
  } else if (!view.sheet) {
    sheetOpenerKey = null;
  }
  renderedViews.set(root, { view, sheetOpenerKey });

  const heading = (): HTMLElement | null => root.querySelector<HTMLElement>(VIEW_HEADING_SELECTOR);
  if (move === 'heading') {
    focusForView(heading());
  } else if (move === 'sheet') {
    focusForView(sheetEl);
  } else if (move === 'opener') {
    const closed = previous?.view.sheet ?? '';
    let opener: HTMLElement | null = null;
    try {
      opener = previous?.sheetOpenerKey ? root.querySelector<HTMLElement>(previous.sheetOpenerKey) : null;
    } catch {
      opener = null;
    }
    // Only something the keyboard can reach: a row that was merely clicked is
    // not a place to leave focus.
    if (opener && (opener.tabIndex < 0 || opener.hasAttribute('disabled'))) opener = null;
    if (opener && !opener.getClientRects().length) opener = null;
    const tile = sheetTileButton(root, closed);
    focusForView(opener ?? (tile?.getClientRects().length ? tile : heading()));
  } else if (sheetEl && activeBeforeKey && document.activeElement === document.body) {
    // Background refreshes replace buttons as well as text inputs.
    const panel = root.querySelector<HTMLElement>('.live-log-drawer[aria-modal]') ?? sheetEl;
    const control = panel.querySelector<HTMLElement>(activeBeforeKey);
    focusForView(control?.getClientRects().length && !control.matches(':disabled') ? control : sheetEl);
  } else if (heldViewFocus === 'sheet') {
    focusForView(sheetEl);
  } else if (heldViewFocus === 'heading') {
    focusForView(heading());
  }
}

/** The library's sheet opens, changes or closes; the page behind it is left alone. */
export function renderSheet(root: HTMLElement, state: AppState): void {
  if (deferRedraw(root, state)) return;
  const split = root.querySelector<HTMLElement>('.library-page > .library-split');
  const previous = renderedViews.get(root);
  const active = document.activeElement instanceof HTMLElement && root.contains(document.activeElement) ? document.activeElement : null;
  const held = active?.matches(VIEW_SHEET_SELECTOR) ? 'sheet' : null;
  const activeKey = focusKeyOf(active, root);
  if (state.activePage !== 'library' || !split || !updateSheet(state, root, split)) return render(root, state);
  collectNotices(state);
  const sheet = split.querySelector<HTMLElement>(':scope > .library-detail');
  if (sheet) {
    for (const part of appParts()) part.drawn?.(sheet, state, root);
    labelSettingRows(sheet);
    applyDomLocalization(sheet, getLocale());
  }
  moveViewFocus(root, state, previous, activeKey, held);
}
