import { gameLayoutKey, LAUNCHER_EXES } from '../app/gameExe';
import { isStoreLauncherTarget } from '../app/appModel';
import { targetStamp } from './recipeTarget';
import { t, trText } from '../i18n';
import type { AppState } from '../app/state';
import { refreshStateFromBridge } from '../app/sync';
import { showToast } from '../app/uiKit';
import { render } from '../app/render';
import { button } from './pageKit';
import { targetKey } from './recipeDrafts';
import { mountApplied, recipeHint, recordName, type Removal } from './appliedRecipes';
import type { Game } from './gameSettings';
import { recipeExtension } from './recipeExtension';
import type { GameRecipeCommands } from '../bridge/types';

export function reservedRecipeNotice({instance, reg}: Game) {
  if (reg.source && reg.source !== 'user_selected') return;
  if (!LAUNCHER_EXES.has(gameLayoutKey(reg.path) ?? '')) return;
  if (reg.id === (instance.primary_registration_id ?? 'main') &&
      (instance.container_config?.game_launcher || isStoreLauncherTarget(instance.profile_slug))) return;
  const name = reg.path.split(/[\\/]/).pop();
  return [name, trText('Recipes unavailable for reserved program names')].join(' · ');
}

export function panelTitle() {
  return trText(recipeExtension()?.title ?? 'Settings history');
}

function fieldName(key:string) {
  const m=t().community;
  const labels:Record<string,string>={
    renderer:m.renderer, args:m.launchArgs, memory:trText('그래픽 메모리'),
    fps:trText('프레임 제한'), resolution:trText('Resolution'), scale:trText('렌더 배율'),
    latency:trText('저지연 전체 화면'), scaling:trText('화면 확대 방식'), queue:trText('D3D11 프레임 큐 깊이'),
    windowsVersion:trText('Windows compatibility mode'), iniVsync:trText('VSync (INI)'),
    controller:trText('Controller'), keys:trText('Key mapping'),
  };
  return labels[key] ?? key;
}

function settingValue(value:unknown):string {
  if (value==null) return '—';
  if (value==='wined3d') return 'WineD3D';
  if (value==='dxmt') return 'DXMT';
  if (value==='native') return trText('원래 크기');
  if (value==='auto') return trText('Automatic');
  if (typeof value==='boolean') return trText(value ? '켬':'끔');
  if (Array.isArray(value)) return value.map(settingValue).join(' ');
  if (typeof value==='object') return Object.entries(value).map(([key,v])=>key+' → '+settingValue(v)).join(', ');
  return String(value);
}

export function recipeChangeText(change:{field:string; before:unknown; after:unknown}) {
  return fieldName(change.field)+' · '+settingValue(change.before)+' → '+settingValue(change.after);
}

type Command = GameRecipeCommands['history'];

export function gamePanel(state:AppState,root:HTMLElement,host:HTMLElement,game:Game):void {
  const extension=recipeExtension();
  if (extension) return extension.panel(state,root,host,game);
  const send=state.bridge.gameRecipe;
  if (!send) return;
  const {reg,instance}=game;
  const identity=targetKey(state,game);
  const area=document.createElement('div');
  area.className='advanced-disclosure-body';
  const result=document.createElement('div');
  result.dataset.result='';
  host.replaceChildren(area);
  area.append(result);
  const same=(instances=state.entries.flatMap(entry=>entry.instance ? [entry.instance] : []))=>{
    const matches=instances.filter(row=>row.instance_id===instance.instance_id);
    const current=matches[0];
    const rows=current?.registrations?.filter(row=>row.id===reg.id);
    return area.isConnected && identity===targetKey(state,game) && matches.length===1 && rows?.length===1 &&
      targetKey(state,{instance:current,reg:rows[0]})===identity;
  };
  let round=0;
  let saving=false;
  const request=async(command:Command,confirm?:string)=>{
    if (!same()) throw Error();
    const reply=await send({instance_id:instance.instance_id,registration_id:reg.id,game_recipe:{...command,confirm}});
    if (!confirm && (!same() || (reply.targetStamp && await targetStamp(game)!==reply.targetStamp))) throw Error();
    return reply;
  };
  const m=t().community;
  async function review(removal:Removal,label:string) {
    const command={recipe:removal};
    if (saving || !same()) return;
    const turn=++round;
    const live=()=>turn===round && same();
    result.textContent=m.loading;
    try {
      const {token,changes}=await request(command);
      if (!live()) return;
      if (!token || !Array.isArray(changes)) throw Error();
      const title=document.createElement('strong');
      title.textContent=reg.label+' · '+label;
      result.replaceChildren(title);
      for (const change of changes) {
        const line=document.createElement('div');
        line.className='game-settings-row';
        line.textContent=recipeChangeText(change);
        result.append(line);
      }
      const note=document.createElement('p');
      note.className='community-rec-hint';
      note.textContent=trText(!changes.length?'Only the history entry will be removed.':
        'Later settings and manual edits are preserved.');
      result.append(note,button('Undo recipe',async b=>{
        if (saving || b.disabled || !b.isConnected || round!==turn) return;
        saving=b.disabled=true;
        try {
          const {instances}=await state.bridge.getInstances({currentSettings:true});
          if (!same(instances) || !live()) throw Error();
          const reply=await request(command,token);
          if (!reply.saved) throw Error();
          if (!removal.group) recordName(removal.remove);
          if (!live()) return;
          result.textContent=m.saved;
          showToast(m.saved);
          try { await refreshStateFromBridge(state); } catch { showToast(m.loadFailed,'error'); }
          if (live()) render(root,state);
        } catch {
          if (live()) result.textContent=recipeHint();
        } finally { saving=false; }
      },true));
    } catch { if (live()) result.textContent=recipeHint(); }
  }
  mountApplied(area,()=>request({recipe:{v:1,scope:'history'}}),
    (field,value)=>fieldName(field)+' · '+settingValue(value),
    (recipe,_entry,name)=>void review(recipe,name),
    ()=>{if (!saving) {round++;result.replaceChildren();}}, {running:instance.status==='running'});
}
