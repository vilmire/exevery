import { runDecision } from '../community/run';
import { filePlan } from '../community/installationFile';
import { localSources } from '../community/own';
import { notify } from './notifications';
import type {AppState,CustomInstallWizardState as Wizard} from './state';
import { recipeTab } from '../community/tab';
import type { Item } from '../community/library';
import { workspace } from '../community/settingsCopies';

const sources=new WeakMap<object,Item|string>();
const delivered=new WeakMap<object,Set<string>>();
const onReady=new WeakMap<object,()=>void>();
const forms=new WeakMap<object,AbortController>();
const pending=new WeakMap<object,Promise<void>>();

export function beginEvents(owner:object,item?:Item|string,ready?:()=>void) {
  forms.get(owner)?.abort();
  forms.set(owner,new AbortController());
  onReady.delete(owner);
  if (ready) onReady.set(owner,ready);
  delivered.delete(owner);
  pending.delete(owner);
  if (item) sources.set(owner,item);
  else sources.delete(owner);
}

export function installSignal(state:AppState,owner:object,name:string,fields:Record<string,unknown>={},wizard?:Wizard) {
  const dispatch=recipeTab()?.installEvent ?? (async (_:AppState,item:Item|string,name:string,fields:Record<string,unknown>)=>{
    const from=typeof item==='string'?item:localSources.get(item);
    if (!from || !from.includes('on.'+name+'(')) return false;
    const handler=filePlan(from).handlers.get(name);
    if (!handler) return false;
    const answer=await runDecision({installEvent:{name,handler,fields}},result=>{
      if (!Array.isArray(result) || typeof result[0]!=='string' || typeof result[1]!=='boolean') throw Error('event');
      return {message:result[0],request:result[1]};
    });
    if (valid() && answer.message) notify(answer.message);
    return answer.request;
  });
  const item=sources.get(owner);
  if (!dispatch || !item) return;
  const session=workspace(state);
  const sent=delivered.get(owner)??new Set<string>();
  const key=name==='install_check'?name+fields.readyToFinish:name;
  if (sent.has(key)) return;
  sent.add(key);
  delivered.set(owner,sent);
  const valid=()=>workspace(state)===session && delivered.get(owner)===sent && sources.get(owner)===item;
  if (['installed','install_failed','install_cancelled'].includes(name)) forms.get(owner)?.abort();
  const task=(pending.get(owner)??Promise.resolve()).then(async()=>{
    if (!valid()) return;
    const requested=['install_started','installer_window','install_ready'].includes(name)
      ? await dispatch(state,item,name,fields,forms.get(owner)?.signal)
      : await dispatch(state,item,name,fields);
    if (!requested || !wizard || !valid() || wizard.step!=='installing' || !wizard.instanceId) return;
    const id=wizard.instanceId;
    const {instances}=await state.bridge.getInstances();
    if (!valid() || wizard.step!=='installing' || wizard.instanceId!==id || state.customInstalls?.[id]!==wizard) return;
    // A recipe can request verification but only the host can offer Finish.
    const row=instances.find(i=>i.instance_id===id);
    if (row?.install_phase==='ready_to_finish' && !['cancelled','install_failed','install_cleanup_unresolved','installed'].includes(row.status)
        && !['failed','cancelled'].includes(row.onboarding_state??'') && wizard.primaryKind==='installer-file' &&
        (wizard.installPhase==='installing' || wizard.installPhase==='ready_to_finish')) {
      if (wizard.installPhase==='installing') onReady.get(owner)?.();
      void installSignal(state,owner,'install_ready',{readyToFinish:true},wizard);
    }
  }).catch(()=>{/* Recipe feedback must not change the installation outcome. */});
  pending.set(owner,task);
  return task;
}
