import type { AppState } from '../app/state';
import { recipeTab } from './tab';

export const workspace = (state: AppState) => recipeTab()?.workspace?.(state) ?? '';
