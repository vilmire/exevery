// Install and launch progress, on a tile, in the sidebar and in an app's sheet.

import type {
  AppInstance,
  CustomInstallPhase,
  RuntimeByteProgress,
  RuntimeInstallPhase,
} from '../bridge/types';
import { trText } from '../i18n';
import { escapeHtml } from './escapeHtml';
import type { LibraryOpenSessionState } from './openSessionState';

// Only set the offset on new content. Changing it on a live bar would move it twice.
export function syncLoopAnimations(content: HTMLElement) {
  if (typeof performance !== 'undefined') {
    content.style.setProperty('--ex-anim-sync', `-${Math.round(performance.now())}ms`);
  }
}

export const UNIFIED_INSTALL_STAGE_ORDER = [
  'preparing',
  'staging',
  'fetching_installer',
  'running_installer',
  'verifying',
  'finalizing',
] as const;

export type UnifiedInstallStageName = (typeof UNIFIED_INSTALL_STAGE_ORDER)[number];

export const runtimeInstallPhaseLabels: Record<RuntimeInstallPhase, string> = {
  runtime_downloading: 'Downloading Windows runtime…',
  runtime_verifying: 'Verifying Windows runtime…',
  runtime_checking_space: 'Checking space for the Windows runtime…',
  runtime_unpacking: 'Unpacking Windows runtime…',
  runtime_checking_archive: 'Checking runtime archive contents…',
  runtime_extracting: 'Extracting Windows runtime files…',
  runtime_activating: 'Activating Windows runtime…',
  dotnet_downloading: 'Downloading Microsoft .NET…',
  dotnet_installing: 'Installing Microsoft .NET (about 2 minutes)…',
};
export const installPhaseCopy: Record<CustomInstallPhase, string> = {
  downloading: '공식 설치 파일을 다운로드하는 중…',
  queued: 'Waiting to install…',
  preparing: 'Preparing Windows runtime…',
  ...runtimeInstallPhaseLabels,
  starting: 'Starting Windows installer…',
  installing: 'Installing…',
  ready_to_finish: 'Windows installer finished',
  finishing: 'Finishing installation…',
  cancelling: 'Cancelling installation…',
};
export const runtimeInstallStageLabels = {
  ...runtimeInstallPhaseLabels,
  running_installer: 'Starting Windows installer…',
} as const;
export type ObservedInstallStage = keyof typeof runtimeInstallStageLabels;

export const UNIFIED_INSTALL_STAGE_LABELS: Record<UnifiedInstallStageName, string> = {
  preparing: 'Preparing instance',
  staging: 'Staging profile',
  fetching_installer: 'Fetching installer',
  running_installer: 'Running installer',
  verifying: 'Verifying installation',
  finalizing: 'Finalizing',
};

export interface UnifiedProgressInput {
  slug: string;
  session: LibraryOpenSessionState;
  instanceStatus?: AppInstance['status'];
  installStage?: UnifiedInstallStageName;
  installMessage?: string;
  observedInstallStages?: ObservedInstallStage[];
  observedInstallBytes?: RuntimeByteProgress;
  rawInstall?: boolean;
  readyToFinish?: boolean;
  startedAtMs?: number;
  nowMs?: number;
  /** The bridge's word that a launched app has no window on screen yet. */
  launchPhase?: AppInstance['launch_phase'];
  launchStartedAtMs?: number;
}

export interface UnifiedProgressDescriptor {
  workflow: 'install' | 'launch';
  step: number;
  totalSteps: number;
  percent: number;
  stageLabel: string;
  statusBadge: string;
  elapsedBadge: string;
  observedInstallStages?: ObservedInstallStage[];
  observedInstallBytes?: RuntimeByteProgress;
  updatingEnvironment?: boolean;
  indeterminate?: boolean;
  readyToFinish?: boolean;
}

export function renderRuntimeBytes(bytes: RuntimeByteProgress | undefined, label: string, showIndeterminate = false): string {
  if (!bytes || !Number.isSafeInteger(bytes.completed) || !Number.isSafeInteger(bytes.total)
    || bytes.total <= 0 || bytes.completed < 0 || bytes.completed > bytes.total) {
    return showIndeterminate
      ? `<div class="install-indeterminate" role="progressbar" aria-label="${escapeHtml(label)}" data-testid="install-indeterminate"></div>`
      : '';
  }
  const percent = Math.floor(bytes.completed / bytes.total * 100);
  const units = new Intl.NumberFormat(undefined, { style: 'unit', unit: 'megabyte', maximumFractionDigits: 1 });
  return `<div class="runtime-byte-progress" data-testid="runtime-byte-progress">
    <progress aria-label="${escapeHtml(label)}" value="${bytes.completed}" max="${bytes.total}"></progress>
    <span>${units.format(bytes.completed / 1e6)} / ${units.format(bytes.total / 1e6)} · ${percent}%</span>
  </div>`;
}

export function formatElapsedBadge(startedAtMs?: number, nowMs = Date.now(), fallbackStatus = 'Starting…'): string {
  if (!startedAtMs || startedAtMs <= 0 || nowMs < startedAtMs) {
    return fallbackStatus;
  }
  const elapsedSec = Math.max(1, Math.round((nowMs - startedAtMs) / 1000));
  if (elapsedSec < 60) {
    return `${elapsedSec}s`;
  }
  const mins = Math.floor(elapsedSec / 60);
  const secs = elapsedSec % 60;
  return `${mins}m ${secs}s`;
}

/**
 * Time-driven launch progress. It eases toward 96% (about two thirds of the
 * way at 20 s) and never reaches it, so a slow start still moves and the bar
 * only completes when the window is actually up. Preparing stops at 70%, and
 * waiting for the window starts no lower than 72%.
 */
export function launchProgressPercent(startedAtMs: number | undefined, nowMs: number, waitingForWindow: boolean): number {
  const elapsedSec = startedAtMs && nowMs > startedAtMs ? (nowMs - startedAtMs) / 1000 : 0;
  const eased = 4 + 92 * (1 - Math.exp(-elapsedSec / 20));
  return waitingForWindow ? Math.min(96, Math.max(72, eased)) : Math.min(70, eased);
}

export function resolveUnifiedProgress(input: UnifiedProgressInput): UnifiedProgressDescriptor | null {
  if (input.launchPhase === 'updating_environment') {
    return {
      workflow: input.installStage || input.instanceStatus === 'installing' ? 'install' : 'launch',
      step: 1, totalSteps: 1, percent: 0, indeterminate: true, updatingEnvironment: true,
      stageLabel: 'Updating Windows environment…', statusBadge: '', elapsedBadge: '',
    };
  }

  // An installation in progress
  if (input.installStage || input.instanceStatus === 'installing') {
    const readyToFinish = input.readyToFinish;
    const observedInstallStages = readyToFinish ? undefined : input.observedInstallStages;
    const observed = observedInstallStages?.at(-1);
    const stage: UnifiedInstallStageName = input.installStage ?? 'preparing';
    const totalSteps = UNIFIED_INSTALL_STAGE_ORDER.length;
    const idx = Math.max(0, UNIFIED_INSTALL_STAGE_ORDER.indexOf(stage));
    const step = idx + 1;
    const bytes = readyToFinish ? undefined : input.observedInstallBytes;
    const percent = bytes && bytes.total > 0 ? bytes.completed / bytes.total * 100 : 0;
    const baseLabel = UNIFIED_INSTALL_STAGE_LABELS[stage] ?? 'Preparing instance';
    const detail = input.installMessage?.trim();
    const stageLabel = readyToFinish ? installPhaseCopy.ready_to_finish
      : observed ? runtimeInstallStageLabels[observed] : input.rawInstall ? 'Installing…'
      : detail ? `${baseLabel} — ${detail}` : `${baseLabel}…`;
    const statusBadge = `Step ${step}/${totalSteps}`;
    const elapsedBadge = formatElapsedBadge(input.startedAtMs, input.nowMs, 'Installing…');
    return {
      workflow: 'install',
      step,
      totalSteps,
      percent,
      stageLabel,
      statusBadge,
      elapsedBadge,
      observedInstallStages,
      observedInstallBytes: bytes,
      readyToFinish,
      indeterminate: !readyToFinish && !bytes,
    };
  }

  // A 3D Metal launch, from the click until the app's window is on screen. A
  // cold start can show nothing for 40 s, so progress follows the clock rather
  // than the few signals there are.
  if (input.session.phase === 'opening' || input.launchPhase) {
    const totalSteps = 2;
    const waitingForWindow = input.launchPhase === 'starting_app';
    const step = waitingForWindow ? 2 : 1;
    const startedAtMs = input.launchStartedAtMs ?? input.startedAtMs;
    const nowMs = input.nowMs ?? Date.now();
    return {
      workflow: 'launch',
      step,
      totalSteps,
      percent: launchProgressPercent(startedAtMs, nowMs, waitingForWindow),
      stageLabel: waitingForWindow ? 'Waiting for the app window…' : 'Preparing Windows environment…',
      statusBadge: `Step ${step}/${totalSteps}`,
      elapsedBadge: formatElapsedBadge(startedAtMs, nowMs, 'Starting…'),
    };
  }

  return null;
}

export const busyRing = '<span class="open-spinner" aria-hidden="true"></span>';

export function renderUnifiedProgressHtml(
  desc: UnifiedProgressDescriptor,
  slug: string,
  variant: 'banner' | 'tile' | 'sidebar' = 'banner'
): string {
  const value = Math.max(0, Math.min(100, Math.round(desc.percent)));
  const safeSlug = escapeHtml(slug);
  if (desc.updatingEnvironment) {
    const label = escapeHtml(trText(desc.stageLabel));
    if (desc.workflow === 'install' && variant === 'sidebar') {
      return `<span class="sidebar-unified-progress" role="status">${label}</span>`;
    }
    return `<span class="environment-update" data-workflow="${desc.workflow}" role="status" aria-label="${label}">${busyRing}</span>`;
  }
  if (desc.readyToFinish && variant === 'sidebar') {
    return `<span class="sidebar-unified-progress status-install-progress" data-testid="sidebar-progress-${safeSlug}" data-workflow="install">
      <span class="sidebar-unified-progress-head"><span class="sidebar-progress-pct">${escapeHtml(trText('Finish installation'))}</span></span>
    </span>`;
  }
  if (desc.workflow === 'install' && variant === 'sidebar') {
    return `<span class="sidebar-unified-progress status-install-progress" data-testid="sidebar-progress-${safeSlug}" data-workflow="install">
      <span class="sidebar-unified-progress-head"><span class="sidebar-progress-pct">${desc.indeterminate ? escapeHtml(trText('Installing…')) : `${value}%`}</span></span>
      <span class="sidebar-unified-progress-track${desc.indeterminate ? ' is-indeterminate' : ''}" aria-hidden="true">
        <span class="sidebar-unified-progress-fill"${desc.indeterminate ? '' : ` style="width: ${value}%"`}></span>
      </span>
    </span>`;
  }
  if (desc.workflow === 'install') {
    const labels = (desc.observedInstallStages ?? []).map((stage) => trText(runtimeInstallStageLabels[stage]));
    const label = trText(desc.stageLabel);
    return `<div class="tile-unified-progress" data-testid="${variant === 'banner' ? 'open' : variant}-progress-${safeSlug}" data-workflow="install" role="status">
      <div>${escapeHtml(label)}</div>
      ${renderRuntimeBytes(desc.observedInstallBytes, label, !desc.readyToFinish)}
      ${labels.length < 2 ? '' : `<ol class="install-runtime-phases">${labels.map((label, index) =>
        `<li${index === labels.length - 1 ? ' aria-current="step"' : ''}>${escapeHtml(label.replace(/(?:…|\.\.\.)$/, ''))}</li>`).join('')}</ol>`}
    </div>`;
  }
  if (variant === 'tile') {
    return `
      <div class="tile-unified-progress" data-testid="tile-progress-${safeSlug}" data-workflow="${desc.workflow}" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${value}">
        <div class="tile-unified-progress-head">
          <span class="tile-progress-step">${desc.step}/${desc.totalSteps}</span>
          <span class="tile-progress-pct">${value}%</span>
        </div>
        <div class="tile-unified-progress-track">
          <div class="tile-unified-progress-fill" style="width: ${value}%"></div>
        </div>
        <div class="tile-unified-progress-stage">${escapeHtml(trText(desc.stageLabel))}</div>
      </div>
    `;
  }
  if (variant === 'sidebar') {
    return `
      <div class="sidebar-unified-progress" data-testid="sidebar-progress-${safeSlug}" data-workflow="${desc.workflow}" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${value}">
        <div class="sidebar-unified-progress-head">
          <span class="sidebar-progress-badge">${escapeHtml(trText(desc.statusBadge))}</span>
          <span class="sidebar-progress-pct">${value}%</span>
        </div>
        <div class="sidebar-unified-progress-track">
          <div class="sidebar-unified-progress-fill" style="width: ${value}%"></div>
        </div>
      </div>
    `;
  }
  return `
    <div class="open-progress unified-progress" data-testid="open-progress-${safeSlug}" data-workflow="${desc.workflow}" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${value}">
      <div class="open-progress-row">
        ${busyRing}
        <span class="open-progress-badge" data-testid="open-progress-badge-${safeSlug}">${escapeHtml(trText(desc.statusBadge))}</span>
        <span class="open-progress-label">${escapeHtml(trText(desc.stageLabel))}</span>
        <span class="open-progress-elapsed" data-testid="open-progress-elapsed-${safeSlug}">${escapeHtml(desc.elapsedBadge)}</span>
        <span class="open-progress-value">${value}%</span>
      </div>
      <div class="open-progress-track"><div class="open-progress-fill" style="width: ${value}%"></div></div>
    </div>
  `;
}
