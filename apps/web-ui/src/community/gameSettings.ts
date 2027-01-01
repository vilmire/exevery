import type { AppInstance, ExecutableRegistration } from '../bridge/types';
import { profileProgram } from '../app/gameExe';
export type Game = { instance: AppInstance; reg: ExecutableRegistration };

export function recipeTarget({instance, reg}: Game): boolean {
  if (!profileProgram(reg.path) || (instance.container_config?.game_launcher && reg.id === instance.primary_registration_id)) return false;
  const folder = reg.launch_override?.install_dir;
  const normalize = (path: string) => path.replace(/\\/g, '/').toLowerCase();
  return !folder || normalize(reg.path).startsWith(normalize(folder).replace(/\/+$/, '') + '/');
}
