// Trusting a launcher's sign-in certificate, asked when the launcher is
// installed rather than found later in Settings.
//
// A launcher whose browser sign-in posts back to its own loopback HTTPS server
// (Battle.net: localbattle.net) makes that certificate when it is installed and
// first run; until a Mac trusts it, a browser sign-in never returns. The user
// chooses on the install form; once the certificate appears the app trusts it
// once, macOS still asks for their password, and a refusal is not retried (the
// Settings button stays). The trust itself is the shell's, pinned to the
// launcher's host name (ShellLauncherCertificates).

import type { AppState } from './state';
import type { AppInstance } from '../bridge/types';
import type { Item } from '../community/library';
import settings from './launcherSettings.json';
import { trText } from '../i18n';
import { notify } from './notifications';
import { installationKey } from './panelTarget';
import { refreshLauncherCertificates } from './sync';

const consentLabel = '설치가 끝나면 런처의 로그인 인증서를 이 Mac에서 신뢰합니다';
const consentNote = '브라우저로 로그인(Google·Apple 등)할 때 필요합니다. 인증서가 만들어지면 macOS가 암호를 묻습니다.';

// Only bundled settings can name a certificate. Community IDs identify posts.
export function recipeSignIn(state: AppState, item?: Item) {
  if (!state.bridge.trustLauncherCertificate || !item || !('official' in item)) return;
  const entry = settings.find(row => row.id === item.official);
  if (!entry?.certificate) return;
  return { id: entry.id, label: trText(consentLabel), note: trText(consentNote) };
}

// Wait for first launch to write the certificate. A refusal ends this request.
export async function trustAfterSetup(state: AppState, instance: AppInstance, id: string) {
  const key = installationKey(state, instance);
  const current = () => state.entries.some(e => e.instance && installationKey(state, e.instance) === key);
  const until = Date.now() + 120_000;
  while (current() && Date.now() < until && state.bridge.trustLauncherCertificate) {
    try {
      const result = await state.bridge.trustLauncherCertificate(id, instance.instance_id);
      if (!current()) return;
      if (!result.pending) {
        state.launcherCertificates = result;
        return;
      }
    } catch {
      break;
    }
    await new Promise(resolve => setTimeout(resolve, 3000));
  }
  if (current()) notify(trText('Sign-in certificates failed.'), 'error', { subject: instance.display_name });
}

const CONSENT_KEY = 'exevery.launcherCertTrustConsent';
/** Certificates this app session already tried to trust: one macOS prompt each. */
const attempted = new Set<string>();

function readConsent(): Set<string> {
  try {
    const raw = globalThis.localStorage?.getItem(CONSENT_KEY);
    const ids = raw ? (JSON.parse(raw) as unknown) : [];
    return new Set(Array.isArray(ids) ? ids.filter((x): x is string => typeof x === 'string') : []);
  } catch {
    return new Set();
  }
}

function writeConsent(ids: Set<string>): void {
  try {
    globalThis.localStorage?.setItem(CONSENT_KEY, JSON.stringify([...ids]));
  } catch {
    // Without storage the choice lasts this session only.
  }
}

export function setLauncherCertConsent(id: string, consent: boolean): void {
  const ids = readConsent();
  if (consent) ids.add(id);
  else ids.delete(id);
  writeConsent(ids);
  if (consent) attempted.delete(id);
}

/** Whether installing this catalog app makes a sign-in certificate the app knows how to trust. */
export function launcherCertIdForSlug(state: AppState, slug: string): string | undefined {
  if (!state.bridge.trustLauncherCertificate) return undefined;
  return settings.find(row => row.id === slug && row.certificate)?.id;
}

/** The choice on a launcher's install form; empty for any other app. */
export function renderLauncherCertConsentHtml(state: AppState, slug: string, checked = false): string {
  const id = launcherCertIdForSlug(state, slug);
  if (!id) return '';
  return `<label class="installer-consent" data-testid="launcher-cert-consent">
    <input type="checkbox" data-launcher-cert-consent="${id}"${checked ? ' checked' : ''}>
    <span>${trText(consentLabel)}</span>
  </label>
  <div class="installer-consent-note">${trText(consentNote)}</div>`;
}

/** Records the install form's choice; call when Install is pressed. */
export function recordLauncherCertConsent(form: HTMLElement): void {
  form.querySelectorAll<HTMLInputElement>('[data-launcher-cert-consent]').forEach((box) => {
    const id = box.dataset.launcherCertConsent;
    if (id) setLauncherCertConsent(id, box.checked);
  });
}

/**
 * Trusts each certificate the user agreed to on an install form, once it
 * exists and is not trusted yet. Does nothing (no request) while no consent
 * is pending.
 */
export async function trustConsentedLauncherCertificates(state: AppState): Promise<void> {
  const trust = state.bridge.trustLauncherCertificate;
  const consent = readConsent();
  if (!trust || consent.size === 0) return;
  await refreshLauncherCertificates(state);
  for (const cert of state.launcherCertificates?.certificates ?? []) {
    if (!consent.has(cert.id)) continue;
    if (cert.status === 'trusted') {
      setLauncherCertConsent(cert.id, false);
      continue;
    }
    if (cert.status !== 'untrusted' || attempted.has(cert.id)) continue;
    attempted.add(cert.id);
    try {
      state.launcherCertificates = await trust(cert.id);
      if (state.launcherCertificates.certificates.find((c) => c.id === cert.id)?.status === 'trusted') {
        setLauncherCertConsent(cert.id, false);
      }
    } catch {
      // Refused or cancelled at the macOS prompt: the Settings button remains.
    }
  }
}
