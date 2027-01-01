import { actionGlyph } from './iconsHtml';
import { applyDomLocalization, getLocale, trText } from '../i18n';
import { isInstallingEntry, localizedAppName } from './appModel';
import { installationKey } from './panelTarget';
import { renderOpeningProgress } from './sidebar';
import type { AppState } from './state';
import { esc } from './uiKit';
import { renderInstallActivity } from './wizard';
import { syncLoopAnimations } from '../runtime/progress';

const watching = new WeakMap<AppState, () => void>();

export function refreshInstallProgress(state: AppState) {
  watching.get(state)?.();
}

/** Keep the current page mounted while checking one installation. */
export function showInstallProgress(state: AppState, root: HTMLElement, chip: HTMLElement | string, openLibrary: () => void) {
  const id = typeof chip === 'string' ? chip : chip.dataset.installChip;
  if (!id || watching.has(state) || document.querySelector('dialog[open]')) return;
  const entry = () => state.entries.find(e => e.instance?.instance_id === id && isInstallingEntry(e));
  const initial = entry();
  if (!initial?.instance) return;
  const identity = installationKey(state, initial.instance);
  const valid = () => {
    const current = entry();
    return current?.instance && installationKey(state, current.instance) === identity ? current : undefined;
  };
  const dialog = document.createElement('dialog');
  dialog.className = 'install-progress-dialog';
  dialog.dataset.testid = 'install-progress-dialog';
  dialog.setAttribute('aria-labelledby', 'install-progress-name');
  dialog.innerHTML = `<header><strong id="install-progress-name" translate="no">${esc(localizedAppName(initial.app, initial.instance))}</strong>
    <button type="button" class="action-icon panel-close" data-close aria-label="${esc(trText('닫기'))}" autofocus>${actionGlyph('close', trText('닫기'))}</button></header>
    <div data-progress></div>
    <footer><button type="button" class="btn-sm" data-open-library>${esc(trText('Open Library'))}</button></footer>`;
  const body = dialog.querySelector<HTMLElement>('[data-progress]')!;
  const close = dialog.querySelector<HTMLButtonElement>('[data-close]')!;
  const view = dialog.querySelector<HTMLButtonElement>('[data-open-library]')!;
  const locate = () => root.querySelector<HTMLElement>(`[data-install-chip="${CSS.escape(id)}"]`);
  const position = () => {
    const anchor = locate()?.getBoundingClientRect();
    if (!anchor) return;
    dialog.style.left = Math.max(8, Math.min(anchor.left, innerWidth - dialog.offsetWidth - 8)) + 'px';
    dialog.style.bottom = Math.max(8, innerHeight - anchor.top + 10) + 'px';
  };
  let navigating = false;
  let previous = '';
  const paint = () => {
    if (!dialog.open) return;
    const current = valid();
    if (!current) return dialog.close();
    const activity = renderInstallActivity(state, root, id);
    const row = activity?.querySelector<HTMLElement>('[data-install-id]');
    const main = row?.querySelector<HTMLElement>('.install-activity-main');
    const next = main?.innerHTML ?? renderOpeningProgress(current);
    if (previous !== next) {
      previous = next;
      const info = document.createElement('div');
      info.className = 'install-activity-main';
      info.innerHTML = next;
      info.querySelector(':scope > strong')?.remove();
      applyDomLocalization(info, getLocale());
      syncLoopAnimations(info);
      body.replaceChildren(info);
    }

    // A background job may become ready while its popover is already open.
    const actions = [...row?.querySelectorAll<HTMLButtonElement>(
      '[data-install-action="finish"], [data-install-action="cancel"]',
    ) ?? []];
    const existing = dialog.querySelector<HTMLElement>('[data-progress-actions]');
    const key = actions.map(b => b.dataset.installAction).join(' ');
    if (existing?.dataset.progressActions !== key) {
      const focused = existing?.contains(document.activeElement);
      existing?.remove();
      if (row && actions.length) {
        const feedback = row.querySelector<HTMLElement>('[data-install-feedback]')!;
        row.className = '';
        row.dataset.progressActions = key;
        row.replaceChildren(...actions, feedback);
        applyDomLocalization(row, getLocale());
        view.before(row);
        row.addEventListener('click', event => {
          if (!valid() || !dialog.open || !row.isConnected) {
            event.stopImmediatePropagation();
            dialog.close();
          }
        }, true);
      }
      if (focused) close.focus({ preventScroll: true });
    }
    position();
  };
  view.onclick = () => {
    if (!valid()) return dialog.close();
    navigating = true;
    dialog.close();
    openLibrary();
    root.querySelector<HTMLElement>(`[data-install-id="${CSS.escape(id)}"]`)?.scrollIntoView({block:'nearest'});
  };
  close.onclick = () => dialog.close();
  dialog.addEventListener('click', e => {
    if (e.target !== dialog) return;
    const b = dialog.getBoundingClientRect();
    if (e.clientX < b.left || e.clientX > b.right || e.clientY < b.top || e.clientY > b.bottom) dialog.close();
  });
  dialog.addEventListener('close', () => {
    watching.delete(state);
    window.removeEventListener('resize', position);
    dialog.remove();
    if (!navigating) (locate() ?? root.querySelector<HTMLElement>('[aria-current="page"][data-nav]'))?.focus({preventScroll:true});
  });
  document.body.append(dialog);
  watching.set(state, paint);
  window.addEventListener('resize', position);
  dialog.showModal();
  paint();
}
