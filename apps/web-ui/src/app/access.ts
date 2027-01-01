import type { AppInstance, OpenAppResult } from '../bridge/types';
import type { AppState } from './state';

/** What is about to be added or opened. Nothing named: a Windows program of the user's choice. */
export interface Opening { slug?: string; instance?: AppInstance; launcher?: boolean }

/**
 * What an app built on this one says before a Windows program is added or
 * opened. Here nothing is refused and nothing is said.
 */
export interface Access {
  /** Reads what `refusal` needs, before something is opened. */
  ready(state: AppState, what: Opening): Promise<void>;
  /** Why not, in a line; it has explained the rest itself. */
  refusal(state: AppState, root: HTMLElement, what: Opening): string | undefined;
  /** Whether `error` was such a refusal of the core, now explained. */
  explained(state: AppState, root: HTMLElement, error: unknown): boolean;
  /** Beside the button that adds or opens it. */
  badge(state: AppState, what: Opening): string;
  /** Above the choice of a program to add. */
  note(state: AppState): string;
  /** Above the recipes, for one that sets up a program. */
  recipes(state: AppState): { html: string; launcher: string; program: string } | undefined;
  wireRecipes(state: AppState, root: HTMLElement, body: HTMLElement): void;
  /** What the core left out of an app it opened, in a line. */
  opened(result: OpenAppResult): string | undefined;
}

const open: Access = {
  ready: async () => undefined,
  refusal: () => undefined,
  explained: () => false,
  badge: () => '',
  note: () => '',
  recipes: () => undefined,
  wireRecipes: () => undefined,
  opened: () => undefined,
};
let current = open;
export const setAccess = (access: Access): void => { current = access; };
export const access = (): Access => current;
