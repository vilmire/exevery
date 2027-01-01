import type { AppInstance, ExecutableRegistration } from '../bridge/types';

/** Bind the edit to what was visible when the sheet was opened. */
export function gameOverrideGuard(instance: AppInstance, reg: ExecutableRegistration) {
  const { created_at, registrations_revision } = instance;
  return {
    override_guard: {
      created_at, registration_id: reg.id, registrations_revision,
      // Older lists without a revision must still identify the original target.
      expected: registrations_revision === undefined ? {
        path: reg.path, args: [...(reg.args ?? [])], launch_override: reg.launch_override ?? {},
      } : undefined,
    },
  };
}
