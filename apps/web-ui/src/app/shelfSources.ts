import type { AppInstance } from '../bridge/types';
import type { ShelfItem, ShelfStatus } from './shelfItems';
import type { AppState } from './state';

/**
 * Games on the shelf that come from somewhere other than an app's own
 * registrations: each has one tile, its own sheet and a page to choose them on.
 * Its Windows environment is an ordinary app record the source `owns`.
 */
export interface ShelfSource {
  /** In test ids and in the sheet's key: `<id>:<game>`. */
  id: string;
  /** Source texts for `trText`. */
  addLabel: string;
  pageTitle: string;
  available(state: AppState): boolean;
  owns(instanceId: string): boolean;
  openPage(state: AppState, root: HTMLElement): void;
  refreshPage(state: AppState, root: HTMLElement): void;
  renderPage(state: AppState, root: HTMLElement): HTMLElement;
  items(state: AppState, root: HTMLElement): ShelfItem[];
  tiles(state: AppState, root: HTMLElement): { tile: HTMLElement; itemKey: string }[];
  /** The sheet that is open, when it is one of this source's games. */
  selected(state: AppState): ShelfSheet | undefined;
  /** Its games are Steam's, and there are some: their results can be shared. */
  hasSteamGames(state: AppState): boolean;
  /** The one key its games' play history is kept under. */
  historyKey: string;
  /** A program that only starts the game: not the game running. */
  isHelper(path: string): boolean;
  /** The Steam game an environment of this source holds. */
  steamGame(state: AppState, instanceId: string): { appid: number; build?: number | null } | undefined;
  /** Open this Mac's existing library without installing a Windows client. */
  alternative?(state: AppState, root: HTMLElement, slug: string): HTMLButtonElement | undefined;
}

export interface ShelfSheet {
  key: string;
  itemKey: string;
  render(root: HTMLElement): HTMLElement;
}

/** How a source's game is started, stopped and described. */
export interface ExternalGame {
  play(state: AppState, root: HTMLElement): void;
  stop(state: AppState, root: HTMLElement): void;
  status(state: AppState, lastTried: string | undefined): ShelfStatus;
}

const sources: ShelfSource[] = [];

export function registerShelfSource(source: ShelfSource): void {
  if (!sources.some((known) => known.id === source.id)) sources.push(source);
}

export const shelfSources = (): readonly ShelfSource[] => sources;
export const availableSources = (state: AppState): ShelfSource[] => sources.filter((source) => source.available(state));
export const shelfSourceOf = (instanceId: string): ShelfSource | undefined => sources.find((source) => source.owns(instanceId));
export const isSourceEntry = (entry: { instance?: AppInstance }): boolean =>
  !!entry.instance && !!shelfSourceOf(entry.instance.instance_id);
