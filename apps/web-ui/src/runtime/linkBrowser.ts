import type { ContainerConfig } from '../bridge/types';

/** The browsers web links can open in. `name` is empty for the Mac's default. */
export function linkBrowserChoices(cfg: ContainerConfig): Array<{ id: string; name: string; selected: boolean }> {
  const current = cfg.link_browser || 'default';
  const choices = [{ id: 'default', name: '' }, ...(cfg.mac_browsers ?? [])];
  // A chosen browser that was since removed stays visible; links then open in the default one.
  if (!choices.some(({ id }) => id === current)) choices.push({ id: current, name: current });
  return choices.map((choice) => ({ ...choice, selected: choice.id === current }));
}
