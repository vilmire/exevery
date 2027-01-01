import { controlLabel } from './padControls';
import type { AppInstance, ControllerFamily, DisplayRequest, DisplaysState, ExecutableRegistration } from '../bridge/types';
import { getLocale, trText } from '../i18n';
import { focusableIn, topModal } from '../runtime/dialogFocus';
import { type PadAction, PadReader, keyAction } from './padReader';
import { notify } from './notifications';
import { helpLink } from './helpLink';
import { refreshView, render } from './render';
import type { AppState } from './state';
import { actionFailedMessage, esc } from './uiKit';

// Playing on another display. The shell knows the displays and decides; this
// asks, shows and passes on.

export interface Choice { id: string; label: string; current?: boolean }
export interface Question { title: string; note?: string; choices: Choice[]; remember?: string }
export type Answer = { id: string; remember: boolean };

/** Another screen than the window's pages: the question and the offer look as the rest of it does. */
export interface DisplayHost {
  ask(question: Question): { answer: Promise<Answer | undefined>; close(): void };
  family(): ControllerFamily | undefined;
  /** It reads its controllers itself, and gives the offer this class. */
  offerClass: string;
}
let host: DisplayHost | undefined;
/** What a move says (`{name}` is the display), and the note below the list in Settings. */
let words = {
  moved: 'Games now open on {name}.',
  note: 'Games open on the first of these that is connected. Your Mac’s display arrangement stays as it is.',
};
export const setDisplayWords = (next: typeof words): void => { words = next; };
/** Told while a question is on screen. */
let onAsking: (asking: boolean) => void = () => undefined;
export const setAskingListener = (listener: typeof onAsking): void => { onAsking = listener; };
export function setDisplayHost(next: DisplayHost | undefined): void { host = next; }

/** `{name}` stays out of the phrase, so that every language has it. */
const named = (phrase: string, name: string): string => trText(phrase).replace('{name}', () => name);
const connected = (displays: DisplaysState): { id: string; name: string }[] =>
  [...displays.displays.filter((display) => display.connected && display.id !== displays.home.id), displays.home];
export const canSwitchDisplay = (state: AppState): boolean => !!state.displays && connected(state.displays).length > 1;

function take(state: AppState, root: HTMLElement, displays: DisplaysState, passive = false): void {
  // An answer without displays says nothing: the window goes on without them.
  if (!displays.displays) return;
  const { ask: _, ...next } = displays;
  if (JSON.stringify(next) === JSON.stringify(state.displays)) return;
  state.displays = next;
  if (passive) refreshView(root, state);
  else render(root, state);
}

async function send(state: AppState, root: HTMLElement, request: DisplayRequest): Promise<DisplaysState> {
  const displays = await state.bridge.setDisplays!(request);
  take(state, root, displays);
  return displays;
}

/** What the player pressed; a display can be gone by then. */
async function change(state: AppState, root: HTMLElement, request: DisplayRequest): Promise<boolean> {
  try {
    await send(state, root, request);
    return true;
  } catch (error) {
    notify(actionFailedMessage('Save display settings', error, { showLogPath: false }), 'error');
    void refreshDisplays(state, root);
    return false;
  }
}

/** At the start, and whenever the shell says that something about the displays changed. */
export async function refreshDisplays(state: AppState, root: HTMLElement): Promise<void> {
  if (!state.bridge.getDisplays) return;
  try {
    take(state, root, await state.bridge.getDisplays(), true);
  } catch {
    return;
  }
  const { displays } = state;
  if (offer && !displays?.displays.some(({ id, connected: here }) => id === offer?.id && here)) endOffer();
  await recheck?.();
}

// ── The question ────────────────────────────────────────────────────────────

/** While a question is open: its displays may go away. */
let recheck: (() => Promise<void>) | undefined;
/** The answer before is still on its way to the shell. */
let answering: Promise<unknown> | undefined;

/**
 * Before something starts: asks where, when the settings say to ask. False when
 * the player closed the question, so nothing is to start.
 */
export async function chooseDisplay(state: AppState, root: HTMLElement, instanceId?: string, registrationId?: string): Promise<boolean> {
  if (!state.bridge.setDisplays || !state.displays || state.displays.connected < 2) return true;
  await answering;
  if (recheck) return false;
  const question = (): Promise<DisplaysState> => send(state, root, {
    action: 'question', ...(instanceId && { instance_id: instanceId }), ...(registrationId && { registration_id: registrationId }),
  });
  let shown: ReturnType<typeof openQuestion> | undefined;
  let asked: DisplaysState;
  let again = true;
  // Nothing is asked twice at once.
  recheck = async () => undefined;
  try {
    asked = await question();
    while (again && asked.ask?.length) {
      again = false;
      const { ask, home } = asked;
      shown = openQuestion({
        title: 'Where do you want to play?',
        choices: [
          ...ask.map(({ id, name }) => ({ id, label: named('Play on {name}', name) })),
          { id: 'mac', label: named('Stay on {name}', home.name) },
        ],
        remember: ask.length > 1 ? 'Do not ask again for these displays' : 'Do not ask again for this display',
      });
      recheck = async () => {
        const now = await question().catch(() => undefined);
        if (!now || JSON.stringify(now.ask) === JSON.stringify(ask)) return;
        // Unplugged while it was open: go on with what is left, on the Mac's display when nothing is.
        asked = now;
        again = true;
        shown?.close();
      };
      const answer = await shown.answer;
      if (again) continue;
      if (!answer) {
        // The button that was pressed waits for its game.
        render(root, state);
        return false;
      }
      try {
        const sent = send(state, root, { action: 'answer', display: answer.id, asked: ask.map(({ id }) => id), remember: answer.remember });
        answering = sent.catch(() => undefined);
        recheck = undefined;
        await sent;
      } catch {
        // Gone at that very moment.
        recheck = async () => undefined;
        asked = await question();
        again = true;
      }
    }
    return true;
  } catch {
    // The game matters more than where it opens.
    return true;
  } finally {
    recheck = answering = undefined;
  }
}

/** The two or more displays there are, or the other one at once. */
export async function switchDisplay(state: AppState, root: HTMLElement): Promise<void> {
  const { displays } = state;
  if (!displays || recheck) return;
  const all = connected(displays);
  if (all.length < 2) return;
  let to = all.find(({ id }) => id !== displays.here)?.id;
  if (all.length > 2) {
    const shown = openQuestion({
      title: 'Play on another display',
      note: 'What is running moves too.',
      choices: all.map(({ id, name }) => ({ id, label: name, current: id === displays.here })),
    });
    recheck = async () => { if (JSON.stringify(connected(state.displays!)) !== JSON.stringify(all)) shown.close(); };
    to = (await shown.answer.finally(() => { recheck = undefined; }))?.id;
  }
  if (to) await moveTo(state, root, to);
}

async function moveTo(state: AppState, root: HTMLElement, id: string): Promise<void> {
  if (!await change(state, root, { action: 'move', display: id })) return;
  const name = state.displays && connected(state.displays).find((display) => display.id === id)?.name;
  if (name) notify(named(words.moved, name), 'success');
}

/** What the button that switches says. */
export function switchLabel(state: AppState): string {
  const all = state.displays ? connected(state.displays) : [];
  const other = all.length === 2 ? all.find(({ id }) => id !== state.displays!.here) : undefined;
  return other ? named('Play on {name}', other.name) : trText('Play on another display');
}

function openQuestion(question: Question): { answer: Promise<Answer | undefined>; close(): void } {
  if (host) return host.ask(question);
  let resolve!: (answer: Answer | undefined) => void;
  const answer = new Promise<Answer | undefined>((done) => { resolve = done; });
  const dialog = document.createElement('dialog');
  dialog.className = 'display-dialog';
  dialog.dataset.testid = 'display-question';
  dialog.setAttribute('aria-modal', 'true');
  dialog.setAttribute('aria-labelledby', 'display-question-title');
  if (question.note) dialog.setAttribute('aria-describedby', 'display-question-note');
  dialog.innerHTML = `
    <h2 id="display-question-title">${esc(trText(question.title))}</h2>
    ${question.note ? `<p id="display-question-note">${esc(trText(question.note))}</p>` : ''}
    <div class="display-choices">
      ${question.choices.map(({ id, label, current }, i) =>
        `<button type="button" class="${i === 0 && question.remember ? 'btn-primary' : ''}" data-display-choice="${esc(id)}"${current ? ' aria-current="true"' : ''}>${esc(label)}</button>`).join('')}
    </div>
    ${question.remember ? `<label class="display-remember"><input type="checkbox" role="switch"> <span>${esc(trText(question.remember))}</span></label>` : ''}
    <button type="button" class="btn-sm" data-cancel>${esc(trText(question.remember ? 'Cancel launch' : 'Cancel'))}</button>`;
  dialog.querySelector<HTMLButtonElement>('[data-cancel]')!.onclick = () => dialog.close();
  const opener = document.activeElement as HTMLElement | null;
  dialog.addEventListener('click', (event) => {
    const id = (event.target as HTMLElement).closest<HTMLElement>('[data-display-choice]')?.dataset.displayChoice;
    if (id) resolve({ id, remember: dialog.querySelector('input')?.checked === true });
    if (id || event.target === dialog) dialog.close();
  });
  const act = (action: PadAction): void => {
    const targets = focusableIn(dialog);
    const at = targets.indexOf(document.activeElement as HTMLElement);
    if (action === 'back') dialog.close();
    else if (action === 'confirm') targets[Math.max(0, at)]?.click();
    else if (action === 'up' || action === 'left') targets[Math.max(0, at - 1)]?.focus();
    else if (action === 'down' || action === 'right') targets[Math.min(targets.length - 1, at + 1)]?.focus();
  };
  dialog.addEventListener('keydown', (event) => {
    // Esc would also close what is open behind it.
    event.stopPropagation();
    const action = keyAction(event);
    // Return, Space and Esc work by themselves.
    if (!action || action === 'confirm' || action === 'back') return;
    event.preventDefault();
    act(action);
  });
  const stop = readPads((action) => { if (topModal() === dialog) act(action); });
  onAsking(true);
  dialog.addEventListener('close', () => {
    stop();
    onAsking(false);
    dialog.remove();
    if (opener?.isConnected) opener.focus({ preventScroll: true });
    resolve(undefined);
  });
  document.body.append(dialog);
  dialog.showModal();
  (dialog.querySelector<HTMLElement>('[aria-current]') ?? dialog.querySelector<HTMLElement>('button'))?.focus();
  return { answer, close: () => dialog.close() };
}

/** The ordinary window reads the controller only while something in it is for one. */
function readPads(act: (action: PadAction) => void): () => void {
  const reader = new PadReader();
  let frame = 0;
  const poll = (now: number): void => {
    frame = requestAnimationFrame(poll);
    if (!document.hasFocus()) return reader.release();
    for (const action of reader.read(navigator.getGamepads?.() ?? [], now)) act(action);
  };
  frame = requestAnimationFrame(poll);
  return () => cancelAnimationFrame(frame);
}

// ── A display that is there again ───────────────────────────────────────────

/** Read from across a room, then gone. */
const OFFER_MS = 12_000;
let offer: { id: string; element: HTMLElement; take(): void; end(): void } | undefined;

/**
 * A display that was in use is back while something is on. Nothing moves
 * without the player. Over a game the shell shows it, in these words.
 */
export function offerDisplay(state: AppState, root: HTMLElement, id: string, name: string, overGame: boolean): Record<string, string> | undefined {
  if (overGame) {
    return { connected: trText('{name} is connected again'), action: trText('Continue there'), hold: trText('Hold {button}') };
  }
  endOffer();
  const element = document.createElement('div');
  element.className = `display-offer${host ? ` ${host.offerClass}` : ''}`;
  element.dataset.testid = 'display-offer';
  element.setAttribute('role', 'status');
  const pad = [...navigator.getGamepads?.() ?? []].some((each) => each?.connected);
  element.innerHTML = `<span>${esc(named('{name} is connected again', name))}</span>
    <button type="button" tabindex="-1"><span>${esc(trText('Continue there'))}</span><kbd>${esc(pad ? controlLabel('back', host?.family()) : 'D')}</kbd></button>`;
  const keydown = (event: KeyboardEvent): void => {
    const typing = (event.target as HTMLElement | null)?.closest?.('input, textarea, select, [contenteditable]');
    if (event.code !== 'KeyD' || typing || event.repeat || event.metaKey || event.ctrlKey || event.altKey) return;
    event.preventDefault();
    offer?.take();
  };
  const stop = host ? undefined : readPads((action) => { if (action === 'display') offer?.take(); });
  const timer = setTimeout(() => endOffer(), OFFER_MS);
  offer = {
    id, element,
    take: () => {
      endOffer();
      void moveTo(state, root, id);
    },
    end: () => {
      clearTimeout(timer);
      stop?.();
      window.removeEventListener('keydown', keydown, true);
      element.remove();
    },
  };
  element.querySelector('button')!.addEventListener('click', () => offer?.take());
  window.addEventListener('keydown', keydown, true);
  document.body.append(element);
  return undefined;
}
function endOffer(): void {
  offer?.end();
  offer = undefined;
}
export function takeOffer(): void { offer?.take(); }

// ── Settings ────────────────────────────────────────────────────────────────

const USES = [['always', 'Always'], ['ask', 'Ask'], ['never', 'Never']] as const;

export function renderDisplaysSection(state: AppState, root: HTMLElement): HTMLElement {
  const section = document.createElement('section');
  section.className = 'system-section';
  section.dataset.testid = 'display-settings';
  const { displays } = state;
  section.hidden = !displays;
  if (!displays) return section;
  const day = new Intl.DateTimeFormat(getLocale(), { dateStyle: 'medium' });
  const rows = displays.displays.map(({ id, name, use, connected: here, last_seen }, i) => `
    <div class="storage-line display-line" role="group" aria-label="${esc(name)}" draggable="true" data-display-row="${esc(id)}">
      <span class="storage-line-label"><i class="display-grip" aria-hidden="true"></i><span><span translate="no">${esc(name)}</span>
        <span class="storage-line-note">${here ? esc(trText('Connected')) : `${esc(trText('Last connected'))} ${esc(day.format(last_seen * 1000))}`}</span></span></span>
      <span class="display-line-controls">
        ${here ? '' : `<button type="button" class="btn-text" data-display-forget="${esc(id)}">${esc(trText('Forget'))}</button>`}
        <button type="button" class="btn-sm" data-display-up="${esc(id)}" aria-label="${esc(trText('Move up'))}"${i === 0 ? ' disabled' : ''}>↑</button>
        <button type="button" class="btn-sm" data-display-down="${esc(id)}" aria-label="${esc(trText('Move down'))}"${i === displays.displays.length - 1 ? ' disabled' : ''}>↓</button>
        <select class="detail-inline-select" data-display-use="${esc(id)}" aria-label="${esc(name)}">
          ${USES.map(([value, label]) => `<option value="${value}"${value === use ? ' selected' : ''}>${esc(trText(label))}</option>`).join('')}
        </select>
      </span>
    </div>`).join('');
  section.innerHTML = `
    <div class="system-section-head"><h2 class="system-section-title">${esc(trText('Displays'))}${helpLink('displays')}</h2></div>
    <div class="storage-split display-list">
      ${rows}
      <div class="storage-line display-line">
        <span class="storage-line-label"><span><span translate="no">${esc(displays.home.built_in ? displays.home.name : trText('This Mac’s display'))}</span></span></span>
        <span class="storage-line-value">${esc(trText('When no other is used'))}</span>
      </div>
      <div class="storage-line-note">${esc(trText(words.note))}</div>
    </div>`;

  const order = displays.displays.map(({ id }) => id);
  const place = (id: string, at: number): void => {
    const next = order.filter((other) => other !== id);
    next.splice(at, 0, id);
    if (next.join() !== order.join()) void change(state, root, { action: 'order', order: next });
  };
  section.addEventListener('click', (event) => {
    const data = (event.target as HTMLElement).closest<HTMLElement>('button')?.dataset;
    if (data?.displayUp) place(data.displayUp, order.indexOf(data.displayUp) - 1);
    else if (data?.displayDown) place(data.displayDown, order.indexOf(data.displayDown) + 1);
    else if (data?.displayForget) void change(state, root, { action: 'forget', display: data.displayForget });
  });
  section.querySelectorAll<HTMLSelectElement>('[data-display-use]').forEach((select) => select.addEventListener('change', () => {
    void change(state, root, { action: 'use', display: select.dataset.displayUse!, use: select.value as 'always' | 'ask' | 'never' });
  }));
  let dragged: HTMLElement | undefined;
  section.querySelectorAll<HTMLElement>('[data-display-row]').forEach((row) => {
    row.addEventListener('dragstart', (event) => {
      dragged = row;
      row.classList.add('is-dragged');
      event.dataTransfer?.setData('text/plain', '');
    });
    row.addEventListener('dragend', () => {
      row.classList.remove('is-dragged');
      dragged = undefined;
    });
    row.addEventListener('dragover', (event) => {
      if (!dragged) return;
      event.preventDefault();
      if (dragged === row) return;
      const box = row.getBoundingClientRect();
      if (event.clientY < box.top + box.height / 2) row.before(dragged);
      else row.after(dragged);
    });
    row.addEventListener('drop', (event) => {
      if (!dragged) return;
      event.preventDefault();
      const now = [...section.querySelectorAll<HTMLElement>('[data-display-row]')].map((each) => each.dataset.displayRow!);
      place(dragged.dataset.displayRow!, now.indexOf(dragged.dataset.displayRow!));
    });
  });
  return section;
}

/** Beside a game's resolution. */
export function renderGameDisplayHtml(state: AppState, instance: AppInstance, reg: ExecutableRegistration, busy: string): string {
  const { displays } = state;
  if (!displays?.displays.length) return '';
  const own = displays.games[`${instance.instance_id}/${reg.id}`] ?? 'settings';
  const option = (value: string, label: string): string => `<option value="${esc(value)}"${value === own ? ' selected' : ''}>${esc(label)}</option>`;
  return `<label class="game-settings-row"><span>${esc(trText('Display to open on'))}</span>
      <select class="detail-inline-select" data-game-sheet-display="${esc(reg.id)}" data-testid="game-settings-display-${esc(reg.id)}"${busy}>
        ${option('settings', trText('As in the settings'))}
        ${option('mac', trText('This Mac’s display'))}
        ${displays.displays.map(({ id, name }) => option(id, name)).join('')}
      </select>
    </label>
    <div class="community-rec-hint">${esc(trText('Used the next time you open it. If that display is not connected, the settings decide.'))}</div>`;
}

export function wireGameDisplay(state: AppState, root: HTMLElement, view: HTMLElement, instance: AppInstance, reg: ExecutableRegistration): void {
  view.querySelector<HTMLSelectElement>('[data-game-sheet-display]')?.addEventListener('change', (event) => {
    void change(state, root, {
      action: 'game', instance_id: instance.instance_id, registration_id: reg.id, display: (event.currentTarget as HTMLSelectElement).value,
    });
  });
}
