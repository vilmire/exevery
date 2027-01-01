import type { AppInstance, LifecycleGuard } from '../bridge/types';
import { targetFields } from '../community/recipeTarget';

// The runner owns a whole environment. An unchanged session name alone does
// not identify the owner or the program the person agreed to stop.
export function lifecycleGuard(instance: AppInstance, stop: boolean, registrationId?: string): { lifecycle_guard?: LifecycleGuard } {
  if (!instance.created_at) return {};
  return { lifecycle_guard: {
    instance_id: instance.instance_id,
    created_at: instance.created_at,
    registrations_revision: instance.registrations_revision,
    registration_id: registrationId,
    active_registration_id: stop ? instance.active_registration_id : undefined,
    active_session_revision: stop ? instance.active_session_revision : undefined,
  } };
}

export function lifecycleKey(instance: AppInstance, stop: boolean, registrationId?: string) {
  const id = stop ? instance.active_registration_id : registrationId ?? instance.primary_registration_id;
  const reg = instance.registrations?.find(row => row.id === id);
  return JSON.stringify([
    instance.instance_id, instance.created_at ?? instance.installed_at, instance.env_id, instance.registrations_revision,
    id, reg ? targetFields({ instance, reg }) : instance.relative_executable_path,
    stop && [instance.active_session_id, instance.active_session_revision, instance.launch_started_at_ms],
  ]);
}
