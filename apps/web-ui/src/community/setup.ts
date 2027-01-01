import { fileDownload } from './installationFile';
import type { RecipeInstallReview, RecipeInstallerSelection } from '../bridge/types';
import { recipeSignIn } from '../app/launcherTrust';
import { installLibraries } from '../app/installOptions';
import { refreshExternalDrives } from '../app/sync';
import { WINDOWS_LOCALE_OPTIONS } from '../app/state';
import { parseRecipe } from './recipe';
import { beginEvents, installSignal } from '../app/recipeEvents';
import { installationValues } from './own';
import { labelDialog } from '../runtime/dialogFocus';
import { openAfterSetup } from './setupCode';
import { installationOptions, scanFolderNotice } from './installOptions';
import { actionGlyph } from '../app/iconsHtml';
import { setupSummary, pinned, pin, instanceStem } from './installed';
import type { Item } from './library';
import { getLocale, trText } from '../i18n';
import type { AppState } from '../app/state';
import { findLauncherCatalogEntry } from '../app/launcherCatalog';
import { resetCustomInstall } from '../app/state';
import { esc } from '../app/uiKit';
import { LauncherPlan, primary } from './automate';
import { gamePicker } from './play';
import { acceptWizardPrimaryPath } from '../app/wizard';
import { localDownloads, localDriveScans, localLaunchers, localScans } from './own';
import { openCommunity } from './page';

export function recipeInstallOptions(state: AppState, name: string, locale: string,
                                     script?: string, start?: boolean, item?: Item): RecipeInstallReview {
  const libraries = installLibraries(state).filter(l => !l.disabled);
  if (state.bridge.attachPrefixLibrary && state.bridge.selectFolder)
    libraries.push({id:'pick:',label:trText('라이브러리 폴더 연결…'),disabled:false});
  const launcher = start !== undefined && script ? parseRecipe(script) : undefined;
  const client = launcher?.clients.length === 1 ? ' · ' + launcher.clients[0] : '';
  return {
    name, nameLabel:trText('Display name'), libraryLabel:trText('Windows 환경 저장 위치'),
    languageLabel:trText('Windows language'), libraries,
    languages:WINDOWS_LOCALE_OPTIONS.map(o => ({id:o.value,label:trText(o.label)})),
    locale:locale || 'auto', uiLanguage:getLocale(),
    startLabel:start === undefined ? undefined : trText('Open after setup') + client,
    start:!!start,
    shortcutLabel:state.bridge.runContainerUtility && installationOptions(script).shortcut !== 'ask'
      ? trText('Mac 응용 프로그램(.app)으로 내보내기') : undefined,
    shortcut:!!launcher?.shortcut,
    signIn:launcher ? recipeSignIn(state,item) : undefined,
    scanFolderNotice:scanFolderNotice(item && localScans.get(item)),
    driveLabel:item && localDriveScans.has(item)
      ? trText('Let this recipe read connected drives to find installed games') : undefined,
  };
}

// Both choices return a local file for the same installation review.
export async function launcherSetup(state: AppState, root: HTMLElement, id: string, item?: Item) {
  if (!item) return openCommunity(state,root,true);
  if (document.querySelector('[data-luau-setup]')) return;
  const name =
    item?.title ??
    findLauncherCatalogEntry(id)?.name ??
    state.entries.find((e) => e.app.slug === id)?.app.name ??
    id;
  const dialog = document.createElement('dialog');
  dialog.className = 'community-library awaiting-source';
  dialog.dataset.luauSetup = id;
  dialog.innerHTML = `<header><strong>${esc(trText(name))}</strong><button class="action-icon panel-close" data-close>${actionGlyph('close', trText('닫기'))}</button></header>
    <p>${esc(trText('Check the executable before continuing.'))}</p>
    <section></section><p role="status">${esc(trText('Loading…'))}</p>`;
  labelDialog(dialog, dialog.querySelector('header strong')!, dialog.querySelector('p')!);
  dialog.querySelector<HTMLButtonElement>('[data-close]')!.autofocus = true;
  document.body.append(dialog);
  const host = dialog.querySelector('section')!;
  const feedback = dialog.querySelector<HTMLElement>('[role=status]')!;
  dialog.onclose = () => dialog.remove();
  dialog.querySelector<HTMLButtonElement>('[data-close]')!.onclick = () => dialog.close();
  dialog.showModal();
  const fail = () => {
    feedback.textContent = trText('Choose an .exe or .msi installer.');
  };
  try {
    const plan = new LauncherPlan(id, undefined, item.script);
    const setup = await plan.source();
    setup.revision = item.revision;
    setup.requirements = item.metadata;
    beginEvents(setup,item);
    if (!dialog.open) return;
    host.insertAdjacentHTML('beforebegin', setupSummary(setup));
    feedback.textContent =
      setup.entry === 'channel' ? trText('Check the product and region before installing the game.') : '';
    for (const { instance } of state.entries) {
      if (
        !instance ||
        !primary(instance) ||
        (item && pinned(instance)?.id !== id) ||
        !(
          instance.profile_slug === id ||
          instance.instance_id.startsWith(instanceStem(id) + '.') ||
          instance.instance_id.startsWith(id + '.')
        )
      )
        continue;
      const button = document.createElement('button');
      button.className = 'btn-sm';
      button.textContent = instance.display_name + ' · ' + instance.instance_id;
      button.onclick = () => {
        dialog.close();
        void gamePicker(state, root, pinned(instance) ?? setup, instance.instance_id);
      };
      host.append(button);
      const saved = pinned(instance);
      if (saved?.revision && setup.revision && saved.revision !== setup.revision) {
        const change = document.createElement('details');
        change.innerHTML = `<summary>v${Number(saved.revision)} → v${Number(setup.revision)}</summary>
          <pre translate="no">${esc(saved.script ?? '')}</pre><hr><pre translate="no">${esc(setup.script ?? '')}</pre>
          <button type="button" class="btn-sm">${esc(trText('Use this recipe'))} · v${Number(setup.revision)}</button>`;
        change.querySelector('button')!.onclick = () => {
          if (!pin(instance, setup)) {
            fail();
            return;
          }
          dialog.close();
          void gamePicker(state, root, setup, instance.instance_id);
        };
        host.append(change);
      }
    }
    const input = document.createElement('input');
    input.className = 'installer-path-input';
    input.id = 'launcher-install-name';
    input.maxLength = 70;
    input.value = installationOptions(setup.script).name ?? trText(name);
    const label = document.createElement('label');
    label.className = 'installer-path-label';
    label.htmlFor = input.id;
    label.textContent = trText('Display name');
    host.append(label,input);
    const install = document.createElement('button');
    install.className = 'btn-primary';
    install.dataset.luauInstall = id;
    install.textContent = trText('Choose installer file…');
    host.append(install);
    const launcherRecipe = localLaunchers.get(item);
    const script = localDownloads.get(item);
    const start = setup.entry !== 'web' && 'official' in item &&
      typeof item.official === 'string' && openAfterSetup(item.official);
    const review = () => recipeInstallOptions(state,input.value.trim(),setup.locale,setup.script,
      setup.entry !== 'web' ? start : undefined,item);
    const file = script && !state.bridge.selectRecipeInstaller ? fileDownload(script) : undefined;
    const pick = script && state.bridge.selectRecipeInstaller
      ? () => state.bridge.selectRecipeInstaller!(script,item && installationValues.get(item),review())
      : file && state.bridge.downloadInstaller
        ? () => state.bridge.downloadInstaller!({filename:file.filename,url:file.url,terms:file.terms,pageOnly:file.pageOnly,review:review()})
        : undefined;
    const download = document.createElement('button');
    if (pick) {
      download.className = 'btn-sm';
      const pageOnly = file?.pageOnly ?? (script && fileDownload(script)?.pageOnly);
      download.textContent = pageOnly ? trText('Choose installer file…') : trText('받기');
      download.dataset.recipeDownload = '';
      if (script) {
        if (pageOnly) install.hidden = true;
        install.className = 'btn-sm';
        download.className = 'btn-primary';
        install.before(download);
      } else host.append(download);
    }
    install.onclick = () => choose(false);
    download.onclick = () => choose(true);
    // The shared review offers both sources. Cancelling leaves the existing
    // environments and the editable name available in setup.
    if (pick) await choose(true);
    async function choose(remote: boolean) {
      if (install.disabled) return;
      const title = input.value.trim();
      if (!title) { input.focus(); return; }
      input.disabled = true;
      install.disabled = download.disabled = true;
      try {
        if (!state.bridge.selectFile) throw Error('unavailable');
        if (remote) await refreshExternalDrives(state);
        if (!dialog.open) return;
        const picked = remote && await pick?.();
        if (!dialog.open) return;
        const source: RecipeInstallerSelection | undefined = !picked || 'local' in picked ? await state.bridge.selectFile() : picked;
        if (!source || source.cancelled || !dialog.open) return;
        if (source.downloadedBytes && !state.bridge.selectRecipeInstaller)
          void installSignal(state,setup,'download_completed',{bytes:source.downloadedBytes});
        if (!(await plan.install(source.path))) {
          fail();
          return;
        }
        if (!dialog.open) return;
        dialog.close();
        resetCustomInstall(state);
        state.customInstallOpen = true;
        const wiz = state.customInstall;
        wiz.recipeDialog = true;
        wiz.launcherSetup = setup;
        wiz.openAfterSetup = start;
        wiz.launcherRecipe = launcherRecipe;
        wiz.communityTemplate = item;
        wiz.gameLauncher = true;
        wiz.webStart = setup.entry === 'web';
        wiz.locale = setup.locale;
        acceptWizardPrimaryPath(state, root, source.path, title, undefined, source);
      } catch {
        fail();
      } finally {
        input.disabled = install.disabled = download.disabled = false;
      }
    };
  } catch {
    feedback.textContent = trText('Rules unavailable. Check settings manually.');
  } finally {
    dialog.classList.remove('awaiting-source');
  }
}
