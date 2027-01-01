import type { AppInstance, ExecutableRegistration, LaunchCandidate, ExeveryBridge } from '../bridge/types';
import catalog from '../app/launcherCatalog.json';
import type { LauncherInput } from './launcherVM';
import { portableLocales } from './environment';
import { runDecision } from './run';

export interface LauncherSetup {
  requirements?: import('./catalogMeta').Metadata;
  id: string;
  locale: string;
  entry: string;
  script?: string;
  revision?: number;
}
type Inventory = Pick<ExeveryBridge, 'getLaunchCandidates' | 'getInstances' | 'runContainerUtility'>;
type Decide = (input: LauncherInput) => Promise<unknown>;
export interface Target {
  kind: 'candidate' | 'direct' | 'product';
  label: string;
  path: string;
  reg?: string;
  identity: string;
}
const localDecision: Decide = (launcher) => runDecision({ launcher }, (data) => data);
const norm = (s: string) => s.replaceAll('\\', '/').normalize('NFC');
const leaf = (s: string) => norm(s).split('/').pop() ?? '';
const parent = (s: string) => norm(s).split('/').slice(1, -1).join('/');
const same = (a: string, b: string) => norm(a).toLowerCase() === norm(b).toLowerCase();
const unique = (items: LaunchCandidate[]) => {
  const out: LaunchCandidate[] = [];
  for (const item of items) {
    if (!/\.exe$/i.test(item.windows_path) || out.some((i) => norm(i.windows_path) === norm(item.windows_path)))
      continue;
    out.push(item);
  }
  return out;
};
export function primary(app: AppInstance) {
  const id = app.primary_registration_id ?? 'main';
  const hits = app.registrations?.filter((r) => r.id === id) ?? [];
  return hits.length === 1 ? hits[0] : undefined;
}
function signature(reg: ExecutableRegistration) {
  return JSON.stringify([reg.id, reg.source, reg.path, reg.args ?? [], reg.working_dir, reg.launch_override]);
}
function inventory(app: AppInstance, items: LaunchCandidate[]): Target[] {
  const main = primary(app);
  if (!main) return [];
  const launcherOnly = catalog.some(({detect}) =>
    detect?.launch === 'openLauncher' && same(detect.launcherExe, leaf(main.path)));
  const out: Target[] = [];
  for (const reg of app.registrations ?? []) {
    if (
      reg.id === main.id ||
      !reg.id ||
      !reg.path ||
      app.registrations!.filter((r) => r.id === reg.id).length !== 1
    )
      continue;
    const route = reg.launch_override;
    // Only the scanner can identify a store product without a launch link.
    // User arguments never confer a launcher action.
    const product = !route?.prefer_direct_exe && (!!route?.launch_uri?.trim() ||
      (reg.source === 'auto_discovered' && !!route?.store_app_id?.trim() && !launcherOnly));
    if (same(reg.path, main.path) && !product) continue;
    out.push({
      kind: product ? 'product' : 'direct',
      label: reg.label,
      path: reg.path,
      reg: reg.id,
      identity: signature(reg),
    });
  }
  for (const c of unique(items)) {
    if (!/^C:\//i.test(norm(c.windows_path)) || app.registrations?.some((r) => same(r.path, c.windows_path)))
      continue;
    out.push({
      kind: 'candidate',
      label: leaf(c.windows_path),
      path: c.windows_path,
      identity: JSON.stringify([c.windows_path, c.host_path, c.kind]),
    });
  }
  return out;
}

export class LauncherPlan {
  readonly id: string;
  private readonly decide: Decide;
  constructor(
    id: string,
    decide: Decide = localDecision,
    readonly script?: string,
  ) {
    this.id = id;
    this.decide = decide;
  }
  private async ask(phase: LauncherInput['phase'], value = '', rows: string[] = []) {
    const a = await this.decide({ phase, id: this.id, script: this.script, value, rows });
    if (!Array.isArray(a) || typeof a[0] !== 'string') throw Error('invalid launcher action');
    return a;
  }
  async source(): Promise<LauncherSetup> {
    const [action, locale, entry] = await this.ask('source');
    if (
      action !== 'slot' ||
      !['auto', ...Object.values<string>(portableLocales)].includes(locale) ||
      !['client', 'play', 'web', 'service', 'channel'].includes(entry)
    )
      throw Error('source');
    return { id: this.id, locale, entry, ...(this.script ? { script: this.script } : {}) };
  }
  async install(path: string) {
    const [action, mode] = await this.ask('install', path.match(/\.(exe|msi)$/i)?.[1].toLowerCase() ?? '');
    return action === 'install' && mode === 'semi-automatic';
  }
  async bind(items: LaunchCandidate[]) {
    // Shortcuts can name other drives or omit required arguments. Only a
    // directly observed local file is eligible for unattended registration.
    const candidates = unique(
      items.filter(
        (c) =>
          c.kind === 'exe' &&
          /^C:\/(?!windows\/)/i.test(norm(c.windows_path)) &&
          !norm(c.windows_path).slice(2).includes(':') &&
          !norm(c.windows_path).split('/').some((part) => !part || part === '..' || part === '.'),
      ),
    );
    // Only the bridge can corroborate a changed file with an exact shortcut
    // target or observed program path. A name match is only a filter.
    const installed = candidates.filter(c =>
      ['created', 'modified', 'replaced'].includes(c.install_change ?? '') &&
      (c.install_evidence === 'start_menu' || c.install_evidence === 'desktop' || c.install_evidence === 'process'));
    const rows = installed.flatMap((c) => [leaf(c.windows_path), parent(c.windows_path)]);
    const [action, n] = await this.ask('bind', '', rows);
    return action === 'register' && Number.isInteger(n) && n > 0 ? installed[n - 1] : undefined;
  }
  async open(app: AppInstance) {
    if (!primary(app) || app.launch_phase || !['installed', 'stopped', 'running'].includes(app.status))
      return 'wait';
    const [action] = await this.ask('open', app.status === 'running' ? 'running' : 'idle');
    return action === 'open' && app.status !== 'running' ? 'open' : action === 'discover' ? 'discover' : 'wait';
  }
  async discover(bridge: Inventory, app: AppInstance) {
    const candidates = await bridge.getLaunchCandidates?.(app.instance_id, 'library');
    return this.filterTargets(inventory(app, candidates?.candidates ?? []), primary(app)?.path);
  }
  async filterTargets(options: Target[], mainPath?: string) {
    const sibling = (path: string) =>
      mainPath && same(norm(path).slice(0, -leaf(path).length), norm(mainPath).slice(0, -leaf(mainPath).length))
        ? leaf(mainPath)
        : '';
    const allowed: Target[] = [];
    for (let start = 0; start < options.length; start += 128) {
      const batch = options.slice(start, start + 128);
      const [action, flags] = await this.ask(
        'discover',
        '',
        batch.flatMap((t) => [t.kind, leaf(t.path), sibling(t.path)]),
      );
      if (
        action !== 'games' ||
        typeof flags !== 'string' ||
        flags.length !== batch.length ||
        !/^[01]+$/.test(flags)
      )
        throw Error('inventory');
      allowed.push(...batch.filter((_, i) => flags[i] === '1'));
    }
    return allowed;
  }
  async resolve(bridge: Inventory, app: AppInstance, target: Target, current: () => boolean) {
    const fresh = async () => {
      const instances = (await bridge.getInstances()).instances.filter((i) => i.instance_id === app.instance_id);
      const item = instances[0],
        client = item && primary(item),
        known = primary(app);
      if (
        !current() ||
        instances.length !== 1 ||
        !client ||
        !known ||
        signature(client) !== signature(known) ||
        item.created_at !== app.created_at ||
        item.launch_phase ||
        !['running', 'installed', 'stopped'].includes(item.status)
      )
        throw Error('changed');
      return item;
    };
    let item = await fresh();
    const match = (await this.discover(bridge, item)).filter(
      (t) => t.identity === target.identity && t.kind === target.kind,
    );
    if (match.length !== 1 || !current()) throw Error('changed');
    let selected = match[0];
    if (selected.kind === 'candidate') {
      if (!bridge.runContainerUtility || (await this.ask('play', 'candidate'))[0] !== 'add' || !current())
        throw Error('action');
      const result = await bridge.runContainerUtility({
        instance_id: item.instance_id,
        utility: 'add_candidate',
        candidate_exe: selected.path,
      });
      if (!result.ok || result.status === 'cancelled') throw Error('cancelled');
      item = await fresh();
      const added = inventory(item, []).filter((t) => t.kind === 'direct' && norm(t.path) === norm(selected.path));
      if (added.length !== 1) throw Error('registration');
      selected = added[0];
      const reg = item.registrations?.find((r) => r.id === selected.reg);
      if (!reg || reg.args?.length || reg.launch_override) throw Error('changed');
    }
    if (!selected.reg || (await this.ask('play', selected.kind))[0] !== 'launch') throw Error('action');
    item = await fresh();
    if (!inventory(item, []).some((t) => t.identity === selected.identity)) throw Error('changed');
    return { instance: item, registration: selected.reg };
  }
  async observe(app: AppInstance, reg: string, expired: boolean) {
    const matched =
      app.status === 'running' &&
      !app.launch_phase &&
      app.active_registration_id === reg &&
      primary(app)?.id !== reg &&
      app.registrations?.some((r) => r.id === reg);
    if (!matched && !expired) return 'wait';
    const [action] = await this.ask('observe', matched ? 'matched' : 'expired');
    return matched && action === 'running' ? 'running' : 'unconfirmed';
  }
}
