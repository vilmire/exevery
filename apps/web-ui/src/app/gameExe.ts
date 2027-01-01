import helpers from './launcherHelpers.json';
import type { ContainerDisplayStatus, ExecutableRegistration } from '../bridge/types';

function executableName(pathOrExe: string): string | null {
  const name = pathOrExe.split(/[\\/]/).pop()?.trim() ?? '';
  return /\.exe$/i.test(name) ? name : null;
}

/** Input layouts and selection IDs retain their existing Unicode casing. */
export function gameLayoutKey(pathOrExe: string): string | null {
  return executableName(pathOrExe)?.toLowerCase() ?? null;
}

/** The renderer addresses programs by filename, including legacy lowercase keys. */
export function sharedPrograms(registrations: ExecutableRegistration[] = []) {
  const names = new Map<string, string[]>();
  for (const reg of registrations) {
    const key = gameLayoutKey(reg.path);
    if (!key || LAUNCHER_EXES.has(key)) continue;
    const labels = names.get(key) ?? [];
    labels.push(reg.label || reg.id);
    names.set(key, labels);
  }
  for (const [key, labels] of names) if (labels.length < 2) names.delete(key);
  return names;
}

/** The core and overlay fold only ASCII letters in per-game configuration keys. */
export function gameConfigKey(pathOrExe: string): string | null {
  return executableName(pathOrExe)?.replace(/[A-Z]/g, letter => letter.toLowerCase()) ?? null;
}

/** Older clients wrote fully lowercased names. Prefer the core's spelling. */
export function gameSetting<T>(map: Readonly<Record<string, T>> | undefined, key: string): T | undefined {
  return map?.[key] ?? map?.[key.toLowerCase()];
}

export const LAUNCHER_EXES: ReadonlySet<string> = new Set(helpers);

export function recipePrograms(names: readonly string[]) {
  const allowed: string[] = [], reserved: string[] = [];
  for (const name of names) (LAUNCHER_EXES.has(name) ? reserved : allowed).push(name);
  return { allowed, reserved };
}

/** Profile names also appear in DXMT section headers. Keep the original case for writes. */
export function profileProgram(path: string) {
  const basename = path.split(/[\\/]/).pop()?.trim();
  if (!basename || basename.length <= 4 || /[\[\]:*?"<>|;=\x00-\x1f\x7f-\x9f]/.test(basename) ||
      new TextEncoder().encode(basename).length > 255) return;
  const exe = gameLayoutKey(basename);
  if (exe && !LAUNCHER_EXES.has(exe)) return { basename, exe };
}

/** A launcher registration can own a child game. A known foreground game takes precedence. */
export function displayForProgram(status?: ContainerDisplayStatus | null, program?: string | null) {
  const wanted = program && gameLayoutKey(program);
  if (wanted && !LAUNCHER_EXES.has(wanted) && status?.program && gameLayoutKey(status.program) !== wanted) return null;
  return status ?? null;
}
