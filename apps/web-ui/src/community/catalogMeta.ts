import { readEnvironment } from './environment';
// Shared by the app and API. Only declarative constraints belong here.
export const categories = ['game', 'launcher', 'business', 'development', 'design', 'utility', 'other'] as const;
export const regions =
  'world EU north-america AD AE AF AG AI AL AM AO AQ AR AS AT AU AW AX AZ BA BB BD BE BF BG BH BI BJ BL BM BN BO BQ BR BS BT BV BW BY BZ CA CC CD CF CG CH CI CK CL CM CN CO CR CU CV CW CX CY CZ DE DJ DK DM DO DZ EC EE EG EH ER ES ET FI FJ FK FM FO FR GA GB GD GE GF GG GH GI GL GM GN GP GQ GR GS GT GU GW GY HK HM HN HR HT HU ID IE IL IM IN IO IQ IR IS IT JE JM JO JP KE KG KH KI KM KN KP KR KW KY KZ LA LB LC LI LK LR LS LT LU LV LY MA MC MD ME MF MG MH MK ML MM MN MO MP MQ MR MS MT MU MV MW MX MY MZ NA NC NE NF NG NI NL NO NP NR NU NZ OM PA PE PF PG PH PK PL PM PN PR PS PT PW PY QA RE RO RS RU RW SA SB SC SD SE SG SH SI SJ SK SL SM SN SO SR SS ST SV SX SY SZ TC TD TF TG TH TJ TK TL TM TN TO TR TT TV TW TZ UA UG UM US UY UZ VA VC VE VG VI VN VU WF WS YE YT ZA ZM ZW'.split(
    ' ',
  );
export const languages =
  'en ko ja zh-Hans zh-Hant de fr es pt-BR ru ar bg ca cs da el fi he hi hu id it ms nl no pl pt ro sk sv th tr uk vi'.split(
    ' ',
  );
// This filter identifies packaged recipes. A publication cannot grant itself that origin.
export const officialTag = 'Exevery';
export const isOfficialTag = (value?: string) => value?.normalize('NFKC').trim().replace(/^#/, '').toLowerCase() === 'exevery';
export const reservedTag = (tag: string) => tag.normalize('NFKC').toLowerCase().includes(officialTag.toLowerCase());
export const tagPattern = /^[\p{L}\p{N}][\p{L}\p{M}\p{N} +_-]{0,23}$/u;
export const scriptApi = 1;
export type Metadata = {
  category?: string;
  region?: string;
  languages?: string[];
  tags?: string[];
  minApp?: string;
  maxApp?: string;
  minRuntime?: number;
  maxRuntime?: number;
  api?: number;
  publishedApp?: string;
  publishedRuntime?: number;
  kind?: 'launcher' | 'folder' | 'installer';
};
export type Host = { app?: string; runtime?: string };
export type Filters = {
  category?: string;
  region?: string;
  language?: string;
  tag?: string;
  kind?: 'launcher' | 'installer' | 'folder';
  sort?: 'recent' | 'likes' | 'success';
};
export function version(value: unknown) {
  if (typeof value !== 'string' || !/^(?:0|[1-9]\d{0,4})(?:\.(?:0|[1-9]\d{0,4})){2}$/.test(value)) return;
  return value.split('.').reduce((n, p) => n * 100000 + Number(p), 0);
}
export function validMetadata(value: unknown): value is Metadata {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return false;
  const m = value as Metadata;
  if (
    Object.keys(m).some(
      (k) =>
        ![
          'category',
          'region',
          'languages',
          'tags',
          'minApp',
          'maxApp',
          'minRuntime',
          'maxRuntime',
          'api',
          'publishedApp',
          'publishedRuntime',
          'kind',
        ].includes(k),
    )
  )
    return false;
  if (
    (m.category !== undefined && !categories.some((c) => c === m.category)) ||
    (m.region !== undefined && !regions.includes(m.region))
  )
    return false;
  if (m.kind !== undefined && !['launcher', 'folder', 'installer'].includes(m.kind)) return false;
  if (m.api !== undefined && m.api !== scriptApi) return false;
  for (const [items, limit] of [
    [m.languages, languages.length],
    [m.tags, 5],
  ] as const) {
    if (items === undefined) continue;
    if (
      !Array.isArray(items) ||
      items.length > limit ||
      items.some((s) => typeof s !== 'string' || s.trim() !== s || s !== s.normalize('NFC'))
    )
      return false;
    if (new Set(items.map((s) => s.toLowerCase())).size !== items.length) return false;
  }
  if (m.tags?.some((t) => !tagPattern.test(t) || reservedTag(t)) || m.languages?.some((l) => !languages.includes(l))) return false;
  for (const v of [m.minApp, m.maxApp, m.publishedApp])
    if (v !== undefined && version(v) === undefined) return false;
  for (const r of [m.minRuntime, m.maxRuntime, m.publishedRuntime])
    if (r !== undefined && (!Number.isInteger(r) || r < 1 || r > 99999)) return false;
  return (
    version(m.minApp ?? '0.0.0')! <= version(m.maxApp ?? '99999.99999.99999')! &&
    (m.minRuntime ?? 1) <= (m.maxRuntime ?? 99999)
  );
}
export function runtimeNumber(value?: string) {
  const match = /^\d{4}\.\d\d\.\d\d-arm64-fex-r([1-9]\d{0,4})$/.exec(value ?? '');
  return match ? Number(match[1]) : undefined;
}
export function compatibility(
  m: Metadata = {},
  host: Host = {},
): 'ok' | 'unknown' | 'unsupported' | 'app' | 'runtime' {
  if (!validMetadata(m)) return 'unsupported';
  const current = version(host.app),
    r = runtimeNumber(host.runtime);
  if (m.minApp || m.maxApp) {
    if (current === undefined) return 'unknown';
    if ((m.minApp && current < version(m.minApp)!) || (m.maxApp && current > version(m.maxApp)!)) return 'app';
  }
  if (m.minRuntime || m.maxRuntime) {
    if (!r) return 'unknown';
    if (r < (m.minRuntime ?? 1) || r > (m.maxRuntime ?? 99999)) return 'runtime';
  }
  return 'ok';
}

export function templateKind(code: string) {
  return readEnvironment(code)?.slot ?? 'launcher';
}
