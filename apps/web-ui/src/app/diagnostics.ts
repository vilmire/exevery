import { trText } from '../i18n';
import { friendlyErrorMessage } from '../runtime/errorCopy';
import { LIVE_LOG_FILTER_PILLS, type LiveLogFilterPill, sanitizeDiagnosticText } from '../runtime/diagnosticLog';
import { reportButton, reportResult, wireReport } from './reporter';
import { type AppState } from './state';
import { localizedAppName, unfinishedInstallLabel } from './appModel';
import { actionFailedMessage, esc } from './uiKit';
import { render } from './render';
import { afterScrolling } from './scrollRefresh';

/** "Create support report": exevery-core writes one redacted zip, the shell saves it to Downloads and shows it in Finder. */
export async function doCreateSupportBundle(state: AppState, root: HTMLElement, instanceId: string): Promise<void> {
  if (!state.bridge.createSupportBundle || state.supportBundleCreatingFor) return;
  state.supportBundleCreatingFor = instanceId;
  state.supportBundleOutcome = undefined;
  render(root, state);
  try {
    const result = await state.bridge.createSupportBundle({ instance_id: instanceId, reveal_in_finder: true });
    state.supportBundleOutcome = { instanceId, zipPath: result.zip_path, revealed: result.revealed };
  } catch (err) {
    state.supportBundleOutcome = { instanceId, error: friendlyErrorMessage(err) };
  } finally {
    state.supportBundleCreatingFor = undefined;
    render(root, state);
  }
}

// ── Live log drawer and bundle export ─────────────────────────────────────────

export async function refreshLiveDiagnosticLogs(state: AppState, root: HTMLElement, passive = false): Promise<void> {
  if (state.liveLogPaused) return;
  if (!state.bridge.getLiveDiagnosticLogs) return;
  const requestId = (state.liveLogRequestId ?? 0) + 1;
  state.liveLogRequestId = requestId;
  const paint = (draw: () => void) => passive ? afterScrolling(root, draw) : draw();
  try {
    const source = state.liveLogSourceFilter ?? 'all';
    const res = await state.bridge.getLiveDiagnosticLogs({ source, tail: 200, instance_id: state.liveLogInstanceId });
    if (requestId !== state.liveLogRequestId || state.liveLogPaused) return;
    const entries = res.entries.map((entry) => ({
      ...entry,
      line: sanitizeDiagnosticText(entry.line),
    }));
    if (!state.liveLogError && JSON.stringify(state.liveLogEntries) === JSON.stringify(entries)) return;
    state.liveLogEntries = entries;
    state.liveLogError = undefined;
    paint(() => {
      // Follow the reader's latest position, not the one at response time.
      const box = root.querySelector<HTMLElement>('[data-testid="live-log-drawer-output"]');
      const follow = !box || box.scrollHeight - box.scrollTop - box.clientHeight < 16;
      render(root, state);
      const updated = root.querySelector<HTMLElement>('[data-testid="live-log-drawer-output"]');
      if (updated && updated !== box && follow) updated.scrollTop = updated.scrollHeight;
    });
  } catch (err) {
    if (requestId !== state.liveLogRequestId || state.liveLogPaused) return;
    state.liveLogError = friendlyErrorMessage(err);
    paint(() => render(root, state));
  }
}

function getFilteredLiveLogLines(state: AppState): string[] {
  const sourceFilter: LiveLogFilterPill = state.liveLogSourceFilter ?? 'all';
  const entries = state.liveLogEntries ?? [];
  if (entries.length > 0) {
    const filtered =
      sourceFilter === 'all'
        ? entries
        : entries.filter((e) => e.source.toLowerCase() === sourceFilter);
    return filtered.map((e) => `[${e.source.toUpperCase()}] (${e.file}) ${sanitizeDiagnosticText(e.line)}`);
  }
  return [];
}

export function renderLiveLogDrawer(state: AppState, root: HTMLElement): HTMLElement {
  const isOpen = state.liveLogDrawerOpen === true;
  const activeFilter: LiveLogFilterPill = state.liveLogSourceFilter ?? 'all';
  const isPaused = state.liveLogPaused === true;
  const isExporting = state.liveLogExporting === true;
  const lines = getFilteredLiveLogLines(state);
  const exportRes = state.liveLogExportResult;

  const drawer = document.createElement('section');
  drawer.className = `live-log-drawer${isOpen ? ' is-open' : ' is-collapsed'}`;
  drawer.dataset.testid = 'live-log-drawer';
  if (isOpen && state.activePage === 'library' && state.libraryDetailOpen) {
    drawer.setAttribute('role', 'dialog');
    drawer.setAttribute('aria-modal', 'true');
    drawer.setAttribute('aria-label', trText('진단 로그'));
    if (!root.querySelector('.live-log-drawer')) {
      queueMicrotask(() => drawer.querySelector<HTMLButtonElement>('.live-log-drawer-toggle')?.focus({ preventScroll: true }));
    }
  }

  const filterPillsHtml = LIVE_LOG_FILTER_PILLS.map((pill) => {
    const isActive = pill.id === activeFilter;
    return `<button type="button" class="live-log-filter-pill${isActive ? ' is-active' : ''}" data-log-filter="${pill.id}" data-testid="${pill.testid}" aria-pressed="${isActive ? 'true' : 'false'}">${esc(pill.koLabel)}</button>`;
  }).join('');

  const exportedBannerHtml = exportRes
    ? `<div class="live-log-export-summary" data-testid="exported-bundle-summary">
        <div class="live-log-export-summary-main">
          <strong>Sanitized Bundle:</strong> <code data-testid="exported-bundle-path">${esc(exportRes.archive_path || exportRes.bundle_dir)}</code>
          <span class="badge badge-verified" style="margin-left:6px">Sanitized (${exportRes.included_files.length} files)</span>
        </div>
        <div class="live-log-export-summary-actions">
          ${state.bridge.openInFinder ? `<button type="button" class="btn-sm" data-action="reveal-exported-bundle" data-testid="reveal-exported-bundle-btn">Finder에서 번들 보기</button>` : ''}
        </div>
      </div>`
    : '';

  const supportReportBannerHtml = reportResult(state, 'support-report-summary');
  const apps = state.entries.filter((entry) => entry.instance);
  const failures = apps.filter((entry) => unfinishedInstallLabel(entry.instance!) === 'Install failed')
    .sort((a, b) => (b.instance?.updated_at ?? '').localeCompare(a.instance?.updated_at ?? '')).slice(0, 4);
  const failureButtons = failures.map((entry) =>
    `<button type="button" class="btn-sm" data-diagnostic-instance="${esc(entry.instance!.instance_id)}">${esc(localizedAppName(entry.app, entry.instance))} · ${esc(trText('Install failed'))}</button>`).join('');

  const bodyHtml = isOpen
    ? `
      <div class="live-log-drawer-body" data-testid="live-log-drawer-body">
        ${failureButtons ? `<div class="diagnostic-recent-failures"><span>Recent installation failures</span>${failureButtons}</div>` : ''}
        ${supportReportBannerHtml}
        ${exportedBannerHtml}
        ${state.liveLogError ? `<div class="action-feedback is-error" data-testid="live-log-drawer-error">${esc(state.liveLogError)}</div>` : ''}
        <pre class="live-log-drawer-pre" data-testid="live-log-drawer-output" tabindex="0"><code>${esc(lines.length > 0 ? lines.join('\n') : trText('No saved logs match these filters.'))}</code></pre>
        <span class="live-log-privacy-note" data-testid="log-drawer-privacy-note">인증 토큰·개인 파일 경로는 자동 마스킹됩니다</span>
      </div>
    `
    : '';

  drawer.innerHTML = `
    <div class="live-log-drawer-bar">
      <div class="live-log-drawer-left">
        <button type="button" class="live-log-drawer-toggle" data-action="toggle-live-log-drawer" data-testid="live-log-drawer-toggle" aria-expanded="${isOpen ? 'true' : 'false'}">
          <span class="status-dot ${isPaused ? 'is-starting' : 'is-running'}" aria-hidden="true"></span>
          <span class="live-log-drawer-title">진단 로그</span>
          <span class="live-log-drawer-chevron" aria-hidden="true">${isOpen ? '▾' : '▴'}</span>
        </button>
        <select class="detail-inline-select" data-testid="diagnostic-app-filter" aria-label="Filter logs by app">
          <option value="">All apps</option>
          ${apps.map((entry) => {
            const label = localizedAppName(entry.app, entry.instance);
            const status = unfinishedInstallLabel(entry.instance!);
            return `<option value="${esc(entry.instance!.instance_id)}"${entry.instance!.instance_id === state.liveLogInstanceId ? ' selected' : ''}>${esc(status ? `${label} · ${trText(status)}` : label)}</option>`;
          }).join('')}
        </select>
        <div class="live-log-filter-group" role="toolbar" aria-label="Log source filters">
          ${filterPillsHtml}
        </div>
      </div>
      <div class="live-log-drawer-right">
        <div class="live-log-drawer-controls">
          ${isOpen
            ? `<button type="button" class="btn-sm" data-action="log-drawer-pause" data-testid="log-drawer-pause-btn">${esc(isPaused ? '실시간 재개' : '일시정지')}</button>
          <button type="button" class="btn-sm" data-action="log-drawer-copy" data-testid="log-drawer-copy-btn"${lines.length ? '' : ' disabled'}>${esc(state.liveLogCopyFeedback ? '복사됨' : '복사')}</button>`
            : ''}
          <details class="quick-menu diagnostic-actions">
            <summary class="btn-sm">More actions</summary>
            <div class="quick-menu-list">
              <button type="button" class="quick-menu-item" data-action="export-diagnostics-bundle" data-testid="export-diagnostics-bundle-btn"${isExporting ? ' disabled' : ''}>${esc(isExporting ? '번들 내보내는 중…' : '진단 번들 내보내기')}</button>
              ${reportButton(state, 'send-support-report-btn', 'quick-menu-item')}
            </div>
          </details>
        </div>
      </div>
    </div>
    ${bodyHtml}
  `;

  drawer.querySelector<HTMLButtonElement>('[data-action="toggle-live-log-drawer"]')?.addEventListener('click', () => {
    state.liveLogDrawerOpen = !state.liveLogDrawerOpen;
    if (state.liveLogDrawerOpen && (!state.liveLogEntries || state.liveLogEntries.length === 0)) {
      void refreshLiveDiagnosticLogs(state, root);
    }
    render(root, state);
  });

  const selectApp = (id: string | undefined): void => {
    state.liveLogInstanceId = id;
    state.liveLogEntries = undefined;
    state.liveLogPaused = false;
    void refreshLiveDiagnosticLogs(state, root);
    render(root, state);
  };
  drawer.querySelector<HTMLSelectElement>('[data-testid="diagnostic-app-filter"]')?.addEventListener('change', (event) => {
    selectApp((event.currentTarget as HTMLSelectElement).value || undefined);
  });
  drawer.querySelectorAll<HTMLButtonElement>('[data-diagnostic-instance]').forEach((button) =>
    button.addEventListener('click', () => selectApp(button.dataset.diagnosticInstance)));
  drawer.querySelectorAll<HTMLButtonElement>('[data-log-filter]').forEach((btn) => {
    btn.addEventListener('click', () => {
      const nextFilter = (btn.dataset.logFilter as LiveLogFilterPill) || 'all';
      state.liveLogSourceFilter = nextFilter;
      state.liveLogDrawerOpen = true;
      void refreshLiveDiagnosticLogs(state, root);
      render(root, state);
    });
  });

  drawer.querySelector<HTMLButtonElement>('[data-action="log-drawer-pause"]')?.addEventListener('click', () => {
    state.liveLogPaused = !state.liveLogPaused;
    if (!state.liveLogPaused && state.liveLogDrawerOpen) {
      void refreshLiveDiagnosticLogs(state, root);
    }
    render(root, state);
  });

  drawer.querySelector<HTMLButtonElement>('[data-action="log-drawer-copy"]')?.addEventListener('click', async () => {
    const text = getFilteredLiveLogLines(state).join('\n');
    try {
      await globalThis.navigator?.clipboard?.writeText?.(text);
    } catch {
      // The clipboard can be unavailable.
    }
    state.liveLogCopyFeedback = true;
    render(root, state);
    setTimeout(() => {
      state.liveLogCopyFeedback = false;
      render(root, state);
    }, 1500);
  });

  drawer.querySelector<HTMLButtonElement>('[data-action="export-diagnostics-bundle"]')?.addEventListener('click', async () => {
    if (!state.bridge.exportDiagnosticsBundle || state.liveLogExporting) return;
    state.liveLogExporting = true;
    state.liveLogDrawerOpen = true;
    state.liveLogError = undefined;
    render(root, state);
    try {
      const activeEntry = state.entries.find((e) => e.app.slug === state.selectedSlug);
      const instanceId = state.liveLogInstanceId ?? activeEntry?.instance?.instance_id ?? state.selectedContainerInstanceId;
      state.liveLogExportResult = await state.bridge.exportDiagnosticsBundle({
        instance_id: instanceId,
      });
      if (!state.liveLogEntries || state.liveLogEntries.length === 0) {
        await refreshLiveDiagnosticLogs(state, root);
      }
    } catch (err) {
      state.liveLogError = actionFailedMessage('Export diagnostics bundle', err);
    } finally {
      state.liveLogExporting = false;
      render(root, state);
    }
  });

  drawer.querySelector<HTMLButtonElement>('[data-action="reveal-exported-bundle"]')?.addEventListener('click', () => {
    const targetPath = state.liveLogExportResult?.archive_path || state.liveLogExportResult?.bundle_dir;
    if (targetPath && state.bridge.openInFinder) {
      void state.bridge.openInFinder(targetPath);
    }
  });

  wireReport(drawer, state, root);

  return drawer;
}
