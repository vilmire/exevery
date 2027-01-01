import { targetFields } from './recipeTarget';
import type { AppState } from '../app/state';
import type { Game } from './gameSettings';
import { workspace } from './settingsCopies';

// Partial commands and pasted text may contain private information. They
// survive navigation in this window but never go to disk or the bridge.
interface Drafts {
  account:string;
  paste?:{text:string; fields:{value:string; checked:boolean; mixed:boolean}[]};
}
const windows=new WeakMap<AppState,Drafts>();
export function drafts(state:AppState) {
  const account=workspace(state);
  const existing=windows.get(state);
  if (existing?.account===account) return existing;
  const created:Drafts={account};
  windows.set(state,created);
  return created;
}

export function targetKey(state:AppState, {instance,reg}:Game) {
  // Older bridges expose the same installation timestamp under installed_at.
  const installation=instance.created_at ? instance : {...instance,created_at:instance.installed_at};
  return JSON.stringify([workspace(state),...targetFields({instance:installation,reg})]);
}

export function keepReview(state:AppState, text:string, host:HTMLElement) {
  const store=drafts(state);
  const inputs=Array.from(host.querySelectorAll('input'));
  const prior=store.paste;
  if (prior?.text===text && prior.fields.length===inputs.length) {
    for (const [index,field] of prior.fields.entries()) {
      inputs[index].value=field.value;
      inputs[index].checked=field.checked;
      inputs[index].indeterminate=field.mixed;
    }
  }
  function snapshot() {
    store.paste=text ? {text, fields:inputs.map(el=>({value:el.value,checked:el.checked,mixed:el.indeterminate}))} : undefined;
  }
  host.oninput=host.onchange=snapshot;
  snapshot();
}
