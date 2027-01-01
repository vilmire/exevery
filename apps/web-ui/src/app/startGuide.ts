import { recipeTab } from '../community/tab';
import { actionGlyph } from './iconsHtml';
import { openNewCustomInstall, type AppEntry, type AppState } from './state';
import { trText } from '../i18n';
import { openCommunity } from '../community/page';
import { librarySymbol } from './libraryPresentation';
import { isInstallInProgress, isRunningEntry, resolveAppArchetype, unfinishedInstallLabel } from './appModel';
import { launchedGame } from './launchedGame';
import { launchRegistration, doOpen } from './lifecycle';
import { shelfOrder, shelfItems, type ShelfItem } from './shelfItems';
import { availableSources } from './shelfSources';
import { setupStep } from './parts';
import { renderRuntimeCard, runtimeMissing } from './runtimePreparation';
import { notify } from './notifications';
import { markPlayTipsSeen, playTips } from './playTips';
import { render } from './render';
import { esc } from './uiKit';

/**
 * The library's start guide: what a new Mac still needs before the first game
 * runs, each step with its real state and its own button. It holds the cards
 * that ask for the same things, so nothing is on the page twice.
 */
const KEY = 'exevery.ui.start-guide';
/** `on`: a new user's, until the first game runs. `open`: asked for in Settings, until closed. */
type Shown = 'on' | 'open' | 'closed';
type StepState = 'done' | 'busy' | 'now' | 'todo';

function read(): Shown | null {
  try { return localStorage.getItem(KEY) as Shown | null; } catch { return 'closed'; }
}
function write(value: Shown): void {
  try { localStorage.setItem(KEY, value); } catch { /* private window: it is not shown there */ }
}

export function openStartGuide(state: AppState, root: HTMLElement): void {
  write('open');
  // They are at the end of the guide.
  markPlayTipsSeen();
  state.activePage = 'library';
  state.customInstallOpen = false;
  state.libraryDetailOpen = false;
  render(root, state);
}

const added = (entry: AppEntry): boolean =>
  Boolean(entry.instance) && !unfinishedInstallLabel(entry.instance!) && !isInstallInProgress(entry);

function shown(state: AppState, played: boolean): Shown {
  const stored = read();
  if (stored === 'open' || stored === 'closed') return stored;
  // Someone who already has apps, or has started one, knows the way.
  const next = played || (stored === null && state.entries.some((entry) => entry.instance)) ? 'closed' : 'on';
  if (next !== stored) write(next);
  return next;
}

export function firstChoicesHtml(): string {
  return `<div class="first-choices">
    <button type="button" class="wizard-choice" data-guide="file">${librarySymbol('file')}<b>${esc(trText('Choose installer file…'))}</b></button>
    <button type="button" class="wizard-choice" data-guide="folder">${librarySymbol('folder')}<b>${esc(trText('Choose portable folder…'))}</b></button>
  </div>`;
}

export function wireFirstChoices(body: HTMLElement, state: AppState, root: HTMLElement): void {
  for (const choice of ['file', 'folder']) {
    body.querySelector(`[data-guide="${choice}"]`)?.addEventListener('click', () => {
      openNewCustomInstall(state);
      render(root, state);
      // Reuse the wizard's picker. Reopening a pending recipe or draft must not change its source.
      const wizard = state.customInstall;
      if (wizard.step !== 'drop' || wizard.primaryPath || wizard.environmentCode || wizard.launcherCatalogId || wizard.webStart || wizard.launcherSetup || wizard.existingEnvironmentId) return;
      root.querySelector<HTMLButtonElement>(`[data-wizard-drop] [data-wizard-action="choose-${choice}"]`)?.click();
    });
  }
}

function addBody(state: AppState, root: HTMLElement): HTMLElement {
  const body = document.createElement('div');
  body.innerHTML = `
    ${firstChoicesHtml()}
    <div class="start-guide-actions">
      ${recipeTab() ? `<button type="button" class="btn-sm library-community" data-guide="community">${librarySymbol('community')}${esc(trText('Community'))}</button>` : ''}
      ${availableSources(state).map((s) => `<button type="button" class="btn-sm" data-guide="${s.id}">${esc(trText(s.addLabel))}</button>`).join('')}
    </div>`;
  wireFirstChoices(body, state, root);
  body.querySelector('[data-guide="community"]')?.addEventListener('click', () => openCommunity(state, root));
  for (const s of availableSources(state)) {
    body.querySelector(`[data-guide="${s.id}"]`)?.addEventListener('click', () => s.openPage(state, root));
  }
  return body;
}

function start(state: AppState, root: HTMLElement, item: ShelfItem, button: HTMLButtonElement): void {
  if (item.entry && item.regId && state.bridge.launchContainerMetal) void launchRegistration(state, item.entry, root, item.regId);
  else if (item.entry) void doOpen(state, item.entry, root, button);
}

function playBody(state: AppState, root: HTMLElement, item: ShelfItem): HTMLElement {
  const body = document.createElement('div');
  const running = Boolean(item.entry && isRunningEntry(item.entry));
  const launcher = item.kind === 'launchers';
  // A game's launcher may be open already; only the game itself counts.
  const waiting = item.regId ? Boolean(launchedGame(item.entry?.instance)) : running;
  body.innerHTML = `
    <p>${esc(trText(launcher ? 'Sign in to the launcher and install a game in it. The game then appears in this library.' : 'It opens in its own window. Later, start it from its tile here.'))}</p>
    ${waiting ? '' : `<div class="start-guide-target"><strong translate="no">${esc(item.title)}</strong><button type="button" class="btn-primary" data-guide="play">${esc(trText('열기'))}</button></div>`}`;
  body.querySelector<HTMLButtonElement>('[data-guide="play"]')?.addEventListener('click', (event) =>
    start(state, root, item, event.currentTarget as HTMLButtonElement));
  return body;
}

/** A game, not only its launcher, has run. */
export const hasPlayed = (items: ShelfItem[]): boolean =>
  items.some((item) => item.kind !== 'launchers' && item.recent !== Infinity);

/** The guide, or nothing when it is not wanted. */
export function renderStartGuide(state: AppState, root: HTMLElement): HTMLElement | undefined {
  // Not known yet: a step would be ticked for a moment.
  if (state.bridge.getRuntimePreparation && !state.runtimePreparation) return undefined;
  const items = shelfOrder(shelfItems(state, root), () => false);
  const played = hasPlayed(items.filter(item => !item.external));
  const mode = shown(state, played);
  if (mode === 'closed') return undefined;
  const setup = setupStep();
  setup?.watch(() => render(root, state));
  const prepared = setup?.progress() ?? 'none';
  if (prepared === 'unknown') return undefined;

  const missing = runtimeMissing(state);
  const installing = state.entries.find((entry) => entry.instance && isInstallInProgress(entry));
  // A game discovered outside Exevery does not register a Windows program.
  const target = items.find(item => !item.external && item.entry && added(item.entry));
  const game = target?.entry && resolveAppArchetype(target.entry.app, target.entry.instance) === 'game-launcher';
  const steps: { id: string; title: string; state: StepState; body?: () => HTMLElement | undefined }[] = [
    { id: 'runtime', title: 'Windows 런타임을 설치하세요', state: !missing ? 'done' : state.runtimePreparation?.state === 'preparing' ? 'busy' : 'todo',
      body: () => renderRuntimeCard(state, root) },
    ...(!setup || prepared === 'none' ? [] : [{ id: setup.id, title: setup.title, state: prepared === 'done' ? 'done' as const : 'todo' as const,
      body: () => setup.guide() }]),
    { id: 'app', title: 'Add a game launcher or an app', state: installing ? 'busy' : target ? 'done' : 'todo',
      body: () => installing || missing ? undefined : addBody(state, root) },
    { id: 'play', title: game ? 'Start your first game' : 'Open your first app', state: played ? 'done' : 'todo', body: () => target && playBody(state, root, target) },
  ];
  const next = steps.find((step) => step.state === 'todo' && (!installing || step.id !== 'play'));
  if (next) next.state = 'now';

  const guide = document.createElement('section');
  guide.className = 'start-guide';
  guide.dataset.testid = 'start-guide';
  guide.setAttribute('aria-labelledby', 'start-guide-title');
  guide.innerHTML = `
    <div class="start-guide-head">
      <h2 id="start-guide-title" data-view-heading tabindex="-1">${esc(trText('Get started with Exevery'))}</h2>
      <button type="button" class="action-icon panel-close" data-guide="close" data-testid="start-guide-close">${actionGlyph('close', trText('닫기'))}</button>
    </div>
    <ol>${steps.map((step, i) => `
      <li data-step="${step.id}" data-state="${step.state}"${step.state === 'now' ? ' aria-current="step"' : ''}>
        <span class="start-guide-mark" aria-hidden="true">${step.state === 'done' ? '✓' : i + 1}</span>
        <div class="start-guide-step"><h3>${esc(trText(step.title))}${step.state === 'done' ? `<span class="sr-only"> – ${esc(trText('Done'))}</span>` : ''}</h3></div>
      </li>`).join('')}</ol>`;
  for (const step of steps) {
    if (step.state !== 'now' && step.state !== 'busy') continue;
    const body = step.body?.();
    if (body) guide.querySelector(`[data-step="${step.id}"] .start-guide-step`)!.append(body);
  }
  if (mode === 'open') {
    guide.append(playTips(game ? 'game' : 'app'));
    guide.insertAdjacentHTML('beforeend', `<div class="start-guide-actions"><button type="button" class="btn-sm" data-help="first-game">${esc(trText('Open Help'))}</button></div>`);
  }
  guide.querySelector('[data-guide="close"]')!.addEventListener('click', () => {
    write('closed');
    // Closing it is an answer to all it asked; Settings has both.
    setup?.postpone();
    if (mode === 'on') notify(trText('Settings → General opens the start guide again.'), 'info');
    render(root, state);
  });
  return guide;
}
