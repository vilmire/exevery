import { installationFile } from './installationFile';
import { identifyRecipeApp } from './recipeApplication';
import { recipeExtension } from './recipeExtension';
import { installationIndex } from './libraryIndex';
import { workspace } from './settingsCopies';
import { appParts } from '../app/parts';
import { access } from '../app/access';
import type { AppState } from '../app/state';
import { appIconInnerHtml, iconStyleAttr } from '../app/iconsHtml';
import { render } from '../app/render';
import { esc } from '../app/uiKit';
import { getLocale, trText } from '../i18n';
import { editor, installationSource } from './editor';
import { useRecipe } from './use';
import { installationLibrary, itemOf, newOwn, ownRecipes, saveOwn } from './own';
import { recipeTab } from './tab';
import { button, confirmButton, kindName, tr, type Page, type Shown, type Tab } from './pageKit';
import { recipeView } from './recipeView';
import { codeOf, importText, readSource, starters, type Kind, type Recipe } from './source';

interface Kept extends Page {
  element: HTMLElement;
  /** What the page was drawn from; a change of plan, account or apps draws it again. */
  drawn: string;
}
const pages = new WeakMap<AppState, Kept>();
const basis = (state: AppState) =>
  [
    getLocale(),
    encodeURIComponent(workspace(state)),
    access().recipes(state)?.html,
    recipeTab()?.basis(state),
    ...state.entries.map(({ app, instance }) => JSON.stringify([
      app.slug, instance?.created_at, instance?.instance_id, instance?.environment_name,
      instance?.registrations?.map(r => [r.id, r.path, r.label, r.launch_override?.launch_uri, r.launch_override?.prefer_direct_exe,
        r.launch_override?.store_app_id, r.launch_override?.epic_catalog_id, r.launch_override?.install_dir]),
    ])),
  ].join('|');

/**
 * The Recipes page. The app redraws everything on every change of state, so
 * the page keeps its own element: a recipe being written, a test that runs and
 * a list that loads all survive that.
 */
export function renderRecipesPage(state: AppState, root: HTMLElement): HTMLElement {
  let page = pages.get(state);
  if (!page) pages.set(state, (page = create(state, root)));
  const typing = page.view.name === 'author' || page.view.name === 'edit' || page.view.name === 'custom';
  const drawn = page.drawn.split('|');
  if (page.drawn && drawn[1] !== encodeURIComponent(workspace(state))) {
    page.say('');
    if (page.view.name === 'author') page.view = {name:'new'};
    if (page.view.name === 'recipe' && page.view.shown.from === 'tab') page.view = { name: 'list' };
  }
  // Ordinary background refreshes should leave an active editor alone.
  if (typing ? drawn[0] !== getLocale() || drawn[1] !== encodeURIComponent(workspace(state)) : page.drawn !== basis(state)) draw(page);
  else keepFocus(page.element);
  return page.element;
}

export function isCommunityOpen(state: AppState) {
  const tab = recipeTab();
  const page = pages.get(state);
  return !!tab && state.activePage === 'recipes' && page?.tab === tab.id && page.view.name !== 'author';
}

// Returning through the top bar keeps the post, including its scroll position.
// Explicit links to the catalog still start at the list.
export function resumeCommunity(state: AppState, root: HTMLElement) {
  const page = pages.get(state);
  if (page && state.activePage !== 'recipes' && page.tab === recipeTab()?.id &&
      (page.view.name === 'list' || page.view.name === 'recipe') &&
      page.drawn === basis(state) && !page.body.querySelector('[data-results][aria-busy="true"]')) {
    return showRecipes(state, root);
  }
  openCommunity(state, root);
}

export function openMyRecipes(state: AppState, root: HTMLElement) {
  const page = pages.get(state) ?? create(state, root);
  pages.set(state, page);
  if (page.tab !== 'mine' || state.activePage === 'recipes') switchList(page, 'mine');
  showRecipes(state, root);
}

export function openCommunity(state: AppState, root: HTMLElement, installationSearch = false) {
  const tab = recipeTab();
  if (!tab) return openMyRecipes(state, root);
  const page = pages.get(state) ?? create(state, root);
  pages.set(state, page);
  switchList(page, tab.id, installationSearch);
  showRecipes(state, root);
}

export function openRecipes(state: AppState, root: HTMLElement): void {
  const page = pages.get(state);
  if (!page || page.view.name === 'list') return openCommunity(state, root);
  showRecipes(state, root);
}

function switchList(page: Page, tab: Tab, installationSearch = false) {
  // A failed save must stay editable, even when using the top bar.
  if (page.body.querySelector('[data-save-failure]:not([hidden]), [data-pending-edit]')) return;
  if (tab !== 'mine') page.savedOnly = false;
  page.tab = tab;
  page.installationSearch = installationSearch;
  page.open({ name: 'list' }, false);
}

function showRecipes(state: AppState, root: HTMLElement) {
  state.activePage = 'recipes';
  state.preparedApps = undefined;
  state.libraryDetailOpen = false;
  state.shelfPage = undefined;
  state.customInstallOpen = false;
  render(root, state);
}

function keepFocus(element: HTMLElement) {
  const active = document.activeElement;
  if (!(active instanceof HTMLElement) || !element.contains(active)) return;
  queueMicrotask(() => {
    if (active.isConnected && document.activeElement !== active) active.focus({ preventScroll: true });
  });
}

function create(state: AppState, root: HTMLElement): Kept {
  const element = document.createElement('div');
  element.className = 'detail-pane recipes-page';
  element.dataset.testid = 'recipes-page';
  element.innerHTML =
    '<div class="recipes-scroll"><div class="recipes-say" role="status"></div><div class="recipes-body"></div></div>';
  const status = element.querySelector<HTMLElement>('.recipes-say')!;
  const scroll = element.querySelector<HTMLElement>('.recipes-scroll')!;
  const body = element.querySelector<HTMLElement>('.recipes-body')!;
  const page: Kept = {
    state,
    root,
    element,
    body,
    tab: 'mine',
    view: { name: 'list' },
    drawn: '',
    open(view, focus = true) {
      if (view.name === 'new' || (view.name === 'recipe' && view.shown.from === 'mine' && !view.shown.recipe.savedCopy))
        page.savedOnly = false;
      const fresh = view.name === 'new';
      if (view.name==='new') {
        const primary=appParts().map(part=>part.recipeAuthor?.(state)).find(tool=>tool?.primary);
        if (primary) view={name:'author',tool:primary.id};
      }
      page.view = view;
      page.say('');
      draw(page);
      if (fresh && view.name==='author') body.querySelector(':scope > details')?.dispatchEvent(new Event('author-new'));
      scroll.scrollTop = 0;
      if (focus) body.querySelector<HTMLElement>('[data-view-heading]')?.focus({ preventScroll: true });
    },
    say(text, action, tone) {
      status.className = 'recipes-say' + (tone === 'error' ? ' is-error' : '');
      status.replaceChildren();
      if (!text) return;
      const line = document.createElement('span');
      line.textContent = text;
      status.append(line);
      if (action) status.append(button(action.label, action.run));
    },
  };
  body.addEventListener('keydown', event => {
    if (event.key !== 'Escape' || event.defaultPrevented || event.repeat || event.isComposing ||
        page.view.name !== 'recipe' || page.view.shown.from !== 'tab' || state.activePage !== 'recipes') return;
    if (!(event.target instanceof Element) ||
        event.target.closest('input, select, textarea, [contenteditable], [role="menu"]') ||
        document.querySelector('dialog[open], [aria-modal="true"], [data-notice-panel], [data-quick-search]') ||
        body.querySelector('[data-save-failure]:not([hidden]), [data-pending-edit], form, textarea')) return;
    event.preventDefault();
    event.stopPropagation();
    body.querySelector<HTMLButtonElement>('[data-back]')?.click();
  });
  return page;
}

function draw(page: Kept) {
  page.drawn = basis(page.state);
  const { body, view } = page;
  body.onpaste = null;
  body.dataset.recipeKind = page.recipeKind ?? 'installation';
  body.className = 'recipes-body is-' + (view.name==='custom' ? view.style : view.name);
  if (view.name==='custom') return view.render(page);
  if (view.name === 'recipe') return recipeView(page, view.shown);
  if (view.name==='edit' || view.name==='new' || view.name==='author')
    return authorView(page,view);
  listView(page);
}

// ── The list ────────────────────────────────────────────────────────────────

function listView(page: Page) {
  const { state, root, body } = page;
  const further = recipeTab();
  const plan = access().recipes(state);
  const extra = recipeExtension()?.tab(state);
  const online = page.tab === further?.id;
  body.classList.toggle('is-community', online);
  body.innerHTML = online ? `
    <header class="recipes-head">
      <h1 data-view-heading tabindex="-1">${tr(further.label)}</h1>
      <div class="recipes-actions">
        <button type="button" class="btn-primary" data-community-share>
          <svg aria-hidden="true" viewBox="0 0 24 24"><path d="M12 15V2m-5 5 5-5 5 5M5 10H3v11h18V10h-2"/></svg>
          ${tr('Share a recipe')}</button>
      </div>
    </header>
    ${plan?.html ?? ''}
    <section class="recipes-list"></section>
    ` : `
    <header class="recipes-head">
      <div>
        <h1 data-view-heading tabindex="-1">${tr(extra && page.tab===extra.id ? extra.title : 'My recipes')}</h1>
      </div>
      <div class="recipes-actions">
        ${further ? '' : `<a class="btn-sm" data-recipes-site href="https://exevery.app/community?type=install" target="_blank" rel="noopener noreferrer">${tr('Installation recipes')} ↗</a>`}
        ${state.bridge.openRecipeFile ? `<button type="button" class="btn-sm" data-import data-testid="recipes-import">${tr('Open recipe…')}</button>` : ''}
        <button type="button" class="btn-primary" data-new data-testid="recipes-new">${tr('New recipe')}</button>
      </div>
    </header>
    ${plan?.html ?? ''}
    <section class="recipes-list"></section>`;
  if (!online) {
    const create = body.querySelector<HTMLButtonElement>('[data-new]')!;
    create.onclick = () => page.open({ name: 'new' });
    const file = body.querySelector<HTMLButtonElement>('[data-import]');
    if (file) file.onclick = async () => {
      if (file.disabled) return;
      const owner = workspace(state);
      file.disabled = true;
      try {
        const picked = await state.bridge.openRecipeFile!();
        if (!picked.cancelled && file.isConnected && owner === workspace(state))
          await previewRecipeFile(state, root, picked.text);
      } catch {
        if (file.isConnected && owner === workspace(state))
          page.say(trText('This file is not a recipe, or could not be read.'), undefined, 'error');
      } finally { file.disabled = false; }
    };
    body.onpaste = event => {
      if (event.target instanceof Element && event.target.closest('input,textarea,[contenteditable]')) return;
      const text = event.clipboardData?.getData('text/plain');
      if (!text || !importText(text).startsWith('-- Exevery Luau ')) return;
      event.preventDefault();
      void previewRecipeFile(state, root, text);
    };
    access().wireRecipes(state, root, body);
  }
  const list = body.querySelector<HTMLElement>('.recipes-list')!;
  if (extra && page.tab===extra.id) return extra.draw(state,root,list);
  if (page.tab === further?.id) return further.list(page, list);
  mine(page, list);

}

/** A card opens what the recipe does; using it is decided there, not from a name. */
function card(
  page: Page,
  shown: Exclude<Shown, { from: 'tab' }>,
  options: { icon?: string; about: string; badge?: string; note?: string },
) {
  const name = shown.recipe.name || trText('Untitled recipe');
  const b = document.createElement('button');
  b.type = 'button';
  b.className = 'recipe-card';
  b.dataset.recipe = 'own';
  b.innerHTML = `
    ${options.icon ? `<span class="prepared-app-icon" aria-hidden="true"${iconStyleAttr(options.icon)}>${appIconInnerHtml(name, undefined, options.icon)}</span>` : ''}
    <span class="recipe-card-text">
      <strong translate="no">${esc(name)}</strong>
      <span>${tr(options.about)}</span>
      ${options.note ? `<span class="recipe-card-note">${esc(options.note)}</span>` : ''}
    </span>
    ${options.badge ? `${options.badge}` : ''}`;
  b.onclick = () => page.open({ name: 'recipe', shown });
  return b;
}

function libraryRecovery(page: Page, list: HTMLElement) {
  const stores = recipeTab()?.libraries?.() ?? [[trText('Installation recipes'), installationLibrary] as const];
  const failed = trText('This Mac could not keep the recipe. Copy it before you leave.');
  for (const [title, read] of stores) {
    try {
      const store = read();
      if (store.damaged) {
        const note = document.createElement('p');
        note.setAttribute('role','alert');
        note.textContent = title + ' · ' + trText('Some entries cannot be read. Recovery keeps a local backup and restores readable entries.');
        if (store.salvaged) note.append(recipeExtension()?.recovered(store.salvaged) ?? '');
        const recover = confirmButton('Recover recipes', 'Confirm recovery', () => {
          try { store.recover(); }
          catch { return page.say(failed, undefined, 'error'); }
          page.open({name:'list'});
          page.say(trText('Saved.'));
        }, note.textContent);
        recover.dataset.recoverRecipes = '';
        list.append(note, recover);
      }
      const originals = store.originals();
      if (!originals.length) continue;
      const detail = document.createElement('details');
      const summary = document.createElement('summary');
      summary.textContent = title + ' · ' + trText('Local backups. Keep this text private.');
      detail.append(summary);
      detail.ontoggle = () => {
        detail.replaceChildren(summary);
        if (!detail.open) return;
        for (const text of originals) {
          const area = document.createElement('textarea');
          area.setAttribute('aria-label', summary.textContent!);
          area.className = 'installer-path-input';
          area.readOnly = true;
          area.spellcheck = false;
          area.value = text;
          detail.append(area);
        }
      };
      list.append(detail);
    } catch { page.say(failed, undefined, 'error'); }
  }
}

function mine(page: Page, list: HTMLElement) {
  libraryRecovery(page, list);
  if (recipeTab()) {
    const filters = document.createElement('div');
    filters.className = 'community-segments';
    for (const saved of [false, true]) {
      const b = button(saved ? 'Saved copies' : 'All recipes', () => {
        if (!!page.savedOnly === saved) return;
        page.savedOnly = saved;
        page.open({ name: 'list' }, false);
        page.body.querySelector<HTMLButtonElement>('[data-copy-filter][aria-pressed=true]')?.focus();
      });
      b.dataset.copyFilter = saved ? 'saved' : 'all';
      b.setAttribute('aria-pressed', String(saved === !!page.savedOnly));
      filters.append(b);
    }
    list.append(filters);
  }
  const extension = recipeExtension();
  if (extension) {
    extension.library(page, list);
    return;
  }
  const index = installationIndex(page,list);
  const own = ownRecipes();
  const installations = document.createElement('section');
  list.append(installations);
  if (!own.length) {
    installations.innerHTML = `<div class="recipes-empty"><p>${tr('Your own recipes appear here. They stay on this Mac until you share them.')}</p></div>`;
    installations.firstElementChild!.append(button('Write your first recipe', () => page.open({ name: 'new' })));
    return;
  }
  installations.className = 'recipes-grid';
  for (const recipe of own) {
    const broken = readSource(recipe.source, recipe.kind).problems.length > 0;
    const row = document.createElement('div');
    row.className = 'recipe-install-row';
    row.append(
      card(
        page,
        { from: 'mine', recipe },
        {
          about: recipe.kind === 'folder' ? 'Portable folder' : recipe.kind === 'installer' ? 'Installer file' : 'Launcher',
          note: [
            broken ? trText('Not finished') : '',
            recipeTab()?.mark(recipe) ?? '',
            new Date(recipe.updated).toLocaleDateString(getLocale()),
          ]
            .filter(Boolean)
            .join(' · '),
        },
      ),
    );
    index(row, recipe.id, recipe.name, [kindName(recipe.kind),recipe.source].join(' '));
    installations.append(row);
  }
}

const back = (page: Page) => {
  const b = document.createElement('button');
  b.type = 'button';
  b.className = 'prepared-apps-back';
  b.dataset.back = '';
  b.innerHTML = `<span aria-hidden="true">‹</span> <span>${tr('Recipes')}</span>`;
  b.onclick = () => page.open({ name: 'list' });
  return b;
};

// ── Starting a new one ──────────────────────────────────────────────────────

function authorView(page:Page, view:Extract<Page['view'],{name:'new'|'edit'|'author'}>) {
  const {body,state}=page;
  if (view.name==='edit') return editor(page,view.recipe);
  const primary=appParts().find(part=>part.recipeAuthor?.(state)?.primary);
  const panel=primary?.recipeTools?.(state,page.root);
  if (!panel) return startView(page);

  body.className='recipes-body is-author';
  const bar=document.createElement('header');
  bar.className='recipe-author';
  const heading=document.createElement('h1');
  heading.dataset.viewHeading='';
  heading.tabIndex=-1;
  heading.textContent=trText('New recipe');
  bar.append(back(page),heading);
  body.replaceChildren(bar,panel);
  recipeExtension()?.author(page,panel);
  if (panel instanceof HTMLDetailsElement) panel.open=true;
  if (view.name==='author' && view.seed) {
    const seed=view.seed;
    delete view.seed;
    queueMicrotask(()=>panel.dispatchEvent(new CustomEvent('author-source',{detail:seed})));
  }
}

function startView(page: Page) {
  const { state, body } = page;
  const tool = appParts().map(part => part.recipeAuthor?.(state)).find(tool => tool?.primary);
  const begin = (recipe: Recipe) => {
    // Preserve installation-specific metadata and conditional folder rules.
    if (tool && !recipe.sha256 && !recipe.metadata) {
      const source = installationSource(recipe);
      if (source !== undefined) return page.open({name:'author', tool:tool.id,
        seed:{kind:'installation', name:recipe.name, source, example:true}});
    }
    const own = newOwn(recipe);
    page.open({ name: 'edit', recipe: own });
  };
  body.innerHTML = `
    <h1 data-view-heading tabindex="-1">${tr('New recipe')}</h1>
    <div class="recipes-choices is-wide" data-empty></div>`;
  body.prepend(back(page));
  const choice = (name: string, run: () => void, about = '') => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'recipe-choice';
    b.innerHTML = `<strong translate="no">${esc(name)}</strong>${about ? `<span>${tr(about)}</span>` : ''}`;
    b.onclick = run;
    return b;
  };
  const empty = body.querySelector<HTMLElement>('[data-empty]')!;

  const kinds: [Kind, string][] = [
    ['launcher', 'A launcher, or any app you install and then open.'],
    ['folder', 'An app that is just a folder and needs no installer.'],
    ['installer', 'Only the Windows language for an installer.'],
  ];
  for (const [kind, about] of kinds) {
    const b = choice(kindName(kind), () => begin({ name: '', kind, language: 'auto', source: starters[kind] }), about);
    b.dataset.kind = kind;
    empty.append(b);
  }
}

// ── Adding one somebody shared ──────────────────────────────────────────────

/** Keep Finder previews outside the current page and its unsaved draft. */
export function previewRecipeFile(state: AppState, root: HTMLElement, source: string | null, application?: string): Promise<void> {
  const dialog = document.createElement('dialog');
  dialog.className = 'community-library recipe-file-preview';
  dialog.setAttribute('aria-label', trText('Shared recipe'));
  const page = create(state, root);
  const close = button('닫기', () => dialog.close());
  close.autofocus = true;
  page.open = () => dialog.close();
  dialog.append(close, page.body);
  const owner = workspace(state);
  const input = importText(source ?? '');
  const extra = recipeTab()?.importCopy?.(input);
  const file = !recipeTab() && installationFile(input);
  const heading = document.createElement('h1');
  const actions = document.createElement('div');
  actions.className = 'recipes-actions';
  const error = document.createElement('p');
  error.className = 'recipe-error';
  error.setAttribute('role','alert');
  const active = () => dialog.open && owner === workspace(state);
  const saved = () => {
    dialog.close();
    const current = pages.get(state);
    if (current?.view.name === 'list' && current.tab === 'mine') {
      current.recipeKind = extra?.kind ?? 'installation';
      current.savedOnly = false;
      draw(current);
    }
  };
  const failed = () => { error.textContent = trText('Could not save a local copy.'); };
  heading.textContent = extra?.title || (file && file.recipe.name) || trText('Shared recipe');
  page.body.append(heading);
  if (!extra && !file) {
    error.textContent = trText('This file is not a recipe, or could not be read.');
  } else {
    const description = document.createElement('p');
    description.translate = false;
    description.textContent = extra?.description || '';
    if (description.textContent) page.body.append(description);
    const code = document.createElement('details');
    const label = document.createElement('summary');
    label.textContent = trText('Original Luau source');
    const text = document.createElement('textarea');
    text.className = 'installer-path-input';
    text.setAttribute('aria-label',trText('Recipe text'));
    text.dataset.paste = '';
    text.rows = 10;
    text.readOnly = true;
    text.value = input;
    code.append(label,text);
    page.body.append(code);
    const lock = extra?.locked?.(state);
    if (lock) heading.insertAdjacentHTML('beforeend',lock);
    else {
      const local = () => {
        if (!file) return;
        const own = newOwn(file.recipe);
        own.generated = file.generated;
        return saveOwn(own) ? own : undefined;
      };
      const save = button('Add to my recipes', () => {
        if (!active() || extra?.locked?.(state)) return;
        try {
          if (extra) extra.save(state);
          else if (!local()) return failed();
          saved();
        } catch { failed(); }
      }, !extra?.prepare && !file);
      actions.append(save);
      if (extra?.prepare || file) actions.append(button('Use this recipe', async b => {
        const ready = () => active() && !state.customInstallOpen && !state.exePromptModal &&
          !document.querySelector('[data-luau-setup]');
        const retry = trText('Check the recipe and current settings, then preview again.');
        if (!ready()) { error.textContent = retry; return; }
        save.disabled = b.disabled = true;
        try {
          const keep = extra ? await extra.prepare?.(state) : local;
          if (!ready()) { error.textContent = retry; return; }
          if (!keep) { error.textContent = trText('Invalid installation recipe.'); return; }
          const own = keep();
          if (!own) return failed();
          const item = itemOf(own);
          if (application) identifyRecipeApp(state,item,application);
          if (!useRecipe(state, root, codeOf(own), item)) { error.textContent = retry; return; }
          saved();
        } catch { error.textContent = retry; }
        finally { save.disabled = b.disabled = false; }
      }, true));
    }
  }
  page.body.append(error,actions);
  return new Promise(resolve => {
    dialog.onclose = () => { dialog.remove(); resolve(); };
    document.body.append(dialog);
    dialog.showModal();
  });
}

/** The selected installer stays in the window, separate from the community post. */
export function openInstallerRecipe(state:AppState, root:HTMLElement, item:import('./library').Item) {
  const installer = state.exePromptModal;
  const tab = recipeTab();
  if (!tab || !installer || installer.busy) return;
  const page = pages.get(state) ?? create(state,root);
  if (page.body.querySelector('[data-save-failure]:not([hidden]), [data-pending-edit]') ||
      ['edit','custom','author'].includes(page.view.name)) {
    installer.error = trText('Save or discard your changes first.');
    render(root,state);
    return;
  }
  pages.set(state,page);
  page.tab = tab.id;
  page.savedOnly = false;
  state.exePromptModal = undefined;
  page.open({name:'recipe',shown:{from:'tab',item,installer}},false);
  showRecipes(state,root);
}
