// Community recommendations (pinned highball-db snapshot) on a game's detail
// panel. Everything here describes; nothing writes. Apply builds an ordinary
// per-game override request — the same one changing the renderer or launch
// arguments by hand sends — and only when the user presses it.

import type {
  CommunityRecommendation,
  CommunitySourceInfo,
  ExecutableRegistration,
  GraphicsBackendType,
  SetContainerGameOverrideRequest,
} from '../bridge/types';
import { shell } from '../app/libraryRules.json';
import type { Messages } from '../i18n/types';

export type CommunityFeedback = { cls: 'is-success' | 'is-error' | 'is-info'; message: string };

function esc(str: string): string {
  return str.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c] ?? c));
}

// Older registrations keep client switches and game arguments together.
function splitArgs(args: readonly string[] = []) {
  const switches: Readonly<Record<string, number>> = shell.switches;
  const client: string[] = [], game: string[] = [];
  for (let i = 0; i < args.length; i++) {
    const key = args[i].trim().toLowerCase();
    if (!Object.hasOwn(switches, key)) game.push(args[i]);
    else {
      client.push(...args.slice(i, i + switches[key] + 1).map(arg => arg.trim()).filter(Boolean));
      i += switches[key];
    }
  }
  return {client, game};
}

export function launcherOwnsArgs(reg: Pick<ExecutableRegistration, 'path'>): boolean {
  const exe = (reg.path ?? '').replace(/\\/g, '/').split('/').pop() ?? '';
  return shell.ownsArgs.includes(exe.toLowerCase());
}

export function gameLaunchArgs(reg: Pick<ExecutableRegistration, 'args' | 'path'>): string[] {
  return launcherOwnsArgs(reg) ? [] : splitArgs(reg.args).game;
}

export function argsWithGameArgs(reg: Pick<ExecutableRegistration, 'args' | 'path'>, gameArgs: readonly string[]): string[] {
  if (launcherOwnsArgs(reg)) return [...(reg.args ?? [])];
  return [...splitArgs(reg.args).client, ...gameArgs];
}

/** Double quotes follow Windows backslash rules. Single quotes can group a
 * value at its start, but an apostrophe inside a name is literal. */
export function splitLaunchArgs(text: string): string[] | undefined {
  const args: string[] = [];
  let value = '';
  let quote = '';
  let started = false;
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (!quote && /\s/.test(ch)) {
      if (started) args.push(value);
      started = false;
      value = '';
      continue;
    }
    if (ch === '\\' && quote !== "'") {
      const start = i;
      while (text[i + 1] === '\\') i++;
      const count = i - start + 1;
      if (text[i + 1] === '"') {
        value += '\\'.repeat(Math.floor(count / 2));
        if (count % 2) value += text[++i];
      } else if (!quote && /\s/.test(text[i + 1] ?? '') && count === 1) {
        value += text[++i];
      } else value += '\\'.repeat(count);
    } else if (ch === quote) quote = '';
    else if (!quote && (ch === '"' || (ch === "'" && (!started || value.endsWith('='))))) quote = ch;
    else value += ch;
    started = true;
  }
  if (started) args.push(value);
  if (quote || args.some(arg => !arg.trim())) return undefined;
  return args;
}

export function joinLaunchArgs(args: readonly string[]): string {
  return args.map(arg => {
    if (arg && !/[\s"']|\\$/.test(arg)) return arg;
    const quoted = arg.replace(/(\\*)"/g, '$1$1\\"').replace(/(\\+)$/, '$1$1');
    return '"' + quoted + '"';
  }).join(' ');
}

function sameArgs(a: readonly string[], b: readonly string[]): boolean {
  return a.length === b.length && a.every((v, i) => v === b[i]);
}

/** What a recommendation can set on Exevery: an available renderer and launch args. */
export function applicableValues(rec: CommunityRecommendation): {
  backend?: GraphicsBackendType;
  launchArgs: string[];
} {
  const entry = rec.entry;
  if (!entry) return { launchArgs: [] };
  const backend = entry.renderer?.available ? entry.renderer.backend : undefined;
  return { backend, launchArgs: [...(entry.launch_args ?? [])] };
}

/**
 * The override request Apply sends, or null when there is nothing to change.
 * Only the fields that differ are named, so Apply never touches a setting the
 * recommendation does not speak to.
 */
export function buildCommunityApplyRequest(
  instanceId: string,
  reg: ExecutableRegistration,
  rec: CommunityRecommendation,
): SetContainerGameOverrideRequest | null {
  const { backend, launchArgs } = applicableValues(rec);
  const req: SetContainerGameOverrideRequest = { instance_id: instanceId, registration_id: reg.id };
  let changed = false;
  if (backend && reg.launch_override?.graphics_backend !== backend) {
    req.graphics_backend = backend;
    changed = true;
  }
  if (launchArgs.length > 0 && !launcherOwnsArgs(reg) && !sameArgs(gameLaunchArgs(reg), launchArgs)) {
    req.args = argsWithGameArgs(reg, launchArgs);
    changed = true;
  }
  return changed ? req : null;
}

function provenanceLabel(m: Messages['community'], kind: string): string {
  switch (kind) {
    case 'maintainer_verified':
      return m.provenanceVerified;
    case 'upstream_report':
      return m.provenanceUpstream;
    case 'blocked':
      return m.provenanceBlocked;
    default:
      return m.provenanceCommunity;
  }
}

function rendererName(raw: string): string {
  switch (raw.toLowerCase()) {
    case 'dxmt':
      return 'DXMT';
    case 'dxvk':
      return 'DXVK';
    case 'wined3d':
      return 'WineD3D';
    case 'd3dmetal':
      return 'D3DMetal';
    case 'vkd3d':
      return 'VKD3D';
    default:
      return raw;
  }
}

/** Text written by the community, shown as written. */
function upstreamText(text: string, cls: string): string {
  return `<span class="${cls}" lang="en" translate="no">${esc(text)}</span>`;
}

export function renderCommunityRecommendationHtml(opts: {
  rec: CommunityRecommendation;
  reg: ExecutableRegistration;
  source?: CommunitySourceInfo;
  messages: Messages['community'];
  busy: boolean;
  feedback?: CommunityFeedback;
}): string {
  const { rec, reg, source, messages: m, busy, feedback } = opts;
  const entry = rec.entry;
  if (!entry || entry.status === 'blocked-anticheat') return '';
  const commit = source?.commit ? source.commit.slice(0, 7) : '';
  const sourceHtml = `<div class="community-rec-source">${esc(m.sourceLine(commit))}</div>`;
  const feedbackHtml = feedback
    ? `<div class="action-feedback ${feedback.cls}" data-testid="community-rec-feedback">${esc(feedback.message)}</div>`
    : '';

  const badgeCls = entry.provenance_kind === 'maintainer_verified' ? 'is-verified' : entry.provenance_kind === 'blocked' ? 'is-blocked' : 'is-community';
  const lastVerified = entry.last_verified ? m.lastVerified(entry.last_verified) : m.notVerified;

  // A renderer Exevery does not ship is left out, not shown as missing.
  const r = entry.renderer?.available ? entry.renderer : undefined;
  const rendererRowHtml = r
    ? `<div class="community-rec-row"><span class="community-rec-key">${esc(m.renderer)}</span><span class="community-rec-value">${esc(rendererName(r.upstream))}</span></div>`
    : '';
  const argsHtml = entry.launch_args.length
    ? `<code class="community-rec-value" translate="no">${esc(joinLaunchArgs(entry.launch_args))}</code>`
    : `<span class="community-rec-value is-empty">${esc(m.none)}</span>`;
  const extras = [
    ...(entry.env ?? []).map((e) => `${e.name}=${e.value}`),
    ...(entry.dll_overrides ?? []).map((d) => `WINEDLLOVERRIDES: ${d}`),
  ];
  const extrasHtml = extras.length
    ? `<div class="community-rec-row"><span class="community-rec-key">${esc(m.extraSettings)}</span>
        <ul class="community-rec-extras">${extras.map((x) => `<li><code translate="no">${esc(x)}</code></li>`).join('')}</ul></div>`
    : '';
  const droppedSettingsHtml = entry.dropped_settings > 0
    ? `<div class="community-rec-dropped">${esc(m.droppedSettings(entry.dropped_settings))}</div>`
    : '';

  const issuesHtml = entry.known_issues.length
    ? `<details class="community-rec-issues" data-testid="community-rec-issues">
        <summary>${esc(m.knownIssues(entry.known_issues.length))}</summary>
        <ul>${entry.known_issues
          .map(
            (i) => `<li>${upstreamText(i.symptom, 'community-issue-symptom')}${
              i.cause ? `<div><span class="community-rec-key">${esc(m.cause)}</span> ${upstreamText(i.cause, 'community-issue-cause')}</div>` : ''
            }${i.fix ? `<div><span class="community-rec-key">${esc(m.fix)}</span> ${upstreamText(i.fix, 'community-issue-fix')}</div>` : ''}</li>`,
          )
          .join('')}</ul>
      </details>`
    : '';

  const applyReq = buildCommunityApplyRequest('', reg, rec);
  const { backend, launchArgs } = applicableValues(rec);
  const nothingApplicable = !backend && launchArgs.length === 0;
  const applyHtml = nothingApplicable
    ? `<div class="community-rec-hint">${esc(m.nothingToApply)}</div>`
    : applyReq
      ? `<div class="community-rec-actions">
          <button type="button" class="btn-sm btn-primary" data-community-apply="${esc(reg.id)}" data-testid="community-rec-apply-${esc(reg.id)}"${busy ? ' disabled' : ''}>${esc(busy ? m.applying : m.apply)}</button>
          <span class="community-rec-hint">${esc(m.applyHint)}</span>
        </div>`
      : `<div class="community-rec-hint" data-testid="community-rec-already-${esc(reg.id)}">${esc(m.alreadyApplied)}</div>`;

  return `<section class="community-rec" data-testid="community-rec-${esc(reg.id)}">
    <div class="community-rec-head">
      <span class="section-label">${esc(m.title)}</span>
      <span class="community-rec-badge ${badgeCls}" data-testid="community-rec-provenance">${esc(provenanceLabel(m, entry.provenance_kind))}</span>
      <span class="community-rec-date">${esc(lastVerified)}</span>
    </div>
    ${rendererRowHtml}
    <div class="community-rec-row"><span class="community-rec-key">${esc(m.launchArgs)}</span>${argsHtml}</div>
    ${extrasHtml}
    ${droppedSettingsHtml}
    ${entry.provenance ? `<details class="community-rec-provenance" data-testid="community-rec-provenance-details"><summary>${esc(m.provenanceDetails)}</summary>${upstreamText(entry.provenance, 'community-provenance-text')}</details>` : ''}
    ${issuesHtml}
    ${applyHtml}
    ${feedbackHtml}
    ${sourceHtml}
  </section>`;
}
