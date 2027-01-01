export type CanonicalLocale =
  | 'en'
  | 'ko'
  | 'ja'
  | 'zh-Hans'
  | 'zh-Hant'
  | 'de'
  | 'fr'
  | 'es'
  | 'pt-BR'
  | 'ru';

export type Locale = CanonicalLocale;

/** Accepts any canonical 10-language code plus legacy `'zh'` alias (normalized to `'zh-Hans'`). */
export type LocaleInput = CanonicalLocale | 'zh';

/** User preference stored in localStorage (`'auto'` or an explicit canonical locale). */
export type LocalePreference = CanonicalLocale | 'auto';

export const SUPPORTED_LOCALES: readonly CanonicalLocale[] = [
  'en',
  'ko',
  'ja',
  'zh-Hans',
  'zh-Hant',
  'de',
  'fr',
  'es',
  'pt-BR',
  'ru',
] as const;

export interface LocaleOption {
  code: LocalePreference;
  nativeName: string;
  englishName: string;
  label: string;
}

export const LOCALE_OPTIONS: readonly LocaleOption[] = [
  {
    code: 'auto',
    nativeName: 'Auto (System)',
    englishName: 'Auto (System)',
    label: 'Auto (System)',
  },
  {
    code: 'en',
    nativeName: 'English',
    englishName: 'English',
    label: 'English',
  },
  {
    code: 'ko',
    nativeName: '한국어',
    englishName: 'Korean',
    label: '한국어 (Korean)',
  },
  {
    code: 'ja',
    nativeName: '日本語',
    englishName: 'Japanese',
    label: '日本語 (Japanese)',
  },
  {
    code: 'zh-Hans',
    nativeName: '简体中文',
    englishName: 'Simplified Chinese',
    label: '简体中文 (Simplified Chinese)',
  },
  {
    code: 'zh-Hant',
    nativeName: '繁體中文',
    englishName: 'Traditional Chinese',
    label: '繁體中文 (Traditional Chinese)',
  },
  {
    code: 'de',
    nativeName: 'Deutsch',
    englishName: 'German',
    label: 'Deutsch (German)',
  },
  {
    code: 'fr',
    nativeName: 'Français',
    englishName: 'French',
    label: 'Français (French)',
  },
  {
    code: 'es',
    nativeName: 'Español',
    englishName: 'Spanish',
    label: 'Español (Spanish)',
  },
  {
    code: 'pt-BR',
    nativeName: 'Português (Brasil)',
    englishName: 'Brazilian Portuguese',
    label: 'Português (Brasil) (Brazilian Portuguese)',
  },
  {
    code: 'ru',
    nativeName: 'Русский',
    englishName: 'Russian',
    label: 'Русский (Russian)',
  },
] as const;

export interface Messages {
  failure: {
    /** Suffix when no log path came back. */
    seeDiagnostics: string;
    /** Prefix for a log path, e.g. "Log: /path". */
    logLabel: string;
    unknown: string;
  };
  confirm: {
    uninstallApp: (name: string) => string;
    /** Appended to a delete confirmation when the size is known. */
    freesSpace: (size: string) => string;
    deleteCompletely: string;
    /** A folder left by an install that never finished; only Storage shows it. */
    incompleteInstall: string;
    deletedFreed: (size: string) => string;
    uninstallAgain: string;
  };
  snapshots: {
    title: string;
    help: string;
    take: string;
    taking: string;
    loading: string;
    empty: string;
    restore: string;
    delete: string;
    restoring: string;
    deleting: string;
    restoreAgain: string;
    deleteAgain: string;
    confirmRestore: (when: string) => string;
    confirmDelete: (when: string) => string;
    created: string;
    deleted: string;
    restored: string;
    /** Game libraries left out of snapshots and kept in place by a restore. */
    gamesKept: (count: number) => string;
    gamesNotMoved: string;
    runningHint: string;
    reasonManual: string;
    reasonPreMigration: string;
    reasonPreInstall: string;
    reasonPreRestore: string;
    autoSkippedSpace: string;
    autoSkippedRunning: string;
    autoSkippedOther: string;
    failed: (message: string) => string;
  };
  nav: {
    library: string;
    recipes: string;
    containers: string;
    system: string;
    navigationLabel: string;
    runningLabel: string;
    stopQuick: string;
    tagline: string;
    engineAndTray: string;
    metalEngine: string;
    runningCount: (count: number) => string;
    idle: string;
    stopAllMetal: string;
    cleanTrayBtn: string;
    languageLabel: string;
  };
  /** Community recommendations (highball-db) on a game's detail panel. */
  community: {
    settingsTitle: string;
    settingsToggle: string;
    settingsHelp: string;
    title: string;
    provenanceVerified: string;
    provenanceUpstream: string;
    provenanceCommunity: string;
    provenanceBlocked: string;
    provenanceDetails: string;
    notVerified: string;
    renderer: string;
    launchArgs: string;
    none: string;
    extraSettings: string;
    cause: string;
    fix: string;
    apply: string;
    applying: string;
    applyHint: string;
    nothingToApply: string;
    applied: string;
    alreadyApplied: string;
    loading: string;
    loadFailed: string;
    gameSettingsTitle: string;
    gameSettingsHint: string;
    launchArgsPlaceholder: string;
    saved: string;
    sourceLine: (commit: string) => string;
    lastVerified: (date: string) => string;
    droppedSettings: (count: number) => string;
    knownIssues: (count: number) => string;
    rendererDefault: (name: string) => string;
  };
  archetypes: {
    gameLauncher: string;
    generalApp: string;
  };
  system: {
    languageTitle: string;
    languageSub: string;
    languageCurrentLabel: string;
  };
}

export interface PhraseEntry {
  en: string;
  ko: string;
  ja: string;
  'zh-Hans': string;
  'zh-Hant': string;
  de: string;
  fr: string;
  es: string;
  'pt-BR': string;
  ru: string;
  zh?: string;
  aliases?: string[];
}
