import { installSignal } from '../app/recipeEvents';
import { labelDialog } from '../runtime/dialogFocus';
import { recipePrograms } from '../app/gameExe';
import { setupMessage } from './setupMessage';
import { parseRecipe } from './recipe';
import { actionGlyph } from '../app/iconsHtml';
import { checkLocal } from './checkLocal';
import { notify } from '../app/notifications';
import type { AppState } from '../app/state';
import type { AppInstance } from '../bridge/types';
import { refreshStateFromBridge } from '../app/sync';
import { launchRegistration } from '../app/lifecycle';
import { launchIntentFor, launchedGame } from '../app/launchedGame';
import { esc } from '../app/uiKit';
import { trText } from '../i18n';
import { LauncherPlan, primary, type LauncherSetup, type Target } from './automate';

// A job only owns its dialog and observation timer. Closing it never stops a game.
export async function gamePicker(
  state: AppState,
  root: HTMLElement,
  setup: LauncherSetup,
  instanceId: string,
  open = false,
) {
  if (document.querySelector('[data-luau-games]')) return;
  const mismatch = await checkLocal(state.bridge, setup.requirements);
  if (mismatch) { notify(mismatch,'error'); return; }
  if (document.querySelector('[data-luau-games]')) return;
  const plan = new LauncherPlan(setup.id,undefined,setup.script);
  const rules = setup.script ? parseRecipe(setup.script) : undefined;
  const {reserved} = recipePrograms(rules?.games ?? []);
  const dialog = document.createElement('dialog');
  dialog.className = 'community-library';
  dialog.dataset.luauGames = instanceId;
  const target = state.entries.find(e => e.instance?.instance_id === instanceId)?.instance?.display_name || instanceId;
  dialog.innerHTML = `<header><strong>${esc(trText('게임 스캔'))}</strong><button class="action-icon panel-close" data-close>${actionGlyph('close', trText('닫기'))}</button></header>
    <p translate="no">${esc(target)}</p>
    <p data-launcher-tip hidden translate="no" aria-live="polite"></p>
    <div class="wizard-actions-row">
    <button class="btn-sm" data-open>${esc(trText('Open launcher'))}</button>
    <button class="btn-sm" data-scan>${esc(trText('게임 스캔'))}</button>
    <button class="btn-sm" data-add>${esc(trText('Choose executable…'))}</button>
    </div><div data-links></div><div data-drives></div><p role="status"></p>
    <input type="search" class="installer-path-input" hidden placeholder="${esc(trText('Search apps…'))}" aria-label="${esc(trText('Search apps'))}">
    <section></section>`;
  const status = dialog.querySelector<HTMLElement>('[role=status]')!;
  const games = dialog.querySelector('section')!;
  const filter = dialog.querySelector<HTMLInputElement>('input[type=search]')!;
  function search() {
    const term = filter.value.trim().toLowerCase();
    for (const row of games.querySelectorAll<HTMLButtonElement>('[data-game-kind]')) {
      row.hidden = !row.textContent?.toLowerCase().includes(term);
    }
    const group = games.querySelector<HTMLDetailsElement>('[data-unverified]');
    if (!group) return;
    group.hidden = !group.querySelector('[data-game-kind]:not([hidden])');
    if (term) group.open = true;
  }
  filter.oninput = search;
  const button = (key: string) => dialog.querySelector<HTMLButtonElement>(`[data-${key}]`)!;
  labelDialog(dialog, dialog.querySelector('header strong')!, dialog.querySelector('p')!);
  dialog.querySelector<HTMLButtonElement>('[data-close]')!.autofocus = true;
  document.body.append(dialog);
  let timer: number | undefined,
    busy = false;
  const current = () => dialog.open;
  const stop = () => window.clearTimeout(timer);
  dialog.onclose = () => {
    stop();
    dialog.remove();
  };
  button('close').onclick = () => dialog.close();
  dialog.showModal();
  const lock = (on: boolean) => {
    busy = on;
    games.inert = on;
    dialog.querySelector<HTMLElement>('[data-links]')!.inert = on;
    for (const key of ['open', 'scan', 'add']) button(key).disabled = on;
  };
  const entry = () => {
    const found = state.entries.find((e) => e.instance?.instance_id === instanceId);
    if (!found?.instance || !current() || !primary(found.instance)) throw Error('instance');
    return found;
  };
  async function refresh() {
    await refreshStateFromBridge(state);
    return entry().instance!;
  }
  async function task(fn: () => Promise<void>) {
    if (busy || !current()) return;
    stop();
    lock(true);
    status.textContent = trText('Loading…');
    try {
      await fn();
    } catch {
      if (current()) status.textContent = trText('Check the executable before continuing.');
    } finally {
      lock(false);
    }
  }
  async function watch(reg: string, deadline: number) {
    const app = await refresh();
    const result = await plan.observe(app, reg, Date.now() >= deadline);
    if (!current()) return;
    if (result === 'running') {
      status.textContent = trText('Game process detected.');
      return;
    }
    if (result === 'unconfirmed') {
      status.textContent = trText('Game start not confirmed. Check the launcher.');
      return;
    }
    status.textContent = trText('Waiting for the game…');
    timer = window.setTimeout(() => void task(() => watch(reg, deadline)), 2000);
  }
  async function play(app: AppInstance, target: Target) {
    if (!state.bridge.launchContainerMetal || launchIntentFor(instanceId)) throw Error('busy');
    const binding = await plan.resolve(state.bridge, app, target, current);
    if (!current()) return;
    const live = entry();
    live.instance = binding.instance;
    if (launchedGame(live.instance) || launchIntentFor(instanceId)) throw Error('busy');
    games.replaceChildren();
    filter.hidden = true;
    await launchRegistration(state, live, root, binding.registration);
    if (!current()) return;
    if (live.actionFeedback?.cls === 'is-error') {
      status.textContent = live.actionFeedback.message;
      return;
    }
    await watch(binding.registration, Date.now() + 120000);
  }
  // Connecting a scheme changes the Mac's handler. Show each association
  // separately and only accept an unambiguous binding to this instance.
  async function links() {
    const host = dialog.querySelector<HTMLElement>('[data-links]')!;
    host.replaceChildren();
    const { getWebLinks, claimWebLink } = state.bridge;
    if (!getWebLinks || !claimWebLink) return;
    const available = await getWebLinks().catch(() => undefined);
    if (!current() || !available?.ok) return;
    for (const row of available.links) {
      if (row.handled_by_exevery || row.instances.length !== 1 || row.instances[0].instance_id !== instanceId)
        continue;
      const b = document.createElement('button');
      b.className = 'btn-sm';
      b.textContent = trText('Connect link') + ' · ' + row.scheme + ' → Exevery';
      b.onclick = () =>
        void task(async () => {
          const check = (await getWebLinks()).links.filter((item) => item.scheme === row.scheme);
          if (
            !current() ||
            check.length !== 1 ||
            check[0].handled_by_exevery ||
            check[0].instances.length !== 1 ||
            check[0].instances[0].instance_id !== instanceId ||
            check[0].instances[0].handler_path !== row.instances[0].handler_path
          )
            throw Error('changed');
          state.webLinks = await claimWebLink(row.scheme);
          if (current()) await scan();
        });
      host.append(b);
    }
  }
  function showGuidance(app:AppInstance, opening: boolean) {
    if (!rules) return;
    const main = primary(app);
    const ready = app.registrations?.some(reg=>reg.id!==main?.id &&
      rules.games.includes((reg.path ?? '').split(/[\\/]/).pop()!.normalize('NFC').toLowerCase()));
    const running = app.status==='running' && main && app.active_registration_id===main.id;
    if (running) void installSignal(state,setup,'launcher_first_run');
    if (ready) void installSignal(state,setup,'game_ready');
    if (!rules.notices) return;
    const note = ready ? rules.notices.game_ready : running || opening ? rules.notices.launcher_first_run : undefined;
    const tip = dialog.querySelector<HTMLElement>('[data-launcher-tip]')!;
    tip.hidden = !note;
    tip.textContent = note ? setupMessage(note).text : '';
  }
  // Only a recipe that asks for other drives shows the choice.
  function drives(app: AppInstance) {
    const host = dialog.querySelector<HTMLElement>('[data-drives]')!;
    host.replaceChildren();
    if (app.drive_access === undefined || !state.bridge.scanContainerGames) return;
    const label = document.createElement('label');
    label.className = 'installer-consent';
    const input = document.createElement('input');
    input.type = 'checkbox';
    input.setAttribute('role', 'switch');
    input.checked = app.drive_access;
    input.onchange = () => void task(async () => {
      await state.bridge.scanContainerGames!(instanceId, input.checked);
      if (current()) await scan(false, true);
    });
    label.append(input, trText('Let this recipe read connected drives to find installed games'));
    host.append(label);
  }
  async function scan(start = false, explicit = false) {
    games.replaceChildren();
    filter.hidden = true;
    let app = await refresh();
    let opening = false;
    dialog.querySelector('strong')!.textContent = app.display_name;
    if (start) {
      const action = await plan.open(app);
      if (!current()) return;
      if (action === 'open') {
        if (!state.bridge.launchContainerMetal) throw Error('bridge');
        const live = entry();
        await installSignal(state,setup,'before_launch');
        if (!current()) return;
        await launchRegistration(state, live, root, primary(app)!.id, () => {
          opening = true;
          if (current()) showGuidance(app, true);
        });
        if (!current()) return;
        if (live.actionFeedback?.cls === 'is-error') {
          status.textContent = live.actionFeedback.message;
          return;
        }
        app = await refresh();
      }
    }
    const [found] = await Promise.all([plan.discover(state.bridge, app), links()]);
    if (!current()) return;
    drives(app);
    showGuidance(app, opening);
    // On first launch, a file scan also finds the launcher's own tools.
    // Keep manual discovery available when the recipe names no game.
    const guided = !explicit && rules?.notices?.launcher_first_run && !rules.games.length;
    const targets = guided ? found.filter(target => target.kind !== 'candidate') : found;
    const playing = launchedGame(app);
    const verified = targets.filter(target => target.kind !== 'candidate');
    const candidates = targets.filter(target => target.kind === 'candidate');
    status.textContent =
      playing?.state === 'running'
        ? playing.registration.label
        : guided && !targets.length ? '' : trText(verified.length ? 'Choose a game to start.'
          : app.drive_access === false ? 'No game found. This recipe is not allowed to read other drives.'
          : 'No game found. Scan again after installation.');
    if (reserved.length) {
      const reason = [reserved.join(', '), trText('Recipes unavailable for reserved program names')].join(' · ');
      status.textContent = targets.length || playing ? [status.textContent, reason].join(' · ') : reason;
    }
    // Programs nothing vouches for are often the launcher's own helpers: they
    // stay folded away until asked for.
    const unverified = document.createElement('details');
    unverified.dataset.unverified = '';
    const summary = document.createElement('summary');
    summary.textContent = trText('Unverified programs');
    unverified.append(summary);
    button('open').classList.toggle('btn-primary', !verified.length && !playing);
    for (const target of [...verified, ...candidates]) {
      if (target === candidates[0]) games.append(unverified);
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'candidate-row';
      b.dataset.gameKind = target.kind;
      b.innerHTML = `<div class="candidate-name" translate="no">${esc(target.label)}</div>
        <div class="candidate-path" translate="no">${esc(target.path)}</div>`;
      b.disabled = !!playing;
      b.onclick = () => void task(() => play(app, target));
      (target.kind === 'candidate' ? unverified : games).append(b);
    }
    filter.hidden = targets.length < 5;
    if (filter.hidden) filter.value = '';
    search();
    if (!playing && app.status === 'running' && Date.now() < until && !targets.length)
      timer = window.setTimeout(() => void task(() => scan(false, explicit)), 15000);
  }
  let until = Date.now() + 120000;
  button('open').onclick = () => void task(() => scan(true));
  button('scan').onclick = () =>
    void task(() => {
      until = Date.now() + 120000;
      return scan(false, true);
    });
  button('add').onclick = () =>
    void task(async () => {
      if (!state.bridge.runContainerUtility) throw Error('unavailable');
      await state.bridge.runContainerUtility({ instance_id: instanceId, utility: 'add_program' });
      if (current()) await scan(false, true);
    });
  await task(() => scan(open));
}
