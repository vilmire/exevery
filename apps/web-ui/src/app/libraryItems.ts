import type { AppInstance, ExecutableRegistration } from '../bridge/types';
import { type GameShelf, gameKey } from './gameShelf';
import { LAUNCHER_REGISTRATION_IDS } from './launchedGame';
import type { AppEntry } from './state';

// What the library lists, shared by every page that shows it so all always
// show the same games.

export function compareDisplayNames(a: string, b: string): number {
  return a.localeCompare(b, undefined, { sensitivity: 'base', numeric: true });
}

export function compareEntriesByName(a: AppEntry, b: AppEntry): number {
  return compareDisplayNames(a.app.name, b.app.name) || a.app.slug.localeCompare(b.app.slug);
}

export const normalizeTitleKey = (s: string): string => s.toLowerCase().replace(/[\s_-]+/g, '');

// Aliases for one launch target may share a tile. A title alone says
// nothing about the executable, its arguments or the game behind a launcher.
function target(reg: ExecutableRegistration) {
  return JSON.stringify([
    normalizeTitleKey(reg.label || reg.id), reg.path?.replaceAll('\\', '/') || reg.id,
    reg.args ?? [], reg.working_dir, reg.launch_override,
  ]);
}

export function librarySubGames(instance: AppInstance, shelf: GameShelf): ExecutableRegistration[] {
  const primaryRegId = instance.primary_registration_id ?? 'main';
  // For duplicate registrations keep the running or pinned copy, then prefer
  // the one with a real icon over an installer placeholder.
  const rank = (r: ExecutableRegistration): number =>
    Number(r.id === instance.active_registration_id) * 4
    + Number(shelf.isPinned(gameKey(instance.instance_id, r.id))) * 2 + Number(!!r.icon_data_url);
  const primary = instance.registrations?.find(r => r.id === primaryRegId);
  const seen = new Set(primary ? [target(primary)] : []);
  return (instance.registrations ?? [])
    .filter((r) => r.id !== primaryRegId && !LAUNCHER_REGISTRATION_IDS.has(r.id))
    .sort((a, b) =>
      compareDisplayNames(normalizeTitleKey(a.label || a.id), normalizeTitleKey(b.label || b.id)) || rank(b) - rank(a))
    .filter((r) => {
      const key = target(r);
      if (seen.has(key)) return false;
      seen.add(key);
      return true;
    });
}
