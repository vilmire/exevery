import { installSignal } from './recipeEvents';
import type { AppState, CustomInstallWizardState as Wizard } from './state';
import type { ContainerWindowsResponse } from '../bridge/types';
import { setupMessage } from '../community/setupMessage';
import { trText } from '../i18n';
import { labelDialog } from '../runtime/dialogFocus';
import { actionFailedMessage, esc } from './uiKit';
import { notify } from './notifications';
import { installationNotice, type InstallStage } from '../community/rules';
import { parseRecipe } from '../community/recipe';
import { installationOptions } from '../community/installOptions';
import { changeBackground, backgroundTarget } from './background';
import { shelfItems } from './shelfItems';

export function recipeOptions(wizard: Wizard) {
  return installationOptions(wizard.launcherSetup?.script ?? wizard.communityTemplate?.script);
}

const open = new WeakMap<Wizard,HTMLDialogElement>();
const seen = new WeakMap<Wizard,Set<InstallStage>>();
const inline = new WeakMap<Wizard,{stage:InstallStage, message:string}>();
const labels = new WeakMap<Wizard,HTMLElement>();

function updateLabel(wizard:Wizard) {
  const label = labels.get(wizard);
  if (!label) return;
  const entry = inline.get(wizard);
  const phase = entry?.stage === 'install_ready' ? 'ready_to_finish' : 'installing';
  const text = entry && wizard.installPhase === phase ? setupMessage(entry.message).text : '';
  if (label.textContent !== text) label.textContent = text;
  label.hidden = !text;
}

export function bindGuidance(wizard:Wizard, label:HTMLElement) {
  labels.set(wizard,label);
  updateLabel(wizard);
}

export function resetGuidance(wizard:Wizard) {
  inline.delete(wizard);
  updateLabel(wizard);
  labels.delete(wizard);
  open.get(wizard)?.close();
  seen.delete(wizard);
}

function ask(wizard:Wizard, notice?:string, picker=false):Promise<boolean> {
  const question = trText(picker ? 'Add an existing EXE to this environment without copying it?' : 'Add this app to Applications on your Mac?');
  const add = trText(picker ? 'Choose EXE…' : 'Add to Applications');
  const dialog = document.createElement('dialog');
  dialog.className = 'wizard-registration-dialog';
  dialog.dataset.recipePrompt = notice ? 'notice' : picker ? 'program' : 'shortcut';
  dialog.innerHTML = '<h2 tabindex="-1" autofocus translate="no">'+esc(wizard.displayName)+'</h2>'+
    '<p translate="no">'+esc(notice ?? question)+'</p><div class="wizard-actions">'+
    (notice ? '' : '<button type="button" class="btn-sm" data-skip>'+esc(trText('Not now'))+'</button>')+
    '<button type="button" class="btn-primary" data-accept>'+esc(notice ? trText('OK') : add)+'</button></div>';
  labelDialog(dialog, dialog.querySelector('h2')!, dialog.querySelector('p')!);
  document.body.append(dialog);
  open.set(wizard,dialog);
  return new Promise(resolve=>{
    dialog.onkeydown = e=>{ if (e.key==='Escape') e.stopPropagation(); };
    dialog.querySelector('[data-skip]')?.addEventListener('click',()=>dialog.close());
    dialog.querySelector('[data-accept]')!.addEventListener('click',()=>dialog.close('yes'));
    dialog.onclose = ()=>{
      if (open.get(wizard) === dialog) open.delete(wizard);
      dialog.remove();
      resolve(dialog.returnValue === 'yes');
    };
    dialog.showModal();
  });
}

export async function guidance(state:AppState,wizard:Wizard,stage:InstallStage) {
  if (seen.get(wizard)?.has(stage)) return;
  const source = wizard.launcherSetup?.script ?? wizard.communityTemplate?.script;
  if (!source?.includes('on.'+stage+'(')) return;
  const rule = source.split('\n').map(line=>installationNotice.exec(line)).find(match=>match?.[1]===stage);
  if (!rule || !rule[2].trim()) return;
  if (wizard.launcherSetup && !parseRecipe(source).notices?.[stage]) return;
  const shown = seen.get(wizard) ?? new Set<InstallStage>();
  shown.add(stage);
  seen.set(wizard,shown);
  const active = wizard===state.customInstall && state.customInstallOpen && (wizard.recipeDialog || state.activePage==='library');
  const message = setupMessage(rule[2]);
  const persistent = message.known && stage !== 'installed';
  if (persistent) {
    inline.set(wizard,{stage,message:rule[2]});
    updateLabel(wizard);
  }
  const acknowledge = active && !persistent && rule[3]==='true';
  notify(message.text,'info',{subject:wizard.displayName,toast:!acknowledge});
  if (acknowledge) {
    open.get(wizard)?.close();
    await ask(wizard,message.text);
  }
}

export function installerWindow(state:AppState, listing:ContainerWindowsResponse) {
  const wizard = state.customInstall;
  if (wizard.step!=='installing' || wizard.installPhase!=='installing' || !state.customInstallOpen ||
      wizard.instanceId!==listing.instance_id || !listing.ok || listing.status!=='running') return;
  if (listing.windows.some(w=>w.visible && !w.minimized && w.width>=32 && w.height>=32 && w.exe &&
    !/^(?:explorer|services|winedevice|wineboot|plugplay|rpcss)\.exe$/i.test(w.exe))) {
    void installSignal(state,wizard,'installer_window',{},wizard);
    void guidance(state,wizard,'installer_window');
  }
}

export async function registeredOptions(state:AppState,root:HTMLElement,wizard:Wizard) {
  const options = recipeOptions(wizard);
  if (options.background && state.bridge.setLibraryBackground) {
    const item = shelfItems(state,root).find(i=>i.instanceId===wizard.instanceId && (!i.regId || i.regId==='main'));
    const reviewed = item && backgroundTarget(state,item);
    if (item && reviewed) {
      try {
        await changeBackground(state,item,{action:'installed',path:options.background,source:'own'},reviewed);
      } catch (error) { notify(actionFailedMessage('Setting the background', error),'warning',{subject:wizard.displayName}); }
    }
  }
  if (options.choose_program==='ask' && state.bridge.runContainerUtility && !wizard.webStart &&
      state.customInstall===wizard && state.customInstallOpen && (wizard.recipeDialog || state.activePage==='library') && wizard.instanceId &&
      await ask(wizard,undefined,true) && state.customInstall===wizard && state.customInstallOpen) {
    try {
      const created = state.entries?.find(e=>e.instance?.instance_id===wizard.instanceId)?.instance?.created_at;
      await state.bridge.runContainerUtility({instance_id:wizard.instanceId,utility:'add_program',expected_created_at:created});
    } catch (error) { notify(actionFailedMessage('EXE registration', error),'warning',{subject:wizard.displayName}); }
  }
  if (options.shortcut!=='ask' || !state.bridge.runContainerUtility || wizard.webStart ||
      state.customInstall!==wizard || !state.customInstallOpen || (!wizard.recipeDialog && state.activePage!=='library')) return false;
  return await ask(wizard) && state.customInstall===wizard && state.customInstallOpen;
}
