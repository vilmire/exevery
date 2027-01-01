import { openRecipes } from '../community/page';
import type { HelpPlace } from '../help/topics';
import { gameShelf, primaryTileKey } from './gameShelf';
import { type EnvironmentSettingsKind, openEnvironmentSettings } from './environmentSettings';
import { appParts } from './parts';
import { shelfSourceOf } from './shelfSources';
import type { AppEntry, AppState } from './state';
import { type SettingsCategory, openDiagnosticLog } from './systemPage';

const KINDS: readonly string[] = ['display', 'keyboard', 'controller'];

/** Whose settings a topic opens: the app looked at last, else the one used last, else any. */
function anApp(state: AppState): AppEntry | undefined {
  const usable = state.entries.filter(({ instance }) => instance?.container_config && !shelfSourceOf(instance.instance_id));
  const used = (entry: AppEntry): number => {
    const at = gameShelf(state).recentIndex(primaryTileKey(entry.instance!.instance_id));
    return at < 0 ? Infinity : at;
  };
  return usable.find(({ app }) => app.slug === state.selectedSlug)
    ?? [...usable].sort((a, b) => (used(a) === used(b) ? 0 : used(a) - used(b)))[0];
}

/** These settings belong to an app, and there is none yet. */
export const placeNeedsApp = (state: AppState, place: HelpPlace): boolean => KINDS.includes(place) && !anApp(state);

function openSettings(state: AppState, root: HTMLElement, category: SettingsCategory, section?: string): void {
  state.settingsCategory = category;
  // The tab also asks for what the page shows.
  root.querySelector<HTMLElement>('[data-nav="system"]')?.click();
  if (!section) return;
  // A section can move to another category. Resolve it again after switching tabs.
  const target = () => root.querySelector<HTMLElement>(`[data-testid="${section}"]`);
  const group = target()?.closest<HTMLElement>('[data-settings-group]');
  if (group?.hidden) root.querySelector<HTMLElement>(`[data-settings-category="${group.dataset.settingsGroup}"]`)?.click();
  target()?.scrollIntoView({ block: 'start' });
}

export function goToPlace(state: AppState, root: HTMLElement, place: HelpPlace, from: HTMLElement): void {
  if (KINDS.includes(place)) {
    const app = anApp(state);
    if (app) openEnvironmentSettings(state, root, app.instance!.instance_id, place as EnvironmentSettingsKind, from);
    return;
  }
  const own = appParts().map((part) => part.places?.[place]).find(Boolean);
  if (own) return own(state, root);
  if (place.startsWith('settings:')) return openSettings(state, root, 'general', place.slice(9));
  switch (place) {
    case 'drives': return openSettings(state, root, 'drives', 'external-drives-section');
    case 'diagnostics': return openDiagnosticLog(state, root);
    case 'recipes': return openRecipes(state, root);
    case 'launchers':
      state.activePage = 'library';
      state.libraryDetailOpen = false;
      state.shelfPage = undefined;
      return openRecipes(state, root);
  }
}
