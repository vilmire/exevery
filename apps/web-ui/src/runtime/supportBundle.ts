import { type Locale, trText } from '../i18n';
import { escapeHtml } from './escapeHtml';

export interface SupportBundleButtonOptions {
  creating?: boolean;
  testid?: string;
  className?: string;
  locale?: Locale;
}

/** "Create support report": saves one redacted zip and shows it in Finder. */
export function renderSupportBundleButtonHtml(opts?: SupportBundleButtonOptions): string {
  const creating = opts?.creating === true;
  const testid = opts?.testid ?? 'create-support-bundle-btn';
  const cls = opts?.className ?? 'btn-sm';
  const rawLabel = creating ? '지원 리포트 만드는 중…' : '지원 리포트 만들기';
  const label = opts?.locale ? trText(rawLabel, opts.locale) : trText(rawLabel);
  return `<button type="button" class="${escapeHtml(cls)}" data-action="create-support-bundle" data-testid="${escapeHtml(testid)}"${creating ? ' disabled' : ''}>${escapeHtml(label)}</button>`;
}

export type SupportBundleOutcome =
  | { instanceId: string; zipPath: string; revealed?: boolean; error?: undefined }
  | { instanceId: string; error: string; zipPath?: undefined };

export function renderSupportBundleResultHtml(
  outcome?: SupportBundleOutcome,
  testid = 'support-bundle-summary',
  locale?: Locale
): string {
  if (!outcome) return '';
  const tr = (raw: string) => (locale ? trText(raw, locale) : trText(raw));
  if (outcome.error !== undefined) {
    return `<div class="action-feedback is-error" data-testid="${escapeHtml(testid)}">${escapeHtml(tr('지원 리포트를 만들지 못했습니다.'))} ${escapeHtml(outcome.error)}</div>`;
  }
  return `<div class="live-log-export-summary support-bundle-summary" data-testid="${escapeHtml(testid)}"><div class="live-log-export-summary-main"><strong>${escapeHtml(tr('지원 리포트를 저장했습니다'))}:</strong> <code data-testid="support-bundle-path">${escapeHtml(outcome.zipPath)}</code></div><div class="live-log-export-summary-note">${escapeHtml(tr('저장하기 전에 개인 정보와 비밀 값을 지웠습니다. 이 파일을 지원 요청에 첨부하세요.'))}</div></div>`;
}
