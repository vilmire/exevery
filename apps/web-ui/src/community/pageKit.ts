import { confirmOperation } from '../app/operationReview';
import type { AppState } from '../app/state';
import { esc } from '../app/uiKit';
import { trText } from '../i18n';
import type { Item, } from './library';
import type { Own } from './own';
import { tokens, type Kind } from './source';

export type Tab = 'mine' | (string & {});
export type Shown =
  | { from: 'mine'; recipe: Own }
  | { from: 'tab'; item: Item; installer?:NonNullable<AppState['exePromptModal']> };
export type View =
  | { name: 'list' }
  | { name: 'new' }
  | { name: 'author'; tool:string; seed?: {kind:string; source:string; name:string; description?:string; example?:boolean} }
  | { name: 'custom'; style:string; render(page:Page):void }
  | { name: 'recipe'; shown: Shown }
  | { name: 'edit'; recipe: Own };

/** What the views of the Recipes page share. */
export interface Page {
  state: AppState;
  root: HTMLElement;
  body: HTMLElement;
  tab: Tab;
  installationSearch?: boolean;
  recipeKind?: 'installation' | 'app';
  savedOnly?: boolean;
  view: View;
  open(view: View, focus?: boolean): void;
  /** One line above the view, with a way on when there is one. */
  say(text: string, action?: { label: string; run: () => void }, tone?: 'error'): void;
}

export const tr = (text: string) => esc(trText(text));
export const kindName = (kind: Kind) =>
  trText(kind === 'folder' ? 'Portable folder' : kind === 'installer' ? 'Installer file' : 'Launcher');

export function button(label: string, run: (b: HTMLButtonElement) => void, primary = false) {
  const b = document.createElement('button');
  b.type = 'button';
  b.className = primary ? 'btn-primary' : 'btn-sm';
  b.textContent = trText(label);
  b.onclick = () => run(b);
  return b;
}

function ignoreRepeat(event: KeyboardEvent) {
  if (event.repeat && (event.key === 'Enter' || event.key === ' ')) event.preventDefault();
}

export function confirmButton(
  label: string, confirm: string, run: () => void | Promise<void>,
  target = '', current: () => boolean = () => true,
) {
  let pending = false;
  const b = button(label, async () => {
    if (pending) return;
    pending = true;
    try {
      const approved = await confirmOperation(b, trText(label), trText(confirm), target || trText(confirm), current);
      if (approved && b.isConnected && !b.disabled && current()) await run();
    } finally { pending = false; }
  });
  b.setAttribute('aria-haspopup', 'dialog');
  b.addEventListener('keydown', ignoreRepeat);
  return b;
}

export function reviewWarning(source: HTMLButtonElement, title: string, warning: string, current: () => boolean) {
  source.addEventListener('keydown', ignoreRepeat);
  return confirmOperation(source, title, trText('Use anyway'), trText(warning), current, false);
}

export const colours = (source: string) =>
  tokens(source)
    .map((t) => (t.type ? `<span class="code-${t.type}">${esc(t.text)}</span>` : esc(t.text)))
    .join('');

export async function copyText(page: Page, text: string) {
  try {
    await navigator.clipboard.writeText(text);
    page.say(trText('Copied. Paste it into a message, or keep it in a file.'));
  } catch {
    page.say(trText('Could not copy. Save it as a file instead.'), undefined, 'error');
  }
}

export async function saveFile(page: Page, name: string, text: string) {
  try {
    const result = await page.state.bridge.saveRecipeFile?.({ name, text });
    if (result && !result.cancelled) page.say(trText('Saved.'));
  } catch {
    page.say(trText('The file could not be saved.'), undefined, 'error');
  }
}
