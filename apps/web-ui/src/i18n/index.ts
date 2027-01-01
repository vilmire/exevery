import { applyBrandText } from '../brand';
import {
  LOCALE_OPTIONS,
  SUPPORTED_LOCALES,
  type CanonicalLocale,
  type Locale,
  type LocaleInput,
  type LocalePreference,
  type Messages,
} from './types';
import { CATALOGS } from './catalogs';
import { EXACT_PHRASES, RAW_PHRASES, lookupExactPhrase } from './phrases';
import { translateDynamicPattern } from './dynamicPatterns';

export { CATALOGS, EXACT_PHRASES, LOCALE_OPTIONS, RAW_PHRASES, SUPPORTED_LOCALES, lookupExactPhrase };
export type { CanonicalLocale, Locale, LocaleInput, LocalePreference };

export const LOCALE_STORAGE_KEY = 'exevery.ui.locale';
export const LEGACY_LOCALE_STORAGE_KEY = 'exevery_ui_locale';

/**
 * Maps a single BCP-47 language tag (or shorthand code) to one of the 10 supported
 * canonical locales, or returns `null` if unrecognized.
 *
 * Mapping rules:
 * - `zh-TW`, `zh-HK`, `zh-MO`, `zh-Hant*` -> `zh-Hant`
 * - `zh-CN`, `zh-SG`, `zh-Hans*`, `zh` -> `zh-Hans`
 * - `pt*` -> `pt-BR`
 * - `ko*` -> `ko`, `ja*` -> `ja`, `de*` -> `de`, `fr*` -> `fr`, `es*` -> `es`, `ru*` -> `ru`, `en*` -> `en`
 */
export function resolveTagToLocale(rawTag: string | null | undefined): CanonicalLocale | null {
  if (!rawTag || typeof rawTag !== 'string') return null;
  const tag = rawTag.trim().replace(/_/g, '-').toLowerCase();
  if (!tag || tag === 'auto') return null;

  if (
    tag === 'zh-tw' ||
    tag === 'zh-hk' ||
    tag === 'zh-mo' ||
    tag.startsWith('zh-hant') ||
    tag.includes('-hant') ||
    tag.endsWith('-tw') ||
    tag.endsWith('-hk') ||
    tag.endsWith('-mo')
  ) {
    return 'zh-Hant';
  }
  if (
    tag === 'zh' ||
    tag === 'zh-cn' ||
    tag === 'zh-sg' ||
    tag.startsWith('zh-hans') ||
    tag.includes('-hans') ||
    tag.startsWith('zh-')
  ) {
    return 'zh-Hans';
  }
  if (tag === 'pt' || tag.startsWith('pt-')) return 'pt-BR';
  if (tag === 'ko' || tag.startsWith('ko-')) return 'ko';
  if (tag === 'ja' || tag.startsWith('ja-')) return 'ja';
  if (tag === 'de' || tag.startsWith('de-')) return 'de';
  if (tag === 'fr' || tag.startsWith('fr-')) return 'fr';
  if (tag === 'es' || tag.startsWith('es-')) return 'es';
  if (tag === 'ru' || tag.startsWith('ru-')) return 'ru';
  if (tag === 'en' || tag.startsWith('en-')) return 'en';
  return null;
}

export function normalizeLocale(input: LocaleInput | string | null | undefined): CanonicalLocale {
  return resolveTagToLocale(input) ?? 'en';
}

function getBrowserNavigatorLanguages(): readonly string[] {
  if (typeof navigator === 'undefined') return [];
  if (Array.isArray(navigator.languages) && navigator.languages.length > 0) {
    return navigator.languages;
  }
  if (typeof navigator.language === 'string' && navigator.language.trim()) {
    return [navigator.language];
  }
  return [];
}

/**
 * Resolves a BCP-47 tag, list of BCP-47 tags, or `"auto"` into one of the 10 canonical locales.
 * Falls back to `'en'` when no supported language matches.
 */
export function resolveLocale(
  input?: string | readonly string[] | null,
  fallback: CanonicalLocale = 'en'
): CanonicalLocale {
  if (Array.isArray(input)) {
    for (const candidate of input) {
      const matched = resolveTagToLocale(candidate);
      if (matched) return matched;
    }
    return fallback;
  }
  if (typeof input === 'string') {
    const trimmed = input.trim();
    if (!trimmed || trimmed.toLowerCase() === 'auto') {
      return resolveLocale(getBrowserNavigatorLanguages(), fallback);
    }
    if (trimmed.includes(',')) {
      const parts = trimmed
        .split(',')
        .map((part) => part.split(';')[0]?.trim() ?? '')
        .filter(Boolean);
      return resolveLocale(parts, fallback);
    }
    return resolveTagToLocale(trimmed) ?? fallback;
  }
  return resolveLocale(getBrowserNavigatorLanguages(), fallback);
}

function readStoredPreference(): LocalePreference | null {
  try {
    if (typeof localStorage === 'undefined') return null;
    const primary = localStorage.getItem(LOCALE_STORAGE_KEY);
    if (primary) {
      if (primary.trim().toLowerCase() === 'auto') return 'auto';
      const resolved = resolveTagToLocale(primary);
      if (resolved) return resolved;
    }
    const legacy = localStorage.getItem(LEGACY_LOCALE_STORAGE_KEY);
    if (legacy) {
      if (legacy.trim().toLowerCase() === 'auto') return 'auto';
      const resolved = resolveTagToLocale(legacy);
      if (resolved) return resolved;
    }
  } catch {
    // ignore storage errors
  }
  return null;
}

export function detectLocale(
  search = globalThis.location?.search ?? '',
  navigatorLanguages?: readonly string[]
): CanonicalLocale {
  const match = /[?&]lang=([a-zA-Z_-]+)/i.exec(search);
  if (match) {
    const rawParam = match[1];
    if (rawParam.toLowerCase() !== 'auto') {
      const fromQuery = resolveTagToLocale(rawParam);
      if (fromQuery) return fromQuery;
    }
  }

  if (navigatorLanguages === undefined) {
    const stored = readStoredPreference();
    if (stored && stored !== 'auto') {
      return stored;
    }
  }

  const langs = navigatorLanguages ?? getBrowserNavigatorLanguages();
  return resolveLocale(langs, 'en');
}

let currentPreference: LocalePreference = 'auto';
let currentLocale: CanonicalLocale = 'en';

function syncDocumentAndNativeShell(locale: CanonicalLocale, notifyShell = true): void {
  try {
    if (typeof document !== 'undefined' && document.documentElement) {
      document.documentElement.lang = locale;
    }
  } catch {
    // ignore DOM errors
  }
  if (notifyShell) {
    try {
      const w =
        typeof globalThis !== 'undefined'
          ? (globalThis as unknown as {
              webkit?: {
                messageHandlers?: { exeveryLocale?: { postMessage?: (msg: unknown) => void } };
              };
            })
          : undefined;
      w?.webkit?.messageHandlers?.exeveryLocale?.postMessage?.({ locale });
    } catch {
      // ignore bridge errors
    }
  }
}

export function setLocale(
  localeOrPref: LocaleInput | LocalePreference | string,
  persist = true
): CanonicalLocale {
  const raw = typeof localeOrPref === 'string' ? localeOrPref.trim() : '';
  if (raw.toLowerCase() === 'auto') {
    currentPreference = 'auto';
    currentLocale = resolveLocale(getBrowserNavigatorLanguages(), 'en');
    if (persist) {
      try {
        if (typeof localStorage !== 'undefined') {
          localStorage.setItem(LOCALE_STORAGE_KEY, 'auto');
          localStorage.setItem(LEGACY_LOCALE_STORAGE_KEY, 'auto');
        }
      } catch {
        // ignore storage errors
      }
    }
  } else {
    const resolved = resolveTagToLocale(raw) ?? 'en';
    currentPreference = resolved;
    currentLocale = resolved;
    if (persist) {
      try {
        if (typeof localStorage !== 'undefined') {
          localStorage.setItem(LOCALE_STORAGE_KEY, resolved);
          localStorage.setItem(LEGACY_LOCALE_STORAGE_KEY, resolved);
        }
      } catch {
        // ignore storage errors
      }
    }
  }

  syncDocumentAndNativeShell(currentLocale, persist);
  return currentLocale;
}

export function getLocale(): CanonicalLocale {
  return currentLocale;
}

export function getLocalePreference(): LocalePreference {
  return currentPreference;
}

export function initLocale(): CanonicalLocale {
  const stored = readStoredPreference();
  if (stored) {
    currentPreference = stored;
  } else {
    currentPreference = 'auto';
    try {
      if (typeof localStorage !== 'undefined') {
        localStorage.setItem(LOCALE_STORAGE_KEY, 'auto');
      }
    } catch {
      // ignore
    }
  }

  currentLocale = detectLocale();
  syncDocumentAndNativeShell(currentLocale, true);
  return currentLocale;
}

export function t(locale?: LocaleInput): Messages {
  const resolved = locale ? normalizeLocale(locale) : currentLocale;
  return CATALOGS[resolved];
}

/**
 * Translates an arbitrary UI string (or dynamic pattern) into the target locale.
 */
export function trText(raw: string, locale: LocaleInput = currentLocale): string {
  if (!raw) return raw;
  const canonical = normalizeLocale(locale);
  const translated = trTextInner(raw, canonical);
  return applyBrandText(translated);
}

function trTextInner(raw: string, locale: CanonicalLocale): string {
  const trimmed = raw.trim();
  if (!trimmed) return raw;

  const exact = lookupExactPhrase(trimmed);
  if (exact) {
    const leading = raw.slice(0, raw.indexOf(trimmed));
    const trailing = raw.slice(raw.indexOf(trimmed) + trimmed.length);
    return `${leading}${exact[locale]}${trailing}`;
  }

  const dynamic = translateDynamicPattern(trimmed, locale);
  if (dynamic !== null) {
    const leading = raw.slice(0, raw.indexOf(trimmed));
    const trailing = raw.slice(raw.indexOf(trimmed) + trimmed.length);
    return `${leading}${dynamic}${trailing}`;
  }

  return raw;
}

const TRANSLATABLE_ATTRS = ['placeholder', 'title', 'aria-label'] as const;

/**
 * Walks a rendered DOM subtree and translates text nodes and attributes
 * (`placeholder`, `title`, `aria-label`) into the active locale.
 */
export function applyDomLocalization(
  root: ParentNode,
  locale: LocaleInput = currentLocale
): void {
  if (typeof document === 'undefined') return;
  const canonical = normalizeLocale(locale);
  if (document.documentElement) {
    document.documentElement.lang = canonical;
  }

  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const textNodes: Text[] = [];
  let node = walker.nextNode();
  while (node) {
    const parent = node.parentElement;
    if (
      parent &&
      parent.tagName !== 'CODE' &&
      parent.tagName !== 'PRE' &&
      parent.tagName !== 'SCRIPT' &&
      parent.tagName !== 'STYLE' &&
      // Names that are the same in every language (key names, keycodes) are marked translate="no".
      !parent.closest('[translate="no"]')
    ) {
      textNodes.push(node as Text);
    }
    node = walker.nextNode();
  }

  for (const textNode of textNodes) {
    const val = textNode.nodeValue;
    if (!val || !val.trim()) continue;
    const translated = trText(val, canonical);
    if (translated !== val) {
      textNode.nodeValue = translated;
    }
  }

  if ('querySelectorAll' in root) {
    const elements = root.querySelectorAll<HTMLElement>('[placeholder], [title], [aria-label]');
    elements.forEach((el) => {
      for (const attr of TRANSLATABLE_ATTRS) {
        const val = el.getAttribute(attr);
        if (!val || !val.trim()) continue;
        const translated = trText(val, canonical);
        if (translated !== val) {
          el.setAttribute(attr, translated);
        }
      }
    });
  }
}
