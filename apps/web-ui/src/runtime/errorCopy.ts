/**
 * Turns a bridge or script failure into something a user can act on. The log
 * path is kept apart from the message; codes and markers are not shown.
 */

import { getLocale, normalizeLocale, trText, type LocaleInput } from '../i18n';

/** A failure split into what to say, what to do, and where to look. */
export interface FriendlyError {
  /** One sentence naming what went wrong, in user vocabulary. */
  summary: string;
  /** What to try next. Absent when there is nothing honest to suggest. */
  action?: string;
  /** Log path, when the failure carried one. */
  logPath?: string;
  /** The original text, for diagnostics panels and bug reports. */
  raw: string;
}

/**
 * Failures of the profile scripts (`EXEVERY_PROFILE_ERROR code=` in profiles/ and
 * exevery-core/src/onboarding.rs), keyed by the `message=` token because several
 * failures share a code.
 */
const GUEST_FAILURES: Record<string, { summary: string; action?: string }> = {
  missing_installer_path: {
    summary: 'The installer file could not be found.',
    action: 'Check that the file still exists at the path you selected, then try again.'
  },
  missing_folder_entrypoint: {
    summary: 'No installer or executable was found in that folder.',
    action: 'Pick the folder that contains setup.exe, or choose the .exe directly.'
  },
  missing_wine_command: {
    summary: 'The Windows compatibility layer is not available.',
    action: 'Open the app again to prepare the runtime. If it persists, the runtime download may be incomplete.'
  },
  installer_failed: {
    summary: "The app's own installer did not finish.",
    action: 'This is the vendor installer failing inside Windows, not Exevery refusing it. The log shows how far it got.'
  },
  missing_verification_target: {
    summary: 'The installed app could not be found afterwards.',
    action: 'The installer may have put it somewhere unexpected. Reinstall, or set the launch target manually in Advanced.'
  },
  registered_executable_missing: {
    summary: 'The program this app points at is no longer there.',
    action: 'Repair or reinstall the app.'
  },
  unsupported_registration_path: {
    summary: 'That launch target is not inside the app, so it cannot be used.',
    action: 'Choose a program inside the installed app folder.'
  },
  missing_launch_registration: {
    summary: 'No program has been chosen to launch for this app.',
    action: 'Open the app details and set which program to run.'
  },
  empty_launch_registration: {
    summary: 'The chosen launch target is empty.',
    action: 'Open the app details and pick the program to run.'
  }
};

/** Bridge-level failures, which are about the connection, not the app. */
const BRIDGE_FAILURES: Array<{ match: RegExp; summary: string; action?: string; statusOnly?: boolean }> = [
  {
    match: /(?:install[_ ]cleanup[_ ]unresolved|^\s*\{).*\bserver_start_failed\b/i,
    summary: 'The Windows environment could not start during installation.',
  },
  {
    match: /\b(?:install[_ ]cleanup[_ ]unresolved|cleanup_unresolved)\b/i,
    summary: 'Windows environment cleanup could not be verified.',
  },
  {
    match: /\binstaller_finish_not_ready\b/i,
    summary: 'Finish the Windows installer first.',
  },
  {
    match: /\bprogram_folder_unavailable\b/i,
    summary: 'The registered program’s folder could not be found.',
  },
  {
    match: /\bshortcut_name_in_use\b/i,
    summary: 'Another item uses this shortcut name.',
    action: 'Change the app name and try again.',
  },
  {
    match: /\binvalid_installer\b/i,
    summary: 'Choose a Windows executable or installer.',
  },
  {
    match: /\binstaller_crashed\b/i,
    summary: 'A Windows process crashed during installation.',
  },
  {
    match: /\bcustom_install_cancelled\b/i,
    summary: 'Installation was cancelled.',
  },
  {
    match: /\bprivate_asset_staging_rejected\b/i,
    summary: 'The selected asset could not be prepared for private installation.',
    action: 'Choose a readable, independent file or folder and use a fresh instance in dedicated private storage.'
  },
  // The shell answers 422 with these when core refuses the file the user
  // picked. They must win over the 502 rule below.
  {
    match: /\binvalid_launch_target\b/i,
    summary: 'The chosen file is not a readable, complete Windows program.',
    action: 'Choose the .exe from your original installation.'
  },
  {
    // The shell's 422 for an installer script that exited nonzero, and the
    // core's own wording for the same thing (exit 30 is that script's code
    // for "the installer ended with an error").
    match: /\binstaller_failed\b|\binstall script failed with exit code 30\b/i,
    summary: "The app's own installer did not finish.",
    action: 'This is the vendor installer failing inside Windows, not Exevery refusing it. The log shows how far it got.'
  },
  {
    match: /\bprimary_asset_missing\b/i,
    summary: 'The chosen file or folder no longer exists.',
    action: 'Choose it again.'
  },
  {
    // Core refusing a second launch, or a change to the environment, while the
    // app is still running or closing (one owned session per app). Before the
    // 502 rule: the shell reports any core failure as 502.
    match: /existing live\/stale owner|concurrent\/unsafe launch|\binstance_running\b/i,
    summary: 'This app is already running or still closing.',
    action: 'Wait for it to close, or stop it from the sidebar, then try again.'
  },
  {
    match: /\bis busy; action lock exists at\b/i,
    summary: 'Another task is using this environment. Wait for it to finish and try again.'
  },
  {
    // Core ran and failed; the bridge itself is fine.
    match: /\bexevery_core_failed\b/i,
    summary: 'Exevery could not finish this.'
  },
  {
    match: /\b(502|bad gateway)\b/i,
    statusOnly: true,
    summary: 'Exevery could not reach its background service.',
    action: 'Quit and reopen Exevery. If that does not help, the service may have crashed — check diagnostics.'
  },
  {
    match: /\b(401|403|unauthorized|forbidden)\b/i,
    summary: 'Exevery could not authenticate with its background service.',
    action: 'Quit and reopen Exevery.'
  },
  {
    match: /\b(timeout|timed out)\b/i,
    summary: 'The operation took too long and was stopped.',
    action: 'Try again. Large downloads and first installs can be slow.'
  },
  {
    match: /\bfailed to fetch\b|\bnetworkerror\b/i,
    summary: 'Exevery lost its connection to the background service.',
    action: 'Quit and reopen Exevery.'
  }
];

/**
 * Answers about the request or the core process, not about what the user did.
 * They go to the log, and the user reads a general sentence.
 */
const INTERNAL_MESSAGES = [
  /^(?:missing (?:required|or invalid)|request body must|malformed http|expected a local|client-supplied) /i,
  /^(?:unsupported (?:or untrusted|container utility|launcher link)|unknown (?:background|launcher certificate|shell-http))\b/i,
  /^invalid (?:instance id|installer slot|picture name)\b/i,
  /^(?:instance|registered app) not found\b/i,
  /^failed to (?:encode|launch exevery-core)\b/i,
  /^(?:exevery-core|shell http bridge|native file dialog) /i,
  /^(?:private known folders require|(?:choose|select) private_known_folders|the specified folder_path) /i,
  /^(?:env (?:created|deleted|create failed|delete failed)|3D Metal (?:session launched|launch failed)|(?:custom )?launch target registered)\b/i,
  /^(?:env id|[a-z_]+) must be /,
  /^(?:instance_id|session_file) /,
];
export const isInternalMessage = (text: string): boolean => INTERNAL_MESSAGES.some((known) => known.test(text));

const logged = new Set<string>();
/** The page's console is kept in the app's log. Once each: a screen may ask on every draw. */
function logDetail(raw: string): void {
  if (!raw || logged.has(raw)) return;
  logged.add(raw);
  console.warn('EXEVERY_BRIDGE_ERROR', raw);
}

const GUEST_ERROR_RE = /EXEVERY_PROFILE_ERROR\s+code=(\d+)\s+message=([^;]+)/i;
const DISK_SPACE_DETAIL_RE = /\b(Not enough free disk space at\s+[^\r\n;]+)/i;
const DISK_SPACE_CODE_RE = /\binsufficient_disk_space\b/i;
const PUBLISHER_BLOCKED = 'The publisher of this game does not allow it to run on Windows compatibility software (error code E111000B).';
const PUBLISHER_BLOCKED_ACTION = 'Changing settings in Exevery does not change this.';
// macOS log paths contain spaces ("Application Support"), so run to a semicolon
// or the end of the string. The scripts print `log=` last.
const LOG_RE = /\blog=([^;]+?)\s*$/i;

function localizeFriendlyError(result: FriendlyError, locale?: LocaleInput): FriendlyError {
  const activeLocale = locale !== undefined ? normalizeLocale(locale) : getLocale();
  if (activeLocale === 'en') {
    return result;
  }
  return {
    ...result,
    summary: trText(result.summary, activeLocale),
    action: result.action ? trText(result.action, activeLocale) : undefined
  };
}

type Explanation = (raw: string) => Pick<FriendlyError, 'summary' | 'action'> | undefined;
const explanations: Explanation[] = [];
/** What an app built on this one says about its own errors. English source text. */
export const addExplanation = (explain: Explanation): void => void explanations.push(explain);

export function toFriendlyError(input: unknown, locale?: LocaleInput): FriendlyError {
  const raw = input instanceof Error ? input.message : String(input ?? '');
  const logPath = LOG_RE.exec(raw)?.[1];

  if (
    /\bpublisher_blocked_wine_proton\b/i.test(raw) ||
    /\be111000b\b/i.test(raw) ||
    /wine,\s*proton,?\s*and\s*steam\s*deck\s*are\s*not\s*supported/i.test(raw)
  ) {
    // The user's language, whatever it is.
    const targetLocale = locale !== undefined ? normalizeLocale(locale) : getLocale();
    return {
      summary: trText(PUBLISHER_BLOCKED, targetLocale),
      action: trText(PUBLISHER_BLOCKED_ACTION, targetLocale),
      logPath,
      raw
    };
  }

  if (/\bprefix_location_unavailable\b/i.test(raw)) {
    return localizeFriendlyError({
      summary: 'The drive holding this Windows environment is not connected.',
      action: 'Connect the drive and try again.',
      logPath,
      raw
    }, locale);
  }

  if (/\bmacos_startup_disk_full\b/i.test(raw)) {
    return localizeFriendlyError({
      summary: 'The Mac startup disk is full.',
      action: 'Free up space on the Mac startup disk and try again.',
      logPath,
      raw
    }, locale);
  }

  const diskDetail = DISK_SPACE_DETAIL_RE.exec(raw);
  if (diskDetail) {
    const summary = diskDetail[1].replace(/\s+log=.*$/, '').trim();
    return localizeFriendlyError({
      summary: summary.endsWith('.') ? summary : `${summary}.`,
      action: 'Free up disk space on the target volume and try again.',
      logPath,
      raw
    }, locale);
  }
  if (DISK_SPACE_CODE_RE.test(raw)) {
    return localizeFriendlyError({
      summary: 'Not enough free disk space.',
      action: 'Free up disk space on the target volume and try again.',
      logPath,
      raw
    }, locale);
  }
  if (/\b(not_a_windows_dll|wine_builtin_file|unsupported_dll_architecture)\b/i.test(raw)) {
    return localizeFriendlyError({
      summary: 'That file is not a Windows DLL Exevery can use.',
      action: "Choose a .dll file from a Windows system folder (System32 or SysWOW64) or from an app's installer.",
      logPath,
      raw
    }, locale);
  }
  for (const explain of explanations) {
    const known = explain(raw);
    if (known) return localizeFriendlyError({ ...known, logPath, raw }, locale);
  }
  if (/\b(rate_limited|runtime_download_rate_limited|http_status=429|HTTP 429|429 Too Many Requests)\b/i.test(raw)) {
    const retryMatch =
      /\bretry_after_seconds\s*[=:]\s*(\d+)\b/i.exec(raw) ??
      /"retry_after_seconds"\s*:\s*(\d+)/i.exec(raw) ??
      /\bRetry-After\s*:\s*(\d+)\b/i.exec(raw);
    const retrySecs = retryMatch?.[1];
    return localizeFriendlyError({
      summary: 'Rate limit reached (HTTP 429). Too many requests in a short window.',
      action: retrySecs
        ? `Please wait ${retrySecs} seconds and try again.`
        : 'Please wait a moment and try again.',
      logPath,
      raw
    }, locale);
  }

  const guest = GUEST_ERROR_RE.exec(raw);
  if (guest) {
    const [, code, rest] = guest;
    // `message=` is sometimes a token (installer_failed) and sometimes a sentence.
    // Match on the token; fall back to the sentence.
    const token = rest.trim().split(/\s+/)[0];
    const known = GUEST_FAILURES[token];
    if (known) {
      return localizeFriendlyError({ summary: known.summary, action: known.action, logPath, raw }, locale);
    }
    const sentence = rest.trim().replace(/\s+log=.*$/, '');
    return localizeFriendlyError({
      summary: sentence ? capitalize(sentence) : `The app reported an error (code ${code}).`,
      action: 'The log has the details.',
      logPath,
      raw
    }, locale);
  }

  const stripped = raw
    .replace(/^BRIDGE_[A-Z_]+:\s*/, '')
    .replace(/^shell-http \S+ \S+ failed \d{3}[^:]*:\s*(?:[a-z][a-z0-9_]*:\s*)?/i, '')
    .replace(/\s*log=[^;]+?\s*$/, '').trim();
  // A sentence written for the user says more than the status it came with.
  const written = trText(stripped, 'ko') !== stripped;

  for (const candidate of BRIDGE_FAILURES) {
    if (candidate.statusOnly && written) continue;
    if (candidate.match.test(raw)) {
      return localizeFriendlyError({ summary: candidate.summary, action: candidate.action, logPath, raw }, locale);
    }
  }

  const technical = /^(?:shell-http\b|EXEVERY_[A-Z_]+\b|[a-z0-9]+(?:_[a-z0-9]+)+\b|[\[{]|error:|(?:\/Users\/|\/Volumes\/))/i;
  const readable = stripped && !technical.test(stripped) && !isInternalMessage(stripped);
  if (!readable) logDetail(raw);
  return localizeFriendlyError({
    summary: readable ? stripped : 'Something went wrong.',
    logPath,
    raw,
  }, locale);
}

/** Single-line form for compact surfaces (tiles, inline status rows). */
export function friendlyErrorMessage(input: unknown, locale?: LocaleInput): string {
  const { summary, action } = toFriendlyError(input, locale);
  return action ? `${summary} ${action}` : summary;
}

function capitalize(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}
