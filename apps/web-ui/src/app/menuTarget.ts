import type { AppInstance } from '../bridge/types';
import { targetFields } from '../community/recipeTarget';
import { launchedGame } from './launchedGame';

// Keep this snapshot local to the action, never in a selector or storage.
export function menuTarget(instance?: AppInstance, registrationId?: string) {
  if (!instance) return;
  const active = launchedGame(instance);
  const target = registrationId ?? instance.primary_registration_id ?? 'main';
  const reg = instance.registrations?.find(r => r.id === target);
  if (registrationId && !reg) return;
  return JSON.stringify([
    instance.instance_id, instance.created_at ?? instance.installed_at, instance.env_id, instance.status,
    instance.active_session_id, instance.active_session_revision, instance.active_registration_id,
    instance.launch_started_at_ms, instance.launch_phase, active?.registration.id,
    reg ? targetFields({instance, reg}) : instance.relative_executable_path,
    reg?.label, reg?.working_dir, reg?.args, instance.registrations_revision, instance.runtime_ready,
  ]);
}

export function runningTarget(instance?: AppInstance) {
  return menuTarget(instance, launchedGame(instance)?.registration.id);
}
