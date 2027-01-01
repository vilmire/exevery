import type { AppInstance, ExecutableRegistration } from '../bridge/types';
import { targetFields } from '../community/recipeTarget';
import { workspace } from '../community/settingsCopies';
import { resolveAppArchetype } from './appModel';
import type { AppEntry, AppState } from './state';
import { hashOf } from './tileArt';
import type { ShelfKind } from './shelfItems';

type Category = Exclude<ShelfKind, 'launchers'>;

// The category is a local display choice, independent of launch settings.
// Keep paths and launch links out of storage, even when a scan reuses an ID.
const choices = new WeakMap<AppState, Map<string, Category | null>>();

export function libraryTargetStamp(instance: AppInstance, registration?: ExecutableRegistration) {
  const reg = registration ?? instance.registrations?.find(r => r.id === (instance.primary_registration_id ?? 'main'));
  const target = reg ? targetFields({ instance, reg }) : [instance.relative_executable_path];
  return hashOf(JSON.stringify([instance.env_id, instance.created_at ?? instance.installed_at, target]));
}

export function libraryKind(state: AppState, entry: AppEntry, registration?: ExecutableRegistration) {
  const instance = entry.instance!;
  const launcher = resolveAppArchetype(entry.app, instance) === 'game-launcher';
  const route = registration?.launch_override;
  const manual = registration?.source === 'user_selected';
  const fromStore = route?.store_app_id || route?.epic_catalog_id || (launcher && route?.launch_uri);
  const inferred: Category = registration && (fromStore || (launcher && !manual)) ? 'games' : 'apps';
  const stamp = libraryTargetStamp(instance, registration);
  if (!registration && launcher) return { kind: 'launchers' as const, stamp };
  const key = 'exevery.library.kind.1.' + JSON.stringify([
    workspace(state), instance.instance_id, registration?.id ?? '', stamp,
  ]);
  let cache = choices.get(state);
  if (!cache) choices.set(state, cache = new Map());
  if (!cache.has(key)) {
    let stored: string | null = null;
    try { stored = localStorage.getItem(key); } catch { /* Session only. */ }
    cache.set(key, stored === 'games' || stored === 'apps' ? stored : null);
  }
  const kind: Category = cache.get(key) ?? inferred;
  return {
    kind, stamp,
    toggle() {
      const next = kind === 'games' ? 'apps' : 'games';
      cache.set(key, next === inferred ? null : next);
      try {
        if (next === inferred) localStorage.removeItem(key);
        else localStorage.setItem(key, next);
      } catch { /* The choice still works in this window. */ }
    },
  };
}
