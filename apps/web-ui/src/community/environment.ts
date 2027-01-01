import type { AppInstance, LaunchCandidate } from '../bridge/types';

// The wizard keeps only the Luau declarations needed to select and verify the input.
export const portableLocales = {
  ja: 'ja_JP.UTF-8', ko: 'ko_KR.UTF-8', 'zh-tw': 'zh_TW.UTF-8', en: 'en_US.UTF-8',
} as const;

export type EnvironmentSlot = 'folder' | 'installer';
export type Environment = { slot: EnvironmentSlot; locale: string; sha256?: string };

export function encodeEnvironment(slot: EnvironmentSlot, locale: string): string | undefined {
  const key = locale === 'auto' ? 'auto' : Object.entries(portableLocales).find(([, value]) => value === locale)?.[0];
  return key && environmentSource(slot,key);
}

export function environmentSource(slot:EnvironmentSlot,language:string,sha256?:string) {
  const lines=['install.kind("'+slot+'")'];
  if (language!=='auto') lines.push('install.language("'+language+'")');
  if (sha256) lines.push('install.sha256("'+sha256+'")');
  return lines.join('\n');
}

export function readEnvironment(code: string): Environment | undefined {
  const match = /^install\.kind\("(folder|installer)"\)(?:\ninstall\.language\("(ja|ko|zh-tw|en)"\))?(?:\ninstall\.sha256\("([a-f0-9]{64})"\))?$/.exec(code.trim());
  if (!match || (match[3] && match[1] !== 'installer')) return;
  return { slot: match[1] as EnvironmentSlot, locale: match[2] ? portableLocales[match[2] as keyof typeof portableLocales] : 'auto',
    ...(match[3] && {sha256:match[3]}) };
}

export function relativeExecutable(value: string): string | undefined {
  const path = value.trim().replaceAll('\\', '/').normalize('NFC');
  if (!/\.exe$/i.test(path) || /[:\x00-\x1f]/.test(path)
    || path.split('/').some(part => !part || part === '.' || part === '..')) return;
  return path;
}

export function portableTarget(instance: AppInstance | undefined, selected: string, candidates: LaunchCandidate[]) {
  const relative = relativeExecutable(selected);
  if (!instance || !relative || !instance.relative_executable_path
    || relativeExecutable(instance.relative_executable_path) !== relative) return;
  const wanted = `/mnt/exevery/instances/${instance.instance_id}/shared/primary-asset/${relative}`;
  const matches = candidates.filter(item => item.kind === 'exe' && item.windows_path.normalize('NFC') === wanted);
  return matches.length === 1 ? matches[0] : undefined;
}

export function shortcutRequest(instance: AppInstance | undefined, target: string, label: string) {
  const registrations = instance?.registrations?.filter(reg => reg.id === 'main');
  if (!instance || instance.primary_registration_id !== 'main' || registrations?.length !== 1
    || registrations[0].path.normalize('NFC') !== target.normalize('NFC') || !label.trim()) return;
  return { instance_id: instance.instance_id, utility: `create_mac_shortcut:main:${label.trim()}` };
}

export type InstallerReview = { actual: string; plan: string; changed?: boolean; accepted?: boolean };

export function installerSlot(code: string | undefined, request: object, review?: InstallerReview, launcherId?: string) {
  const template = readEnvironment(code ?? '');
  if (!launcherId && template?.slot !== 'installer') return;
  const expected = launcherId ? '' : template?.sha256 ?? '';
  const plan = JSON.stringify([launcherId ?? code, request]);
  const approved = review?.plan === plan ? review.actual : undefined;
  return { plan, slot: { expected, ...(approved ? { approved } : {}) } };
}

export function reviewDigest(error: unknown) {
  const response = error as { code?: string; details?: { actual?: unknown } } | undefined;
  const actual = response?.details?.actual;
  return response?.code === 'review_installer' && typeof actual === 'string' && /^[a-f0-9]{64}$/.test(actual)
    ? actual : undefined;
}
