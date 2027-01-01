import { launcherRegistrations } from './launcherPolicy';
// Which game a launcher instance is running (or about to run), for the
// sidebar's Running row and the library's game chips.
//
// A game that starts through its launcher (Battle.net, Steam, Epic) runs in the
// launcher's instance: the instance is "running" as soon as the launcher is up,
// and the shell reports the game itself in `active_registration_id` once its
// process appears (matched by install folder). The launcher may take 20-30 s to
// sign in and start the game, so the registration the user asked for is
// remembered briefly to say "starting" in the meantime.

import type { AppInstance, ExecutableRegistration } from '../bridge/types';

/** Registrations that are the launcher itself, not one of its games. */
export const LAUNCHER_REGISTRATION_IDS = new Set(['main', ...launcherRegistrations]);

/** How long a launch request is shown as "starting" while the game has not appeared. */
export const LAUNCH_INTENT_TTL_MS = 120_000;

export const LAUNCH_HELP_MS = 30_000;
export type LaunchStage = 'pending' | 'delayed' | 'unconfirmed';
interface Intent {
  registrationId: string;
  atMs: number;
  posting: boolean;
  timer?: ReturnType<typeof setTimeout>;
}

const intents = new Map<string, Intent>();

export function recordLaunchIntent(instanceId: string, registrationId?: string, nowMs = Date.now()): void {
  if (!instanceId) return;
  const previous = intents.get(instanceId);
  if (previous?.timer) clearTimeout(previous.timer);
  if (registrationId) intents.set(instanceId, { registrationId, atMs: nowMs, posting: false });
  else intents.delete(instanceId);
}

export function launchStage(instanceId: string, registrationId: string, nowMs = Date.now()): LaunchStage | undefined {
  const intent = intents.get(instanceId);
  if (!intent || intent.registrationId !== registrationId) return;
  const age = nowMs - intent.atMs;
  if (age >= LAUNCH_INTENT_TTL_MS && !intent.posting) return 'unconfirmed';
  return age >= LAUNCH_HELP_MS ? 'delayed' : 'pending';
}

export function launchIntentFor(instanceId: string | undefined, nowMs = Date.now()): string | undefined {
  if (!instanceId) return;
  const intent = intents.get(instanceId);
  if (intent && launchStage(instanceId, intent.registrationId, nowMs) !== 'unconfirmed') return intent.registrationId;
}

// A clock boundary can fall between two polls, leaving both fingerprints
// identical. Redraw at those two boundaries, never once per second.
export async function trackLaunch<T>(id: string, reg: string, send: () => Promise<T>, redraw: () => void): Promise<T> {
  recordLaunchIntent(id, reg);
  const intent = intents.get(id)!;
  intent.posting = true;
  const schedule = (delay: number) => {
    intent.timer = setTimeout(() => {
      if (intent !== intents.get(id)) return;
      if (delay === LAUNCH_HELP_MS) schedule(LAUNCH_INTENT_TTL_MS - LAUNCH_HELP_MS);
      redraw();
    }, delay);
  };
  schedule(LAUNCH_HELP_MS);
  try {
    redraw();
    return await send();
  } catch (error) {
    if (intent === intents.get(id)) recordLaunchIntent(id);
    throw error;
  } finally {
    intent.posting = false;
  }
}

// Never resurrect "starting" after a short-lived game exits into its launcher.
export function reconcileLaunches(instances: AppInstance[], previous: (AppInstance | undefined)[]): void {
  for (const [id, intent] of intents) {
    const instance = instances.find(item => item.instance_id === id);
    const stopped = instance?.status !== 'running' && previous.some(item => item?.instance_id === id && item.status === 'running');
    const active = instance?.active_registration_id;
    const gameFound = active && !isLauncherRegistration(instance, active) && instance.registrations?.some(reg => reg.id === active);
    const superseded = gameFound && active !== intent.registrationId;
    const confirmed = active === intent.registrationId && !instance?.launch_phase;
    if (!instance || stopped || superseded || confirmed || (instance.status === 'stopped' && !intent.posting)) {
      recordLaunchIntent(id);
    }
  }
}

export function isLauncherRegistration(instance: AppInstance, id: string): boolean {
  return LAUNCHER_REGISTRATION_IDS.has(id) || id === (instance.primary_registration_id ?? 'main');
}

export interface LaunchedGame {
  registration: ExecutableRegistration;
  /** The game's process is up (`running`) or the launcher is still starting it (`starting`). */
  state: 'running' | 'starting';
}

/**
 * The game (not the launcher) a running launcher instance is running or
 * starting. Undefined when the instance runs only the launcher, or when it is
 * not a launcher with games.
 */
export function launchedGame(instance: AppInstance | undefined, nowMs = Date.now()): LaunchedGame | undefined {
  if (!instance) return undefined;
  const registrations = instance.registrations ?? [];
  const active = instance.active_registration_id;
  if (active && !isLauncherRegistration(instance, active)) {
    const registration = registrations.find((r) => r.id === active);
    if (registration) {
      return { registration, state: instance.launch_phase ? 'starting' : 'running' };
    }
  }
  const asked = launchIntentFor(instance.instance_id, nowMs);
  if (asked && !isLauncherRegistration(instance, asked) && asked !== active) {
    const registration = registrations.find((r) => r.id === asked);
    if (registration) {
      return { registration, state: 'starting' };
    }
  }
  return undefined;
}
