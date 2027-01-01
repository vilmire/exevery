import { gameConfigKey, gameSetting, gameLayoutKey, profileProgram } from './gameExe';
import type { AppInstance, ExecutableRegistration } from '../bridge/types';

/** No limit at all: the game's own vertical sync is lifted too. 0 leaves the pace to the game. */
export const UNLIMITED_FPS = 1000;
export const FPS_CAPS = ['default', '0', '1000', '30', '40', '45', '60', '72', '90', '120', '144', '165', '240'] as const;

// The selected capture window may belong to a game launched from another
// registration. Resolve all unambiguous profile keys in one pass.
export function profileGameKeys(app: AppInstance) {
  const unique = new Set<string>();
  const duplicate = new Set<string>();
  for (const reg of app.registrations ?? []) {
    const name = reg && profileProgram(reg.path);
    if (!name) continue;
    if (unique.has(name.exe)) duplicate.add(name.exe);
    unique.add(name.exe);
  }
  return [...unique].filter((exe) => !duplicate.has(exe));
}

export function performanceGame(app: AppInstance, reg?: ExecutableRegistration) {
  const name = reg && profileProgram(reg.path);
  if (!name) return;
  const { basename, exe } = name;
  if (app.registrations?.filter((r) => gameLayoutKey(r.path) === exe).length !== 1) return;
  return profileValues(app, basename, exe);
}

// The shell can identify a launcher child before it has a registration.
export function foregroundProfile(app: AppInstance, basename: string) {
  const exe = profileProgram(basename)?.exe;
  if (!exe || basename.toLowerCase() !== exe ||
      app.registrations?.some((r) => gameLayoutKey(r.path) === exe)) return;
  return profileValues(app, basename, exe);
}

function profileValues(app: AppInstance, basename: string, exe: string) {
  const c = app.container_config;
  if (!c) return;
  const key = gameConfigKey(basename)!;
  const profile = gameSetting(c.game_performance_profiles, key);
  const enabled = !!(
    profile?.enabled ||
    gameSetting(c.game_display_limits, key) ||
    gameSetting(c.game_render_scales, key) ||
    gameSetting(c.game_d3d11_frame_latencies, key)
  );
  return { basename, exe, enabled, cap: profile?.enabled ? String(profile.fps ?? 'default') : 'default' };
}
