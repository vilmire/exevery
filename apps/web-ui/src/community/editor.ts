import { installationText } from './installationFile';
import { ruleDialog } from './ruleDialog';
import { appParts } from '../app/parts';
import { esc } from '../app/uiKit';
import { trText } from '../i18n';
import guide from './authoring.md?raw';
import { newOwn, saveOwn, staleRecipe, type Own } from './own';
import { button, confirmButton, colours, copyText, kindName, saveFile, tr, type Page } from './pageKit';
import { languageOptions } from './recipeView';
import {
      readSource,
      currentSource,
  reference,
  sourceLimit,
    valuesOf,
  withValues,
  type Kind,
  type Recipe,
  type Language,
} from './source';

type Field =
  | { name: string; label: string; hint?: string; files: 'many' | 'one' }
  | { name: string; label: string; hint?: string; options: [string, string][] }
  | { name: string; label: string; hint?: string; text: true }
  | { name: string; label: string; hint?: string; on: string };
const windowsLanguage: Field = {
  name: 'language',
  label: 'Windows language',
  options: [
    ['', 'This Mac’s language'],
    ['en', 'English'],
    ['ja', '日本語'],
    ['ko', '한국어'],
    ['zh-tw', '繁體中文'],
  ],
};
const shortcut: Field = { name: 'shortcut', label: 'Suggest an app icon on the Mac', on: 'true' };
/** The usual things come first; the rest is behind "More settings". */
const fields: Record<Kind, { usual: Field[]; more: Field[] }> = {
  launcher: {
    usual: [
      { name: 'client', label: 'Launcher program', hint: 'The program that opens after setup, like Launcher.exe.', files: 'many' },
      { name: 'game', label: 'Games to offer', hint: 'Leave empty to offer every game found. Separate names with commas.', files: 'many' },
      windowsLanguage,
      {
        name: 'format',
        label: 'Installer files',
        options: [
          ['', 'EXE'],
          ['msi', 'MSI'],
          ['both', 'EXE, MSI'],
        ],
      },
    ],
    more: [
      {
        name: 'graphics',
        label: 'Graphics',
        options: [
          ['', 'No suggestion'],
          ['auto', 'Automatic'],
          ['dxmt', 'DXMT'],
          ['wined3d', 'WineD3D'],
        ],
      },
      {
        name: 'resolution',
        label: 'Display resolution',
        options: [
          ['', 'No suggestion'],
          ['native', 'Native resolution'],
          ...['75%', '67%', '50%', '1280x720', '1600x900', '1920x1080', '2560x1440'].map((r) => [r, r.replace('x', ' × ')] as [string, string]),
        ],
      },
      {
        name: 'entry',
        label: 'After setup',
        options: [
          ['', 'Sign in and install a game in the launcher.'],
          ['web', 'Start the game on the publisher website after signing in.'],
          ['play', 'Finish updating, then press Play in the launcher.'],
          ['service', 'Wait for the library service and sign in before playing.'],
          ['channel', 'Check the product and region before installing the game.'],
        ],
      },
      { name: 'folder', label: 'Folder name', hint: 'Match the launcher only inside a folder with this exact name.', text: true },
      { name: 'component', label: 'Offer Microsoft .NET Framework', on: 'dotnet' },
      shortcut,
    ],
  },
  folder: {
    usual: [{ name: 'prefer', label: 'Program to open', hint: 'The program in the folder, like Game.exe.', files: 'one' }],
    more: [shortcut],
  },
  installer: { usual: [{ name: 'component', label: 'Offer Microsoft .NET Framework', on: 'dotnet' }], more: [] },
};

const id = (name: string) => 'recipe-' + name;
function fieldHtml(f: Field) {
  const hint = f.hint ? `<span class="recipe-hint" id="${id(f.name)}-hint">${tr(f.hint)}</span>` : '';
  const describedBy = f.hint ? ` aria-describedby="${id(f.name)}-hint"` : '';
  if ('on' in f)
    return `<label class="recipe-check"><input type="checkbox" role="switch" id="${id(f.name)}" data-field="${f.name}"> ${tr(f.label)}</label>`;
  const control =
    'options' in f
      ? `<select class="installer-path-input" id="${id(f.name)}" data-field="${f.name}"${describedBy}>${f.options
          .map(([v, l]) => `<option value="${v}">${tr(l)}</option>`)
          .join('')}</select>`
      : `<input class="installer-path-input" id="${id(f.name)}" data-field="${f.name}"${describedBy} autocomplete="off" spellcheck="false" translate="no">`;
  return `<div class="recipe-field"><label for="${id(f.name)}">${tr(f.label)}</label>${control}${hint}</div>`;
}

/** "launcher, Game.EXE" as the file names a recipe holds. */
const fileNames = (text: string) =>
  [
    ...new Set(
      text
        .split(',')
        .map((n) => n.trim().replace(/["']/g, ''))
        .filter(Boolean)
        .map((n) => (/\.exe$/i.test(n) ? n : n + '.exe')),
    ),
  ];

// Preserve the language fallback when moving an installer into a script.
export function installationSource(recipe: Recipe) {
  const generated = (recipe as Own).generated;
  if (generated?.rules === recipe.source && typeof generated.from === 'string') return generated.from;
  const { kind, language, source } = recipe;
  const read = readSource(source, kind);
  if (read.problems.length || (kind === 'folder' && read.statements.some(row => row.condition))) return;
  const prefix = kind === 'launcher' ? '' : 'install.kind("' + kind + '")\n';
  const base = language !== 'auto' && !valuesOf(read.statements, 'language').length ? 'language("' + language + '")\n' : '';
  const rules = kind === 'installer' && read.statements.some(row => row.condition)
    ? read.plain.replace(/^if installer\(("(?:exe|msi)")\) then (.*) end$/gm, 'on.installer_selected($1, function() $2 end)')
    : currentSource(recipe);
  return prefix + base + rules;
}

export function editor(page: Page, own: Own) {
  const { state, body } = page;
  const source = currentSource(own);
  if (source !== own.source) own = { ...own, source };
  const kind = own.kind;
  const { usual, more } = fields[kind];
  body.innerHTML = `
    <button type="button" class="prepared-apps-back" data-back><span aria-hidden="true">‹</span> <span>${tr('Recipes')}</span></button>
    <header class="recipes-head">
      <div><h1 data-view-heading tabindex="-1">${tr('Edit recipe')}</h1>
      <p>${esc(kindName(kind))} · <span data-kept>${tr('Changes are saved on this Mac.')}</span></p></div>
      <div class="recipes-actions" data-main></div>
    </header>
    <div class="recipe-editor">
      <input class="installer-path-input" id="recipe-name" aria-label="${tr('Name')}" placeholder="${tr('Name')}" maxlength="70" autocomplete="off" translate="no">
      <section class="recipe-form" aria-label="${tr('Settings')}">
        ${
          kind === 'launcher'
            ? ''
            : `<div class="recipe-field"><label for="recipe-base">${tr('Windows language')}</label>
                <select class="installer-path-input" id="recipe-base">${languageOptions(own.language)}</select></div>`
        }
        ${usual.map(fieldHtml).join('')}
        ${more.length ? `<details class="recipe-more"><summary>${tr('More settings')}</summary>${more.map(fieldHtml).join('')}</details>` : ''}
        ${
          kind === 'installer'
            ? `<details class="recipe-more"><summary>${tr('More settings')}</summary><div class="recipe-field"><label for="recipe-hash">${tr('Checksum of the installer (SHA-256)')}</label>
                <input class="installer-path-input" id="recipe-hash" maxlength="64" autocomplete="off" spellcheck="false" translate="no" aria-describedby="recipe-hash-hint">
                <span class="recipe-hint" id="recipe-hash-hint">${tr('Optional. Exevery then says when somebody picks a different file.')}</span></div></details>`
            : ''
        }
      </section>
      <section class="recipe-source" aria-label="${tr('Rules')}">
        <div class="recipe-source-head"><label for="recipe-source">${tr('Rules')} (Luau)</label></div>
        <div class="code-editor"><pre aria-hidden="true" translate="no"></pre>
          <textarea id="recipe-source" data-testid="recipe-source" maxlength="${sourceLimit}" wrap="off" spellcheck="false" autocapitalize="off" autocomplete="off" translate="no" aria-describedby="recipe-problems"></textarea></div>
        <div id="recipe-problems" class="recipe-problems" role="status"></div>
        <details class="recipe-more"><summary>${tr('All functions')}</summary><ul class="recipe-reference">${reference
          .filter((r) => r.kinds.includes(kind))
          .map(
            (r, i) => `<li><div><code translate="no">${colours(r.example)}</code><span id="recipe-fn-${i}">${tr(r.about)}</span></div>
              <button type="button" class="btn-sm" data-insert="${esc(r.example)}" aria-describedby="recipe-fn-${i}">${tr('Insert')}</button></li>`,
          )
          .join('')}</ul></details>
      </section>
    </div>
    <section class="recipe-share"><h2>${tr('Share')}</h2>
      <p>${tr('Send it to somebody as text or a file.')}</p>
      <div class="recipes-actions" data-share></div></section>`;

  const q = <T extends HTMLElement>(s: string) => body.querySelector<T>(s)!;
  const text = q<HTMLTextAreaElement>('#recipe-source');
  const helper = ruleDialog(q('.recipe-editor'), text, kindName(kind));
  helper.content.append(q('.recipe-form'));
  q('.recipe-source-head').append(helper.add);
  const pre = q('.code-editor pre');
  const problems = q('#recipe-problems');
  const name = q<HTMLInputElement>('#recipe-name');
  const kept = q('[data-kept]');
  name.value = own.name;
  text.value = own.source;
  const scriptTool=appParts().map(part=>part.recipeAuthor?.(state)).find(tool=>tool?.id==='luau');
  if (scriptTool) q('[data-share]').append(button(scriptTool.label+' ↗',()=>{
    if (!fallback.hidden) return page.say(trText('Save or discard your changes first.'),undefined,'error');
    const source=installationSource(own);
    if (source===undefined) return page.say(trText('This function belongs to another kind of recipe.'),undefined,'error');
    page.open({name:'author',tool:scriptTool.id,seed:{kind:'installation',name:own.name,source}});
  }));

  const goTo = (line: number) => {
    const lines = text.value.split('\n');
    const start = lines.slice(0, line - 1).reduce((n, l) => n + l.length + 1, 0);
    text.focus();
    text.setSelectionRange(start, start + (lines[line - 1]?.length ?? 0));
  };
  const failed = trText('This Mac could not keep the recipe. Copy it before you leave.');
  const changed = trText('This recipe changed or was deleted. Your edits are still here.');
  const fallback = document.createElement('div');
  fallback.dataset.saveFailure = '';
  kept.setAttribute('aria-live', 'polite');
  const separate = button('Save as a separate copy', () => {
    const copy = newOwn(own);
    if (!saveOwn(copy)) return page.say(failed, undefined, 'error');
    page.tab = 'mine';
    page.open({ name: 'recipe', shown: { from: 'mine', recipe: copy } });
    page.say(trText('Saved.'));
  });
  separate.dataset.saveSeparate = '';
  const discard = confirmButton('Discard draft', 'Confirm deletion', () => {
    page.tab = 'mine';
    page.open({ name: 'list' });
  });
  fallback.append(separate, discard);
  fallback.hidden = !staleRecipe(own);
  if (!fallback.hidden) kept.textContent = changed;

  const keep = () => {
    const saved = saveOwn(own);
    kept.textContent = saved ? trText('Changes are saved on this Mac.') : staleRecipe(own) ? changed : failed;
    fallback.hidden = saved;
    return saved;
  };
  /** Draws colours, line problems and the form from the rules. */
  const show = () => {
    const read = readSource(own.source, kind);
    const wrong = new Set(read.problems.map((p) => p.line));
    pre.innerHTML = own.source
      .split('\n')
      .map((l, i) => `<div${wrong.has(i + 1) ? ' class="is-wrong"' : ''}>${colours(l) || ' '}</div>`)
      .join('');
    problems.replaceChildren(
      ...read.problems.map((p) => {
        const row = document.createElement(p.line ? 'button' : 'p');
        row.className = 'recipe-problem';
        // "Use one of these:" leads up to the values; otherwise the name comes first.
        const says = trText(p.text);
        const leads = /[:：]$/.test(says);
        row.textContent = [
          p.line ? trText('Line') + ' ' + p.line : '',
          leads ? `${says} ${p.detail ?? ''}` : p.detail,
          leads ? '' : says,
        ]
          .filter(Boolean)
          .join(' · ');
        if (row instanceof HTMLButtonElement) {
          row.type = 'button';
          row.onclick = () => goTo(p.line);
        }
        return row;
      }),
    );
    text.setAttribute('aria-invalid', String(!!read.problems.length));
    for (const control of body.querySelectorAll<HTMLInputElement | HTMLSelectElement>('[data-field]')) {
      if (control === document.activeElement) continue;
      const values = valuesOf(read.statements, control.dataset.field!);
      if (control instanceof HTMLInputElement && control.type === 'checkbox')
        control.checked = values.some((v) => v === 'true' || v === 'dotnet');
      // The default is an empty choice, also when the rules spell it out.
      else if (control instanceof HTMLSelectElement) {
        control.value = values.at(-1) ?? '';
        if (control.selectedIndex < 0) control.selectedIndex = 0;
      } else control.value = values.join(', ');
    }
  };
  const base = body.querySelector<HTMLSelectElement>('#recipe-base');
  // Keep legacy header defaults while editing unrelated rules.
  let fallbackLanguage=base && !valuesOf(readSource(own.source,kind).statements,'language').length ? own.language : 'auto';
  const change = (source: string) => {
    own.source = source;
    if (base) {
      own.language = (valuesOf(readSource(source,kind).statements,'language').at(-1) ?? fallbackLanguage) as Language;
      base.value = own.language;
    }
    if (text.value !== source) text.value = source;
    keep();
    show();
  };
  text.oninput = () => change(text.value);
  text.onscroll = () => (pre.style.transform = `translate(${-text.scrollLeft}px, ${-text.scrollTop}px)`);
  name.oninput = () => {
    own.name = name.value.trim();
    keep();
  };
  if (base) {
    // Older copies may keep the fallback language only in their header.
    const language=valuesOf(readSource(text.value,kind).statements,'language').at(-1);
    if (language) base.value=language;
    const fallbackSource=(value:string)=>{
      const rest=withValues(own.source,'language',[]);
      return value==='auto' ? rest : 'language("'+value+'")\n'+rest;
    };
    base.onchange = () => {
      fallbackLanguage='auto';
      change(fallbackSource(base.value));
    };
  }
  const hash = body.querySelector<HTMLInputElement>('#recipe-hash');
  if (hash) {
    hash.value = own.sha256 ?? '';
    hash.onchange = () => {
      const value = hash.value.trim().toLowerCase();
      const ok = !value || /^[a-f0-9]{64}$/.test(value);
      hash.setCustomValidity(ok ? '' : trText('A SHA-256 checksum has 64 letters and digits.'));
      if (!ok) return void hash.reportValidity();
      own.sha256 = value || undefined;
      keep();
    };
  }
  for (const f of [...usual, ...more]) {
    const control = q<HTMLInputElement | HTMLSelectElement>('#' + id(f.name));
    control.onchange = () => {
      const value = control.value.trim();
      const values =
        'on' in f
          ? (control as HTMLInputElement).checked
            ? [f.on]
            : []
          : 'files' in f
            ? f.files === 'many'
              ? fileNames(value)
              : fileNames(value).slice(0, 1)
            : value
              ? [value.replace(/["']/g, '')]
              : [];
      if ('files' in f) control.value = values.join(', ');
      change(withValues(own.source, f.name, values));
    };
  }
  for (const b of body.querySelectorAll<HTMLButtonElement>('[data-insert]'))
    b.onclick = () => {
      // On a line of its own, after the one with the cursor.
      const lines = text.value.split('\n');
      const at = text.value.slice(0, text.selectionStart).split('\n').length;
      const here = lines[at - 1].trim() ? at : at - 1;
      lines.splice(here, lines[at - 1].trim() ? 0 : 1, b.dataset.insert!);
      change(lines.join('\n'));
      goTo(here + 1);
    };

  // ── Done and share ──
  const leave = () => {
    if (!fallback.hidden) return separate.focus();
    page.tab = 'mine';
    page.open({ name: 'list' });
  };
  q<HTMLButtonElement>('[data-back]').onclick = leave;
  const done = button(
    'Finish editing',
    () => {
      if (!keep()) return;
      page.tab = 'mine';
      page.open({ name: 'recipe', shown: { from: 'mine', recipe: own } });
    },
    true,
  );
  done.dataset.testid = 'recipe-done';
  q('[data-main]').append(done, fallback);
  const share = q('[data-share]');
  share.append(button('Copy as text', () => void copyText(page, installationText(own))));
  if (state.bridge.saveRecipeFile) share.append(button('Save as a file…', () => void saveFile(page, own.name, installationText(own))));
  share.prepend(
    button('Copy a prompt for an AI assistant', () => {
      const wrong = readSource(own.source, kind).problems;
      const report = wrong.length
        ? `\nThe editor marked these lines:\n${wrong.map((p) => `line ${p.line}: ${p.text} ${p.detail ?? ''}`).join('\n')}\n`
        : '';
      void copyText(page, `${guide}\n\nMy recipe so far:\n\n${installationText(own)}${report}`);
    }),
  );
  show();
}
