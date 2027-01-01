import { paintAfterPress } from '../app/heldPointer';
import type { AppState } from '../app/state';
import { trText } from '../i18n';
import { readEnvironment } from './environment';
import type { Item } from './library';
import { openInstallerRecipe } from './page';
import { button } from './pageKit';
import { workspace } from './settingsCopies';
import { recipeTab } from './tab';

type Prompt = NonNullable<AppState['exePromptModal']>;
type Search = {
  owner:string; path:string; digest?:string; offset:number; more:boolean;
  items:Item[]; pending:boolean; failed:boolean; paint:()=>void;
};
const expected = (item:Item) => item.code==='exe-1-luau' ? item.installerSHA256 : undefined;
const searches = new WeakMap<Prompt, Search>();

/** A drive refresh may redraw the dialog while a large installer is being read. */
export function installerMatches(state:AppState,root:HTMLElement,modal:Prompt,path:string,dialog:HTMLElement) {
  const list = recipeTab()?.installerList;
  const checksum = state.bridge.installerChecksum;
  if (!list || !checksum) return;
  const owner = workspace(state);
  const previous = searches.get(modal);
  const search:Search = previous?.owner === owner && previous.path === path ? previous : {
    owner,path,offset:0,items:[],more:true,pending:false,failed:false,paint:()=>{},
  };
  searches.set(modal,search);
  const current = () => state.exePromptModal === modal && searches.get(modal) === search &&
    modal.inspect.exe_path === path && !modal.busy && workspace(state) === owner;
  const row = document.createElement('div');
  row.className = 'recipes-actions';
  row.dataset.installerMatch = '';
  row.setAttribute('role','status');
  row.title = trText('Your installer and its SHA-256 stay on this Mac.');
  const load = async () => {
    if (!current() || search.pending) return;
    search.pending = true;
    search.failed = false;
    search.paint();
    try {
      if (!search.digest) {
        const {sha256} = await checksum(path);
        if (!/^[a-f0-9]{64}$/.test(sha256)) throw Error('checksum');
        search.digest = sha256;
      }
      // Bound background work on large catalogs. More pages are opt-in.
      for (let i=0; i<4 && current() && search.more; i++) {
        const result = await list(state,search.offset);
        if (!current()) return;
        search.more = result.more;
        search.offset += 20;
        for (const item of result.items) {
          if (expected(item) === search.digest && !search.items.some(m=>m.id===item.id))
            search.items.push(item);
        }
        if (search.items.length) break;
      }
    } catch {
      search.failed = true;
    } finally {
      search.pending = false;
      if (current()) search.paint();
    }
  };
  const afterPress = paintAfterPress(dialog);
  const paint = () => {
    row.replaceChildren();
    const manual = dialog.querySelector<HTMLButtonElement>('[data-installer-start]');
    if (manual && search.items.length) manual.textContent = trText('Install without a recipe');
    for (const item of search.items) {
      const review = button('Review matching recipe',async () => {
        if (!current() || !review.isConnected || expected(item)!==search.digest || review.disabled) return;
        review.disabled=true;
        try {
          const checked=await recipeTab()?.inspectInstaller?.(state,item);
          if (!current() || !review.isConnected) return;
          if (!checked || readEnvironment(checked.code)?.sha256!==search.digest) throw Error();
          openInstallerRecipe(state,root,checked);
        } catch {
          if (current()) { search.failed=true; search.paint(); }
        } finally { review.disabled=false; }
      });
      review.append(' · ' + item.title);
      row.append(review);
    }
    if (search.pending) row.append(trText('Checking installer recipes by SHA-256…'));
    else if (search.failed) row.append(trText('Recipe lookup failed.'),button('Try again',load));
    else if (search.more) row.append(button('Check more recipes',load));
    else if (!search.items.length) row.append(trText('No matching installer recipes.'));
  };
  search.paint = () => afterPress(paint);
  if (previous !== search) void load();
  else search.paint();
  return row;
}
