import type { AppInstance } from '../bridge/types';
import { targetFields } from '../community/recipeTarget';
import { workspace } from '../community/settingsCopies';
import type { AppState } from './state';

export function installationKey(state: AppState, instance: AppInstance) {
  return JSON.stringify([workspace(state), instance.instance_id, instance.env_id, instance.created_at ?? instance.installed_at]);
}

export function panelTarget(state: AppState, instance: AppInstance) {
  const key = installationKey(state, instance);
  const programs = (i: AppInstance) => i.registrations_revision ?? JSON.stringify(
    (i.registrations ?? []).map(reg => targetFields({ instance: i, reg })),
  );
  const revision = programs(instance);
  return () => {
    const current = state.entries.find(e => e.instance?.instance_id === instance.instance_id)?.instance;
    return !!current && installationKey(state, current) === key && programs(current) === revision;
  };
}

const panels = new WeakMap<AppState, () => void>();

export function watchPanel(state: AppState, check: () => void) {
  panels.set(state, check);
  return () => { if (panels.get(state) === check) panels.delete(state); };
}

export function checkPanel(state: AppState) {
  panels.get(state)?.();
}
