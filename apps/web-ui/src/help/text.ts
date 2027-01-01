import type { ControllerControl, ControllerFamily } from '../bridge/types';
import { type CanonicalLocale, getLocale, t, trText } from '../i18n';
import { helpShortcuts } from './shortcuts';
import { OFF_LINE } from './topics';

export interface HelpWords {
  shortcuts: Record<string, string>;
  /** A chord in the names on the controller. */
  chord(value: string): string;
  control(control: ControllerControl): string;
  /** Marks a name on screen, and a key or button; both get text that may go into the output as it is. */
  name(text: string): string;
  key(text: string): string;
  /** Makes ordinary text safe for the output. */
  text(text: string): string;
  locale?: CanonicalLocale;
}
export type { ControllerFamily };

const NAME = /\[\[(.+?)\]\]/g;
export const isChord = (shortcut: string): boolean => helpShortcuts().chords.includes(shortcut);

/** A name on screen, from the catalog (`nav.library`) or the phrases. */
export function screenName(key: string, locale: CanonicalLocale = getLocale()): string {
  if (key === 'nav.recipes') return trText('Community', locale);
  const [group, field] = key.split('.');
  const catalog = (t(locale) as unknown as Record<string, Record<string, unknown>>)[group]?.[field];
  // A button's "…" is not part of its name in a sentence.
  return (typeof catalog === 'string' ? catalog : trText(key, locale)).replace(/(…|\.\.\.)$/, '');
}

/** One sentence of a topic, in the reader's language, with the shortcuts and names of this Mac. */
export function helpText(source: string, words: HelpWords): string {
  const locale = words.locale ?? getLocale();
  const off = Object.entries(words.shortcuts).some(([id, value]) => !value && source.includes(`{${id}}`));
  return words.text(trText(off ? OFF_LINE : source, locale))
    .replace(NAME, (_, key: string) => words.name(words.text(screenName(unescapeKey(key), locale))))
    .replace(/\{(\w+)\}/g, (_, id: string) => {
      const shortcut = words.shortcuts[id];
      return words.key(words.text(shortcut === undefined ? words.control(id as ControllerControl)
        : isChord(id) ? words.chord(shortcut) : shortcut));
    });
}

/** The key was made safe with the sentence around it. */
const unescapeKey = (key: string): string => key.replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, '&');
