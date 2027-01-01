import type { Metadata, } from './catalogMeta';
import { customCode, parseRecipe } from './recipe';
import { readEnvironment } from './environment';
import { validateRules } from './rules';

export interface Draft {
  metadata?: Metadata;
  description?: string;
  title: string;
  code: string;
  script: string;
}
export interface Ref {
  id: string;
  revision: number;
}
/** Items come from the server or a stored file; their id and revision reach storage keys and markup. */
export const validRef = (ref: Ref) =>
  typeof ref.id === 'string' && /^(tpl|own)_[a-z0-9]{26}$/.test(ref.id) && Number.isSafeInteger(ref.revision);
export type Item = Draft & Ref & { updated: number; installerSHA256?:string };
export function checkedDraft(input: Draft): Draft {
  const title = input.title.trim();
  const code = input.code.trim();
  const script = input.script.trim();
  const env = readEnvironment(code);
  if (
    !title ||
    title.length > 70 ||
    !/^[\p{L}\p{M}\p{N} ._+()&'!-]+$/u.test(title) ||
    (!env && code !== customCode)
  )
    throw Error('template');
  if (code === customCode) parseRecipe(script);
  else if (script) validateRules(script, env?.slot === 'installer');
  return { title, code, script };
}
