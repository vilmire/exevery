import { toFriendlyError } from './errorCopy';

export function hasFailureRequiringLogLink(input: {
  instanceStatus?: string;
  sessionPhase?: string;
  sessionError?: { operation: string; message: string };
  feedbackCls?: string;
}): boolean {
  if (input.instanceStatus === 'install_failed') return true;
  if (input.sessionPhase === 'failed') return true;
  if (input.sessionError && input.sessionError.message) return true;
  if (input.feedbackCls === 'is-error') return true;
  return false;
}

export function extractDiagnosticLogDetails(input: {
  slug?: string;
  instanceId?: string;
  sessionError?: { operation: string; message: string };
  feedbackMessage?: string;
  diagnostics?: { log_bundle_path?: string; logs?: string[] };
}): { summary: string; logPath?: string; lines: string[] } {
  const rawError = input.feedbackMessage || input.sessionError?.message || '';
  const friendly = rawError ? toFriendlyError(rawError) : undefined;
  const logPath =
    friendly?.logPath ||
    (input.diagnostics?.log_bundle_path?.trim() ? input.diagnostics.log_bundle_path.trim() : undefined);
  const lines: string[] = [];
  if (input.instanceId) {
    lines.push(`Instance: ${input.instanceId}`);
  }
  if (input.sessionError?.operation) {
    lines.push(`Operation: ${input.sessionError.operation}`);
  }
  if (friendly?.summary) {
    lines.push(`Summary: ${friendly.summary}`);
  }
  if (friendly?.action) {
    lines.push(`Suggested Action: ${friendly.action}`);
  }
  if (input.diagnostics?.logs && input.diagnostics.logs.length > 0) {
    lines.push(...input.diagnostics.logs);
  }
  if (lines.length === 0) {
    lines.push('Diagnostic log ready. Check instance or runtime logs for details.');
  }
  return {
    summary: friendly?.summary || 'Diagnostic Log',
    logPath,
    lines,
  };
}

export type LiveLogFilterPill = 'all' | 'wine' | 'fex' | 'dxmt';

export interface LiveLogFilterPillDef {
  id: LiveLogFilterPill;
  koLabel: string;
  enLabel: string;
  testid: string;
}

export const LIVE_LOG_FILTER_PILLS: readonly LiveLogFilterPillDef[] = [
  { id: 'all', koLabel: '전체 (All)', enLabel: 'All', testid: 'log-filter-all' },
  { id: 'wine', koLabel: 'Wine', enLabel: 'Wine', testid: 'log-filter-wine' },
  { id: 'fex', koLabel: 'FEX', enLabel: 'FEX', testid: 'log-filter-fex' },
  { id: 'dxmt', koLabel: 'DXMT / Metal', enLabel: 'DXMT / Metal', testid: 'log-filter-dxmt' },
] as const;

export function sanitizeDiagnosticText(input: string): string {
  if (!input) return input;
  return input
    .replace(/\/Users\/(?!<redacted>|Shared\/)[^/\s"':)]+/g, '/Users/<redacted>')
    .replace(/\b(?:EXEVERY|EXEV|EXEVERY)(?:-[A-Z0-9]{2,}){2,}\b/gi, '<redacted-license-key>')
    .replace(/\bpdl_[A-Za-z0-9_-]+/g, 'pdl_<redacted>')
    .replace(/(Authorization:\s*Bearer\s+)[^\s"',;]+/gi, '$1<redacted-token>')
    .replace(
      /(X-Amz-(?:Signature|Credential|Security-Token)=)[^&\s"',;]+/gi,
      '$1<redacted-presigned>'
    )
    .replace(
      /("(?:license_key|signature_hex|payload_base64|api_key|secret|token|password|access_token|refresh_token)"\s*:\s*")[^"]*(")/gi,
      '$1<redacted>$2'
    )
    .replace(
      /\b((?:license_key|signature_hex|payload_base64|api_key|secret|token|password|access_token|refresh_token)\s*[:=]\s*"?)[^"\s,;]+("?)/gi,
      '$1<redacted>$2'
    );
}
