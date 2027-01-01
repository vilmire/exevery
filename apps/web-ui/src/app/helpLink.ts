import { trText } from '../i18n';
import { helpTopic } from '../help/topics';
import { esc } from './uiKit';

/** A small "?" beside something hard to understand: opens its topic on the Help page. */
export function helpLink(topic: string): string {
  const name = `${trText('Help')}: ${trText(helpTopic(topic)!.title)}`;
  return `<a href="#help" class="help-link" data-help="${esc(topic)}" aria-label="${esc(name)}" title="${esc(name)}"></a>`;
}

/** Heard here once for every `[data-help]`, wherever it is drawn. */
export function installHelpLinks(open: (topic: string, link: HTMLElement) => void): void {
  document.addEventListener('click', (event) => {
    const link = (event.target as Element | null)?.closest?.<HTMLElement>('[data-help]');
    if (!link) return;
    event.preventDefault();
    event.stopPropagation();
    open(link.dataset.help!, link);
  }, { capture: true });
}
