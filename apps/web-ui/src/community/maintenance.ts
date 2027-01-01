import { confirmDotnet } from '../app/operationReview';
import { panelTarget } from '../app/panelTarget';
import { environmentInUse, supportsSnapshots } from '../app/appModel';
import { checkLocal } from './checkLocal';
import { parseRecipe } from './recipe';
import { recipeChangeText } from './gamePanel';
import type { AppState } from '../app/state';
import type { AppInstance, ExeveryBridge } from '../bridge/types';
import { t, trText } from '../i18n';
import { actionFailedMessage, esc } from '../app/uiKit';
import { render } from '../app/render';
import { refreshStateFromBridge } from '../app/sync';
import { notify } from '../app/notifications';
import { applySettings, installComponent, pin, pinned, previewSettings, SettingsChanged, settingsSummary, setupSummary } from './installed';
import { gamePicker } from './play';
import { primary } from './automate';

type MaintenanceBridge = Pick<ExeveryBridge, 'getInstances' | 'createSnapshot' | 'runContainerUtility'>;

export async function updateInstaller(bridge: MaintenanceBridge, app: AppInstance) {
  const id = app.instance_id;
  if (!bridge.createSnapshot || !bridge.runContainerUtility || !primary(app)) throw Error('unavailable');
  async function check() {
    const hits = (await bridge.getInstances()).instances.filter((x) => x.instance_id === id);
    const item = hits[0];
    if (
      hits.length !== 1 ||
      item.created_at !== app.created_at ||
      primary(item)?.path !== primary(app)?.path ||
      !supportsSnapshots(item.prefix_path_override) ||
      item.prefix_path_override !== app.prefix_path_override ||
      item.launch_phase ||
      !['installed', 'stopped'].includes(item.status)
    )
      throw Error(t().snapshots.runningHint);
  }
  await check();
  const backup = await bridge.createSnapshot(id);
  if (!backup.ok || backup.instance_id !== id || !backup.snapshot?.id) throw Error(t().snapshots.failed(''));
  await check();
  // The shell opens a local file picker. A template cannot supply its path.
  const result = await bridge.runContainerUtility({ instance_id: id, utility: 'run_installer' });
  return result.status !== 'cancelled';
}

const busy = new Set<string>();
export function maintenance(state: AppState, root: HTMLElement, app: AppInstance, running: boolean) {
  const setup = pinned(app);
  if (!setup) return;
  const id = app.instance_id;
  const panel = document.createElement('div');
  panel.className = 'recipe-actions';
  panel.innerHTML = `<details ${state.openRecipe === id ? 'open' : ''}><summary>Luau ${setup.revision ? '· v' + Number(setup.revision) : ''}</summary>
   ${setupSummary(setup)}${setup.script ? `<pre translate="no">${esc(setup.script)}</pre>` : ''}
   <p>${esc(running ? t().snapshots.runningHint : t().snapshots.help)}</p>
   <div class="wizard-actions-row"></div></details>`;
  const details = panel.querySelector('details')!;
  details.ontoggle = () => {
    if (details.isConnected) state.openRecipe = details.open ? id : undefined;
  };
  const actions = panel.querySelector('div')!;
  const make = (label: string, action: () => Promise<void>, requiresStop = true, refresh = requiresStop) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'btn-sm';
    if (requiresStop) b.dataset.consequential = '';
    b.textContent = label;
    b.disabled = requiresStop && running;
    b.onclick = async () => {
      if (busy.has(id) || b.disabled || !b.isConnected) return;
      busy.add(id);
      details.inert = true;
      b.textContent = trText('Loading…');
      try {
        await action();
      } catch (error) {
        if (error instanceof SettingsChanged) notify(trText('Review the shared defaults again in the app details.'), 'warning');
        else notify(actionFailedMessage(label, error), 'error');
      } finally {
        busy.delete(id);
        details.inert = false;
        b.textContent = label;
        if (refresh) {
          if (state.snapshots) delete state.snapshots[id];
          await refreshStateFromBridge(state).catch(() => undefined);
          render(root, state);
        }
      }
    };
    actions.append(b);
    return b;
  };
  make(trText('게임 스캔'), () => gamePicker(state, root, setup, id), false);
  const previous = pinned(app, true);
  const currentRules = () => details.isConnected && details.open && JSON.stringify(pinned(app)) === JSON.stringify(setup);
  if (previous?.revision) {
    const note = document.createElement('p');
    note.textContent = trText('Restoring rules keeps your current settings and installed programs.');
    details.insertBefore(note, actions);
    make(trText('Restore rules only') + ' · Luau v' + previous.revision, async () => {
      const mismatch = await checkLocal(state.bridge, previous.requirements);
      if (mismatch) throw Error(mismatch);
      if (!currentRules() || JSON.stringify(pinned(app, true)) !== JSON.stringify(previous)) throw Error('changed');
      if (!pin(app, previous)) throw Error('storage');
    }).dataset.restoreRules = '';
  }
  if (
    setup.script &&
    parseRecipe(setup.script).dotnet &&
    state.bridge.installDotnet &&
    !state.dotnetByInstance?.[id]?.installed
  ) {
    const same = panelTarget(state, app);
    const valid = (): boolean => {
      const entry = state.entries.find(item => item.instance?.instance_id === id);
      return !!entry && same() && currentRules() && !environmentInUse(state, entry);
    };
    const button: HTMLButtonElement = make(trText('Microsoft .NET Framework 넣기'), async () => {
      if (!await confirmDotnet(button, app, app.environment_name || app.display_name || id, valid)) return;
      const mismatch = await checkLocal(state.bridge, setup.requirements);
      if (mismatch) throw Error(mismatch);
      const info = await installComponent(state.bridge, app, valid);
      if (same()) state.dotnetByInstance = { ...state.dotnetByInstance, [id]: info };
    });
  }
  if (settingsSummary(setup) && state.bridge.setContainerConfig) {
    const review = document.createElement('div');
    review.dataset.sharedDefaults = '';
    review.setAttribute('aria-live', 'polite');
    details.append(review);
    make(trText('Preview changes') + ' · ' + trText('Shared defaults'), async () => {
      review.replaceChildren();
      const mismatch = await checkLocal(state.bridge, setup.requirements);
      if (mismatch) throw Error(mismatch);
      const { changes, binding } = await previewSettings(state.bridge, app, setup);
      if (!currentRules()) throw new SettingsChanged();
      if (!changes.length) {
        review.textContent = t().community.nothingToApply;
        return;
      }
      const scope = document.createElement('p');
      scope.textContent = trText('These defaults apply to programs without their own settings in this Windows environment.');
      review.append(scope);
      const list = document.createElement('dl');
      list.className = 'recipe-summary';
      for (const change of changes) {
        const field = document.createElement('dt');
        field.textContent = recipeChangeText(change);
        const programs = document.createElement('dd');
        programs.setAttribute('translate', 'no');
        programs.textContent = change.programs.join(', ') || '—';
        list.append(field, programs);
      }
      review.append(list);
      const confirm = make(trText('Apply shared defaults'), async () => {
        await applySettings(state.bridge, app, setup, binding, () => confirm.isConnected && currentRules());
      });
      confirm.dataset.applyDefaults = '';
      const cancel = document.createElement('button');
      cancel.type = 'button';
      cancel.className = 'btn-sm';
      cancel.textContent = trText('Cancel');
      cancel.onclick = () => { if (!busy.has(id)) review.replaceChildren(); };
      review.append(confirm, cancel);
    }, true, false).dataset.previewDefaults = '';
  }
  if (supportsSnapshots(app.prefix_path_override) && state.bridge.createSnapshot && state.bridge.runContainerUtility) {
    make(t().snapshots.take + ' → ' + trText('Choose installer file…'), async () => {
      await updateInstaller(state.bridge, app);
    });
  }
  return panel;
}
