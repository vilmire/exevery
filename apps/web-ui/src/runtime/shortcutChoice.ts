import type { LaunchCandidate } from '../bridge/types';

/** The Start-menu or desktop shortcut to offer after an installer finishes.
 *  An installer often makes several (a launcher and the game it came with):
 *  the one named like the app being added is the one the user asked for, so
 *  it goes before whichever happens to be listed first. */
export function shortcutToOffer(candidates: LaunchCandidate[] | undefined, appName: string): LaunchCandidate | undefined {
  const shortcuts = (candidates ?? []).filter((item) =>
    item.kind === 'lnk' && ['start_menu', 'desktop'].includes(item.shortcut_origin ?? ''));
  const plain = (text: string): string => text.replace(/\.lnk$/i, '').normalize('NFKC').toLowerCase().replace(/[^\p{L}\p{N}]+/gu, '');
  const wanted = plain(appName);
  if (!wanted) return shortcuts[0];
  return shortcuts.find((item) => plain(item.name) === wanted)
    ?? shortcuts.find((item) => { const name = plain(item.name); return name !== '' && (name.includes(wanted) || wanted.includes(name)); })
    ?? shortcuts[0];
}

/** The launch candidates with one row per program. A Start-menu and a desktop
 *  shortcut to the same program, or two differently named ones, register the
 *  same thing (the program's path), so listing each made the user pick between
 *  rows that do not differ. The row kept for a program is the shortcut named
 *  like the app when there is one. Recipes and portable imports need the
 *  observed executable itself, even if a shortcut points at it. */
export function distinctLaunchCandidates(
  candidates: LaunchCandidate[], appName: string, prefer: 'shortcut' | 'executable' = 'shortcut',
): LaunchCandidate[] {
  const groups = new Map<string, LaunchCandidate[]>();
  for (const item of candidates) {
    const key = item.windows_path.replace(/\\/g, '/').toLowerCase();
    const group = groups.get(key);
    if (group) group.push(item); else groups.set(key, [item]);
  }
  return [...groups.values()].flatMap(group => {
    if (prefer === 'executable') {
      // Do not turn two real files on a case-sensitive volume into one match.
      const programs = group.filter(item => item.kind === 'exe');
      if (programs.length) return programs;
    }
    return [shortcutToOffer(group, appName) ?? group[0]];
  });
}
