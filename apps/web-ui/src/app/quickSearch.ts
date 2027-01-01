import { actionGlyph } from './iconsHtml';
import { trText } from '../i18n';
import { closeNoticePanel } from './notifications';

export const SEARCH_ICON = '<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><circle cx="10" cy="10" r="7"/><path d="m15.5 15.5 5 5"/></svg>';

export interface Destination {
  name: string;
  detail?: string;
  keywords?: string;
  group?: 'apps' | 'pages';
  onlyWhenSearching?: boolean;
  /** Direct subject names rank ahead of aliases from a shared environment. */
  subject?: string;
  /** Match these words without treating them as app names. */
  terms?: string;
  open(query: string): void;
}

export function matchesDestination(row: Pick<Destination, 'name' | 'detail' | 'keywords'>, query: string): boolean {
  const haystack = [row.name, row.detail, row.keywords].join(' ').normalize().toLowerCase();
  return query.normalize().toLowerCase().trim().split(/\s+/).every(word => haystack.includes(word));
}

/** The search and compact task list only navigate. Neither starts a program. */
export function showDestinations(rows: Destination[], trigger: HTMLElement, title = trText('Search apps and settings')): HTMLDialogElement | undefined {
  if (document.querySelector('dialog[open], [aria-modal="true"]')) return;
  closeNoticePanel();
  const dialog = document.createElement('dialog');
  dialog.className = 'quick-search';
  dialog.dataset.testid = 'quick-search';
  dialog.setAttribute('aria-label', title);
  dialog.setAttribute('aria-modal', 'true');
  const head = document.createElement('div');
  head.innerHTML = SEARCH_ICON;
  const search = document.createElement('input');
  search.type = 'search';
  search.placeholder = title;
  search.setAttribute('aria-label', title);
  search.autofocus = true;
  const close = document.createElement('button');
  close.type = 'button';
  close.className = 'action-icon panel-close';
  close.innerHTML = actionGlyph('close', trText('닫기'));
  close.setAttribute('aria-label', trText('닫기'));
  const dismiss = () => {
    dialog.close();
    dialog.remove();
    if (trigger.isConnected) trigger.focus();
    else if (trigger.dataset.testid) document.querySelector<HTMLElement>(`[data-testid="${CSS.escape(trigger.dataset.testid)}"]`)?.focus();
  };
  close.addEventListener('click', dismiss);
  head.append(search, close);
  const list = document.createElement('section');
  dialog.append(head, list);
  const filter = () => {
    list.replaceChildren();
    // A direct setting or app name takes precedence over a mention in a description.
    const query = search.value.trim();
    const named: Destination[] = [];
    const scoped: Destination[] = [];
    const direct: Destination[] = [];
    const words = ' ' + query.normalize().toLowerCase().replace(/\s+/g, ' ') + ' ';
    const tokens = words.trim().split(' ');
    const related: Destination[] = [];
    for (const row of rows) {
      if (!query && row.onlyWhenSearching) continue;
      if (!query) { named.push(row); continue; }
      // Typing just an app name should not list every setting in its environment.
      if (row.subject && !tokens.some(word => matchesDestination({ name: row.name, keywords: row.terms }, word))) continue;
      if (matchesDestination({ name: row.name }, query)) named.push(row);
      else if (matchesDestination({ name: row.name, detail: row.subject, keywords: row.terms }, query)) {
        // A launcher and its programs often share the first word of their names.
        if (row.subject && words.includes(' ' + row.subject.normalize().toLowerCase() + ' ')) scoped.push(row);
        else direct.push(row);
      }
      else if (matchesDestination({ ...row, keywords: [row.terms, row.keywords].join(' ') }, query)) related.push(row);
    }
    const overview = !query && named.some(row => row.group === 'pages');
    const results = overview ? [
      ...named.filter(row => row.group === 'pages'),
      ...named.filter(row => row.group === 'apps').slice(0, 5),
      ...named.filter(row => !row.group).slice(0, 6),
    ] : [...named, ...scoped, ...direct, ...related];
    let group: Destination['group'];
    for (const row of results) {
      if (overview && group !== row.group && row.group !== 'pages') {
        const label = document.createElement('strong');
        label.textContent = trText(row.group === 'apps' ? 'Library' : 'Settings');
        list.append(label);
      }
      group = row.group;
      const button = document.createElement('button');
      button.type = 'button';
      const name = document.createElement('span');
      name.textContent = row.name;
      button.append(name);
      if (row.detail) {
        const detail = document.createElement('small');
        detail.textContent = row.detail;
        button.append(detail);
      }
      button.addEventListener('click', () => { dismiss(); row.open(search.value); });
      list.append(button);
    }
    if (!list.childElementCount) list.textContent = trText('No search results');
    list.scrollTop = 0;
  };
  filter();
  search.addEventListener('input', filter);
  dialog.addEventListener('keydown', event => {
    if (event.isComposing) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      dismiss();
    } else if (event.key === 'Enter' && event.target === search) {
      event.preventDefault();
      list.querySelector('button')?.click();
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      const items = [search, ...list.querySelectorAll('button')];
      const index = items.findIndex(item => item === document.activeElement);
      items[(Math.max(index, 0) + (event.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length].focus();
    }
  });
  dialog.addEventListener('click', event => { if (event.target === dialog) dismiss(); });
  dialog.addEventListener('close', () => dialog.remove(), { once: true });
  document.body.append(dialog);
  dialog.showModal();
  search.focus();
  return dialog;
}
