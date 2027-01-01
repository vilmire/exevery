import { trText } from '../i18n';
import { DISCOVER_TOPICS, WHATS_NEW, helpTopic } from '../help/topics';
import { isRunningEntry } from './appModel';
import { helpPicture } from './helpArt';
import { helpWords } from './helpPage';
import { helpText } from '../help/text';
import { shelfItems } from './shelfItems';
import { hasPlayed } from './startGuide';
import { setupStep } from './parts';
import { render } from './render';
import type { AppState } from './state';
import { esc } from './uiKit';

/**
 * Two cards on the library page, each shown until it is closed or followed, and never again:
 * what else Exevery can do, after the first game; and what an update brought. Not while anything
 * runs, and only one of the two for one person.
 */
const MORE = 'exevery.ui.more-topics';
const NEWS = 'exevery.ui.whats-new';

function read(key: string): string | null {
  try { return localStorage.getItem(key); } catch { return 'seen'; }
}
function write(key: string, value: string): void {
  try { localStorage.setItem(key, value); } catch { /* private window: not shown there */ }
}

export type DiscoverCard = 'news' | 'more';
/** Which card is due. `known`: this Mac already had apps the first time this is asked. */
export function dueCard(known: boolean, played: boolean): DiscoverCard | undefined {
  const news = read(NEWS);
  // Someone new has no "before" to compare with.
  if (news === null && !known) write(NEWS, WHATS_NEW.id);
  else if (news !== WHATS_NEW.id) return 'news';
  return played && read(MORE) === null ? 'more' : undefined;
}

export function closeCard(card: DiscoverCard): void {
  if (card === 'news') write(NEWS, WHATS_NEW.id);
  // What is new is among the topics: the other card would say it a second time.
  write(MORE, 'seen');
}

export function renderDiscover(state: AppState, root: HTMLElement): HTMLElement | undefined {
  if (state.entries.some(isRunningEntry)) return undefined;
  // One thing at a time: the card of what is to be set up is there first.
  const setup = setupStep();
  setup?.watch(() => render(root, state));
  if (['todo', 'unknown'].includes(setup?.progress() ?? 'none')) return undefined;
  const card = dueCard(state.entries.some((entry) => entry.instance), hasPlayed(shelfItems(state, root)));
  if (!card) return undefined;
  const section = document.createElement('section');
  section.className = `play-tips discover is-${card}`;
  section.dataset.testid = card === 'news' ? 'whats-new' : 'more-topics';
  const words = helpWords();
  section.innerHTML = `
    <div class="start-guide-head"><h2>${card === 'news'
      ? `<button type="button" data-show-news aria-expanded="false" aria-controls="discover-news">${esc(trText('What’s new in Exevery'))}</button>`
      : esc(trText('What else you can do'))}</h2>
      <button type="button" class="btn-sm" data-discover-close>${esc(trText('Got it'))}</button></div>
    ${card === 'news'
      ? `<ul class="discover-news" id="discover-news" hidden>${WHATS_NEW.lines.map(({ text, topic }) => `<li><span>${esc(trText(text))}</span><button type="button" class="btn-text" data-help="${topic}" aria-label="${esc(`${trText('Help')}: ${trText(helpTopic(topic)!.title)}`)}">${esc(trText('Learn more'))}</button></li>`).join('')}</ul>`
      : `<div class="discover-cards">${DISCOVER_TOPICS.map((id) => {
        const topic = helpTopic(id)!;
        return `<button type="button" class="discover-card" data-help="${id}">${helpPicture(topic.picture, 'xbox', words.shortcuts).replaceAll('help-pad', `help-pad-${id}`)}
          <strong>${esc(trText(topic.title))}</strong><span>${helpText(topic.what, words)}</span></button>`;
      }).join('')}</div>`}
    <p${card === 'news' ? ' hidden' : ''}>${esc(trText('All of it is in Help, in the top bar.'))}</p>`;
  const show = section.querySelector('[data-show-news]');
  show?.addEventListener('click', () => {
    const open = show.getAttribute('aria-expanded') !== 'true';
    show.setAttribute('aria-expanded', String(open));
    section.querySelectorAll<HTMLElement>('.discover-news, p').forEach(el => { el.hidden = !open; });
  });
  section.querySelector('[data-discover-close]')!.addEventListener('click', () => {
    closeCard(card);
    render(root, state);
  });
  // Following a card is an answer too. The page itself changes through `[data-help]` (helpLink.ts),
  // which hears the press first.
  section.querySelectorAll<HTMLElement>('[data-help]').forEach((link) => { link.dataset.discover = card; });
  return section;
}
