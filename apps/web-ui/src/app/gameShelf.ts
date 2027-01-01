import { libraryTargetStamp } from './libraryKind';
import { gameConfigKey, gameSetting, LAUNCHER_EXES } from './gameExe';
import type { AppInstance, DisplayResolutionLimit, ExecutableRegistration } from '../bridge/types';
import { launchedGame, isLauncherRegistration } from './launchedGame';
import { shelfSourceOf } from './shelfSources';

const storageKey = 'exevery.game-shelf.v1';
const recentLimit = 12;

// Keep ids and the display choice, never titles, paths, command lines or account data.
type Recent = { key: string; resolution?: DisplayResolutionLimit };
export const gameKey = (instanceId: string, registrationId: string) => JSON.stringify([instanceId, registrationId]);
// A primary tile may have no registration or acquire a new one on repair.
export const primaryTileKey = (id: string) => gameKey(id, '');
function validResolution(value: unknown): value is DisplayResolutionLimit {
  return typeof value === 'string' && /^(native|[1-9]\d%|[1-9]\d{2,4}x[1-9]\d{2,4})$/.test(value);
}

export class GameShelf {
  private pinned = new Set<string>();
  private hidden = new Set<string>();

  isHidden(id: string) { return this.hidden.has(id); }
  setHidden(id: string, hidden: boolean) {
    if (hidden) this.hidden.add(id);
    else this.hidden.delete(id);
    this.save();
  }
  private recent: Recent[] = [];
  private running = new Set<string>();
  private targets = new Map<string, string>();

  // Keep a pin reversible if a store temporarily assigns its ID to another game.
  // Never store paths, titles or launch URIs in the shelf.
  private bind(instance: AppInstance, reg?: ExecutableRegistration) {
    const id = instance.instance_id;
    const key = gameKey(id, reg?.id ?? '');
    const stamp = libraryTargetStamp(instance, reg);
    const scoped = JSON.stringify([id, reg?.id ?? '', stamp]);
    this.targets.set(key, scoped);
    if (!this.pinned.has(key) && !this.recent.some(r => r.key === key)) return;
    // Older entries lack a route. Keep their navigation history on first sight,
    // but do not offer an unverified resolution as a setting to restore.
    let first = scoped;
    try {
      // Leave the original shelf untouched until the next explicit shelf edit.
      const slot = storageKey + '.binding.' + key;
      const saved = localStorage.getItem(slot);
      if (saved && saved.startsWith(key.slice(0, -1) + ',')) first = saved;
      else localStorage.setItem(slot, scoped);
    } catch { /* The in-memory binding still protects this session. */ }
    if (this.pinned.delete(key)) this.pinned.add(first);
    for (const entry of this.recent) if (entry.key === key) {
      entry.key = first;
      delete entry.resolution;
    }
  }

  private bound(key: string) { return this.targets.get(key) ?? key; }

  constructor() {
    try {
      const stored = JSON.parse(localStorage.getItem(storageKey) ?? '{}');
      if (Array.isArray(stored.hidden)) this.hidden = new Set(stored.hidden.filter((v: unknown) => typeof v === 'string'));
      if (Array.isArray(stored.pinned)) this.pinned = new Set(stored.pinned.filter((v: unknown) => typeof v === 'string'));
      if (Array.isArray(stored.recent)) this.recent = stored.recent
        .filter((v: Recent) => typeof v?.key === 'string' && (!v.resolution || validResolution(v.resolution)))
        .slice(0, recentLimit);
      // Until the first refresh, restore the saved targets for local navigation.
      for (const key of [...this.pinned, ...this.recent.map(row => row.key).reverse()]) {
        if (!key.startsWith('[')) continue;
        try {
          const parts = JSON.parse(key);
          if (Array.isArray(parts) && parts.length === 3 && typeof parts[2] === 'number')
            this.targets.set(gameKey(parts[0], parts[1]), key);
        } catch { /* An unrecognised legacy key is left untouched. */ }
      }
    } catch { /* Storage may be unavailable in a private window. */ }
  }

  private save(): void {
    try { localStorage.setItem(storageKey, JSON.stringify({ hidden: [...this.hidden], pinned: [...this.pinned], recent: this.recent })); }
    catch { /* Retain this session's choices in memory. */ }
  }

  isPinned(key: string): boolean { return this.pinned.has(this.bound(key)); }
  togglePin(key: string): void {
    key = this.bound(key);
    if (this.pinned.has(key)) this.pinned.delete(key);
    else this.pinned.add(key);
    this.save();
  }
  forgetInstance(id: string) {
    this.hidden.delete(id);
    const belongs = (key: string) => key.startsWith('[' + JSON.stringify(id) + ',');
    for (const key of this.targets.keys()) if (belongs(key)) {
      this.targets.delete(key);
      try { localStorage.removeItem(storageKey + '.binding.' + key); } catch { /* Session only. */ }
    }
    for (const key of this.pinned) if (belongs(key)) this.pinned.delete(key);
    for (const key of this.running) if (belongs(key)) this.running.delete(key);
    this.recent = this.recent.filter(r => !belongs(r.key));
    this.save();
  }
  hasRecent(): boolean { return this.recent.length > 0; }
  recentIndex(key: string): number { return this.recent.findIndex(item => item.key === this.bound(key)); }
  lastResolution(key: string): DisplayResolutionLimit | undefined {
    return this.recent.find(item => item.key === this.bound(key))?.resolution;
  }

  private initialized = false;

  // This is local navigation history, independent of gameplay statistics.
  // Never infer a successful start from a click or an in-progress request.
  // Don't overwrite the launch configuration with edits made mid-session.
  observe(instances: AppInstance[]): void {
    const active = new Set<string>();
    let changed = false;
    for (const instance of instances) {
      if (!shelfSourceOf(instance.instance_id)) {
        this.bind(instance);
        for (const reg of instance.registrations ?? []) this.bind(instance, reg);
      }
      if (instance.status !== 'running' || instance.launch_phase) continue;
      const game = launchedGame(instance);
      const id = instance.instance_id;
      const single = !!shelfSourceOf(id);
      const primary = this.bound(primaryTileKey(id));
      const reg = instance.active_registration_id;
      if (game?.state === 'starting') continue;
      if (reg && !game && !isLauncherRegistration(instance, reg)) continue;
      // A source's game has a single tile even when its executable changes.
      const key = !single && game ? this.bound(gameKey(id, game.registration.id)) : primary;
      active.add(key);
      // Returning to a launcher after closing a child is not another launch.
      if (game && !single) active.add(primary);
      if (this.running.has(key) || (!this.initialized && this.recentIndex(key) >= 0)) continue;
      const exe = game && gameConfigKey(game.registration.path);
      const cfg = instance.container_config;
      const resolution = exe && !LAUNCHER_EXES.has(exe) && cfg
        ? gameSetting(cfg.game_display_limits, exe) ?? cfg.display_resolution_limit ?? 'native' : undefined;
      this.recent = [{ key, resolution }, ...this.recent.filter(item => item.key !== key)].slice(0, recentLimit);
      changed = true;
    }
    this.initialized = true;
    this.running = active;
    if (changed) this.save();
  }
}

const shelves = new WeakMap<object, GameShelf>();
export function gameShelf(state: object): GameShelf {
  let shelf = shelves.get(state);
  if (!shelf) { shelf = new GameShelf(); shelves.set(state, shelf); }
  return shelf;
}
