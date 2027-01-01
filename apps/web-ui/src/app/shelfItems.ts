import {
  isInstallInProgress, isRunningEntry, localizedAppName,
  unfinishedInstallLabel,
} from './appModel';
import { gameKey, gameShelf, primaryTileKey } from './gameShelf';
import type { ExecutableRegistration } from '../bridge/types';
import { libraryKind } from './libraryKind';
import { compareDisplayNames, compareEntriesByName, librarySubGames, normalizeTitleKey } from './libraryItems';
import { type ExternalGame, availableSources, isSourceEntry } from './shelfSources';
import type { AppEntry, AppState } from './state';

/** A game or app of the library. */
export interface ShelfItem {
  key: string;
  kind: ShelfKind;
  stamp?: number;
  title: string;
  /** Where it comes from (Steam, an environment's name); empty when that is its own title. */
  source: string;
  icon?: string;
  instanceId: string;
  /** A game or program inside an environment; without it, the environment's own program. */
  regId?: string;
  registration?: ExecutableRegistration;
  entry?: AppEntry;
  /** A shelf source's game: started and stopped by it, not through its app record. */
  external?: ExternalGame;
  sheetSlug?: string;
  pinned: boolean;
  recent: number;
}
type LabelTarget = Pick<ShelfItem, 'instanceId' | 'regId' | 'registration' | 'source' | 'entry'>;

export function distinguishTargets(group: LabelTarget[]): string[] {
  const describe = (item: LabelTarget, detail: number) => {
    const reg = item.registration;
    const file = reg?.path?.split(/[\\/]/).slice(-detail).join('/');
    return [file, item.source].filter(Boolean).join(' · ');
  };
  const unique = (labels: string[]) => new Set(labels).size === group.length;
  if (group.every(item => !item.regId)) {
    const names = group.map(item => item.entry?.instance?.environment_name?.trim() ?? '');
    if (names.every(Boolean) && unique(names.map(normalizeTitleKey))) return names;
    // Use the same short identifier as the Windows environment list.
    const suffixes = group.map(item => item.instanceId.slice(-8));
    if (unique(suffixes)) return suffixes;
  }
  let labels = group.map(item => describe(item, 1));
  if (!unique(labels)) labels = group.map(item => describe(item, 2));
  if (!unique(labels)) labels = group.map((item, i) =>
    [item.registration?.launch_override?.store_app_id || item.regId || item.instanceId, labels[i]].filter(Boolean).join(' · '));
  if (!unique(labels)) labels = group.map((item, i) => [item.instanceId, item.regId, labels[i]].filter(Boolean).join(' · '));
  return labels;
}

export function registrationQualifiers(instanceId: string, registrations: ExecutableRegistration[] = []) {
  const sameNames = new Map<string, ExecutableRegistration[]>();
  for (const reg of registrations) {
    const name = normalizeTitleKey(reg.label || reg.id);
    const rows = sameNames.get(name) ?? [];
    rows.push(reg);
    sameNames.set(name, rows);
  }
  const qualifiers = new Map<string, string>();
  for (const group of sameNames.values()) {
    if (group.length < 2) continue;
    const labels = distinguishTargets(group.map(registration => ({
      instanceId, regId: registration.id, registration, source: '',
    })));
    group.forEach((reg, index) => qualifiers.set(reg.id, labels[index]));
  }
  return qualifiers;
}

export type ShelfKind = 'games' | 'launchers' | 'apps';

export type ShelfPhase =
  | 'ready' | 'starting' | 'running' | 'installing' | 'unconfirmed'
  /** The drive its Windows environment is on is not connected. */
  | 'offline'
  /** Another game of the same launcher is running: one at a time. */
  | 'blocked'
  /** Something only the main window can finish (an install that failed or stopped halfway). */
  | 'attention';

export interface ShelfStatus {
  phase: ShelfPhase;
  /** Source text for `trText`. */
  label: string;
  detail?: string;
  /** Already said in the user's language by the code that failed. */
  error?: string;
  /** The game in the way, when blocked. */
  otherTitle?: string;
}

export function shelfItems(state: AppState, root: HTMLElement): ShelfItem[] {
  const shelf = gameShelf(state);
  const items: ShelfItem[] = [];
  const recentOf = (key: string): number => {
    const index = shelf.recentIndex(key);
    return index < 0 ? Infinity : index;
  };
  for (const source of availableSources(state)) items.push(...source.items(state, root));
  for (const entry of [...state.entries].sort(compareEntriesByName)) {
    const instance = entry.instance;
    if (!instance || isSourceEntry(entry)) continue;
    const busy = isInstallInProgress(entry);
    if (shelf.isHidden(instance.instance_id) && !isRunningEntry(entry) && !busy) continue;
    const env = localizedAppName(entry.app, instance);
    for (const reg of librarySubGames(instance, shelf)) {
      const key = gameKey(instance.instance_id, reg.id);
      const { kind, stamp } = libraryKind(state, entry, reg);
      items.push({
        key, kind, stamp, registration: reg, title: reg.label || reg.id, source: env, icon: reg.icon_data_url,
        instanceId: instance.instance_id, regId: reg.id, entry, pinned: shelf.isPinned(key), recent: recentOf(key),
      });
    }
    if (instance.profile_slug === 'raw-onboarding' && unfinishedInstallLabel(instance) && !busy) continue;
    const key = primaryTileKey(instance.instance_id);
    const { kind, stamp } = libraryKind(state, entry);
    items.push({
      key, kind, stamp, title: env, source: '',
      icon: instance.icon_data_url, instanceId: instance.instance_id, entry, pinned: shelf.isPinned(key), recent: recentOf(key),
    });
  }
  // A local qualifier distinguishes equal labels in search, on tiles and
  // in the recent banner without changing the registered name or shortcut.
  const groups = new Map<string, ShelfItem[]>();
  for (const item of items) {
    if (!item.entry) continue;
    const name = normalizeTitleKey(item.title);
    const group = groups.get(name) ?? [];
    group.push(item);
    groups.set(name, group);
  }
  for (const group of groups.values()) {
    if (group.length < 2) continue;
    const labels = distinguishTargets(group);
    group.forEach((item, i) => { item.source = labels[i]; });
  }
  return items;
}

/** Running first, then what was played last, then pinned games, then the rest: games before apps before launchers. */
export function shelfOrder(items: ShelfItem[], running: (item: ShelfItem) => boolean): ShelfItem[] {
  const kind = { games: 0, apps: 1, launchers: 2 };
  return [...items].sort((a, b) =>
    Number(running(b)) - Number(running(a))
    || (a.recent === b.recent ? 0 : a.recent - b.recent)
    || Number(b.pinned) - Number(a.pinned)
    || kind[a.kind] - kind[b.kind]
    || compareDisplayNames(a.title, b.title));
}
