export interface RecipeLibraryContext { page: import('../community/pageKit').Page }
import type { AppInstance, ContainerConfig, ExecutableRegistration, SetContainerConfigRequest } from '../bridge/types';
import type { AppState } from './state';
import type { ShelfItem } from './shelfItems';

// Places in the window that an app built on this one can fill. Nothing here
// knows what fills them, and each works when nothing does.

// ── The settings of one environment (environmentSettings.ts) ────────────────

export type EnvironmentSettingsKind = 'display' | 'keyboard' | 'controller';
export type SettingsPatch = Partial<Omit<SetContainerConfigRequest, 'instance_id'>>;
export interface SettingsPanelHost {
  state: AppState;
  root: HTMLElement;
  instance: AppInstance;
  controls: HTMLFieldSetElement;
  /** Opened for one program. */
  registration?: ExecutableRegistration;
  /** The environment is a game launcher's. */
  launcher: boolean;
  /** A screen where nothing can be pointed at: lists in place of drawings. */
  list?: boolean;
  config(): ContainerConfig;
  /** Draws again, unless the panel was closed or something is being saved. */
  repaint(): void;
  save(patch: SettingsPatch, message: string): Promise<void>;
  say(message: string, ok: boolean): void;
  /** Closes it, for something only the window can show. */
  close(): void;
}
export interface SettingsPanelView {
  saved?(config: ContainerConfig): void;
  hasDraft?(): boolean;
  discardDraft?(): void;
  draw(): void;
  /** While it is open; ends with the function it answers with. */
  watch?(repaint: () => void): () => void;
}
export type SettingsPanel = (host: SettingsPanelHost) => SettingsPanelView;

const panels = new Map<EnvironmentSettingsKind, SettingsPanel>();
export const setSettingsPanel = (kind: EnvironmentSettingsKind, panel: SettingsPanel): void => void panels.set(kind, panel);
export const settingsPanel = (kind: EnvironmentSettingsKind): SettingsPanel | undefined => panels.get(kind);

export interface EnvironmentRowsHost {
  instance: AppInstance;
  busy: boolean;
  save(patch: SettingsPatch, message: string): Promise<void>;
}

// ── The rest of the window ─────────────────────────────────────────────────

/** Something to set up before the first game, in the start guide and as a card of its own. */
export interface SetupStep {
  id: string;
  title: string;
  /** `none`: nothing to do on this Mac. */
  progress(): 'none' | 'unknown' | 'todo' | 'done';
  watch(changed: () => void): void;
  postpone(): void;
  guide(): HTMLElement;
  card(): HTMLElement;
}
export interface PartSettings { category: string; label?: string; iconPath?: string; sections: HTMLElement[] }

export interface AppPart {
  /** Once, before the first page: reads what the part shows, and keeps it current. */
  start?(state: AppState, root: HTMLElement): Promise<void>;
  /** After every drawing of the window. */
  drawn?(window: HTMLElement, state: AppState, root: HTMLElement): void;
  /** At the end of the top bar. */
  foot?(state: AppState): string;
  /** A question to ask in the library; the first part with one is heard. */
  invitation?(state: AppState, root: HTMLElement): HTMLElement | undefined;
  /** Its own screen in place of the window's pages; true when it drew one. `state.ownScreen` says that it is there. */
  draw?(root: HTMLElement, state: AppState): boolean;
  /** Whether the app starts on that screen; `displays` is done when the displays are known. */
  begin?(state: AppState, root: HTMLElement, displays: Promise<void>): Promise<boolean>;
  /** The first picture, before anything is known. */
  bootScreen?(): string | undefined;
  /** The page is wanted instead. */
  leave?(state: AppState, root: HTMLElement): void;
  /** Every second. */
  tick?(state: AppState, root: HTMLElement): void;
  /** Functions that the program around the page calls, by their names on `window`. */
  globals?(state: AppState, root: HTMLElement): Record<string, (...args: never[]) => unknown>;
  /** Buttons in the top bar. */
  buttons?: { id: string; label: string; title: string; icon: string; open(state: AppState, root: HTMLElement): void }[];
  /** Sections for a group of Settings there is, or for one of its own (`label`). */
  settings?(state: AppState, root: HTMLElement): PartSettings[];
  /** Group several settings pages under a single sidebar entry. */
  settingsGroup?: { pages: string[]; title: string };
  /** Rows at the end of an environment's advanced settings. `save` keeps a change and draws the page again. */
  environmentRows?(state: AppState, root: HTMLElement, host: EnvironmentRowsHost): HTMLElement[];
  /** Additional controls in the detail sheet's background panel. */
  backgroundExtra?(state: AppState, item: ShelfItem): HTMLElement | undefined;
  /** Extra actions beside the shortcut for this exact program. */
  fileAction?(state: AppState, root: HTMLElement, instance: AppInstance, registrationId: string | undefined, label: string): HTMLButtonElement | undefined;
  /** Additional ways to open a reviewed program. No automatic launches. */
  launchChoice?(state: AppState, root: HTMLElement, instance: AppInstance, registrationId: string | undefined, label: string): HTMLElement | undefined;
  programLinks?(state: AppState, root: HTMLElement, instance: AppInstance, registrationId: string | undefined, label: string):
    { name: string; terms?: string; open(): void }[];
  recipeAuthor?(state: AppState): {id:string; label:string; primary?:boolean} | undefined;
  recipeTools?(state: AppState, root: HTMLElement, target?: { instance: AppInstance; reg: ExecutableRegistration },
    library?: RecipeLibraryContext): HTMLElement | undefined;
  /** Optional controls next to a program's picture settings. */
  programDisplay?(state: AppState, root: HTMLElement, instance: AppInstance, registration?: ExecutableRegistration, sheet?: { overview: HTMLElement | null }): HTMLElement | undefined;
  /** Search must not mount settings or start background work. */
  settingsLinks?(state: AppState): { category: string; label: string; aliases?: string[] }[];
  /** Places the Help page's buttons lead to. */
  places?: Record<string, (state: AppState, root: HTMLElement) => void>;
  setup?: SetupStep;
  /** What to know once a game is on screen, as rows of the page. */
  playTips?(row: (title: string, note: string, value?: string) => string): { rows: string; again: Promise<void> };
}

const parts: AppPart[] = [];
export const addPart = (part: AppPart): void => void parts.push(part);
export const appParts = (): readonly AppPart[] => parts;
export const setupStep = (): SetupStep | undefined => parts.find((part) => part.setup)?.setup;
