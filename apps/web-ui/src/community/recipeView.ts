import { installationText } from './installationFile';
import { recipeExtension } from './recipeExtension';
import { appParts } from '../app/parts';
import { runtimeMissing } from '../app/runtimePreparation';
import { paintAfterPress } from '../app/heldPointer';
import { esc } from '../app/uiKit';
import { WINDOWS_LOCALE_OPTIONS } from '../app/state';
import { render } from '../app/render';
import { trText } from '../i18n';
import type { Item, } from './library';
import { localSources, itemOf, newOwn, ownRecipes, removeOwn, saveOwn, savedInstallation, separateCopyName } from './own';
import { button, colours, confirmButton, copyText, kindName, saveFile, tr, type Page, type Shown } from './pageKit';
import { recipeTab } from './tab';
import { portableLocales } from './environment';
import { codeOf, currentSource, fromCode, languages, readSource, type Recipe } from './source';
import { useRecipe } from './use';

export const languageOptions = (current: string) =>
  languages
    .map((l) => {
      const label =
        l === 'auto'
          ? trText('This Mac’s language')
          : (WINDOWS_LOCALE_OPTIONS.find((o) => o.value === portableLocales[l])?.label ?? l);
      return `<option value="${l}"${l === current ? ' selected' : ''}>${esc(label)}</option>`;
    })
    .join('');

export function recipeOf(item: Item): Recipe | undefined {
  return fromCode(item.title, item.code, item.script);
}

/** What a recipe does, what it changes, and everything to do with it. */
export function recipeView(page: Page, shown: Shown) {
  const { state, root, body } = page;
  const item = shown.from === 'tab' ? shown.item : undefined;
  let recipe = item ? recipeOf(item) : shown.from === 'tab' ? undefined : shown.recipe;
  if (recipe) recipe = { ...recipe, source: currentSource(recipe) };
  const name = item?.title ?? (recipe?.name || trText('Untitled recipe'));
  const kind = recipe?.kind ?? 'launcher';
  const read = recipe && readSource(recipe.source, recipe.kind);
  const generated = shown.from === 'mine' && shown.recipe.generated?.rules === shown.recipe.source
    ? shown.recipe.generated : undefined;
  const original = generated?.from;
  const preview = original ?? (item && localSources.get(item)) ?? recipe?.source;
  const author = appParts().map(part => part.recipeAuthor?.(state)).find(tool => tool?.primary);
  const editSource = () => {
    if (!author || !original) return false;
    page.open({name:'author', tool:author.id, seed:{kind:'installation', source:original, name, example:true}});
    return true;
  };
  const about =
    shown.from === 'mine' ? 'On this Mac' : recipeTab()!.about;
  body.innerHTML = `
    <button type="button" class="prepared-apps-back" data-back><span aria-hidden="true">‹</span> <span>${tr(item ? recipeTab()!.label : 'Recipes')}</span></button>
    <header class="recipes-head">
      <div class="recipe-title">
        <div><h1 data-view-heading tabindex="-1" translate="no">${esc(name)}</h1>
        <p>${esc(kindName(kind))} · ${tr(about)}${item ? ` · v${Number(item.revision)}` : ''}</p></div>
      </div>
    </header>
    <div data-notes></div>
    ${
      preview?.trim()
        ? `<details class="recipe-code"${shown.from === 'mine' ? ' open' : ''}><summary>${tr('Rules')} (Luau)</summary><pre translate="no">${colours(preview)}</pre></details>`
        : ''
    }
    <div class="recipes-actions is-secondary" data-more></div>
    <div data-below></div>
    <div class="recipes-actions" data-main></div>`;
  const back = body.querySelector<HTMLButtonElement>('[data-back]')!;
  if (shown.from === 'tab' && shown.installer) {
    back.textContent = '‹ ' + trText('Installer file');
    const file = document.createElement('span');
    file.setAttribute('translate','no');
    file.textContent = shown.installer.inspect.exe_name ?? '';
    body.querySelector('.recipe-title')?.append(file);
  }
  back.onclick = () => {
    if (shown.from === 'tab' && shown.installer && !state.exePromptModal) {
      state.exePromptModal = shown.installer;
      delete shown.installer;
      state.activePage = 'library';
      render(root,state);
    } else page.open({name:'list'});
  };
  const main = body.querySelector<HTMLElement>('[data-main]')!;
  const more = body.querySelector<HTMLElement>('[data-more]')!;
  const notes = body.querySelector<HTMLElement>('[data-notes]')!;
  const below = body.querySelector<HTMLElement>('[data-below]')!;
  const note = (text: string, plain = false) => {
    const p = document.createElement('p');
    p.className = plain ? 'recipe-facts' : 'recipe-note';
    p.textContent = text;
    notes.append(p);
  };

  const paint = paintAfterPress(notes, more, below, main, ...body.querySelectorAll<HTMLElement>('.recipe-code'));
  if (!recipe || !read || read.problems.length)
    note(trText(shown.from === 'mine' ? 'This recipe is not finished yet. Edit it to see what is missing.' : 'This recipe needs a newer version of Exevery.'));
  // ── Use ──
  const ready = () => {
    if (!runtimeMissing(state)) return true;
    page.say(trText('Windows support is not installed yet. The library installs it.'), {
      label: 'Go to the library',
      run: () => {
        state.activePage = 'library';
        render(root, state);
      },
    });
    return false;
  };
  const use = (run: (b: HTMLButtonElement) => void) => {
    const b = button('Use this recipe', (b) => ready() && run(b), true);
    b.dataset.testid = 'recipe-use';
    main.append(b);
    return b;
  };
  const refresh = () => page.say(trText('Check the recipe and current settings, then preview again.'),
    { label: 'My recipes', run: () => { page.tab = 'mine'; page.open({name:'list'}); } }, 'error');
  const unusable = () => page.say(trText('This recipe needs a newer version of Exevery.'), undefined, 'error');
  if (shown.from === 'mine') {
    use(() => {
      let current: Item;
      try { current = itemOf(shown.recipe); }
      catch { return refresh(); }
      if (!useRecipe(state, root, codeOf(shown.recipe), current)) unusable();
    }).disabled = !!read!.problems.length;
  } else {
    recipeTab()!.recipe({ page, shown, recipe, valid: !read?.problems.length, use, unusable, note, more, below, paint });
  }

  if (shown.from === 'tab' && recipeTab()?.allowCopy?.(page, shown) === false) return;

  // ── Keep, copy, share ──
  if (shown.from === 'mine') {
    more.append(button('Edit', () => editSource() || page.open({ name: 'edit', recipe: shown.recipe })));
    recipeExtension()?.details(page,below,shown.recipe.id);
  } else if (recipe) {
    const create = async (source: HTMLButtonElement, separate: boolean) => {
      if (!source.isConnected || source.disabled) return;
      if (shown.from === 'tab') {
        const tab = recipeTab();
        if (tab?.allowCopy?.(page, shown) === false) return;
        const snapshot = recipe;
        if (tab?.beforeCopy && !await tab.beforeCopy(page, shown, source)) return;
        if (!source.isConnected || recipe !== snapshot || recipeTab() !== tab || tab?.allowCopy?.(page, shown) === false) return;
      }
      if (editSource()) return;
      const rows = item ? ownRecipes() : [];
      const existing = item && savedInstallation(recipe!, rows);
      if (existing && !separate) return page.open({ name: 'edit', recipe: existing });
      const own = newOwn({ ...recipe!, name: separate ? separateCopyName(name, rows) : name, metadata: item?.metadata });
      if (item) own.savedCopy = true;
      if (!saveOwn(own)) return page.say(trText('This Mac could not keep the recipe. Copy it before you leave.'), undefined, 'error');
      page.open({ name: 'edit', recipe: own });
    };
    if (item && savedInstallation(recipe)) {
      more.append(
        button('Open saved copy', () => {
          const current = savedInstallation(recipe!);
          if (!current) return refresh();
          page.open({ name: 'edit', recipe: current });
        }),
        button('Save as a separate copy', source => void create(source, true)),
      );
    } else {
      more.append(button('Make my own copy', source => void create(source, false)));
    }
  }
  if (recipe) {
    const exportText = () => (original && (recipeTab()?.installationText?.(name, original) ??
      '-- Exevery Luau installation ' + JSON.stringify({name,description:''}) + '\n' + original))
      || installationText({ ...recipe!, name, source:preview! });
    more.append(button('Copy as text', () => void copyText(page, exportText())));
    if (state.bridge.saveRecipeFile)
      more.append(button('Save as a file…', () => void saveFile(page, name, exportText())));
  }
  if (shown.from === 'mine')
    more.append(
      confirmButton('Delete', 'Confirm deletion', () => {
        if (!removeOwn(shown.recipe.id, shown.recipe)) return refresh();
        page.open({ name: 'list' });
        const left = recipeTab()?.deleted(shown.recipe);
        if (left) page.say(left);
      }, name),
    );
}
