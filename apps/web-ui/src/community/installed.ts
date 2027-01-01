import { lifecycleGuard } from '../app/lifecycleGuard';
import { reviewStamp } from './recipeTarget';
import type { AppInstance, ExeveryBridge, SetContainerConfigRequest } from '../bridge/types';
import type { LauncherSetup } from './automate';
import { gameConfigKey, gameSetting, recipePrograms } from '../app/gameExe';
import { offeredGraphicsBackend } from '../app/appModel';
import { primary } from './automate';
import { validRef } from './library';
import { parseRecipe } from './recipe';
import recipes from './recipes';
import { trText } from '../i18n';
import { esc } from '../app/uiKit';
import { WINDOWS_LOCALE_OPTIONS } from '../app/state';

const key = (app: AppInstance) => 'exevery:recipe:1:' + app.instance_id;
export const instanceStem = (id: string) => 'luau-' + id.replaceAll('_', '-');
function checkedScript(script:string) {
  parseRecipe(script);
  return script.trim().split('\n').filter(line=>!line.startsWith('suggest(')).join('\n');
}
export function pin(app: AppInstance, setup: LauncherSetup) {
  if (!primary(app) || !app.instance_id.startsWith(instanceStem(setup.id) + '.')) return false;
  try {
    // Bundled rules can change independently of the local copy.
    const builtin = Object.hasOwn(recipes, setup.id) ? recipes[setup.id as keyof typeof recipes] : undefined;
    if (builtin && setup.script === undefined) setup = { ...setup, script: builtin };
    const published = builtin && Number.isSafeInteger(setup.revision) && setup.revision! > 0;
    if (!setup.script || (builtin ? !published && setup.script !== builtin : !validRef({id:setup.id, revision:setup.revision!}))) return false;
    setup = { ...setup, script: checkedScript(setup.script) };
    const old = pinned(app);
    localStorage.setItem(
      key(app),
      JSON.stringify({ created: app.created_at, setup, previous: old?.id === setup.id ? old : undefined }),
    );
    return true;
  } catch {
    return false;
  }
}
export function pinned(app: AppInstance, previous = false): LauncherSetup | undefined {
  try {
    const data = JSON.parse(localStorage.getItem(key(app)) ?? 'null');
    if (!data || data.created !== app.created_at || !primary(app)) return;
    const setup = (previous ? data.previous : data.setup) as LauncherSetup;
    if (!setup) return;
    if (!app.instance_id.startsWith(instanceStem(setup.id) + '.')) return;
    if (setup.script !== undefined) {
      if (!Object.hasOwn(recipes, setup.id) && !validRef({ id: setup.id, revision: setup.revision! })) return;
      return { ...setup, script: checkedScript(setup.script) };
    } else if (!Object.hasOwn(recipes, setup.id)) return;
    return setup;
  } catch {
    return;
  }
}

export function proposed(setup: LauncherSetup) {
  const rule = parseRecipe(setup.script ?? recipes[setup.id as keyof typeof recipes]);
  return {
    ...(rule.graphics ? { graphics_backend: rule.graphics } : {}),
    ...(rule.resolution ? { display_resolution_limit: rule.resolution } : {}),
  };
}
export function settingsSummary(setup: LauncherSetup) {
  return Object.values(proposed(setup)).join(' · ');
}
export function setupSummary(setup: LauncherSetup) {
  const rule = parseRecipe(setup.script ?? recipes[setup.id as keyof typeof recipes]);
  const {allowed, reserved} = recipePrograms(rule.games);
  const rows = [
    [trText('Installer file'), rule.format === 'both' ? 'EXE / MSI' : rule.format.toUpperCase()],
    [trText('Windows language'), setup.locale === 'auto' ? trText('Auto (System Default)') : WINDOWS_LOCALE_OPTIONS.find((o) => o.value === setup.locale)?.label ?? setup.locale],
    [trText('Launch target'), rule.clients.join(' / ')],
    [trText('Folder name'), rule.folder],
    [trText('게임 스캔'), rule.games.length ? allowed.join(' / ') : '*.exe'],
    [trText('Recipes unavailable for reserved program names'), reserved.join(' / ')],
    [trText('Settings'), settingsSummary(setup)],
    ['Microsoft .NET Framework', rule.dotnet ? trText('Optional') : ''],
    [trText('Mac 바로가기'), rule.shortcut ? trText('Optional') : ''],
  ];
  return (
    '<dl class="recipe-summary">' +
    rows
      .map(([label, value]) => (value ? `<dt>${esc(label)}</dt><dd translate="no">${esc(value)}</dd>` : ''))
      .join('') +
    '</dl>'
  );
}
function setupError(error: unknown): never {
  if ((error as { code?: string } | null)?.code === 'exevery_core_failed')
    throw Object.assign(Error('setup'), { code: 'setup_rejected', cause: error });
  throw error;
}
type ConfigBridge = Pick<ExeveryBridge, 'setContainerConfig' | 'getInstances' | 'gameRecipe'>;
export class SettingsChanged extends Error {}

function environment(app: AppInstance) {
  const client = primary(app);
  if (!client?.path) throw new SettingsChanged();
  return JSON.stringify([app.instance_id, app.created_at, app.prefix_path_override, client.id, client.path]);
}

async function checkStopped(bridge: Pick<ExeveryBridge, 'getInstances'>, app: AppInstance) {
  const expected = environment(app);
  const found = (await bridge.getInstances({ currentSettings: true })).instances.filter((i) => i.instance_id === app.instance_id);
  const live = found[0];
  if (
    found.length !== 1 ||
    environment(live) !== expected ||
    !['installed', 'stopped'].includes(live.status) ||
    live.launch_phase
  )
    throw new SettingsChanged();
  return live;
}

// Compare the scope of a shared change as well as its values. A new program
// or a removed override can change who inherits the defaults.
function settingsReview(app: AppInstance, setup: LauncherSetup) {
  const cfg = app.container_config;
  if (!cfg) throw new SettingsChanged();
  const proposal = proposed(setup);
  const graphics = cfg.graphics_backend ?? 'auto';
  const resolution = cfg.display_resolution_limit ?? 'native';
  const rows = (app.registrations ?? []).map(reg => {
    const key = gameConfigKey(reg.path);
    const route = reg.launch_override;
    return {
      id: reg.id, path: reg.path, label: reg.label || reg.id,
      product: [route?.store_app_id, route?.epic_catalog_id, route?.launch_uri, route?.install_dir, route?.prefer_direct_exe],
      renderer: proposal.graphics_backend && route?.graphics_backend,
      limit: proposal.display_resolution_limit && key && gameSetting(cfg.game_display_limits, key),
    };
  });
  const ids = new Set(rows.map(row => row.id));
  if (ids.size !== rows.length || rows.some(row => !row.id || !row.path)) throw new SettingsChanged();
  const changes: {field: 'renderer' | 'resolution'; before: string; after: string; programs: string[]}[] = [];
  const patch: SetContainerConfigRequest = { instance_id: app.instance_id };
  const counts = new Map<string, number>();
  for (const row of rows) counts.set(row.label, (counts.get(row.label) ?? 0) + 1);
  const names = (selected: typeof rows) => selected.map(row =>
    counts.get(row.label) === 1 ? row.label : row.label + ' · ' + row.id);
  if (proposal.graphics_backend && proposal.graphics_backend !== graphics) {
    patch.graphics_backend = proposal.graphics_backend;
    changes.push({
      field: 'renderer', before: graphics, after: proposal.graphics_backend,
      programs: names(rows.filter(row => !row.renderer || offeredGraphicsBackend(row.renderer) !== row.renderer)),
    });
  }
  if (proposal.display_resolution_limit && proposal.display_resolution_limit !== resolution) {
    patch.display_resolution_limit = proposal.display_resolution_limit;
    changes.push({
      field: 'resolution', before: resolution, after: proposal.display_resolution_limit,
      programs: names(rows.filter(row => !row.limit)),
    });
  }
  const binding = JSON.stringify([environment(app), rows, proposal, changes]);
  const client=primary(app)!;
  const scope = [app.instance_id,app.created_at,app.prefix_path_override,client.id,graphics,resolution,
    Object.keys(cfg.game_display_limits ?? {}).sort().map(key=>[key,cfg.game_display_limits![key]]),
    (app.registrations ?? []).map(reg=>{
      const route=reg.launch_override;
      return [reg.id,reg.path,reg.label,route?.store_app_id,route?.launch_uri,route?.epic_catalog_id,
        route?.prefer_direct_exe,route?.install_dir,route?.graphics_backend];
    })];
  return { changes, binding, patch, scope, registration:client.id };
}

export async function previewSettings(bridge: ConfigBridge, app: AppInstance, setup: LauncherSetup) {
  return settingsReview(await checkStopped(bridge, app), setup);
}

export async function applySettings(bridge: ConfigBridge, app: AppInstance, setup: LauncherSetup,
    expected?: string, active = () => true) {
  if (!Object.keys(proposed(setup)).length) return;
  if (!bridge.setContainerConfig) throw Error('settings');
  const binding = expected ?? settingsReview(app, setup).binding;
  const current = await previewSettings(bridge, app, setup);
  if (current.binding !== binding || !active()) throw new SettingsChanged();
  if (!current.changes.length) return;
  if (bridge.gameRecipe) {
    const recipe={v:1,scope:'defaults',...Object.fromEntries(current.changes.map(c=>[c.field,c.after]))} as const;
    const target={instance_id:app.instance_id, registration_id:current.registration};
    const review=await bridge.gameRecipe({...target,game_recipe:{recipe}}).catch(setupError);
    if (!review.token || review.targetStamp!==await reviewStamp(current.scope) || !active()) throw new SettingsChanged();
    const saved=await bridge.gameRecipe({...target,game_recipe:{recipe,confirm:review.token}}).catch(setupError);
    if (!saved.saved) throw new SettingsChanged();
    return;
  }
  const result = await bridge.setContainerConfig(current.patch).catch(setupError);
  if (result.instance_id !== app.instance_id) throw Error('settings');
  if (!result.ok) throw Object.assign(Error('settings'), { code: 'setup_rejected' });
}

// Installer consent covers a new environment. Review any additional apps
// or custom defaults from the installed environment before changing them.
export async function applyNewSettings(bridge: ConfigBridge, app: AppInstance, setup: LauncherSetup) {
  const review = settingsReview(app, setup);
  if (review.changes.length && (app.registrations?.length !== 1 ||
      review.changes.some(c => c.before !== (c.field === 'renderer' ? 'auto' : 'native')))) {
    throw new SettingsChanged();
  }
  const rules = setup.script ?? recipes[setup.id as keyof typeof recipes];
  await applySettings(bridge, app, setup, review.binding, () => {
    const saved = pinned(app);
    return saved?.id === setup.id && saved.revision === setup.revision && saved.script === rules;
  });
}

export async function installComponent(
  bridge: Pick<ExeveryBridge, 'getInstances' | 'installDotnet'>,
  app: AppInstance,
  valid: () => boolean = () => true,
) {
  const live = await checkStopped(bridge, app);
  if (!valid() || app.registrations_revision !== live.registrations_revision || live.active_session_id) throw new SettingsChanged();
  return installReviewedComponent(bridge, app);
}

export async function installReviewedComponent(
  bridge: Pick<ExeveryBridge, 'getInstances' | 'installDotnet'>,
  app: AppInstance,
) {
  if (!bridge.installDotnet) throw Error('unavailable');
  const guard = lifecycleGuard(app, false).lifecycle_guard;
  if (!guard) throw new SettingsChanged();
  const info = await bridge.installDotnet(app.instance_id, guard, app.prefix_path_override ?? '').catch(setupError);
  if (info.instance_id !== app.instance_id || info.installed === undefined) throw Error('Microsoft .NET');
  if (!info.installed) throw Object.assign(Error('Microsoft .NET'), { code: 'setup_rejected' });
  return info;
}
