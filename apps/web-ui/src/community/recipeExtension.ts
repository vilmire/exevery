import type { AppState } from '../app/state';
import type { Game } from './gameSettings';
import type { Page } from './pageKit';

interface RecipeExtension {
  tab(state:AppState): { id:string; title:string; action:string; draw:(state:AppState,root:HTMLElement,list:HTMLElement)=>void } | undefined;
  library(page:Page,list:HTMLElement):(row:HTMLElement,id:string,name:string,terms:string)=>void;
  recovered(count:number):string;
  details(page:Page,host:HTMLElement,id:string):void;
  author(page:Page,panel:HTMLElement):void;
  installed(state:AppState, root:HTMLElement, instanceId:string, target:string, source?:string):HTMLElement | undefined;
  title:string;
  panel(state:AppState,root:HTMLElement,host:HTMLElement,game:Game):void;
}

let extension:RecipeExtension | undefined;
export const setRecipeExtension = (value:RecipeExtension) => { extension = value; };
export const recipeExtension = () => extension;
