import settings from '../app/launcherSettings.json';
import clients from './launcherClients.json';
import { setupCode } from './setupCode';
import { parseRecipe } from './recipe';

export const bundledProfiles = new Set(settings.filter(row => row.profile).map(row => row.id));

// Old installations can predate per-instance rules. Keep their client matching
// and guidance separate from the installation scripts published in Community.
const recipes = Object.fromEntries(Object.entries(clients).map(([id, source]) => {
  parseRecipe(source);
  return [id, [source, setupCode(id)].filter(Boolean).join('\n')];
}));

export default recipes;
