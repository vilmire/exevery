import type { GameRecipeResponse } from '../bridge/types';
import { trText } from '../i18n';
import { button } from './pageKit';

export type Removal = {v:1; scope:'history'; remove:string;group?:string};
type Row = NonNullable<GameRecipeResponse['applied']>[number];

const hints:Record<string,string> = {
  other_target:'Another program uses this setting. Keep its value or use a separate Windows environment.',
  busy:'Close the Windows environment and try again.',
  shared:'Use a separate program folder and a unique executable name.',
  cache:'Check the runtime library cache or exclude this component.',
  ini:'Check the INI file and setting, or exclude that option.',
  defaults:'Check access to the program files and registry.',
  conflict:'Review the current frame limit, window mode and launch arguments.',
  launcher:'This launcher controls the arguments. Exclude them to continue.',
  profile:'Enable the game profile first.',
  missing:'No matching recipe to undo.',
  limit:'Remove an applied recipe before adding another.',
};
export function recipeHint(issue?:string) {
  return trText(issue && Object.hasOwn(hints,issue) ? hints[issue] :
    'Check the recipe and current settings, then preview again.');
}

const storageKey=(id:string)=>'exevery.recipeLabel.'+id;
export function recordName(id:string|undefined,name?:string) {
  if (!id) return;
  try {
    if (name) localStorage.setItem(storageKey(id),name);
    else localStorage.removeItem(storageKey(id));
  } catch { /* The core keeps the receipt independently. */ }
}

function appliedName(entry:Row) {
  try { return localStorage.getItem(storageKey(entry.id)); } catch { return null; }
}

export function statusLabel(part:Row['parts'][number]) {
  switch (part.status) {
    case 'active': return trText('Matches saved settings');
    case 'modified': return trText('Modified manually');
    case 'overridden': return trText('Overridden by another recipe');
    default: return trText('Not verified');
  }
}

interface HistoryOptions {
  running:boolean;
  action?(host:HTMLElement, entry:Row, label:string):void;
}

export function mountApplied(host:HTMLElement, read:()=>Promise<GameRecipeResponse>,
    describe:(k:string,v:unknown)=>string, preview:(recipe:Removal,entry:Row,name:string)=>void, invalidate:()=>void,
    options:HistoryOptions) {
  const block=document.createElement('div');
  block.className='advanced-disclosure-body';
  const cards=document.createElement('div');
  const open=button('Applied recipes',async b=>{
    if (b.disabled) return;
    if (cards.children.length) {invalidate(); cards.replaceChildren(); b.setAttribute('aria-expanded','false');return;}
    b.disabled=true;
    b.setAttribute('aria-expanded','true');
    try {
      const {applied,current}=await read();
      if (!block.isConnected) return;
      if (!Array.isArray(applied)) throw Error();
      const note=document.createElement('p');
      note.className='community-rec-hint';
      note.textContent=trText(applied.length?'Later settings and manual edits are preserved.':'No applied recipes.');
      cards.replaceChildren(note);
      if (current?.length) {
        const overview=document.createElement('section');
        overview.dataset.currentSettings='';
        const heading=document.createElement('strong');
        heading.textContent=trText('Current settings and sources');
        overview.append(heading);
        for (const entry of current) {
          const row=document.createElement('div');
          row.className='game-settings-row';
          const value=document.createElement('span');
          const source=document.createElement('small');
          value.textContent=describe(entry.field,entry.value);
          const receipt=entry.id && applied.find(r=>r.id===entry.id);
          source.textContent=entry.source==='recipe' ? (receipt && appliedName(receipt)) || trText('Recipe') :
            trText(entry.source==='modified'?'Modified manually':entry.source==='default'?'Environment default':'Program setting');
          row.append(value,source);
          overview.append(row);
        }
        cards.append(overview);
      }
      const batches=new Set<string>();
      if (options.running && applied.some(row=>row.parts.some(p=>p.status==='active'))) {
        const hint=document.createElement('p');
        hint.className='community-rec-hint';
        hint.textContent=trText('Reopen the Windows environment for all changes to take effect.');
        cards.append(hint);
      }
      for (const entry of applied) {
        const row=document.createElement('div');
        row.className='game-settings-row';
        const text=document.createElement('div');
        const title=document.createElement('strong');
        const names=entry.parts.map(({scope})=>trText(scope==='launch'?'Launch settings':
          scope==='performance'?'Display and performance':'Program settings'));
        title.textContent=appliedName(entry) || names.join(' + ');
        text.append(title);
        entry.parts.forEach((part,index)=>{
          const summary=document.createElement('p');
          summary.className='community-rec-hint';
          const status=document.createElement('strong');
          status.dataset.recipeStatus=part.status ?? 'unknown';
          status.textContent=statusLabel(part);
          const values=part.summary?.map(c=>describe(c.field,c.value)) ?? [];
          summary.append(names[index]+' · ',status,values.length ? ' · '+values.join(' / ') : '');
          text.append(summary);
        });
        if (entry.time) {
          const time=document.createElement('small');
          time.textContent=new Date(entry.time).toLocaleString();
          text.append(time);
        }
        const remove=button('Review removal',()=>preview({scope:'history',v:1,remove:entry.id},entry,title.textContent ?? ''));
        remove.dataset.removeRecipe=entry.id;
        if (entry.parts.length>1) {
          const select=document.createElement('select');
          select.className='detail-inline-select';
          select.setAttribute('aria-label',trText('Review removal'));
          const all=document.createElement('option');
          all.setAttribute('value','');
          all.textContent=names.join(' + ');
          select.append(all);
          for (const [index,part] of entry.parts.entries()){
            const option=document.createElement('option');
            option.setAttribute('value',part.scope);
            option.textContent=names[index];
            select.append(option);
          }
          select.onchange=invalidate;
          text.append(select);
          remove.onclick=()=>{
            const group=select.value;
            preview({scope:'history',v:1,remove:entry.id,...(group?{group}:{})},
              {...entry,parts:entry.parts.filter(part=>!group||part.scope===group)},
              [appliedName(entry), ...names.filter((_,i)=>!group||entry.parts[i].scope===group)].filter(Boolean).join(' · '));
          };
        }
        options.action?.(text,entry,title.textContent ?? '');
        row.append(text,remove);
        if (entry.batch && !batches.has(entry.batch)) {
          const batch=entry.batch;
          batches.add(batch);
          const members=applied.filter(item=>item.batch===batch);
          if (members.length>1) {
            const label=trText('Remove combination')+' · '+members.map(item=>appliedName(item)||trText('Recipe')).join(' + ');
            const removeAll=button('Remove combination',()=>preview({scope:'history',v:1,remove:batch},
              {...entry,parts:members.flatMap(m=>m.parts)},label));
            removeAll.dataset.removeCombination=batch;
            removeAll.setAttribute('aria-label',label);
            row.append(removeAll);
          }
        }
        cards.append(row);
      }
    } catch {cards.textContent=recipeHint();}
    finally {b.disabled=false;}
  });
  open.dataset.appliedRecipes='';
  open.setAttribute('aria-expanded','false');
  block.append(open,cards);
  host.append(block);
}
