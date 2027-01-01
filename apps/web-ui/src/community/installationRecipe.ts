import type { CustomInstallWizardState } from '../app/state';
import type { AppInstance, ExeveryBridge, InstallationRecipe } from '../bridge/types';
import { trText } from '../i18n';
import { localSources } from './own';

export function installationRecipe(wizard: CustomInstallWizardState, download?: string): InstallationRecipe | undefined {
  const item = wizard.communityTemplate;
  const setup = wizard.launcherSetup;
  const launcher = setup?.id ?? download ?? wizard.launcherCatalogId;
  const source = setup?.script ?? item?.script ?? '';
  const code = wizard.environmentCode ?? item?.code;
  if (!source && !code) return;
  return {
    id: item?.id ?? launcher, title: item?.title, revision: item?.revision ?? setup?.revision,
    code, source, authored: item && localSources.get(item), locale: wizard.locale,
  };
}

export function showInstallationRecipe(advanced: HTMLDetailsElement, body: HTMLElement,
  bridge: ExeveryBridge, instance: AppInstance) {
  if (!bridge.getInstallationRecipe) return;
  const panel = document.createElement('details');
  panel.hidden = true;
  panel.dataset.testid = 'installation-recipe';
  body.append(panel);
  let requested = false;
  const load = async () => {
    if (!advanced.open || requested) return;
    requested = true;
    try {
      const { recipe, instance_id, created_at } = await bridge.getInstallationRecipe!(instance.instance_id);
      if (!recipe || instance_id !== instance.instance_id || (instance.created_at && instance.created_at !== created_at)) return;
      const heading = document.createElement('summary');
      heading.textContent = [trText('Recipe at installation'), recipe.title || recipe.id,
        recipe.revision != null && 'v' + recipe.revision].filter(Boolean).join(' · ');
      const info = document.createElement('p');
      info.textContent = [created_at, recipe.title && recipe.id, recipe.code, recipe.locale].filter(Boolean).join(' · ');
      info.translate = false;
      const code = (text: string) => {
        const pre = document.createElement('pre');
        pre.translate = false;
        pre.style.cssText = 'max-height:22rem;overflow:auto;white-space:pre-wrap;overflow-wrap:anywhere;user-select:text';
        pre.textContent = text;
        return pre;
      };
      panel.append(heading, info);
      if (recipe.source) panel.append(code(recipe.source));
      if (recipe.authored && recipe.authored !== recipe.source) {
        const original = document.createElement('details');
        const label = document.createElement('summary');
        label.textContent = trText('Original Luau source');
        original.append(label, code(recipe.authored));
        panel.append(original);
      }
      panel.hidden = false;
    } catch { requested = false; }
  };
  advanced.addEventListener('toggle', load);
  void load();
}
