import { PHRASES_DESIGN_LIBRARY } from './phrasesDesignLibrary';
import { PHRASES_DESIGN } from './phrasesDesign';
import { PHRASES_RECIPE_ENVIRONMENT } from './phrasesRecipeEnvironment';
import { PHRASES_RECIPE_SAFETY } from './phrasesRecipeSafety';
import { PHRASES_RECIPE_REVIEW } from './phrasesRecipeReview';
import { PHRASES_APPLIED_RECIPES } from './phrasesAppliedRecipes';
import { PHRASES_GAME_RECIPES } from './phrasesGameRecipes';
import type { PhraseEntry } from './types';
import { PHRASES_ACTION_FAILED } from './phrasesActionFailed';
import { PHRASES_ADD_APP } from './phrasesAddApp';
import { PHRASES_APP_DETAILS } from './phrasesAppDetails';
import { PHRASES_APP_PANEL } from './phrasesAppPanel';
import { PHRASES_BACKGROUND } from './phrasesBackground';
import { PHRASES_COMMON } from './phrasesCommon';
import { PHRASES_COMMUNITY } from './phrasesCommunity';
import { PHRASES_CONTROLLER } from './phrasesController';
import { PHRASES_DIAGNOSTICS } from './phrasesDiagnostics';
import { PHRASES_DISPLAY } from './phrasesDisplay';
import { PHRASES_DISPLAYS } from './phrasesDisplays';
import { PHRASES_ENVIRONMENT_OPTIONS } from './phrasesEnvironmentOptions';
import { PHRASES_ENVIRONMENT_TOOLS } from './phrasesEnvironmentTools';
import { PHRASES_ENVIRONMENTS } from './phrasesEnvironments';
import { PHRASES_ERRORS } from './phrasesErrors';
import { PHRASES_FOLDERS } from './phrasesFolders';
import { PHRASES_GENERAL } from './phrasesGeneral';
import { PHRASES_HELP } from './phrasesHelp';
import { PHRASES_INSTALLATIONS } from './phrasesInstallations';
import { PHRASES_INSTALLER } from './phrasesInstaller';
import { PHRASES_LIBRARY } from './phrasesLibrary';
import { PHRASES_LIBRARY_ACTIONS } from './phrasesLibraryActions';
import { PHRASES_RESULTS } from './phrasesResults';
import { PHRASES_RUNNING_APPS } from './phrasesRunningApps';
import { PHRASES_RUNTIME } from './phrasesRuntime';
import { PHRASES_SETTINGS } from './phrasesSettings';
import { PHRASES_SHELL } from './phrasesShell';
import { PHRASES_SHELL_ERRORS } from './phrasesShellErrors';
import { PHRASES_START_GUIDE } from './phrasesStartGuide';
import { PHRASES_STORAGE } from './phrasesStorage';
import { PHRASES_USAGE } from './phrasesUsage';

export const RAW_PHRASES: Record<string, PhraseEntry> = {
  ...PHRASES_DISPLAYS,
  ...PHRASES_COMMON,
  ...PHRASES_APP_DETAILS,
  ...PHRASES_ENVIRONMENTS,
  ...PHRASES_ENVIRONMENT_OPTIONS,
  ...PHRASES_ADD_APP,
  ...PHRASES_DIAGNOSTICS,
  ...PHRASES_FOLDERS,
  ...PHRASES_ERRORS,
  ...PHRASES_APP_PANEL,
  ...PHRASES_SHELL,
  ...PHRASES_RUNNING_APPS,
  ...PHRASES_ENVIRONMENT_TOOLS,
  ...PHRASES_LIBRARY_ACTIONS,
  ...PHRASES_STORAGE,
  ...PHRASES_INSTALLATIONS,
  ...PHRASES_BACKGROUND,
  ...PHRASES_START_GUIDE,
  ...PHRASES_CONTROLLER,
  ...PHRASES_DISPLAY,
  ...PHRASES_SETTINGS,
  ...PHRASES_RUNTIME,
  ...PHRASES_INSTALLER,
  ...PHRASES_COMMUNITY,
  ...PHRASES_GAME_RECIPES,
  ...PHRASES_APPLIED_RECIPES,
  ...PHRASES_DESIGN_LIBRARY,
  ...PHRASES_DESIGN,
  ...PHRASES_RECIPE_SAFETY,
  ...PHRASES_RECIPE_REVIEW,
  ...PHRASES_RECIPE_ENVIRONMENT,
  ...PHRASES_LIBRARY,
  ...PHRASES_ACTION_FAILED,
  ...PHRASES_USAGE,
  ...PHRASES_HELP,
  ...PHRASES_RESULTS,
  ...PHRASES_SHELL_ERRORS,
};

export type EnrichedPhraseEntry = PhraseEntry & { zh: string };

export const EXACT_PHRASES: Record<string, EnrichedPhraseEntry> = {};
export const KO_TO_ENTRY = new Map<string, EnrichedPhraseEntry>();
export const EN_TO_ENTRY = new Map<string, EnrichedPhraseEntry>();

function registerEntry(entry: PhraseEntry, explicitKey?: string): void {
  const enriched: EnrichedPhraseEntry = {
    ...entry,
    zh: entry.zh ?? entry['zh-Hans'],
  };
  const koKey = entry.ko.trim();
  const enKey = entry.en.trim();

  if (!KO_TO_ENTRY.has(koKey)) {
    KO_TO_ENTRY.set(koKey, enriched);
  }
  if (!EN_TO_ENTRY.has(enKey)) {
    EN_TO_ENTRY.set(enKey, enriched);
  }
  if (explicitKey && !EXACT_PHRASES[explicitKey]) {
    EXACT_PHRASES[explicitKey] = enriched;
  }
  if (!EXACT_PHRASES[koKey]) {
    EXACT_PHRASES[koKey] = enriched;
  }
  if (!EXACT_PHRASES[enKey]) {
    EXACT_PHRASES[enKey] = enriched;
  }
  if (entry.aliases) {
    for (const alias of entry.aliases) {
      const trimmedAlias = alias.trim();
      if (!KO_TO_ENTRY.has(trimmedAlias)) {
        KO_TO_ENTRY.set(trimmedAlias, enriched);
      }
      if (!EN_TO_ENTRY.has(trimmedAlias)) {
        EN_TO_ENTRY.set(trimmedAlias, enriched);
      }
      if (!EXACT_PHRASES[trimmedAlias]) {
        EXACT_PHRASES[trimmedAlias] = enriched;
      }
    }
  }
}

for (const entry of PHRASES_GENERAL) {
  registerEntry(entry);
}

for (const [key, entry] of Object.entries(RAW_PHRASES)) {
  registerEntry(entry, key);
}

export function lookupExactPhrase(trimmed: string): EnrichedPhraseEntry | undefined {
  return KO_TO_ENTRY.get(trimmed) ?? EN_TO_ENTRY.get(trimmed) ?? EXACT_PHRASES[trimmed];
}

/** Adds the translations of screens that are not part of this app. */
export function registerPhrases(phrases: Record<string, PhraseEntry>): void {
  Object.assign(RAW_PHRASES, phrases);
  for (const [key, entry] of Object.entries(phrases)) registerEntry(entry, key);
}
