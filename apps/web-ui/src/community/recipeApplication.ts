import { belongsToLibrary, libraryLabel } from '../app/externalDrives';
import { labelDialog } from '../runtime/dialogFocus';
import { access } from '../app/access';
import { environmentInUse, isInstallingEntry, isRunningEntry, isWaitingForRegistration, unfinishedInstallLabel } from '../app/appModel';
import { showInstallProgress } from '../app/installProgress';
import { launchIntentFor } from '../app/launchedGame';
import { launchRegistration } from '../app/lifecycle';
import { notify } from '../app/notifications';
import { render } from '../app/render';
import type { AppEntry, AppState, CustomInstallWizardState as Wizard } from '../app/state';
import { refreshStateFromBridge } from '../app/sync';
import { resumeInstallation } from '../app/wizard';
import type { AppInstance, ExecutableRegistration } from '../bridge/types';
import { runWindowAction } from '../app/windowsPanel';
import { trText } from '../i18n';
import type { Item } from './library';
import { actionGlyph } from '../app/iconsHtml';
import { button } from './pageKit';
import { reviewStamp, targetFields } from './recipeTarget';
import { workspace } from './settingsCopies';

type Origin = { key:string; owner:string };
type Link = { id:string; created?:string; registration?:string; stamp?:string };
const origins = new WeakMap<Item | Wizard, Origin>();
const prefix = 'exevery.recipeApp.1.';

export function identifyRecipeApp(state:AppState, item:Item, key:string) {
  origins.set(item, {key, owner:workspace(state)});
}

export function inheritRecipeApp(item:Item, selected:Item) {
  const source=origins.get(item);
  if (source) origins.set(selected,source);
}

function origin(wizard:Wizard) {
  return origins.get(wizard) ?? (wizard.communityTemplate && origins.get(wizard.communityTemplate));
}

function links({key,owner}:Origin):Link[] {
  const raw = JSON.parse(localStorage.getItem(prefix + key) ?? '[]');
  if (!Array.isArray(raw)) throw Error();
  return raw.filter(row => row?.owner === owner && typeof row.id === 'string');
}

function record(app:Origin, link:Link) {
  const key = prefix + app.key;
  const rows = JSON.parse(localStorage.getItem(key) ?? '[]');
  if (!Array.isArray(rows)) throw Error();
  const rest = rows.filter(row => row?.owner !== app.owner || row.id !== link.id);
  localStorage.setItem(key, JSON.stringify([{...link,owner:app.owner}, ...rest].slice(0,100)));
}

// Before registration we can show progress, but cannot authorize any launch.
export function rememberInstall(state:AppState, wizard:Wizard, instance?:AppInstance) {
  const app = origin(wizard);
  if (!app || app.owner !== workspace(state) || !wizard.instanceId || wizard.existingEnvironmentId) return;
  if (instance && instance.instance_id !== wizard.instanceId) return;
  try { record(app, {id:wizard.instanceId, created:instance?.created_at}); }
  catch { notify(trText('Could not save a local copy.'), 'warning'); }
}

function stamp(instance:AppInstance, reg:ExecutableRegistration) {
  return reviewStamp([...targetFields({instance,reg}), reg.args, reg.working_dir, reg.launch_override]);
}

export async function bindRegistration(state:AppState, wizard:Wizard, instance?:AppInstance, registration?:string) {
  const app = origin(wizard);
  if (!app || app.owner !== workspace(state) || !registration || !instance?.created_at ||
      instance.instance_id !== wizard.instanceId || !instance.registrations_revision || wizard.existingEnvironmentId) return;
  const matches = instance.registrations?.filter(r => r.id === registration);
  if (matches?.length !== 1 || registration !== instance.primary_registration_id) return;
  try {
    const digest = await stamp(instance, matches[0]);
    if (app.owner !== workspace(state)) return;
    const pending = links(app).find(row => row.id === wizard.instanceId);
    if (pending?.created !== instance.created_at || pending.registration) return;
    record(app,{id:wizard.instanceId,created:instance.created_at,registration,stamp:digest});
  } catch { notify(trText('Could not save a local copy.'), 'warning'); }
}

function confirmTarget(instance:AppInstance, reg:ExecutableRegistration) {
  const dialog = document.createElement('dialog');
  dialog.className = 'community-library';
  dialog.dataset.testid = 'recipe-app-reconnect';
  const title = document.createElement('strong');
  title.textContent = trText('Launch target');
  const name = document.createElement('p');
  name.textContent = instance.display_name;
  name.translate = false;
  const details = document.createElement('pre');
  details.translate = false;
  const reason = document.createElement('p');
  reason.textContent = trText('Review the launch target before linking it to this recipe again.');
  details.textContent = [reg.path, reg.working_dir, reg.args?.length ? trText('Launch arguments are hidden for privacy.') : '', instance.instance_id].filter(Boolean).join('\n');
  const close = button('Cancel',()=>dialog.close());
  close.autofocus = true;
  const actions = document.createElement('footer');
  actions.className = 'wizard-actions-row';
  actions.append(close, button('Link and launch', () => dialog.close('link'), true));
  dialog.append(title, name, reason, details, actions);
  labelDialog(dialog, title, name);
  return new Promise<boolean>(resolve=>{
    dialog.onclose=()=>{ dialog.remove(); resolve(dialog.returnValue==='link'); };
    document.body.append(dialog);
    dialog.showModal();
  });
}

function choose(entries:{id:string; name:string; target?:string; disk?:string}[]) {
  const dialog = document.createElement('dialog');
  dialog.className = 'community-library';
  dialog.dataset.testid = 'recipe-app-target';
  const heading = document.createElement('strong');
  heading.textContent = trText('Launch target');
  const header = document.createElement('header');
  const close = button('', () => dialog.close());
  close.className = 'action-icon panel-close';
  close.innerHTML = actionGlyph('close', trText('닫기'));
  close.autofocus = true;
  header.append(heading, close);
  dialog.append(header);
  labelDialog(dialog, heading);
  for (const {id,name,target,disk} of entries) {
    const row = document.createElement('section');
    const select = button('',()=>dialog.close(id));
    select.translate = false;
    select.textContent = name;
    const detail = document.createElement('small');
    detail.textContent = [disk, target].filter(Boolean).join(' · ') || id;
    select.title = id;
    select.append(detail);
    row.append(select);
    dialog.append(row);
  }
  return new Promise<string>(resolve=>{
    dialog.onclose = ()=>{dialog.remove();resolve(dialog.returnValue);};
    document.body.append(dialog);
    dialog.showModal();
  });
}

async function focus(state:AppState, instance:AppInstance, registration:string) {
  const id = instance.instance_id;
  const listing = await state.bridge.getContainerWindows?.(id);
  if (!listing?.ok || listing.status !== 'running' || listing.instance_id !== id ||
      !instance.active_session_revision || listing.session_revision !== instance.active_session_revision ||
      instance.active_registration_id !== registration) return false;
  const visible = listing.windows.filter(w=>w.visible || w.minimized);
  const front = visible.filter(w=>w.foreground);
  const candidates = front.length ? front : visible;
  if (candidates.length !== 1) return false;
  const target = 'window:' + candidates[0].hwnd;
  return runWindowAction(state,id,target,'focus',undefined,listing);
}

// False falls back to the normal document preview. No path, display name
// or executable from a newly opened document can select a local program.
export async function reopenRecipeApp(state:AppState, root:HTMLElement, key:string, documentText:string):Promise<boolean> {
  const app = {key,owner:workspace(state)};
  const changed = () => notify(trText('The selected app changed. Reopen its settings.'),'warning');
  try {
    const saved = links(app);
    // An install can start before the first sign-in. Carry only unfinished
    // local work forward, never a launch approval from another workspace.
    if (app.owner && !saved.length) {
      saved.push(...links({key,owner:''}).filter(r=>!r.registration && !r.stamp));
    }
    const currentWizard = state.customInstall;
    if (state.customInstallOpen && currentWizard.step !== 'done' && origin(currentWizard)?.key === key && origin(currentWizard)?.owner === app.owner &&
        ['drop','confirm'].includes(currentWizard.step)) {
      state.activePage = 'library';
      render(root,state);
      return true;
    }
    if (!saved.length) return false;
    await refreshStateFromBridge(state);
    if (app.owner !== workspace(state)) return false;
    const current = (row:Link) => state.entries.find(e=>e.instance?.instance_id===row.id &&
      (!row.created || row.created === e.instance.created_at));
    const matches = saved.flatMap<{row:Link;entry?:AppEntry}>(row=>{
      const entry = current(row);
      if (!entry && !row.registration && state.customInstalls?.[row.id]?.step === 'installing')
        return [{row,entry:undefined}];
      if (!entry?.instance || (unfinishedInstallLabel(entry.instance) && !isInstallingEntry(entry) && !isWaitingForRegistration(entry.instance))) return [];
      return [{row,entry}];
    });
    if (!matches.length) return false;
    const id = matches.length === 1 ? matches[0].row.id :
      await choose(matches.map(({row,entry})=>({
        target: entry?.instance?.registrations?.find(reg => reg.id === row.registration)?.path,
        disk: state.prefixLibraries?.filter(library => belongsToLibrary(entry?.instance?.prefix_path_override, library)).map(libraryLabel)[0],
        id:row.id, name:entry?.instance?.display_name ?? state.customInstalls?.[row.id]?.displayName ?? row.id,
      })));
    if (!id) return true;
    let link = matches.find(m=>m.row.id===id)?.row;
    if (!link || app.owner !== workspace(state)) return false;
    let entry = current(link);
    const wizard = state.customInstalls?.[id];
    if (!link.registration) {
      if (wizard?.step === 'done' && wizard.finishingRecipe) return true;
      if (entry && isInstallingEntry(entry)) {
        showInstallProgress(state,root,id,()=>{
          state.activePage = 'library';
          state.customInstallOpen = false;
          render(root,state);
        });
        return true;
      }
      if (wizard?.step === 'installing' || isWaitingForRegistration(entry?.instance)) {
        const resumed = resumeInstallation(state,root,id,entry?.instance?.display_name ?? wizard!.displayName,wizard);
        origins.set(resumed,app);
        if (entry?.instance) rememberInstall(state,resumed,entry.instance);
        return true;
      }
      // A workspace change or an interrupted setup can leave registration
      // committed on disk with no local launch permission.
      const instance = entry?.instance;
      if (!instance?.created_at || !instance.registrations_revision || unfinishedInstallLabel(instance) ||
          !documentText.startsWith('-- Exevery Luau installation ')) return false;
      const registered = instance.registrations?.filter(r=>r.id===instance.primary_registration_id);
      if (registered?.length!==1 || !registered[0].id || !registered[0].path) return false;
      const reg = registered[0];
      const recordAtInstall = await state.bridge.getInstallationRecipe?.(id);
      if (!recordAtInstall || recordAtInstall.instance_id!==id || recordAtInstall.created_at!==instance.created_at ||
          !recordAtInstall.recipe?.authored || recordAtInstall.recipe.authored!==documentText.slice(documentText.indexOf('\n')+1) ||
          app.owner!==workspace(state)) return false;
      const digest = await stamp(instance,reg);
      if (app.owner!==workspace(state) || !await confirmTarget(instance,reg)) return true;
      await refreshStateFromBridge(state);
      entry = current(link);
      const live = entry?.instance;
      if (app.owner!==workspace(state) || !live || live.created_at!==instance.created_at ||
          live.registrations_revision!==instance.registrations_revision || live.primary_registration_id!==reg.id ||
          unfinishedInstallLabel(live)) { changed(); return true; }
      link = {id,created:instance.created_at,registration:reg.id,stamp:digest};
      record(app,link);
    }
    if (!entry?.instance || !link.registration || !link.created || !link.stamp || unfinishedInstallLabel(entry.instance)) return false;
    const what = {slug:entry.app.slug,instance:entry.instance};
    await access().ready(state,what);
    if (app.owner !== workspace(state) || current(link) !== entry || access().refusal(state,root,what)) return true;
    const instance = entry.instance;
    const regs = instance.registrations?.filter(r=>r.id===link.registration);
    if (!instance.registrations_revision || regs?.length !== 1 || instance.primary_registration_id !== link.registration ||
        await stamp(instance,regs[0]) !== link.stamp || current(link)?.instance !== instance || app.owner !== workspace(state)) {
      changed();
      return false;
    }
    if (entry.session.phase === 'opening' || instance.launch_phase || launchIntentFor(id)) return true;
    if (isRunningEntry(entry) || instance.active_session_id) {
      if (!await focus(state,instance,link.registration))
        notify(trText('Could not bring the window on screen.'),'warning',{destination:{instanceId:id}});
      return true;
    }
    if (environmentInUse(state,entry) || !state.bridge.launchContainerMetal) { changed(); return true; }
    state.activePage = 'library';
    render(root,state);
    await launchRegistration(state,entry,root,link.registration);
    return true;
  } catch {
    changed();
    return true;
  }
}
