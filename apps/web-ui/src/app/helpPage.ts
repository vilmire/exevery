import { type HelpWords, helpText, isChord } from '../help/text';
import { helpFamily, helpShortcuts } from '../help/shortcuts';
import { appParts } from './parts';
import { controlLabel, chordLabel } from './padControls';
import { applyDomLocalization, getLocale, trText } from '../i18n';
import { HELP_GROUPS, HELP_TOPICS, type HelpTopic, helpTopic } from '../help/topics';
import { helpPicture } from './helpArt';
import { goToPlace, placeNeedsApp } from './helpPlaces';
import { render } from './render';
import type { AppState } from './state';
import { esc } from './uiKit';

/** The Help page: topics from help/topics.ts, with the shortcuts and button names of this Mac. */
export function openHelp(state: AppState, root: HTMLElement, topic?: string): void {
  if (state.ownScreen) appParts().forEach((part) => part.leave?.(state, root));
  document.querySelectorAll<HTMLDialogElement>('dialog[open]').forEach((dialog) => dialog.close());
  state.activePage = 'help';
  state.liveLogDrawerOpen = false;
  state.help = { topic: helpTopic(topic)?.id, query: '' };
  render(root, state);
}

/** What the page says about this Mac; `plain` for searching. */
export function helpWords(plain = false): HelpWords {
  const family = helpFamily();
  const { now, usual } = helpShortcuts();
  return {
    shortcuts: now() ?? usual,
    chord: (value) => chordLabel(value, family),
    control: (control) => controlLabel(control, family),
    name: (text) => plain ? text : `<b>${text}</b>`,
    key: (text) => plain ? text : `<kbd translate="no">${text}</kbd>`,
    text: plain ? (text) => text : esc,
  };
}
const fold = (text: string): string => text.normalize('NFKD').replace(/[\u0300-\u036f]/g, '').normalize('NFC').toLocaleLowerCase();

/** Topics with every word that was typed, in the reader's language or in English; titles first. */
export function searchHelp(query: string, words = helpWords(true)): HelpTopic[] {
  const wanted = fold(query).split(/\s+/).filter(Boolean);
  if (!wanted.length) return [...HELP_TOPICS];
  const both = (text: string): string => fold(`${helpText(text, words)} ${helpText(text, { ...words, locale: 'en' })}`);
  const rank = (topic: HelpTopic): number => {
    const title = both(topic.title);
    if (wanted.every((word) => title.includes(word))) return 0;
    const all = `${title} ${[topic.what, ...(topic.steps ?? []), ...(topic.points ?? []), ...(topic.notes ?? [])].map(both).join(' ')}`;
    return wanted.every((word) => all.includes(word)) ? 1 : 2;
  };
  return HELP_TOPICS.map((topic) => ({ topic, rank: rank(topic) })).filter((hit) => hit.rank < 2)
    .sort((a, b) => a.rank - b.rank).map((hit) => hit.topic);
}

function listHtml(query: string, current: string | undefined): string {
  const row = (topic: HelpTopic): string =>
    `<button type="button" class="help-row" data-topic="${topic.id}"${topic.id === current ? ' aria-current="page"' : ''}>${esc(trText(topic.title))}</button>`;
  if (query.trim()) {
    const hits = searchHelp(query);
    return hits.map(row).join('') || `<p class="help-none" role="status">${esc(trText('No topic matches.'))}</p>`;
  }
  return HELP_GROUPS.map((group) => `<h2>${esc(trText(group.title))}</h2>${group.topics.map(row).join('')}`).join('');
}

function topicHtml(state: AppState, topic: HelpTopic): string {
  const words = helpWords();
  const line = (text: string): string => helpText(text, words);
  const list = (tag: string, items: readonly string[] | undefined): string =>
    items ? `<${tag} class="help-steps">${items.map((item) => `<li>${line(item)}</li>`).join('')}</${tag}>` : '';
  const shortcuts = topic.shortcuts?.map((id) => {
    const value = words.shortcuts[id];
    return `<div class="storage-line web-link-line"><div class="storage-line-label">${esc(trText(helpShortcuts().names[id]))}</div>
      <div class="storage-line-value"><kbd class="shortcut-key" translate="no">${esc(!value ? trText('Off') : isChord(id) ? words.chord(value) : value)}</kbd></div></div>`;
  }).join('');
  const needsApp = placeNeedsApp(state, topic.go.place);
  return `
    <button type="button" class="btn-text help-back" data-topic="">‹ ${esc(trText('All topics'))}</button>
    <h2 class="help-title" tabindex="-1">${line(topic.title)}</h2>
    <p class="help-what">${line(topic.what)}</p>
    ${helpPicture(topic.picture, helpFamily(), words.shortcuts)}
    ${list('ol', topic.steps)}${list('ul', topic.points)}
    ${shortcuts ? `<div class="storage-split help-shortcuts">${shortcuts}</div>` : ''}
    ${(topic.notes ?? []).map((note) => `<p class="help-note">${line(note)}</p>`).join('')}
    ${needsApp ? `<p class="help-note">${line('Add an app first. These settings belong to an app.')}</p>` : ''}
    <div class="help-go"><button type="button" class="btn-primary" data-help-go="${needsApp ? 'launchers' : topic.go.place}">${esc(trText(needsApp ? 'Choose a launcher' : topic.go.label))}</button></div>
    ${topic.also ? `<nav class="help-also" aria-label="${esc(trText('See also'))}"><h3>${esc(trText('See also'))}</h3>
      ${topic.also.map((id) => `<button type="button" class="btn-sm" data-topic="${id}">${esc(trText(helpTopic(id)!.title))}</button>`).join('')}</nav>` : ''}`;
}

export function renderHelpPage(state: AppState, root: HTMLElement): HTMLElement {
  const help = state.help ??= { query: '' };
  const page = document.createElement('div');
  page.className = 'detail-pane help-page';
  page.dataset.testid = 'help-page';
  page.innerHTML = `
    <div class="page-header">
      <div class="page-title" data-view-heading role="heading" aria-level="1" tabindex="-1">${esc(trText('Help'))}</div>
      <input type="search" class="library-search-input" data-testid="help-search" aria-label="${esc(trText('Search help'))}" placeholder="${esc(trText('Search help'))}" value="${esc(help.query)}" autocomplete="off" spellcheck="false">
    </div>
    <div class="help-layout">
      <nav class="help-list" aria-label="${esc(trText('All topics'))}"></nav>
      <article class="help-topic" data-testid="help-topic"></article>
    </div>`;
  const list = page.querySelector<HTMLElement>('.help-list')!;
  const article = page.querySelector<HTMLElement>('.help-topic')!;
  // Without a choice a wide window shows the first topic, a narrow one the list.
  const paintList = (): void => { list.innerHTML = listHtml(help.query, help.topic ?? HELP_TOPICS[0].id); };
  const paintTopic = (): void => {
    page.classList.toggle('has-topic', Boolean(help.topic));
    article.innerHTML = topicHtml(state, helpTopic(help.topic) ?? HELP_TOPICS[0]);
    applyDomLocalization(article, getLocale());
  };
  paintList();
  paintTopic();
  page.querySelector<HTMLInputElement>('input')!.addEventListener('input', (event) => {
    help.query = (event.target as HTMLInputElement).value;
    // In a narrow window the topic is in front of the list.
    if (help.query) page.classList.remove('has-topic');
    paintList();
  });
  page.addEventListener('click', (event) => {
    const button = (event.target as HTMLElement).closest<HTMLElement>('[data-topic],[data-help-go]');
    if (!button) return;
    if (button.dataset.helpGo) return goToPlace(state, root, button.dataset.helpGo as HelpTopic['go']['place'], button);
    help.topic = button.dataset.topic || undefined;
    paintList();
    paintTopic();
    article.scrollTop = 0;
    (help.topic ? article.querySelector<HTMLElement>('.help-title') : page.querySelector<HTMLElement>('[data-view-heading]'))?.focus();
  });
  // They can have been changed since, and another controller connected.
  const kept = (): string => JSON.stringify([helpShortcuts().now(), helpFamily()]);
  const before = kept();
  void helpShortcuts().read().then(() => { if (page.isConnected && kept() !== before) paintTopic(); });
  return page;
}
