import type { AppState } from '../app/state';
import type { Own } from './own';
import type { Page, Shown } from './pageKit';
import type { Recipe } from './source';

/** The parts of a recipe's own page. */
export interface RecipeKit {
  page: Page;
  shown: Extract<Shown, { from: 'tab' }>;
  recipe?: Recipe;
  /** Its rules can be read here. */
  valid: boolean;
  /** The button that sets the app up. */
  use(run: (button: HTMLButtonElement) => void): HTMLButtonElement;
  unusable(): void;
  /** Defer updates that move controls during a press. */
  paint(draw: () => void): void;
  note(text: string, plain?: boolean): void;
  /** Buttons below the rules, and the space after them. */
  more: HTMLElement;
  below: HTMLElement;
}
/** One more list of recipes, from an app built on this one, and what it adds to the user's own. */
export interface RecipeTab {
  installationText?(name: string, source: string): string | undefined;
  id: string;
  label: string;
  /** Under the name of a recipe from it. */
  about: string;
  /** What its list depends on; a change draws the page again. */
  basis(state: AppState): string;
  workspace?(state: AppState): string;
  list(page: Page, element: HTMLElement): void;
  libraries?(): readonly (readonly [string, () => { damaged:boolean; salvaged:number; recover():void; originals():string[] }])[];
  importCopy?(text:string): {
    kind?: 'app'|'installation';
    title:string;
    locked?(state:AppState):string | undefined;
    description?:string;
    save(state:AppState):string;
    /** Inspect without writing. Commit only if this preview is still active. */
    prepare?(state:AppState):Promise<(() => import('./own').Own | undefined) | undefined>;
  } | undefined;
  installEvent?(state:AppState,item:import('./library').Item|string,name:string,fields:Record<string,unknown>,signal?:AbortSignal):Promise<boolean>;
  configureInstallation?(state:AppState, item:import('./library').Item, use:(selected:import('./library').Item)=>boolean):void;
  inspectInstaller?(state: AppState, item: import('./library').Item): Promise<import('./library').Item | undefined>;
  installerList?(state:AppState,offset:number):Promise<{items:import('./library').Item[];more:boolean}>;
  recipe(kit: RecipeKit): void;
  beforeCopy?(page: Page, shown: Extract<Shown, { from: 'tab' }>, source: HTMLButtonElement): Promise<boolean>;
  allowCopy?(page: Page, shown: Extract<Shown, { from: 'tab' }>): boolean;
  /** Said of an own recipe in the list, and once it is deleted. */
  mark(own: Own): string;
  deleted(own: Own): string;
}
let current: RecipeTab | undefined;
export const setRecipeTab = (tab: RecipeTab): void => { current = tab; };
export const recipeTab = (): RecipeTab | undefined => current;
