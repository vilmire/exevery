import { launcherSetup } from '../community/setup';
import { bundledProfiles } from '../community/recipes';
import { access } from './access';
import { getLocale, trText } from '../i18n';
import { catalogTemplateEntries, localizedAppName, localizedAppSummary } from './appModel';
import { appIconInnerHtml, iconStyleAttr } from './iconsHtml';
import { render } from './render';
import { type AppState, resetCustomInstall } from './state';
import { esc } from './uiKit';
import launcherCatalog from './launcherCatalog.json';
import { recommended } from '../community/setupCode';

type CatalogView = NonNullable<AppState['preparedApps']>;
type PublisherInstaller = {
  id: string;
  name: string;
  publisher: string;
  downloadPage: string;
  downloadLabel?: string;
};

const officialInstallers: readonly PublisherInstaller[] = launcherCatalog.filter(item=>recommended(item.id));

export function reviewPublisherInstaller(state: AppState, root: HTMLElement, id: string): void {
  if (officialInstallers.some(item => item.id === id)) void launcherSetup(state, root, id);
}

export function openPreparedApps(state: AppState, root: HTMLElement, from: CatalogView['from']): void {
  state.preparedApps = { from, query: '', filter: 'all' };
  render(root, state);
}

/** Keep an installed app's details. New installations use the recipe review. */
export function openPreparedProfile(state: AppState, root: HTMLElement, slug: string): void {
  if (bundledProfiles.has(slug) && !state.entries.some(e => e.app.slug === slug && e.instance)) {
    void launcherSetup(state, root, slug);
    return;
  }
  state.preparedApps = undefined;
  resetCustomInstall(state);
  state.customInstallOpen = false;
  state.selectedSlug = slug;
  state.selectedRegId = undefined;
  state.libraryDetailOpen = true;
  render(root, state);
}

function cardIdentity(slug: string, name: string, subtitle: string): string {
  return `
    <div class="prepared-app-identity">
      <span class="prepared-app-icon" aria-hidden="true"${iconStyleAttr(slug)}>${appIconInnerHtml(name, undefined, slug)}</span>
      <div>
        <h3 class="prepared-app-name">${esc(name)}</h3>
        <p class="prepared-app-publisher">${esc(subtitle)}</p>
      </div>
    </div>`;
}

export function renderPreparedApps(state: AppState, root: HTMLElement, catalog: CatalogView): HTMLElement {
  const templates = catalogTemplateEntries(state);
  const filters = [['all', 'All'], ['built-in', trText('Provided by Exevery')], ['installer', 'Publisher installers']] as const;
  const view = document.createElement('section');
  view.className = 'prepared-apps-page';
  view.dataset.testid = 'prepared-apps-page';
  view.innerHTML = `
    <div class="prepared-apps-top">
      <button type="button" class="prepared-apps-back" data-testid="prepared-apps-back"><span aria-hidden="true">‹</span>
        <span>${catalog.from === 'add' ? 'Back' : 'Back to library'}</span></button>
      <div class="prepared-apps-heading">
        <div>
          <h1 data-view-heading tabindex="-1">Ready-made apps</h1>
          <p>${esc(trText('Installing creates a Windows environment. The installer size covers the download only.'))}</p>
        </div>
        <button type="button" class="btn-sm" data-prepared-manual>Add Windows app${access().badge(state, {})}</button>
      </div>
      <div class="prepared-apps-controls">
        <div class="prepared-apps-filters" role="group" aria-label="Installation options">
          ${filters.map(([key, label]) => `<button type="button" class="library-filter-chip" data-prepared-filter="${key}" aria-pressed="${catalog.filter === key}">${label}</button>`).join('')}
        </div>
        <input type="search" class="library-search-input" data-testid="prepared-apps-search" aria-label="Search apps"
          placeholder="Search apps…" value="${esc(catalog.query)}" autocomplete="off" spellcheck="false">
      </div>
      <div class="action-feedback" data-prepared-feedback role="status"></div>
    </div>
    <section class="prepared-apps-group" data-prepared-group="built-in">
      <h2>${esc(trText('Provided by Exevery'))}</h2>
      <div class="prepared-apps-grid">
        ${templates.map(({ app, instance }) => `
          <article class="prepared-app-card" data-prepared-card data-search="${esc(`${localizedAppName(app)} ${app.name} ${app.slug} #Exevery ${trText('Provided by Exevery')}`)}">
            ${cardIdentity(app.slug, localizedAppName(app), localizedAppSummary(app))}
            <div class="prepared-app-actions">
              <button type="button" class="btn-primary" data-prepared-profile="${esc(app.slug)}" data-testid="wizard-template-${esc(app.slug)}">${instance ? 'Details' : 'Install'}</button>
            </div>
          </article>`).join('')}
      </div>
    </section>
    <section class="prepared-apps-group" data-prepared-group="installer">
      <h2>Publisher installers</h2>
      <div class="prepared-apps-grid">
        ${officialInstallers.map(({ id, name, publisher, downloadPage, downloadLabel }) => `
          <article class="prepared-app-card" data-prepared-card data-search="${esc(`${trText(name)} ${name} ${id} ${publisher} ${downloadLabel ?? ''}`)}" data-testid="prepared-installer-${esc(id)}">
            ${cardIdentity(id, trText(name), publisher)}
            <div class="prepared-app-actions">
              <button type="button" class="btn-primary" data-prepared-install="${esc(id)}">Install</button>
              <a class="btn-sm prepared-app-download" href="${esc(downloadPage)}" target="_blank" rel="noopener noreferrer">${esc(trText(downloadLabel ?? 'Official download'))} <span aria-hidden="true">↗</span></a>
            </div>
          </article>`).join('')}
      </div>
    </section>
    <p class="prepared-apps-empty" data-testid="prepared-apps-empty" role="status" hidden>No matching apps found.</p>
  `;

  function returnToAdd(): void {
    state.preparedApps = undefined;
    state.customInstallOpen = true;
    render(root, state);
  }
  view.querySelector('[data-prepared-manual]')!.addEventListener('click', returnToAdd);
  view.querySelector('[data-testid="prepared-apps-back"]')!.addEventListener('click', () => {
    state.preparedApps = undefined;
    render(root, state);
  });

  const search = view.querySelector<HTMLInputElement>('[data-testid="prepared-apps-search"]')!;
  const empty = view.querySelector<HTMLElement>('[data-testid="prepared-apps-empty"]')!;
  const groups = view.querySelectorAll<HTMLElement>('[data-prepared-group]');
  const buttons = view.querySelectorAll<HTMLButtonElement>('[data-prepared-filter]');
  function applyFilters(): void {
    const term = search.value.trim().toLocaleLowerCase(getLocale());
    let visible = 0;
    groups.forEach((group) => {
      const enabled = catalog.filter === 'all' || catalog.filter === group.dataset.preparedGroup;
      let matches = 0;
      group.querySelectorAll<HTMLElement>('[data-prepared-card]').forEach((card) => {
        card.hidden = !enabled || !card.dataset.search!.toLocaleLowerCase(getLocale()).includes(term);
        if (!card.hidden) matches += 1;
      });
      group.hidden = matches === 0;
      visible += matches;
    });
    empty.hidden = visible > 0;
    buttons.forEach((button) => button.setAttribute('aria-pressed', String(button.dataset.preparedFilter === catalog.filter)));
  }
  buttons.forEach((button) => button.addEventListener('click', () => {
    catalog.filter = button.dataset.preparedFilter as CatalogView['filter'];
    applyFilters();
  }));
  search.addEventListener('input', () => {
    catalog.query = search.value;
    applyFilters();
  });
  applyFilters();

  view.querySelectorAll<HTMLButtonElement>('[data-prepared-profile]').forEach((button) => {
    button.addEventListener('click', () => openPreparedProfile(state, root, button.dataset.preparedProfile!));
  });
  view.querySelectorAll<HTMLButtonElement>('[data-prepared-install]').forEach((button) => {
    button.addEventListener('click', () => {
      if (button.dataset.preparedInstall) reviewPublisherInstaller(state, root, button.dataset.preparedInstall);
    });
  });
  return view;
}
