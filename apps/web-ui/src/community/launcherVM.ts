import recipes from './recipes';
import helpers from '../app/launcherHelpers.json';
import { matchesClient, parseRecipe } from './recipe';
import { portableLocales } from './environment';
import { LuauState } from 'luau-web';
import source from './launchers.luau?raw';

export interface LauncherInput {
  id: string;
  script?: string;
  phase: 'source' | 'install' | 'bind' | 'open' | 'discover' | 'play' | 'observe';
  value: string;
  rows: string[];
}

// Load only the local program. Never interpolate paths or user data into source.
export async function evaluateLauncher(input: LauncherInput): Promise<unknown> {
  if (input.rows.length > 768 || input.rows.some((s) => typeof s !== 'string' || s.length > 512)) {
    // Never choose a client from a partial inventory.
    if (input.phase === 'bind') return ['review'];
    throw Error('capacity');
  }
  const script =
    input.script ?? (Object.hasOwn(recipes, input.id) ? recipes[input.id as keyof typeof recipes] : undefined);
  if (!script) throw Error('missing recipe');
  const rule = parseRecipe(script);
  const locale = rule.language ? portableLocales[rule.language as keyof typeof portableLocales] : 'auto';
  if (input.phase === 'bind' && input.rows.length % 2) throw Error('inventory');
  const rows = input.phase === 'bind'
    ? input.rows.flatMap((leaf, i) => i % 2 ? [] : [matchesClient(rule, leaf, input.rows[i + 1])
        && rule.clients.indexOf(leaf.normalize('NFC').toLowerCase()) + 1])
    : input.rows.map(value => value.normalize('NFC').toLowerCase());
  const state = await LuauState.createAsync();
  try {
    const run = state.loadstring(source, 'launcher', true);
    return await run(
      rule.clients.join('|'),
      rule.games.join('|'),
      locale,
      rule.entry,
      rule.format,
      input.phase,
      input.value,
      helpers.join('|'),
      ...rows,
    );
  } finally {
    state.destroy();
  }
}
