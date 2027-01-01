import type { AppInstance, AppearanceGuard } from '../bridge/types';
import { targetFields } from '../community/recipeTarget';
import { installationKey } from './panelTarget';
import type { AppState } from './state';

/** Keep drafts independent of a scan's reusable IDs. Paths stay in memory. */
export function appearanceTarget(state: AppState, instance: AppInstance, registrationId?: string, environment = false) {
  const identify = (app: AppInstance) => {
    const id = registrationId ?? app.primary_registration_id ?? 'main';
    const reg = app.registrations?.find(r => r.id === id);
    const route = reg ? targetFields({ instance: app, reg }) : [id, app.relative_executable_path];
    return JSON.stringify([installationKey(state, app), environment ? 'environment' : 'app', registrationId, environment ? null : route]);
  };
  const key = identify(instance);
  const guard = (): AppearanceGuard | undefined => {
    const app = state.entries.find(e => e.instance?.instance_id === instance.instance_id)?.instance;
    if (!app || identify(app) !== key) return;
    const registration = app.registrations?.find(r => r.id === registrationId);
    if (registrationId && !registration) return;
    return {
      created_at: app.created_at ?? app.installed_at,
      registrations_revision: app.registrations_revision,
      registration_path: registration?.path,
    };
  };
  return { key, guard };
}
