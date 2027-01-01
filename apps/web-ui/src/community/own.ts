import { readUniqueLibrary } from './recipeStorage';
import { trText } from '../i18n';
import { cleanName, codeOf, languages, readSource, sourceLimit, type Kind, type Recipe } from './source';
import type { Item } from './library';
import type { InstallationFlow } from '../bridge/types';

/**
 * The user's own recipes, kept on this Mac. They save themselves while being
 * written, unfinished ones too, and need no account.
 */
const key = 'exevery:installationLuau:1';
const limit = 200;
// Object spread carries this through editor copies. JSON never persists it.
const snapshot = Symbol();
export interface Own extends Recipe {
  [snapshot]?: string | null;
  id: string;
  /** Local origin only. A copy keeps no link to the original. */
  savedCopy?: true;
  /** Local authoring input, valid only while the generated rules still match. */
  generated?: { from: string; rules: string; configurable?: boolean; scan?: string; scanDrives?: boolean; download?: boolean; launcher?: string; flow?: InstallationFlow };
  /** Goes up with each use after a change, so an installed copy knows which one it holds. */
  revision: number;
  updated: number;
  /** The rules as they were when last used; a use after a change raises `revision`. */
  used?: string;
}

function valid(x: unknown): x is Own {
  const r = x as Own | null;
  return (
    !!r &&
    typeof r === 'object' &&
    typeof r.id === 'string' && /^own_[a-z0-9]{26}$/.test(r.id) &&
    typeof r.name === 'string' &&
    typeof r.source === 'string' &&
    r.source.length <= sourceLimit &&
    (['launcher', 'folder', 'installer'] satisfies Kind[]).some((k) => k === r.kind) &&
    languages.includes(r.language) &&
    Number.isSafeInteger(r.revision) &&
    typeof r.updated === 'number'
  );
}
export const installationLibrary = () => readUniqueLibrary(key, valid);

export function ownRecipes(): Own[] {
  try {
    const { rows } = installationLibrary();
    for (const row of rows) row[snapshot] = JSON.stringify(row);
    return rows.sort((a, b) => b.updated - a.updated);
  } catch {
    return [];
  }
}

// Compare the actual rules. Local edits and older, unmarked copies stay independent.
export function savedInstallation(recipe: Recipe, rows = ownRecipes()) {
  const name = cleanName(recipe.name);
  return rows.find(r => r.savedCopy === true && !('published' in r && r.published) && r.name === name && r.kind === recipe.kind &&
    r.source === recipe.source && r.language === recipe.language && r.sha256 === recipe.sha256);
}

export function separateCopyName(name: string, rows: Own[]) {
  const taken = new Set(rows.map(r => r.name));
  for (let n = 2; ; n++) {
    const suffix = ' (' + n + ')';
    const candidate = cleanName(name).slice(0, 70 - suffix.length).trimEnd() + suffix;
    if (!taken.has(candidate)) return candidate;
  }
}

function matches(recipe: Own, rows: Own[]) {
  const found = rows.filter(r => r.id === recipe.id);
  return recipe[snapshot] === null ? !found.length :
    found.length === 1 && recipe[snapshot] === JSON.stringify(found[0]);
}

export function staleRecipe(recipe: Own) {
  try { return !matches(recipe, installationLibrary().rows); }
  catch { return false; }
}

export function newOwn(recipe: Recipe): Own {
  const bytes = crypto.getRandomValues(new Uint8Array(26));
  const id = 'own_' + Array.from(bytes, (b) => 'abcdefghijklmnopqrstuvwxyz0123456789'[b % 36]).join('');
  const {name, kind, source, language, metadata, sha256} = recipe;
  const generated = (recipe as Own).generated;
  return { name: cleanName(name), kind, source, language, metadata, sha256, id, revision: 1,
    ...(generated?.rules === source && 'id' in recipe && snapshot in recipe ? {generated:{...generated}} : {}),
    updated: Date.now(), [snapshot]: null };
}
function commit(recipe: Own, {rows, write}: ReturnType<typeof installationLibrary>) {
  if (!matches(recipe, rows)) throw new Error();
  const rest = rows.filter(r => r.id !== recipe.id);
  if (rest.length >= limit) throw new Error();
  const next = { ...recipe, updated: Date.now() };
  const saved = write([next, ...rest]);
  recipe.updated = next.updated;
  recipe[snapshot] = JSON.stringify(next);
  return saved;
}

export function saveOwn(recipe: Own) {
  try {
    commit(recipe, installationLibrary());
    return true;
  } catch { return false; }
}

// Roll back only our own write, to the exact bytes checked by that write.
export function saveWithSettings<T>(recipe: Own, save: () => T): T {
  const store = installationLibrary();
  const previous = recipe[snapshot];
  const after = commit(recipe, store);
  try {
    return save();
  } catch (error) {
    if (localStorage.getItem(key) === after) {
      if (store.raw === null) localStorage.removeItem(key);
      else localStorage.setItem(key, store.raw);
      recipe[snapshot] = previous;
    }
    throw error;
  }
}

export function removeOwn(id: string, expected?: Own) {
  try {
    const {rows, write} = installationLibrary();
    if (expected && (expected.id !== id || !matches(expected, rows))) return false;
    const rest = rows.filter(r => r.id !== id);
    if (rest.length !== rows.length - 1) return false;
    write(rest);
    return true;
  } catch { return false; }
}

/** The recipe as the installation knows it. Its `own_` id is never sent anywhere. */
export const localFlows = new WeakMap<Item, InstallationFlow>();
export const localScans = new WeakMap<Item, string>();
/** Recipes whose scan asks to read connected drives. */
export const localDriveScans = new WeakSet<Item>();
export const configurableInstalls = new WeakSet<Item>();
export const installationValues = new WeakMap<Item,Record<string,unknown>>();
export const localSources = new WeakMap<Item, string>();
export const localLaunchers = new WeakMap<Item, string>();
export const localDownloads = new WeakMap<Item, string>();
export function downloadSource(own: Own) {
  return own.kind !== 'folder' && own.generated?.rules === own.source && own.generated.download
    && typeof own.generated.from === 'string' && own.generated.from.length <= sourceLimit ? own.generated.from : undefined;
}

export function itemOf(own: Own): Item {
  if (staleRecipe(own)) throw new Error();
  const plain = readSource(own.source, own.kind).plain;
  const scan = own.kind === 'launcher' && own.generated?.rules === own.source ? own.generated.scan : undefined;
  const download = downloadSource(own);
  const launcher = own.kind === 'launcher' && own.generated?.rules === own.source ? own.generated.launcher : undefined;
  const now = codeOf(own) + '\n' + plain + (scan ? '\n' + scan : '') + (download ? '\n' + download : '') + (launcher ? '\n' + launcher : '');
  if (own.used !== now) {
    const next = {...own, used: now, revision: own.revision + Number(own.used !== undefined)};
    if (!saveOwn(next)) throw new Error();
    Object.assign(own, next);
  }
  const item = {
    id: own.id,
    revision: own.revision,
    title: own.name || trText('Untitled recipe'),
    code: codeOf(own),
    script: plain,
    updated: own.updated,
  };
  const input = own.generated;
  const source = input?.rules === own.source && typeof input.from === 'string' && input.from.length <= sourceLimit
    ? input.from : own.source;
  if (source !== plain) {
    localSources.set(item, source);
    if (input?.rules===own.source && input.configurable) configurableInstalls.add(item);
  }
  if (input?.rules === own.source && input.flow) localFlows.set(item,input.flow);
  if (launcher) localLaunchers.set(item, launcher);
  if (download) localDownloads.set(item, download);
  if (typeof scan === 'string' && scan) localScans.set(item, scan);
  if (scan && own.generated?.scanDrives === true) localDriveScans.add(item);
  return item;
}
