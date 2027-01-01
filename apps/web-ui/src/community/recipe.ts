import { installationOption } from './installOptions';
// The recipe service keeps a copy of these rules. This is a data
// parser, never a source generator. The worker receives only scalar values.
export const customCode = 'install.kind("launcher")';
export class InvalidRule extends Error {
  constructor(readonly line: number) {
    super('Invalid launcher rule ' + line);
  }
}
export function validLoopback(value: string) {
  const parts = value.split('.');
  return parts.length === 4 && parts[0] === '127'
    && parts.every(p => /^(0|[1-9][0-9]{0,2})$/.test(p) && Number(p) <= 255)
    && !['127.0.0.0', '127.0.0.1', '127.255.255.255'].includes(value);
}

export function parseRecipe(source: string) {
  const lines = source.trim().split('\n');
  if (source.length > 2048 || lines.length > 16) throw new InvalidRule(Math.min(17, lines.length));
  const clients: string[] = [],
    games: string[] = [];
  const notices: Record<string,string> = {};
  // Validate retired hints in saved recipes without exposing them to consumers.
  const legacyHints = new Set<string>();
  const values = new Map<string, string>();
  for (const [i, line] of lines.entries()) {
    const bad = new InvalidRule(i + 1);
    const local = /^loopback\("([0-9.]+)"\)$/.exec(line);
    if (local) {
      if (!validLoopback(local[1]) || values.has('loopback')) throw bad;
      values.set('loopback',local[1]);
      continue;
    }
    const option = installationOption(line);
    if (option) {
      if (values.has(option[0])) throw bad;
      values.set(option[0],option[1]);
      continue;
    }
    const notice = /^on\.(install_started|installer_window|install_ready|installed|launcher_first_run|game_ready)\(function\(\) notify\("([\p{L}\p{M}\p{N} _.,!?()+:;\/'’‘“”«»「」『』、。！？：，…–—·×%&-]{1,96})"(?:, (?:true|false))?\) end\)$/u.exec(line);
    if (notice) {
      if (Object.hasOwn(notices,notice[1]) || !notice[2].trim()) throw bad;
      notices[notice[1]] = notice[2];
      continue;
    }
    const hint = /^suggest\("([\p{L}\p{M}\p{N}_ .()+-]{1,80}\.exe)","(sharp|low-latency|windowed|win7|win10|vsync|controller-mouse)"\)$/u.exec(line);
    if (hint) {
      const exe = hint[1].normalize('NFC').toLowerCase();
      if (!games.includes(exe) || legacyHints.has(exe)) throw bad;
      legacyHints.add(exe);
      continue;
    }
    const file = /^(client|game)\("([\p{L}\p{M}\p{N}_ .()+-]{1,80}\.exe)"\)$/u.exec(line);
    if (file) {
      const name = file[2].normalize('NFC').toLowerCase();
      if (name.startsWith(' ') || name.startsWith('.') || clients.includes(name) || games.includes(name)) throw bad;
      (file[1] === 'client' ? clients : games).push(name);
      continue;
    }
    const match =
      /^(?:language\("(en|ko|ja|zh-tw)"\)|entry\("(client|web|play|service|channel)"\)|format\("(exe|msi|both)"\)|folder\("([\p{L}\p{M}\p{N}_ ()+-]{1,64})"\)|shortcut\((true|false)\)|graphics\("(auto|dxmt|wined3d)"\)|component\("(dotnet)"\)|resolution\("(native|75%|67%|50%|1280x720|1600x900|1920x1080|2560x1440)"\))$/u.exec(
        line,
      );
    const key = line.split('(')[0],
      value = match?.slice(1).find((s) => s !== undefined);
    if (!value || value !== value.trim() || values.has(key)) throw bad;
    values.set(key, value);
  }
  if (!clients.length) throw new InvalidRule(1);
  return {
    clients,
    ...(values.has('loopback') ? { loopback: values.get('loopback') } : {}),
    ...(Object.keys(notices).length ? {notices} : {}),
    games,
    folder: values.get('folder')?.normalize('NFC').toLowerCase() ?? '',
    language: values.get('language'),
    format: values.get('format') ?? 'exe',
    entry: values.get('entry') ?? 'client',
    dotnet: values.has('component'),
    shortcut: values.get('shortcut') === 'true',
    graphics: values.get('graphics') as 'auto' | 'dxmt' | 'wined3d' | undefined,
    resolution: values.get('resolution') as
      | 'native'
      | '75%'
      | '67%'
      | '50%'
      | '1280x720'
      | '1600x900'
      | '1920x1080'
      | '2560x1440'
      | undefined,
  };
}

export function matchesClient(rule: ReturnType<typeof parseRecipe>, leaf: string, directory: string) {
  if (!rule.clients.includes(leaf.normalize('NFC').toLowerCase())) return false;
  const parts = directory.normalize('NFC').toLowerCase().split(/[\\/]/);
  return !parts.some(part => part === '.' || part === '..') && (!rule.folder || parts.includes(rule.folder));
}
