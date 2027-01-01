import { notify } from './notifications';
import { lifecycleKey } from './lifecycleGuard';
import { trText } from '../i18n';
import { environmentName, isRunningEntry, localizedAppName } from './appModel';
import { launchedGame } from './launchedGame';
import { doStop } from './lifecycle';
import { quitTargets, stopReviewedApps } from './runtimeActions';
import type { AppEntry, AppState } from './state';
import { esc } from './uiKit';

// The question before an app is quit. Every way to quit one from the window
// goes through here, so all of them ask alike and obey the same setting.

const PREFERENCE = 'exevery.quit.confirm';
const LOSS = 'This stops every Windows program in the same environment. Progress that was not saved is lost.';

export function asksBeforeQuit(): boolean {
  try { return globalThis.localStorage?.getItem(PREFERENCE) !== 'disabled'; } catch { return true; }
}

export function setAsksBeforeQuit(ask: boolean): void {
  try {
    if (ask) globalThis.localStorage?.removeItem(PREFERENCE);
    else globalThis.localStorage?.setItem(PREFERENCE, 'disabled');
  } catch { /* it asks again next time */ }
}

let open: HTMLDialogElement | undefined;

/** Only a single environment can skip the question. */
export function confirmQuit(title: string, note = LOSS, environments?: string[], programs: string[] = [], confirmLabel = trText('Quit')): Promise<boolean> {
  if (open) return Promise.resolve(false);
  if (!environments && !asksBeforeQuit()) return Promise.resolve(true);
  const dialog = open = document.createElement('dialog');
  dialog.className = 'quit-dialog';
  dialog.dataset.testid = 'quit-dialog';
  dialog.setAttribute('aria-modal', 'true');
  dialog.setAttribute('aria-labelledby', 'quit-dialog-title');
  const targets = environments ?? programs;
  dialog.setAttribute('aria-describedby', targets.length ? 'quit-dialog-note quit-targets' : 'quit-dialog-note');
  dialog.innerHTML = `
    <h2 id="quit-dialog-title" translate="no">${esc(title)}</h2>
    <p id="quit-dialog-note">${esc(trText(note))}</p>
    ${targets.length ? `<div class="quit-targets" id="quit-targets">
      <strong>${esc(trText(environments ? 'Windows environments' : 'Programs with open windows'))} (${targets.length})</strong>
      <div translate="no">${targets.map(esc).join('<br>')}</div>
    </div>` : ''}
    ${environments ? '' : `<label class="quit-dialog-remember"><input type="checkbox" role="switch" data-testid="quit-dont-ask"> <span>${esc(trText('Don’t ask again'))}</span></label>`}
    <div class="quit-dialog-actions">
      <button type="button" data-quit="no" data-testid="quit-cancel">${esc(trText('Cancel'))}</button>
      <button type="button" class="is-quit" data-quit="yes" data-testid="quit-confirm">${esc(confirmLabel)}</button>
    </div>`;
  const opener = document.activeElement as HTMLElement | null;
  return new Promise((resolve) => {
    let quit = false;
    dialog.addEventListener('click', (event) => {
      if (!dialog.open || event.detail > 1) return;
      const answer = (event.target as HTMLElement).closest<HTMLElement>('[data-quit]')?.dataset.quit;
      if (!answer && event.target !== dialog) return;
      quit = answer === 'yes';
      // The box counts only with an answer that quits.
      if (quit && !environments && dialog.querySelector('input')?.checked) setAsksBeforeQuit(false);
      dialog.close();
    });
    // Esc would also close what is open behind it.
    dialog.addEventListener('keydown', event => {
      event.stopPropagation();
      if (event.repeat && (event.key === 'Enter' || event.key === ' ')) event.preventDefault();
    });
    dialog.addEventListener('close', () => {
      open = undefined;
      dialog.remove();
      if (opener?.isConnected) opener.focus({ preventScroll: true });
      resolve(quit);
    });
    document.body.append(dialog);
    dialog.showModal();
    dialog.querySelector<HTMLElement>('[data-quit="no"]')!.focus();
  });
}

export function quitTitle(name: string): string {
  return trText('Quit “{name}”?').replace('{name}', () => name);
}

export async function askAndStop(state: AppState, entry: AppEntry, root: HTMLElement, btn = document.createElement('button'), programs: string[] = []): Promise<void> {
  if (!entry.instance) return;
  const reviewed = lifecycleKey(entry.instance, true);
  const game = launchedGame(entry.instance)?.registration;
  const title = quitTitle(game?.label || localizedAppName(entry.app, entry.instance));
  if (!await confirmQuit(title, LOSS, undefined, programs)) return;
  // It may have ended, or its record been read again, while the question was open.
  const now = state.entries.find(({ app }) => app.slug === entry.app.slug);
  if (now?.instance && isRunningEntry(now) && lifecycleKey(now.instance, true) === reviewed) {
    await doStop(state, now, root, btn);
  } else if (now?.instance && isRunningEntry(now)) {
    notify('The selected app changed. Reopen its settings.', 'warning');
  }
}

const stoppingAll = new WeakSet<AppState>();

export async function askAndStopAll(state: AppState, root: HTMLElement): Promise<void> {
  if (stoppingAll.has(state)) return;
  const targets = state.entries.filter(isRunningEntry);
  if (targets.length < 2) return;
  const reviewed = quitTargets(state);
  const names = targets.map(({ app, instance }) => {
    const game = launchedGame(instance)?.registration;
    const name = game?.label || localizedAppName(app, instance);
    const environment = environmentName(app, instance);
    return name === environment ? name : `${name} · ${environment}`;
  });
  stoppingAll.add(state);
  try {
    if (await confirmQuit(trText('Quit all Windows apps?'), 'Progress that was not saved is lost.', names)) await stopReviewedApps(root, state, reviewed);
  } finally {
    stoppingAll.delete(state);
  }
}

export function quitSettingsSection(): HTMLElement {
  const section = document.createElement('section');
  section.className = 'system-section';
  section.dataset.testid = 'quit-settings';
  section.innerHTML = `
    <div class="system-section-head"><h2 class="system-section-title">${esc(trText('Quitting apps'))}</h2></div>
    <div class="storage-split">
      <label class="storage-line"><span class="storage-line-label">
        <input type="checkbox" role="switch" data-testid="quit-confirm-toggle"${asksBeforeQuit() ? ' checked' : ''}>
        <span>${esc(trText('Ask before quitting an app'))}</span>
      </span></label>
    </div>`;
  const toggle = section.querySelector('input')!;
  toggle.addEventListener('change', () => setAsksBeforeQuit(toggle.checked));
  return section;
}
