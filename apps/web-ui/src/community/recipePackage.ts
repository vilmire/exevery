import { parseRecipe } from './recipe';
import { currentSource, fromText, readSource, toText, type Recipe } from './source';

const marker = 'EXEVERY-PACK-2';
export const packLimit = 64 * 1024;
// Share only normalized rules, never the title, notes, local IDs or app paths.
export function rules(recipe: Recipe) {
  const read = readSource(recipe.source, recipe.kind);
  if (read.problems.length) return;
  const text = toText({ ...recipe, name: 'Recipe', source: read.plain });
  if (fromText(text)?.source === read.plain) return text;
}

export function readPackagedRules(body:string) {
  const recipe = fromText(body);
  if (!recipe) return;
  const canonical = rules(recipe);
  if (!canonical) return;
  if (canonical === body) return recipe;
  // Earlier packages included normalized launcher hints. Verify their exact
  // canonical form and placement too, before discarding them.
  if (recipe.kind !== 'launcher' || !recipe.source.includes('suggest(')) return;
  try { parseRecipe(recipe.source); } catch { return; }
  const source = currentSource(recipe);
  if (source !== recipe.source && body.endsWith(recipe.source + '\n') &&
      body.slice(0, -recipe.source.length-1) + source + '\n' === canonical)
    return { ...recipe, source };
}

export function sameRules(a:Recipe, b:Recipe) {
  const text = rules(a);
  return !!text && text === rules(b);
}

// A portable bundle may contain an installation on its own. Never
// silently drop additional entries from an unsupported file format.
export function packagedInstallation(text:string) {
  if (text.length > packLimit || new TextEncoder().encode(text).length > packLimit) return;
  const [header, line, ...extra] = text.trim().replace(/\r\n?/g,'\n').split('\n');
  if (header !== marker || extra.length) return;
  try {
    const body = JSON.parse(line);
    if (typeof body === 'string') return readPackagedRules(body);
  } catch { return; }
}
