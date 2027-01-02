// Generate the synchronous web and native views of the bundled Luau declarations.
// Only repository sources enter this build step. User recipes run in the app.
import { LuauState } from 'luau-web';
import { readFileSync, writeFileSync, readdirSync, existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { resolve } from 'node:path';

const root = fileURLToPath(new URL('.', import.meta.url));
const read = path => readFileSync(resolve(root, path), 'utf8');
const list = path => readdirSync(resolve(root, path)).sort();
const declarations = {}, summaries = {};
const steps = {}, entries = [], hosts = [], claimed = new Set();
// Listing is a distribution decision, independent of what a recipe does.
let unlisted;
const labels = JSON.parse(read('src/community/setupMessages.json'));

function unpack(value) {
  if (typeof value?.keys !== 'function') return value;
  const keys = value.keys();
  if (keys.every(n => typeof n === 'number')) {
    return keys.sort((a,b) => a-b).map(n => unpack(value.get(n)));
  }
  return Object.fromEntries(keys.sort().map(key => [key, unpack(value.get(key))]));
}

function emit(path, value) {
  const body = JSON.stringify(value, null, 2) + '\n';
  if (existsSync(resolve(root,path)) && read(path) === body) return;
  if (process.argv.includes('--check')) throw Error('Regenerate ' + path + ' with node launcher-data.mjs');
  writeFileSync(resolve(root,path),body);
}

function add(id, row, plan, schemes = [], profile = false) {
  if (!/^[a-z0-9-]+$/.test(id) || Object.hasOwn(steps,id) || !row.name) throw Error(id);
  if (Object.hasOwn(row,'recommended')) throw Error('Use distribution.luau for ' + id);
  const built = buildPlan(id, plan);
  if (row.openAfterSetup !== undefined && typeof row.openAfterSetup !== 'boolean')
    throw Error('Invalid openAfterSetup for ' + id);
  if (row.openAfterSetup) built.openAfterSetup = true;
  steps[id] = unlisted.includes(id) ? null : built;
  const aliases = [...schemes, ...(row.aliases ?? [])];
  for (const scheme of aliases) {
    if (!/^[a-z][a-z0-9+.-]{0,62}$/.test(scheme) || claimed.has(scheme) ||
        ['http','https','file','mailto','tel','data','javascript'].includes(scheme)) throw Error('Invalid scheme in ' + id);
    claimed.add(scheme);
  }
  const certificate = row.certificate;
  if (certificate && (!/^[a-z0-9.-]+$/.test(certificate.hostname) ||
    !Number.isInteger(certificate.port) || certificate.port < 1 || certificate.port > 65535)) throw Error('Invalid certificate in ' + id);
  if (row.summaries) summaries[id] = {name:row.catalogName ?? row.name, text:row.summaries};
  hosts.push({id, name: row.name, profile, schemes:aliases, certificate, recommended:unlisted.includes(id) ? false : undefined});
}

const state = await LuauState.createAsync();
const callbacks = Object.fromEntries(['result','check','download'].map(key =>
  [key, read('src/community/setup' + key[0].toUpperCase() + key.slice(1) + '.luau').trim()]));
const workflow = read('../../exevery-core/src/default_workflow.luau').trim();
callbacks.workflow = 'install.workflow([[\n' + workflow + '\n]])';
function buildPlan(id, plan) {
  const used = new Set();
  const guidance = plan.steps.map(([stage, message, action]) => {
    if (!['install_started','installer_window','install_ready','installed','launcher_first_run','game_ready'].includes(stage)
        || used.has(stage) || !Object.hasOwn(labels,message) || typeof action !== 'boolean')
      throw Error('Invalid setup step for ' + id);
    used.add(stage);
    return 'on.' + stage + '(function() notify(' + JSON.stringify(labels[message].en) + ', ' + action + ') end)';
  }).join('\n');
  if (!plan.callbacks.every(key => Object.hasOwn(callbacks,key))
      || new Set(plan.callbacks).size !== plan.callbacks.length) throw Error('Invalid callbacks for ' + id);
  return {guidance, callbacks:plan.callbacks};
}

try {
  const [distribution] = await state.loadstring(read('src/community/distribution.luau'),'distribution',true)();
  const bundled = unpack(distribution);
  unlisted = bundled.unlisted;
  for (const [id, policy] of Object.entries(bundled.installers)) {
    if (!/^[a-z0-9-]+$/.test(id) || !policy.hosts.length ||
        policy.hosts.some(host => !/^[a-z0-9.-]+$/.test(host)) ||
        [policy.terms, policy.page].some(url => url && new URL(url).protocol !== 'https:')) {
      throw Error('Invalid publisher policy for ' + id);
    }
  }
  emit('src/community/installerPolicies.json', bundled.installers);
  const [plan] = await state.loadstring(read('src/community/setupPlan.luau'),'setup plan',true)();
  const [empty] = await state.loadstring('return {}','generic',true)();
  for (const kind of ['installer','folder']) steps[kind] = buildPlan(kind, unpack((await plan(kind,empty))[0]));
  async function run(path, prefix = '') {
    const [row] = await state.loadstring(prefix + '\n' + read(path),path,true)();
    return [unpack(row),unpack((await plan('launcher',row))[0])];
  }
  const base = '../../exevery-core/src/container/';
  const [shared, modules] = await state.loadstring('return {},{}','library',true)();
  const order = read(base+'launcher_recipes/order.txt').trim().split('\n');
  for (const [i,id] of order.entries()) {
    const [mod] = await state.loadstring(read(base+'launcher_recipes/'+id+'.luau'),id,true)(shared);
    modules.set(i+1,mod);
  }
  const [rules] = await state.loadstring(read('src/community/libraryRules.luau'),'library rules',true)(modules);
  const {identities, artwork, publisherArtwork, clientCache, helpers, reporting, skipProgramIcons} = unpack(rules);
  const unique = (rows,key) => new Set(rows.map(r=>r[key])).size === rows.length;
  if (!unique(identities,'store') || !unique(artwork,'prefix')) throw Error('Duplicate library rule');
  for (const rule of identities) {
    if (!/^[a-z0-9-]+$/.test(rule.store) || !!rule.prefix === !!rule.registration) throw Error('Invalid store rule');
    for (const pattern of [rule.registration,rule.uri].filter(Boolean)) {
      if (!pattern.startsWith('^') || new RegExp(pattern).test('')) throw Error('Invalid identity pattern');
    }
  }
  function checkPath(path) {
    if (path.split('/').some(part=>!part || part==='.' || part==='..' || /[\\:]/.test(part))) throw Error('Invalid artwork path');
  }
  [...clientCache.clients,clientCache.macClient,clientCache.cache,...Object.values(clientCache.fields).flat()].forEach(checkPath);
  for (const {prefix,manifest,web,folders,catalog} of artwork) {
    if (!/^[a-z0-9-]+-$/.test(prefix) || [manifest,web,folders,catalog].filter(Boolean).length !== 1)
      throw Error('Invalid artwork rule');
    const paths = [manifest?.path,web?.channels,web?.root,web?.responses,web?.cache,
      folders?.root,folders?.subfolder,catalog?.legacyFile,catalog?.root,catalog?.channel,catalog?.cache];
    paths.filter(p=>p!==undefined).forEach(checkPath);
  }
  if (!unique(publisherArtwork, 'registration')) throw Error('Duplicate publisher artwork');
  for (const {registration,url,sha256} of publisherArtwork) {
    const source = new URL(url);
    if (!/^[a-z0-9_-]+$/.test(registration) || !/^[a-f0-9]{64}$/.test(sha256) ||
        source.protocol !== 'https:' || source.username || source.password || source.port || source.hash || source.search)
      throw Error('Invalid publisher artwork');
  }
  emit('src/app/launcherHelpers.json',helpers);
  const [library] = await state.loadstring(read(base+'launcher_library.luau'), 'stores', true)(shared,modules);
  const [projection] = await library.get('shell_policy')();
  const shell = unpack(projection);
  for (const key of ['id','store','prefix','scheme']) {
    if (!unique(shell.clients,key)) throw Error('Duplicate launcher ' + key);
  }
  for (const client of shell.clients) {
    if (!/^[a-z0-9-]+-$/.test(client.prefix) || !/^[a-z][a-z0-9.+-]*$/.test(client.scheme) ||
        !client.programs.length || client.programs.some(name => !/^[a-z0-9. _-]+\.exe$/.test(name)))
      throw Error('Invalid client ' + client.id);
    [...(client.folders ?? []), ...(client.paths ?? [])].forEach(checkPath);
  }
  [...shell.installed,...shell.indexes,...shell.search].forEach(path => checkPath(path.replace(/\/$/,'')));
  emit('src/app/libraryRules.json',{identities,artwork,publisherArtwork,clientCache,shell,reporting,skipProgramIcons});
  const [stores] = await library.get('store_identifiers')();
  emit('src/app/storeSlugs.json', stores.keys().sort());
  for (const id of list('../../profiles')) {
    const base = '../../profiles/' + id + '/';
    if (!existsSync(resolve(root,base + 'install.luau'))) continue;
    const [row, setup] = await run(base + 'settings.luau');
    const code = read(base + 'install.luau');
    // Existing installations need client identification, never installer actions.
    declarations[id] = code.split('\n').map(line => line.trim())
      .filter(line => /^(client|format)\("/.test(line) && line !== 'format("exe")')
      .join('\n').toLowerCase();
    // Inspect only the callback declarations, without an installer or a filesystem.
    const [links] = await state.loadstring(
      'local links = {}\nlocal function ignore(...) end\n' +
      'local client,format,place,directory,whole_with,remove,download,environment,complete,waits_for,longest,end_session,launch = ' +
      'ignore,ignore,ignore,ignore,ignore,ignore,ignore,ignore,ignore,ignore,ignore,ignore,ignore\n' +
      'local outcome = ignore\nlocal install = {download_page=ignore}\n' +
      'local function link(uri) table.insert(links, assert(string.match(uri, "^([a-z0-9.+%-]+)://"))) end\n' +
      'local on = {installer_selected=ignore,install_started=ignore,installed=ignore,before_launch=function(f) f() end}\n' +
      code + '\nreturn links',id,true)();
    add(id,row,setup,unpack(links),true);
  }
  for (const file of list('src/community/launchers').filter(f=>f.endsWith('.luau'))) {
    const [row, setup] = await run('src/community/launchers/' + file,
      'local function ignore(...) end\nlocal client,entry,language,folder,loopback = ignore,ignore,ignore,ignore,ignore');
    if (row.id + '.luau' !== file) throw Error(file);
    const rules = read('src/community/launchers/' + file).split('\nreturn {', 1)[0].trim();
    if (!rules.split('\n').every(line => /^(client|entry|language|folder|loopback)\("/.test(line)))
      throw Error('Unexpected client declaration in ' + file);
    declarations[row.id] = rules;
    add(row.id,row,setup);
    entries.push(row);
  }
} finally { state.destroy(); }
for (const id of unlisted) {
  if (!hosts.some(host=>host.id===id)) throw Error('Unknown unlisted launcher ' + id);
}
emit('src/app/launcherCatalog.json',entries);
emit('src/community/launcherClients.json',declarations);
emit('src/community/setupSteps.json',{callbacks,steps});
emit('src/app/launcherSettings.json',hosts);
emit('src/app/launcherSummaries.json',summaries);
