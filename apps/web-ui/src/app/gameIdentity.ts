import { reporting } from './libraryRules.json';
import { launcherRegistrations } from './launcherPolicy';
import { trText } from '../i18n';
import type { AppInstance, ExecutableRegistration, ObservedProduct } from '../bridge/types';

export type StoreGame = {
  store: string;
  game_id: string;
  version: string | null;
};

const {products, stores} = reporting;
const catalog = new Map(products.map(row => [row.key, row]));
const knownStores = new Set([...products, ...stores].map(row => row.store));
export function knownHistoryGame(key: string): boolean {
  return /^[a-z0-9-]+\/[a-z0-9-]{1,32}$/.test(key) && knownStores.has(key.split('/')[0]);
}

const numeric = (s: string) => /^[1-9]\d{0,9}$/.test(s) && Number(s) <= 4294967295;
export function observedGame(product: ObservedProduct): StoreGame | undefined {
  if (typeof product.game_id !== 'string') return;
  if (stores.some(row => row.uri && row.store === product.store) && numeric(product.game_id)) {
    return {store:product.store, game_id:product.game_id, version:null};
  }
  const entry = catalog.get(product.store + ':' + product.game_id);
  if (!entry) return;
  const value = product.version;
  const version = typeof value === 'string' && /^\d{1,8}(\.\d{1,8}){1,3}$/.test(value) ? value : null;
  return {store:entry.store, game_id:entry.id, version};
}

export function registrationGame(instance: AppInstance, reg: ExecutableRegistration): StoreGame | undefined {
  if (reg.id === instance.primary_registration_id || reg.id === 'main') return;
  const override = reg.launch_override;
  const app = override?.store_app_id ?? '';
  const slug = instance.profile_slug;
  for (const rule of stores) {
    const { store, prefix } = rule;
    const own = rule.slugs.includes(slug);
    if (rule.installedCode && own && typeof app === 'string' && /^[a-z0-9]{2,16}$/i.test(app)
        && reg.id === prefix + app.toLowerCase() && override?.install_dir) {
      return {store, game_id:app.toLowerCase(), version:null};
    }
    const catalogID = override?.epic_catalog_id;
    if (rule.catalog && own && reg.id.startsWith(prefix) && !launcherRegistrations.has(reg.id)
        && typeof catalogID === 'string' && /^[a-f0-9]{32}$/.test(catalogID)) {
      return {store, game_id:catalogID, version:null};
    }
    if (!rule.uri) continue;
    const match = new RegExp(rule.uri, 'i').exec(override?.launch_uri ?? '');
    const id = match?.[1] ?? (own && reg.id === prefix + app ? app : '');
    if (typeof id === 'string' && numeric(id) && (!app || app === id)) return {store, game_id:id, version:null};
  }
  return;
}

export function productGame(instance: AppInstance, product: ObservedProduct) {
  const reg = instance.registrations?.find(r => r.id === product.registration);
  const registered = reg && registrationGame(instance, reg);
  const observed = observedGame(product);
  if (registered && observed && registered.store === observed.store && registered.game_id !== observed.game_id) return;
  return registered ? {...registered, version:observed?.version ?? null} : observed;
}

const titles = new Map(products.map(row => [row.store + '/' + row.id, row.title]));

export function gameTitle(key: string) {
  const title = titles.get(key);
  return title ? trText(title) : key.replace('/', ' #');
}
