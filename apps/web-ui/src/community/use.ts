import { refreshExternalDrives } from '../app/sync';
import { installationOptions } from './installOptions';
import { notify } from '../app/notifications';
import { trText } from '../i18n';
import { configurableInstalls, installationValues, localDownloads } from './own';
import { recipeTab } from './tab';
import { acceptWizardPrimaryPath } from '../app/wizard';
import { access } from '../app/access';
import type { AppState } from '../app/state';
import { resetCustomInstall } from '../app/state';
import { render } from '../app/render';
import { readEnvironment } from './environment';
import { validRef, type Item } from './library';
import { customCode } from './recipe';
import { launcherSetup, recipeInstallOptions } from './setup';
import { workspace } from './settingsCopies';
import { runtimeMissing } from '../app/runtimePreparation';
const pendingDownload = new WeakSet<AppState>();

async function useDownload(state:AppState, root:HTMLElement, code:string, item:Item, script:string, locale:string) {
  if (pendingDownload.has(state)) return;
  pendingDownload.add(state);
  const owner = workspace(state), previous = state.customInstall, page = state.activePage;
  const current = () => owner === workspace(state) && previous === state.customInstall && page === state.activePage;
  try {
    await refreshExternalDrives(state);
    if (!current()) return;
    const options = recipeInstallOptions(state,installationOptions(item.script).name ?? item.title,locale,item.script,undefined,item);
    const picked = await state.bridge.selectRecipeInstaller!(script,installationValues.get(item),options);
    if (!current()) return;
    const source = 'local' in picked ? await state.bridge.selectFile?.() : picked;
    if (!source || source.cancelled || !current()) return;
    resetCustomInstall(state);
    const wizard = state.customInstall;
    wizard.recipeDialog = true;
    wizard.environmentCode = code;
    wizard.communityTemplate = item;
    wizard.locale = locale;
    state.customInstallOpen = true;
    acceptWizardPrimaryPath(state,root,source.path,options.name,undefined,source);
  } catch {
    if (current()) notify(trText('Choose an .exe or .msi installer.'),'error');
  } finally { pendingDownload.delete(state); }
}

/**
 * Hands a recipe to the ordinary installation: the file picker, the review
 * page and the user's own confirmation. False when the code is not known here
 * or the item is malformed.
 */
export function useRecipe(state: AppState, root: HTMLElement, code: string, item: Item, installer?:NonNullable<AppState['exePromptModal']>): boolean {
  if (!item || !validRef(item)) return false;
  if (runtimeMissing(state) && (code === customCode || readEnvironment(code))) {
    const owner = workspace(state);
    state.fileAwaitingRuntime = undefined;
    state.recipeAfterSetup = {
      name: item.title,
      resume: () => {
        if (workspace(state) === owner && !state.exePromptModal)
          useRecipe(state, root, code, item, installer);
      },
    };
    state.activePage = 'library';
    state.libraryDetailOpen = false;
    state.shelfPage = undefined;
    render(root, state);
    return true;
  }
  if (configurableInstalls.has(item)) {
    const configure=recipeTab()?.configureInstallation;
    if (!configure) return false;
    configure(state,item,selected=>useRecipe(state,root,code,selected,installer));
    return true;
  }
  if (code === customCode) {
    void launcherSetup(state, root, item.id, item);
    return true;
  }
  const environment = readEnvironment(code);
  if (!environment) return false;
  if (access().refusal(state, root, {})) return true;
  const download = localDownloads.get(item);
  if (environment.slot === 'installer' && download && state.bridge.selectRecipeInstaller && !installer) {
    void useDownload(state,root,code,item,download,environment.locale);
    return true;
  }
  resetCustomInstall(state);
  const wizard = state.customInstall;
  wizard.environmentCode = code;
  wizard.communityTemplate = item;
  wizard.locale = environment.locale;
  state.preparedApps = undefined;
  state.libraryDetailOpen = false;
  state.shelfPage = undefined;
  state.customInstallOpen = true;
  state.activePage = 'library';
  if (environment.slot === 'installer' && environment.sha256 && installer?.inspect.exe_path) {
    acceptWizardPrimaryPath(state,root,installer.inspect.exe_path,installer.installName?.trim() || undefined,installer);
  } else render(root,state);
  return true;
}
