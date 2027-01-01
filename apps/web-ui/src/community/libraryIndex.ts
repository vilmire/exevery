import type { AppState } from '../app/state';
import { trText } from '../i18n';
import { type Page } from './pageKit';
import { workspace } from './settingsCopies';

export const preference = (state: AppState, field: string) => 'exevery.recipeLibrary.1.' + JSON.stringify([workspace(state), field]);

type Entry = { element:HTMLElement; identity:string; title:string; terms:string };

export function installationIndex(page:Page,list:HTMLElement) {
  const {state}=page;
  const owner=workspace(state);
  const active=()=>owner===workspace(state);
  const entries:Entry[]=[];
  const bar=document.createElement('div');
  bar.className='recipe-library-tools';
  const search=document.createElement('input');
  search.type='search';
  search.className='installer-path-input';
  search.placeholder=trText('Search installation recipes');
  search.setAttribute('aria-label',search.placeholder);
  search.dataset.recipeSearch='';
  const order=document.createElement('select');
  order.className='detail-inline-select';
  order.setAttribute('aria-label',trText('Sort recipes'));
  order.dataset.recipeOrder='';
  for(const [value,label] of [['','Default order'],['name','Name']]) {
    const option=document.createElement('option');
    option.setAttribute('value',value);
    option.textContent=trText(label);
    order.append(option);
  }
  const note=document.createElement('p');
  note.setAttribute('role','status');
  bar.append(search,order);
  list.append(bar,note);
  function filter() {
    if(!active()) return;
    const words=search.value.trim().normalize('NFKC').toLowerCase().split(/\s+/);
    const ordered=order.value==='name' ? entries.slice().sort((a,b)=>a.title.localeCompare(b.title)) : entries;
    for(const row of ordered) {
      row.element.parentElement?.append(row.element);
      row.element.hidden=!words.every(word=>row.terms.includes(word));
    }
    note.textContent=entries.length && entries.every(row=>row.element.hidden) ? trText('No matching recipes.') : '';
  }
  search.oninput=order.onchange=filter;
  return (element:HTMLElement, identity:string, title:string, details:string)=>{
    entries.push({element,identity,title,terms:(title+' '+details).normalize('NFKC').toLowerCase()});
  };
}
