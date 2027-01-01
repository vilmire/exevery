import { portableLocales, readEnvironment, environmentSource } from './environment';
import { customCode, parseRecipe, validLoopback } from './recipe';
import { installationOption } from './installOptions';
import { installationNotice, validateRules } from './rules';
import type { Metadata } from './catalogMeta';

// The form supports a restricted set of literal Luau statements.
export type Kind = 'launcher' | 'folder' | 'installer';
export type Language = 'auto' | keyof typeof portableLocales;
export const languages = ['auto', ...Object.keys(portableLocales)] as Language[];
/** Generous for a commented recipe; the plain form has its own limits. */
export const sourceLimit = 8192;
// A full editor buffer must still fit after exporting its metadata.
const headerLimit = 512;

/** A recipe as it is kept and edited on this Mac. */
export interface Recipe {
  name: string;
  kind: Kind;
  /** The Windows language of a folder or installer recipe; a launcher's is in its rules. */
  language: Language;
  sha256?: string;
  source: string;
  metadata?: Metadata;
}

interface Fn {
  kinds: Kind[];
  values?: readonly string[];
  file?: boolean;
  once?: boolean;
}
const languageValues = Object.keys(portableLocales);
const functions: Record<string, Fn> = {
  client: { kinds: ['launcher'], file: true },
  game: { kinds: ['launcher'], file: true },
  format: { kinds: ['launcher'], values: ['exe', 'msi', 'both'], once: true },
  language: { kinds: ['launcher', 'folder', 'installer'], values: languageValues, once: true },
  component: { kinds: ['launcher', 'installer'], values: ['dotnet'], once: true },
  graphics: { kinds: ['launcher'], values: ['auto', 'dxmt', 'wined3d'], once: true },
  resolution: {
    kinds: ['launcher'],
    values: ['native', '75%', '67%', '50%', '1280x720', '1600x900', '1920x1080', '2560x1440'],
    once: true,
  },
  shortcut: { kinds: ['launcher', 'folder'], values: ['true', 'false'], once: true },
  loopback: { kinds: ['launcher'], once: true },
  folder: { kinds: ['launcher'], once: true },
  entry: { kinds: ['launcher'], values: ['client', 'web', 'play', 'service', 'channel'], once: true },
  prefer: { kinds: ['folder'], file: true },
};
const conditions: Record<string, Fn> = {
  multiple: { kinds: ['folder'] },
  has: { kinds: ['folder'], file: true },
  installer: { kinds: ['installer'], values: ['exe', 'msi'] },
};

export interface Problem {
  /** The line as the writer sees it, from 1; 0 when it is about the whole recipe. */
  line: number;
  /** An English phrase of phrasesCommunity.ts. */
  text: string;
  /** Names and values: shown as they are. */
  detail?: string;
}
export interface Statement {
  declaration?: string;
  name: string;
  value: string;
  condition?: string;
  line: number;
}
export interface Reading {
  statements: Statement[];
  problems: Problem[];
  /** What runs and what is shared. Empty while there are problems. */
  plain: string;
}

const problem = {
  unknown: 'Exevery does not know this function. The list of functions shows everything a recipe can use.',
  kind: 'This function belongs to another kind of recipe.',
  quotes: 'Put the text in quotation marks, like "Game.exe".',
  bracket: 'A bracket or quotation mark is missing.',
  file: 'Write only the file name, ending in .exe, without a folder.',
  value: 'This value is not known here. Use one of these:',
  twice: 'This is set twice. Keep one of the two lines.',
  condition: 'An if needs a condition, then, and an end.',
  single: 'Write one function per line, like client("Launcher.exe").',
  name: 'This name has characters a recipe cannot use.',
  client: 'Add the launcher’s program, like client("Launcher.exe").',
  long: 'The recipe is too long. There is room for 16 functions.',
};

/** The line without its comment. `--` inside quotation marks is text. */
function withoutComment(line: string) {
  let quote = '';
  for (let i = 0; i < line.length; i++) {
    const c = line[i];
    if (quote) {
      if (c === quote) quote = '';
    } else if (c === '"' || c === "'") quote = c;
    else if (c === '-' && line[i + 1] === '-') return line.slice(0, i);
  }
  return line;
}

const call = /^([A-Za-z_]\w*)\s*\(([^()]*(?:\([^()]*\)[^()]*)*)\)\s*;?$/;

/** `name("value")`, or what is wrong with it. */
function readCall(text: string, table: Record<string, Fn>, kind: Kind): { name: string; value: string } | Problem {
  const bad = (what: string, detail?: string): Problem => ({ line: 0, text: what, ...(detail ? { detail } : {}) });
  const match = call.exec(text);
  const word = /^[A-Za-z_]\w*/.exec(text)?.[0];
  if (!match) {
    if (word && !Object.hasOwn(table, word) && !/^\s*\(/.test(text.slice(word.length)))
      return bad(problem.single);
    return bad(word && !Object.hasOwn(table, word) ? problem.unknown : problem.bracket, word);
  }
  const [, name, raw] = match;
  // Only the legacy launcher grammar accepts this call, for saved files.
  if (table === functions && kind === 'launcher' && name === 'suggest') {
    const pair = /^"([^"]+)"\s*,\s*"([a-z0-9-]+)"$/.exec(raw.trim());
    if (!pair) return bad(problem.value);
    return { name, value: pair[1].normalize('NFC') + '","' + pair[2] };
  }
  if (!Object.hasOwn(table, name)) return bad(problem.unknown, name);
  const fn = table[name];
  if (!fn.kinds.includes(kind)) return bad(problem.kind, name);
  const inside = raw.trim();
  if (name === 'multiple') return inside ? bad(problem.bracket, 'multiple()') : { name, value: '' };
  if (name === 'shortcut')
    return fn.values!.includes(inside) ? { name, value: inside } : bad(problem.value, fn.values!.join(', '));
  const quoted = /^(["'])(.*)\1$/.exec(inside);
  if (!quoted) return bad(/["']/.test(inside) ? problem.bracket : problem.quotes);
  const value = quoted[2].trim();
  if (fn.file) {
    const file = value.normalize('NFC').replace(/\.exe$/i, '.exe');
    if (!file.endsWith('.exe') || /[\\/:]/.test(file) || /^\./.test(file)) return bad(problem.file);
    return /^[\p{L}\p{M}\p{N}_ .()+-]{1,80}\.exe$/u.test(file) ? { name, value: file } : bad(problem.name, file);
  }
  if (fn.values && !fn.values.includes(value)) return bad(problem.value, fn.values.join(', '));
  if (name === 'loopback' && !validLoopback(value)) return bad(problem.name, value);
  if (name === 'folder' && !/^[\p{L}\p{M}\p{N}_ ()+-]{1,64}$/u.test(value)) return bad(problem.name, value);
  return { name, value };
}

const plainCall = (name: string, value: string) =>
  name.startsWith('on.') ? `${name}(function() notify("${value}") end)` : name === 'shortcut' ? `shortcut(${value})` : name === 'multiple' ? 'multiple()' : `${name}("${value}")`;

export function readSource(source: string, kind: Kind): Reading {
  const statements: Statement[] = [];
  const problems: Problem[] = [];
  let open: { condition?: string; line: number } | undefined;
  const lines = source.replace(/\r\n?/g, '\n').split('\n');
  for (const [i, raw] of lines.entries()) {
    const line = i + 1;
    const say = (p: Problem) => problems.push({ ...p, line });
    let text = withoutComment(raw).trim();
    if (!text) continue;
    if (/^end\s*;?$/.test(text)) {
      if (!open) say({ line, text: problem.condition });
      open = undefined;
      continue;
    }
    let condition = open?.condition;
    const start = /^if\b(.*)$/.exec(text);
    if (start) {
      const whole = /^(.*?)\s*\bthen\b\s*(.*)$/.exec(start[1].trim());
      if (!whole || open) {
        say({ line, text: problem.condition });
        continue;
      }
      const test = readCall(whole[1].trim(), conditions, kind);
      if ('text' in test) say(test);
      condition = 'text' in test ? undefined : plainCall(test.name, test.value);
      if (!whole[2]) {
        open = { condition, line };
        continue;
      }
      const body = /^(.*\S)\s+end\s*;?$/.exec(whole[2]);
      if (!body) {
        say({ line, text: problem.condition });
        continue;
      }
      text = body[1];
      if ('text' in test) continue;
    }
    const option = !condition && installationOption(text);
    const notice = !condition && kind!=='folder' && installationNotice.exec(text);
    const late = !condition && kind==='launcher' &&
      /^on\.(launcher_first_run|game_ready)\(/.test(text) && installationNotice.exec(text.replace(/^on\.\w+/, 'on.installed'));
    if (option || notice || late) {
      const name = option ? option[0] : text.split('(')[0];
      const value = option ? option[1] : (notice || late || [])[2];
      if (statements.some(s=>s.name===name)) say({line,text:problem.twice});
      else statements.push({name,value,line,declaration:text});
      continue;
    }
    const read = readCall(text, functions, kind);
    if ('text' in read) {
      say(read);
      continue;
    }
    if (condition && kind === 'launcher') {
      say({ line, text: problem.condition });
      continue;
    }
    // A launcher's rules are a list of facts. In the others the last one wins.
    const twin = kind === 'launcher' && functions[read.name]?.once && statements.some(s => s.name === read.name);
    const sameFile =
      kind === 'launcher' &&
      functions[read.name]?.file &&
      statements.some((s) => functions[s.name]?.file && s.value.toLowerCase() === read.value.toLowerCase());
    if (twin || sameFile) {
      say({ line, text: problem.twice, detail: plainCall(read.name, read.value) });
      continue;
    }
    statements.push({ ...read, line, ...(condition ? { condition } : {}) });
  }
  if (open) problems.push({ line: open.line, text: problem.condition });
  if (kind === 'launcher' && !problems.length && !statements.some((s) => s.name === 'client'))
    problems.push({ line: 0, text: problem.client });
  const plain = statements
    .map((s) => {
      const action = s.declaration ?? plainCall(s.name, s.value);
      return s.condition ? `if ${s.condition} then ${action} end` : action;
    })
    .join('\n');
  if (statements.length > 16 || plain.length > 2048 || source.length > sourceLimit)
    problems.push({ line: statements[16]?.line ?? 0, text: problem.long });
  if (!problems.length && plain) {
    // The strict grammar has the last word on every recipe.
    try {
      if (kind === 'launcher') parseRecipe(plain);
      else validateRules(plain, kind === 'installer');
    } catch (error) {
      const at = (error as { line?: number }).line;
      problems.push({ line: at ? (statements[at - 1]?.line ?? 0) : 0, text: problem.name });
    }
  }
  if (problems.length) return { statements, problems, plain: '' };
  const current = statements.filter(row => row.name !== 'suggest');
  return { statements: current, problems, plain: current.length === statements.length ? plain :
    plain.split('\n').filter(line => !line.startsWith('suggest(')).join('\n') };
}

// ── The form beside the code ────────────────────────────────────────────────

/** What the form shows for a function: its values outside any `if`. */
export function valuesOf(statements: Statement[], name: string) {
  return statements.filter((s) => s.name === name && !s.condition).map((s) => s.value);
}

/** The source with `name` set to `values`, every other line left as it was written. */
export function withValues(source: string, name: string, values: string[]) {
  const lines = source.split('\n');
  // Every line that sets it, also one with a mistake in it; not one inside an if.
  const old: number[] = [];
  let inside = false;
  for (const [i, line] of lines.entries()) {
    const text = withoutComment(line).trim();
    if (/^if\b/.test(text)) inside = !/\bend\s*;?$/.test(text);
    else if (/^end\s*;?$/.test(text)) inside = false;
    else if (!inside && new RegExp(`^${name}\\s*\\(`).test(text)) old.push(i);
  }
  const next = values.map((v) => plainCall(name, v));
  const kept = lines.filter((_, i) => !old.includes(i));
  let at = old.length ? old[0] : kept.length;
  if (!old.length) while (at > 0 && !kept[at - 1].trim()) at--;
  kept.splice(at, 0, ...next);
  return kept.join('\n').replace(/^\n+/, '');
}

// ── Codes ───────────────────────────────────────────────────────────────────

/** The declarations the installation wizard needs before reading the rules. */
export function codeOf(recipe: Pick<Recipe, 'kind' | 'language' | 'sha256'>) {
  if (recipe.kind === 'launcher') return customCode;
  return environmentSource(recipe.kind, recipe.language, recipe.sha256);
}

/** Rebuild a form recipe from its installation declarations and rules. */
export function fromCode(name: string, code: string, script: string): Recipe | undefined {
  if (code === customCode) return { name, kind: 'launcher', language: 'auto', source: script };
  const env = readEnvironment(code);
  if (!env) return;
  const language = (Object.entries(portableLocales).find(([, v]) => v === env.locale)?.[0] ?? 'auto') as Language;
  return { name, kind: env.slot, language, source: script, ...(env.sha256 ? { sha256: env.sha256 } : {}) };
}

// ── Recipes as text ─────────────────────────────────────────────────────────

const namePattern = /^[\p{L}\p{M}\p{N} ._+()&'!-]{1,70}$/u;
export const validName = (name: string) => namePattern.test(name) && name === name.trim();
/** The nearest name the service accepts. */
export const cleanName = (name: string) =>
  name
    .normalize('NFC')
    .replace(/[^\p{L}\p{M}\p{N} ._+()&'!-]+/gu, ' ')
    .replace(/\s+/g, ' ')
    .trim()
    .slice(0, 70)
    .trim();

/** Keep comments when reopening a saved launcher. Validate the entire input first. */
export function currentSource({kind,source}: Recipe) {
  const retired = /^\s*suggest\s*\(/m;
  if (kind !== 'launcher' || !retired.test(source) || readSource(source, kind).problems.length) return source;
  return source.split(/\r\n?|\n/).filter(line => !retired.test(line)).join('\n');
}

/** A recipe to paste into a message or keep in a file. Valid Luau, readable by a person. */
export function toText(recipe: Recipe) {
  const head = ['-- Exevery recipe', `-- name: ${cleanName(recipe.name) || 'Recipe'}`, `-- for: ${recipe.kind}`];
  if (recipe.kind !== 'launcher') head.push(`-- language: ${recipe.language}`);
  if (recipe.sha256) head.push(`-- sha256: ${recipe.sha256}`);
  const source = currentSource(recipe).trim();
  return head.join('\n') + '\n' + (source ? source + '\n' : '');
}

export function importText(text:string) {
  const body = text.replace(/^\uFEFF/, '').replace(/\r\n?/g, '\n');
  if (/^\s*(?:--\s*Exevery\b|EXEVERY-)/i.test(body)) return body;
  return /```[a-z]*\n([\s\S]*?)```/.exec(body)?.[1].replace(/^\uFEFF/, '') ?? body;
}

/** Bare Luau can be valid in more than one grammar. Only the user can choose. */
export function recipeChoices(body:string): Recipe[] {
  if (body.length > sourceLimit + headerLimit + 1 || !body.trim() || /^\s*EXEVERY-/i.test(body)) return [];
  const head: Record<string, string> = {};
  const lines = body.split('\n');
  let marker = false, offset = 0;
  for (const raw of lines) {
    const line = raw.trim();
    const field = /^--\s*(name|for|language|sha256):\s*(.*)$/i.exec(line);
    if (field) {
      const key = field[1].toLowerCase();
      if (key in head) return [];
      head[key] = field[2].trim();
    } else if (/^--\s*Exevery\s+recipe$/i.test(line)) {
      if (marker) return [];
      marker = true;
    } else if (line) break;
    offset += raw.length + 1;
    if (offset > headerLimit) return [];
  }
  const source = body.slice(offset).trim();
  if (source.length > sourceLimit) return [];
  // Only leading comments can declare another file format. A comment in
  // the rules is part of the author's text, even if it mentions Exevery.
  for (const raw of source.split('\n')) {
    const line = raw.trim();
    if (/^EXEVERY-/i.test(line)) return [];
    if (line && !line.startsWith('--')) break;
    if (/^--\s*Exevery\b/i.test(line) &&
        (!marker || /^--\s*Exevery\s+(?:Luau|launch|recipe)\b/i.test(line))) return [];
  }
  const kinds: Kind[] = ['launcher', 'folder', 'installer'];
  if ('for' in head && !kinds.some((k) => k === head.for)) return [];
  if ('language' in head && !languages.some((l) => l === head.language)) return [];
  if ('sha256' in head && !/^[a-f0-9]{64}$/i.test(head.sha256)) return [];
  const language = languages.find((l) => l === head.language) ?? 'auto';
  return kinds.flatMap((kind):Recipe[] => {
    if (head.sha256 && kind !== 'installer') return [];
    if ('for' in head) {
      if (head.for !== kind) return [];
    } else if (!readSource(source,kind).plain) return [];
    return [{
      name: cleanName(head.name ?? ''), kind, language, source,
      ...(head.sha256 ? { sha256: head.sha256.toLowerCase() } : {}),
    }];
  });
}

export function fromText(text:string): Recipe | undefined {
  const choices = recipeChoices(importText(text));
  return choices.length === 1 ? choices[0] : undefined;
}

// ── Colours ─────────────────────────────────────────────────────────────────

export type Token = { text: string; type?: 'comment' | 'string' | 'word' | 'call' };
export function tokens(source: string): Token[] {
  const out: Token[] = [];
  const pattern = /(--[^\n]*)|("[^"\n]*"?|'[^'\n]*'?)|\b(if|then|end|true|false)\b|([A-Za-z_]\w*)(?=\s*\()/g;
  let last = 0;
  for (const m of source.matchAll(pattern)) {
    if (m.index > last) out.push({ text: source.slice(last, m.index) });
    out.push({ text: m[0], type: m[1] ? 'comment' : m[2] ? 'string' : m[3] ? 'word' : 'call' });
    last = m.index + m[0].length;
  }
  if (last < source.length) out.push({ text: source.slice(last) });
  return out;
}

// ── The list of functions ───────────────────────────────────────────────────

/** Every function with an example to insert; `about` is a phrase of phrasesCommunity.ts. */
export const reference: { kinds: Kind[]; example: string; about: string }[] = [
  { kinds: ['launcher'], example: 'client("Launcher.exe")', about: 'The launcher’s own program. Add a line for each name it may have.' },
  { kinds: ['launcher'], example: 'game("Game.exe")', about: 'Offer only these games afterwards. Without it, every program found is offered.' },
  { kinds: ['launcher'], example: 'format("both")', about: 'Which installer files to accept: exe, msi or both. Without it, exe.' },
  { kinds: ['launcher'], example: 'language("en")', about: 'The Windows language: en, ja, ko or zh-tw. Without it, this Mac’s language.' },
  { kinds: ['launcher', 'installer'], example: 'component("dotnet")', about: 'Offer to install Microsoft .NET Framework. The user decides.' },
  { kinds: ['launcher'], example: 'graphics("dxmt")', about: 'Suggest a graphics option: auto, dxmt or wined3d. The user decides.' },
  { kinds: ['launcher'], example: 'resolution("75%")', about: 'Suggest a display resolution. The user decides.' },
  { kinds: ['launcher', 'folder'], example: 'shortcut(true)', about: 'Suggest an app icon on the Mac.' },
  { kinds: ['launcher'], example: 'loopback("127.0.0.238")', about: 'Require a local IPv4 address before opening. macOS asks for administrator approval when needed.' },
  { kinds: ['launcher'], example: 'folder("Example")', about: 'Match the launcher only inside a folder with this exact name.' },
  { kinds: ['launcher'], example: 'entry("client")', about: 'What to tell the user after setup: client, web, play, service or channel.' },
  { kinds: ['folder'], example: 'prefer("Game.exe")', about: 'The program to open when the folder has it exactly once.' },
  { kinds: ['folder'], example: 'if multiple() then prefer("Game.exe") end', about: 'Only when the folder has more than one program.' },
  { kinds: ['folder'], example: 'if has("Game.exe") then language("ja") end', about: 'Only when the folder has this program.' },
  { kinds: ['installer'], example: 'language("ko")', about: 'The Windows language: en, ja, ko or zh-tw. Without it, this Mac’s language.' },
  { kinds: ['installer'], example: 'if installer("msi") then language("ja") end', about: 'Only for one type of installer: exe or msi.' },
];

export const starters: Record<Kind, string> = {
  launcher: 'client("Launcher.exe")\n',
  folder: '',
  installer: '',
};

export const examples: Recipe[] = [
  { name: 'New launcher', kind: 'launcher', language: 'auto',
    source: 'client("Launcher.exe")\nfolder("Example")\ngame("Game.exe")\nformat("both")\nentry("play")' },
  { name: 'Installed app', kind: 'launcher', language: 'auto',
    source: 'client("Editor.exe")\nformat("both")\nshortcut(true)' },
  { name: 'Portable app', kind: 'folder', language: 'auto',
    source: 'prefer("Example.exe")\nprefer("Example64.exe")\nshortcut(true)' },
  { name: 'Installer language', kind: 'installer', language: 'auto',
    source: 'if installer("msi") then language("en") end' },
];
