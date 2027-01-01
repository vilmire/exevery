import { installationOption } from './installOptions';
import { portableLocales } from './environment';

export interface Choice {
  index?: number;
  locale?: string;
  shortcut?: boolean;
  dotnet?: boolean;
}
export type InstallStage='install_started'|'installer_window'|'install_ready'|'installed';
export const installationNotice=/^on\.(install_started|installer_window|install_ready|installed)\(function\(\) notify\("([\p{L}\p{M}\p{N} _.,!?()+:;\/'’‘“”«»「」『』、。！？：，…–—·×%&-]{1,96})"(?:, (true|false))?\) end\)$/u;
export interface Input {
  stage?:InstallStage;
  script: string;
  names: string[];
  installer?: string;
}
const filename = String.raw`[\p{L}\p{M}\p{N}_ .()+-]{1,80}\.exe`;
const installerRule = /^(?:if installer\("(?:exe|msi)"\) then )?(?:language\("(?:en|ko|zh-tw|ja)"\)|component\("dotnet"\))(?: end)?$/;
const rule = new RegExp(
  String.raw`^(?:if (?:has\("(${filename})"\)|multiple\(\)) then )?(?:prefer\("(${filename})"\)|language\("(?:en|ja|ko|zh-tw)"\)|shortcut\((?:true|false)\))(?: end)?$`,
  'u',
);

export function validateRules(source: string, installer = false) {
  const lines = source.trim().split('\n');
  if (!source.trim() || source.length > 2048 || lines.length > 16) throw Error('rules');
  const names = new Set<string>();
  for (const line of lines) {
    if (installationOption(line)) continue;
    const notice=installer && installationNotice.exec(line);
    if (notice && notice[2].trim()) continue;
    const match = (installer ? installerRule : rule).exec(line);
    if (!match || line.startsWith('if ') !== line.endsWith(' end')) throw Error('rules');
    if (match[1]) names.add(match[1]);
    if (match[2]) names.add(match[2]);
  }
  return names;
}

// Never interpolate filesystem strings into Luau. Only validated literals
// from the template and integer indices enter the VM.
export function program({ script, names, installer, stage }: Input) {
  const keys = validateRules(script, installer !== undefined);
  if (installer !== undefined && installer !== 'exe' && installer !== 'msi') throw Error('format');
  if (names.length > 4096) throw Error('capacity');
  if (stage!==undefined && (!installer || !['install_started','installer_window','install_ready','installed'].includes(stage))) throw Error('stage');
  const matches: string[] = [];
  for (const key of keys) {
    const wanted = key.normalize('NFC').toLowerCase();
    const refs = names.flatMap((name, i) => (name.normalize('NFC').toLowerCase() === wanted ? [i + 1] : []));
    if (refs.length === 1) matches.push(`["${key}"]=${refs[0]}`);
  }
  return `local refs = {${matches.join(',')}}
local index, locale, link, dotnet = 0, "", -1, false
local message = ""
local function notify(s) message = s end
local on = {
  install_started = function(fn) if ${stage==='install_started'} then fn() end end,
  installer_window = function(fn) if ${stage==='installer_window'} then fn() end end,
  install_ready = function(fn) if ${stage==='install_ready'} then fn() end end,
  installed = function(fn) if ${stage==='installed'} then fn() end end,
}
local function component(name) dotnet = name == "dotnet" end
local function has(name) return refs[name] ~= nil end
local function installer(kind) return kind == "${installer ?? ''}" end
local function multiple() return ${names.length} > 1 end
local function prefer(name) if has(name) then index = refs[name] end end
local function language(code) locale = code end
local function shortcut(value) link = if value then 1 else 0 end
${script.trim().split('\n').filter(line=>!installationOption(line)).join('\n')}
${stage ? "return message" : "return index, locale, link, dotnet"}`;
}

export function decode(value: unknown, count: number): Choice {
  if (!Array.isArray(value) || value.length !== 4) throw Error('result');
  const [i, lang, link, dotnet] = value;
  if (
    typeof dotnet !== 'boolean' ||
    !Number.isInteger(i) ||
    i < 0 ||
    i > count ||
    ![-1, 0, 1].includes(link) ||
    typeof lang !== 'string' ||
    (lang && !Object.hasOwn(portableLocales, lang))
  )
    throw Error('result');
  return {
    ...(dotnet ? { dotnet:true } : {}),
    ...(i ? { index: i - 1 } : {}),
    ...(lang ? { locale: portableLocales[lang as keyof typeof portableLocales] } : {}),
    ...(link !== -1 ? { shortcut: link === 1 } : {}),
  };
}
