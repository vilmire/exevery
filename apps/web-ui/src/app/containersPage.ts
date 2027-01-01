import { scanGames } from './gameScan';
import { offersDirectLaunch } from './launcherPolicy';
import { menuTarget } from './menuTarget';
import { panelTarget } from './panelTarget';
import { confirmDotnet, reviewOperation } from './operationReview';
import { openSearchItem } from './settingsNavigation';
import { installReviewedComponent } from '../community/installed';
import { driveCreator, driveManagement, driveSize, sharedSetupSize } from './windowsDrives';
import { reportButton, reportResult, wireReport } from './reporter';
import { access } from './access';
import { t, trText } from '../i18n';
import { renderNameEditor } from './appearance';
import { renderLoopbackAliases } from './loopbackAliases';
import {
  shaderMemoryChoiceOf,
  shaderMemoryLimitFromInput,
  type ShaderMemoryChoice,
} from '../runtime/shaderMemoryLimit';
import { renderGraphicsMemoryControl, wireGraphicsMemoryControl } from './graphicsMemory';
import { processorRows } from './processorSettings';
import { closeLauncherChoices } from '../runtime/closeLauncher';
import { linkBrowserChoices } from '../runtime/linkBrowser';
import type {
  CpuClock,
  CpuCores,
  ContainerConfig,
  AppInstance,
  ExecutableRegistration,
  GoneGame,
  InstalledProgram,
  GraphicsBackendType,
  SetContainerConfigRequest,
  WineSyncMode,
} from '../bridge/types';
import { extractDiagnosticLogDetails } from '../runtime/diagnosticLog';
import { isWineTool, renderContainerGroupedToolbarHtml } from '../runtime/environmentTools';
import { type AppState } from './state';
import { lifecycleGuard, lifecycleKey } from './lifecycleGuard';
import { workspace } from '../community/settingsCopies';
import { actionFailedMessage, esc, formatBytes, programPathLabel } from './uiKit';
import { appIconInnerHtml, iconStyleAttr } from './iconsHtml';
import {
  environmentName, environmentInUse,
  isStoreLauncherTarget,
  isRunningEntry,
  isWaitingForRegistration,
  unfinishedInstallLabel,
  localizedAppName,
  offeredGraphicsBackend, offersDxmt,
  prettyGraphicsBackend,
  resolveAppArchetype,
} from './appModel';
import { renderInstallActivity } from './wizard';
import { registrationQualifiers } from './shelfItems';
import { gameOverrideGuard } from './gameOverrideGuard';
import { splitInstallerArgs } from './install';
import { refreshDotnet, refreshExternalDrives, refreshStateFromBridge } from './sync';
import { refreshBundles } from './storageBundles';
import { libraryIssue, belongsToLibrary, libraryLabel, openExternalDrivesModal } from './externalDrives';
import { doOpen, launchRegistration } from './lifecycle';
import { askAndStop, confirmQuit, quitTitle } from './quitPrompt';
import { launchedGame, launchStage } from './launchedGame';
import { refreshLiveDiagnosticLogs } from './diagnostics';
import { appVcruntimeEnabled } from './launcherCatalog';
import { appParts } from './parts';
import { refreshView, render } from './render';
import { notify, notifyContainerUtilityResult } from './notifications';
import { environmentConfig, renderEnvironmentSettingsButtons, wireEnvironmentSettingsButtons } from './environmentSettings';

/**
 * Which .NET the environment runs programs on, and a way to put Microsoft's
 * in when it has Wine Mono (new environments get it by default).
 */
function renderDotnetRowHtml(state: AppState, instanceId: string, busyAttr: string): string {
  if (!state.bridge.installDotnet) return '';
  const info = state.dotnetByInstance?.[instanceId];
  if (!info) return '';
  const installing = state.dotnetInstalling === instanceId;
  const value = info.installed
    ? '<span>Microsoft .NET Framework 4.8</span>'
    : installing
      ? '<span>Microsoft .NET Framework를 넣는 중… 몇 분 걸립니다.</span>'
      : `<span>Wine Mono</span> <button type="button" class="btn-sm" data-action="container-dotnet-install" data-testid="container-dotnet-install"${busyAttr}>Microsoft .NET Framework 넣기</button>`;
  return `
        <div class="info-row" data-testid="container-dotnet-row">
          <span class="info-key">.NET</span>
          <span class="info-val">${value}</span>
        </div>
        ${info.installed || installing ? '' : '<div class="info-row-hint">일부 .NET 프로그램(런처의 로그인 도우미 등)은 Wine Mono로 실행되지 않습니다. Microsoft에서 받아 이 환경에 넣습니다. 앱을 종료한 뒤 누르세요.</div>'}`;
}

/** Games the launcher no longer lists: the user decides, nothing is removed by a scan. */
function goneGamesHtml(gone: GoneGame[] | undefined, registrations: ExecutableRegistration[], busyAttr: string): string {
  const still = (gone ?? []).filter((g) => registrations.some((r) => r.id === g.id));
  if (!still.length) return '';
  const rows = still.map((g) => `
    <div class="container-game-row" data-testid="gone-game-row">
      <div class="container-game-meta">
        <div class="container-game-title">${esc(g.label)}</div>
      </div>
      <div class="container-game-controls">
        <button type="button" class="btn-sm" data-game-shortcut="${esc(g.id)}" data-game-label="${esc(g.label)}" data-remove-shortcut="library"${busyAttr}>${esc(trText('Remove from list'))}</button>
      </div>
    </div>`).join('');
  return `
    <div class="container-section-head">
      <div class="section-label"><span>${esc(trText('No longer in the launcher'))}</span> (${still.length})</div>
    </div>
    <div class="info-row-hint">${esc(trText('The launcher no longer lists these games. Remove them here if you uninstalled them; a game on a drive that is not connected may come back.'))}</div>
    <div class="container-games-list" data-testid="gone-games-list">${rows}</div>`;
}

/** What the last scan found installed in an environment and nothing starts yet. */
function installedProgramsHtml(programs: InstalledProgram[] | undefined, busyAttr: string): string {
  if (!programs?.length) return '';
  const rows = programs.map((program, i) => `
    <div class="container-game-row" data-testid="installed-program-row">
      <div class="container-game-meta" title="${esc(program.exe ?? program.folder)}">
        <div class="container-game-title">${esc(program.name)}</div>
        <div class="container-game-path">${esc(programPathLabel(program.exe ?? program.folder))}</div>
      </div>
      <div class="container-game-controls">
        <button type="button" class="btn-sm" data-installed-program="${i}"${busyAttr}>${esc(trText(program.exe ? 'Add program' : 'Choose file…'))}</button>
      </div>
    </div>`).join('');
  return `
    <div class="container-section-head">
      <div class="section-label"><span>${esc(trText('Installed programs'))}</span> (${programs.length})</div>
    </div>
    <div class="info-row-hint">${esc(trText('Installed in this environment but not in its list yet.'))}</div>
    <div class="container-games-list" data-testid="installed-programs-list">${rows}</div>`;
}

const utilityDrafts = new WeakMap<AppState, Map<string, string>>();

export function elementScrollKey(el: Element, seenCounts: Map<string, number>): string {
  const htmlEl = el as HTMLElement;
  const base =
    htmlEl.id
      ? `#${htmlEl.id}`
      : htmlEl.dataset?.testid
        ? `[data-testid="${htmlEl.dataset.testid}"]`
        : htmlEl.className && typeof htmlEl.className === 'string'
          ? `.${htmlEl.className.trim().split(/\s+/).join('.')}`
          : el.tagName.toLowerCase();
  const idx = seenCounts.get(base) ?? 0;
  seenCounts.set(base, idx + 1);
  return `${base}@${idx}`;
}

export function renderContainersPage(state: AppState, root: HTMLElement): HTMLElement {
  const wrap = document.createElement('div');
  wrap.className = 'detail-pane containers-page';
  wrap.dataset.testid = 'containers-page';

  const header = document.createElement('div');
  header.className = 'page-header';
  header.innerHTML = `
    <div>
      <div class="page-title" data-view-heading role="heading" aria-level="1" tabindex="-1">Windows 환경</div>
      <div class="container-meta-line" data-shared-setup-size>${esc(sharedSetupSize(state))}</div>
    </div>
  `;
  wrap.append(header);

  if (state.bridge.createWindowsEnvironment && state.newDriveName === undefined) header.append(driveCreator(state, root));

  const installedEntries = state.entries.filter((e) => !!e.instance);

  if (
    (!state.selectedContainerInstanceId ||
      !installedEntries.some((e) => e.instance?.instance_id === state.selectedContainerInstanceId)) &&
    installedEntries.length > 0
  ) {
    state.selectedContainerInstanceId = installedEntries[0].instance!.instance_id;
  }

  const selectedEntry = installedEntries.find(
    (e) => e.instance?.instance_id === state.selectedContainerInstanceId
  );

  const layout = document.createElement('div');
  layout.className = 'containers-layout';

  // ── Left column: the list of environments ──────────────────────────────
  const listCol = document.createElement('div');
  listCol.className = 'containers-list-col';
  listCol.dataset.testid = 'containers-list';

  const installedHtml = installedEntries.length === 0
    ? `<div class="envs-empty">설치된 앱이 없습니다.</div>`
    : installedEntries.map((entry) => {
        const inst = entry.instance!;
        const isSel = inst.instance_id === state.selectedContainerInstanceId ? ' is-selected' : '';
        const isRunning = isRunningEntry(entry);
        const runningBadge = isRunning ? `<span class="badge badge-running">실행 중</span>` : '';
        const installStatus = unfinishedInstallLabel(inst);
        return `
          <button type="button" class="container-list-card${isSel}${isRunning ? ' is-running' : ''}" ${isSel ? 'aria-current="page" ' : ''}data-container-select="${esc(inst.instance_id)}" data-testid="container-card-${esc(inst.instance_id)}">
            <div class="container-list-card-head">
              <div class="library-tile-icon container-card-icon"${iconStyleAttr(entry.app.slug, inst)}>${appIconInnerHtml(entry.app.name, inst.icon_data_url, entry.app.slug)}</div>
              <div class="container-list-card-meta">
                <div class="container-list-card-name" translate="no">${esc(environmentName(entry.app, inst))}</div>
                <div class="container-meta-line" data-drive-size-for="${esc(inst.instance_id)}">
                  ${installStatus ? `<span class="badge badge-partial">${esc(trText(installStatus))}</span>` : runningBadge}
                  ${driveSize(state, inst.instance_id)}
                </div>
              </div>
            </div>
          </button>
        `;
      }).join('');

  listCol.innerHTML = `
    <div class="containers-cards-stack">${installedHtml}</div>
  `;

  if (state.bridge.createWindowsEnvironment && state.newDriveName !== undefined) listCol.prepend(driveCreator(state, root));
  listCol.querySelectorAll<HTMLButtonElement>('[data-container-select]').forEach((btn) => {
    btn.addEventListener('click', () => {
      layout.scrollTop = 0;
      state.selectedContainerInstanceId = btn.dataset.containerSelect ?? undefined;
      state.containerActionFeedback = undefined;
      render(root, state);
    });
  });

  layout.append(listCol);

  // ── Right column: the selected environment and its settings ────────────
  const detailCol = document.createElement('div');
  detailCol.className = 'containers-detail-col';
  detailCol.dataset.testid = 'container-detail-pane';

  if (!selectedEntry || !selectedEntry.instance) {
    detailCol.innerHTML = `
      <div class="envs-empty">${esc(trText(state.bridge.createWindowsEnvironment
        ? 'Start with an empty C: drive. Windows files are set up on first use.'
        : '설치된 앱이 없습니다.'))}</div>
    `;
    layout.append(detailCol);
    wrap.append(layout);
    return wrap;
  }

  const inst = selectedEntry.instance;
  const emptyDrive = inst.profile_slug === 'windows-environment' && !inst.registrations?.length;
  const waitingForProgram = isWaitingForRegistration(inst) || emptyDrive;
  const installActivity = renderInstallActivity(state, root, inst.instance_id);
  if (installActivity && !waitingForProgram) {
    detailCol.append(installActivity);
    layout.append(detailCol);
    wrap.append(layout);
    return wrap;
  }
  const app = selectedEntry.app;
  const cfg = environmentConfig(selectedEntry);
  const appRenderer = offeredGraphicsBackend(cfg.graphics_backend);
  const busyAttr = state.containerBusy || state.driveDeleting ? ' disabled' : '';
  const removalAttr = environmentInUse(state, selectedEntry) ? ' disabled' : busyAttr;
  const unchanged = panelTarget(state, inst);
  const prefix = inst.prefix_path_override;
  const primary = inst.primary_registration_id ?? 'main';
  const current = () => {
    const live = state.entries.find(entry => entry.instance?.instance_id === inst.instance_id)?.instance;
    if (live && unchanged() && live.prefix_path_override === prefix && (live.primary_registration_id ?? 'main') === primary) return live;
  };
  const currentLibrary = state.prefixLibraries?.find((library) =>
    belongsToLibrary(inst.prefix_path_override, library)
  );
  const libraryDisconnected = currentLibrary?.connected === false;
  const prefixMoveDisabled = state.containerBusy || isRunningEntry(selectedEntry) || libraryDisconnected ? ' disabled' : '';
  const otherLibraries = state.prefixLibraries?.filter((library) => library.id !== currentLibrary?.id) ?? [];
  const registrations: ExecutableRegistration[] = inst.registrations && inst.registrations.length > 0
    ? inst.registrations
    : waitingForProgram ? [] : [
        {
          id: 'primary',
          label: app.name,
          path: inst.relative_executable_path || 'Default entrypoint'
        }
      ];

  const isContainerError = state.containerActionFeedback?.cls === 'is-error';
  const containerLogDetails = isContainerError
    ? extractDiagnosticLogDetails({
        instanceId: inst.instance_id,
        feedbackMessage: state.containerActionFeedback?.message,
      })
    : undefined;
  const containerDiagnosticPanelHtml =
    isContainerError && state.containerDiagnosticLogRevealed && containerLogDetails
      ? `<div class="diagnostic-log-panel" data-testid="container-diagnostic-log-output">
          <div class="diagnostic-log-head">
            <span class="diagnostic-log-title">${esc(trText('진단 로그'))}</span>
            <div class="diagnostic-log-head-actions">
              ${containerLogDetails.logPath && state.bridge.openInFinder ? `<button type="button" class="btn-sm" data-action="container-open-log-finder" data-log-path="${esc(containerLogDetails.logPath)}" data-testid="container-open-log-finder-btn">${esc(trText('로그 폴더 열기'))}</button>` : ''}
              ${reportButton(state, 'container-panel-send-support-report-btn')}
            </div>
          </div>
          ${reportResult(state, 'container-panel-support-report-summary')}
          <pre class="diagnostic-log-pre"><code>${esc(containerLogDetails.lines.join('\n'))}</code></pre>
        </div>`
      : '';
  const feedbackHtml = state.containerActionFeedback
    ? `<div class="action-feedback ${esc(state.containerActionFeedback.cls)}" data-testid="container-feedback"><span>${esc(state.containerActionFeedback.message)}</span>${isContainerError ? ` <button type="button" class="btn-sm btn-view-log" data-action="container-view-log" data-testid="container-view-log-btn">${esc(trText('로그 보기'))}</button> ${reportButton(state, 'container-send-support-report-btn')}` : ''}</div>${isContainerError ? reportResult(state, 'container-support-report-summary') : ''}${containerDiagnosticPanelHtml}`
    : '';

  const launched = launchedGame(inst);
  const qualifiers = registrationQualifiers(inst.instance_id, registrations);
  const gamesRowsHtml = registrations.map((reg) => {
    const gameStatus = launched?.registration.id === reg.id ? launched.state : undefined;
    const savedRenderer = reg.launch_override?.graphics_backend;
    // A per-game renderer the engine does not ship is the app's default.
    const curRenderer = savedRenderer && offeredGraphicsBackend(savedRenderer) === savedRenderer ? savedRenderer : '';
    const qualifier = qualifiers.get(reg.id);
    const labelId = 'program-' + encodeURIComponent(reg.id);
    const described = qualifier ? ' aria-describedby="' + esc(labelId) + '"' : '';
    const directToggle = offersDirectLaunch(reg)
      ? `<label class="container-game-direct" title="${esc(trText('로그인이나 소유 확인이 필요한 게임은 런처 없이 켜지지 않습니다.'))}">
          <input type="checkbox" role="switch"${described} data-game-direct="${esc(reg.id)}" data-testid="container-game-direct-${esc(reg.id)}"${reg.launch_override?.prefer_direct_exe === true ? ' checked' : ''}${busyAttr}>
          <span>${esc(trText('런처 없이 exe로 실행'))}</span>
        </label>`
      : '';
    // A program shows by its name; its Windows path, for
    // whoever needs them, are in the tooltip.
    const rawLabel = reg.label || reg.id;
    const looksLikeId = rawLabel === inst.instance_id || /^[a-z0-9-]+(\.[a-z0-9-]+)+$/.test(rawLabel);
    const displayLabel = looksLikeId ? localizedAppName(selectedEntry.app) : rawLabel;
    const tip = reg.path ?? "";
    return `
      <div class="container-game-row" data-testid="container-game-row-${esc(reg.id)}">
        <div class="container-game-meta" title="${esc(tip)}">
          <div class="container-game-icon" aria-hidden="true"${iconStyleAttr(reg.id, inst, reg)}>${appIconInnerHtml(displayLabel, reg.icon_data_url, reg.id)}</div>
          <div class="container-game-title" id="${esc(labelId)}" translate="no">${esc(displayLabel)}${qualifier ? `<small style="display:block;overflow:hidden;text-overflow:ellipsis">${esc(qualifier)}</small>` : ''}</div>
        </div>
        <div class="container-game-controls">
          <details class="quick-menu">
            <summary class="btn-sm" aria-label="${esc(trText('Program options'))} · ${esc(displayLabel)}"${described}>⋯</summary>
            <div class="quick-menu-list">
              <strong class="program-options-name" translate="no">${esc(displayLabel)}</strong>
              ${directToggle}
              <select class="detail-inline-select"${described} data-game-renderer="${esc(reg.id)}" data-testid="container-game-renderer-${esc(reg.id)}" aria-label="그래픽 렌더러 선택" title="그래픽 렌더러 선택"${busyAttr}>
                <option value=""${curRenderer === '' ? ' selected' : ''}>기본값 (${esc(prettyGraphicsBackend(cfg.graphics_backend))})</option>
                ${offersDxmt(curRenderer || undefined, cfg.graphics_backend) ? `<option value="dxmt"${curRenderer === 'dxmt' ? ' selected' : ''}>DXMT</option>` : ''}
                <option value="wined3d"${curRenderer === 'wined3d' ? ' selected' : ''}>${esc(trText('WineD3D (문제 해결용)'))}</option>
              </select>
              <button type="button" class="quick-menu-item" data-program-settings="${esc(reg.id)}" aria-describedby="${esc(labelId)}"${busyAttr}>${esc(trText('Settings'))}</button>
              <button type="button" class="quick-menu-item" data-game-shortcut="${esc(reg.id)}" data-game-label="${esc(reg.label || reg.id)}"${busyAttr}>Mac 바로가기 생성</button>
              <button type="button" class="quick-menu-item" data-game-shortcut="${esc(reg.id)}" data-game-label="${esc(reg.label || reg.id)}" data-remove-shortcut="mac"${removalAttr}>Remove Mac shortcut</button>
              ${inst.registrations?.length && reg.id !== primary ? `<button type="button" class="quick-menu-item" data-game-shortcut="${esc(reg.id)}" data-remove-shortcut="library"${removalAttr}>Remove from library</button>` : ''}
            </div>
          </details>
          <button type="button" class="btn-sm"${described} data-game-launch="${esc(reg.id)}" data-testid="container-game-launch-${esc(reg.id)}"${launched || selectedEntry.session.phase === 'opening' ? ' disabled' : busyAttr}>${gameStatus === 'running' ? '실행 중' : gameStatus === 'starting' ? '시작 중…' : launchStage(inst.instance_id, reg.id) === 'unconfirmed' ? '다시 시도' : '실행'}</button>
        </div>
      </div>
    `;
  }).join('');

  const drives = cfg.drive_mounts ?? [];
  // drive-add replaces an existing mapping. Keep the Add picker away from
  // both live Wine links and saved mappings, including disconnected drives.
  const usedLetters = new Set([
    ...Object.keys(inst.windows_drive_paths ?? {}),
    ...drives.map(d => d.letter),
    ...(state.externalDrives ?? []).filter(d => d.autoMount || d.connected).map(d => d.driveLetter),
  ].map(letter => letter.trim().toUpperCase().replace(/:$/, '')));
  const driveLetters = [...'DEFGHIJKLMNOPQRSTUVWXY'].filter(letter => !usedLetters.has(letter));
  const driveDraft = state.containerDriveDraft?.instanceId === inst.instance_id ? state.containerDriveDraft : undefined;
  const letterTaken = driveDraft && !driveLetters.includes(driveDraft.letter);
  // Group only exact paths for display. Each saved letter remains a separate removal target.
  const mapped = new Map<string, Set<string>>();
  const live = new Map(Object.entries(inst.windows_drive_paths ?? {}).map(([letter, path]) =>
    [letter.toUpperCase().replace(/:$/, '') + ':', path]));
  function addMapping(path: string, letter: string) {
    const letters = mapped.get(path) ?? new Set<string>();
    letters.add(letter.toUpperCase().replace(/:$/, '') + ':');
    mapped.set(path, letters);
  }
  for (const [letter, path] of [...live].sort()) addMapping(path, letter);
  for (const d of drives) addMapping(d.host_path, d.letter);
  const driveRows = [...mapped].map(([path, letters]) => {
    const volume = state.externalDrives?.find(d => d.mounted && d.hostPath === path && d.totalBytes > 0);
    const free = letters.has('C:') && currentLibrary?.connected
      ? currentLibrary.freeBytes
      : volume?.freeBytes ?? volume?.availableBytes;
    const label = letters.has('C:') && path.endsWith('/drive_c')
      ? currentLibrary ? libraryLabel(currentLibrary) : trText('Windows 환경')
      : path;
    const saved = drives.filter(d => d.host_path === path);
    return `<div class="info-row drive-path-row">
      <div class="drive-aliases">${[...letters].map(letter =>
        `<code class="external-drive-letter-badge" translate="no">${esc(letter)}\\</code>${
          inst.windows_drive_paths && live.get(letter) !== path ? `<small>${esc(trText('미연결'))}</small>` : ''}`).join('')}</div>
      <span class="info-val" title="${esc(path)}" aria-label="${esc(path)}" translate="no">${esc(label)}
        ${saved.map(d => d.label ? `<small>${esc(d.letter)}: ${esc(d.label)}</small>` : '').join('')}
      </span>
      ${free === undefined ? '' : `<span class="drive-space">${esc(trText('Free space'))} ${esc(formatBytes(free, 1000))}</span>`}
      ${saved.map(d => `<button type="button" class="btn-sm" data-testid="container-drive-${esc(d.letter)}"
        data-drive-remove="${esc(d.letter)}"${removalAttr}>${esc(trText('연결 해제'))} · ${esc(d.letter)}:</button>`).join('')}
    </div>`;
  }).join('');
  const advOpenAttr = state.containerAdvancedOpen ? ' open' : '';
  const shaderMemory = shaderMemoryChoiceOf(cfg.shader_memory_limit);
  const koreanSupportOn = cfg.korean_account_support ?? false;
  const proxyDirectOn = !(cfg.proxy_auto_detect ?? false);
  const mapControllersOn = cfg.map_controllers ?? true;
  const appVcruntimeOn = appVcruntimeEnabled(cfg.app_vcruntime, (inst.registrations ?? []).map((reg) => reg.path));

  const archetype = resolveAppArchetype(app, inst);
  const archetypeSpecificHtml = (() => {
    if (archetype === 'game-launcher') {
      return `
        <div class="container-section" data-testid="container-archetype-game-launcher">
          <div class="container-section-head">
            <div class="section-label"><span>${esc(trText('런처 및 게임'))}</span> (${registrations.length})</div>
            ${state.bridge.scanContainerGames && !libraryDisconnected
              ? `<button type="button" class="btn-sm" data-container-action="scan-games"${busyAttr}>${esc(trText('게임 스캔'))}</button>`
              : ''}
          </div>
          ${inst.drive_access === undefined || !state.bridge.scanContainerGames || libraryDisconnected ? ''
            : `<label class="installer-consent"><input type="checkbox" role="switch" data-container-drives ${inst.drive_access ? 'checked' : ''}${busyAttr}>${esc(trText('Let this recipe read connected drives to find installed games'))}</label>`}
          <div class="container-games-list" data-testid="container-games-list">${gamesRowsHtml}</div>
          ${goneGamesHtml(state.containerGoneGames?.[inst.instance_id], registrations, removalAttr)}
          ${installedProgramsHtml(state.containerInstalledPrograms?.[inst.instance_id], busyAttr)}
          <div class="container-settings-grid">
            <div class="info-row">
              <span class="info-key">${esc(trText('게임이 켜지면 런처 닫기'))}</span>
              <span class="info-val">
                <select class="detail-inline-select" data-container-cfg="close_launcher_after" data-testid="container-select-close-launcher"${busyAttr}>
                  ${closeLauncherChoices(cfg.close_launcher_after).map(({ seconds, label, selected }) =>
                    `<option value="${seconds}"${selected ? ' selected' : ''}>${esc(trText(label))}</option>`).join('')}
                </select>
              </span>
            </div>
            <div class="info-row-hint">${esc(trText('런처가 쓰던 메모리를 게임에 줍니다. 런처가 있어야 하는 게임은 함께 꺼질 수 있습니다. 클라우드 저장은 런처를 다시 열면 동기화됩니다.'))}</div>
          </div>
        </div>
      `;
    }
    return `
      <div class="container-section" data-testid="container-archetype-general">
        <div class="container-section-head">
          <div class="section-label"><span>이 환경의 앱</span> (${registrations.length})</div>
          ${state.bridge.scanContainerGames && !libraryDisconnected
            ? `<button type="button" class="btn-sm" data-container-action="scan-games"${busyAttr}>${esc(trText('Find installed programs'))}</button>`
            : ''}
        </div>
        <div class="container-games-list" data-testid="container-games-list">${gamesRowsHtml}</div>
        ${installedProgramsHtml(state.containerInstalledPrograms?.[inst.instance_id], busyAttr)}
      </div>
    `;
  })();


  detailCol.innerHTML = `
    <div class="container-detail-header">
      <div class="container-detail-title-row">
        <div class="app-detail-icon"${iconStyleAttr(app.slug, inst)}>${appIconInnerHtml(app.name, inst.icon_data_url, app.slug)}</div>
        <div>
          <div data-environment-name-slot></div>
          <div class="container-meta-line" data-drive-size-for="${esc(inst.instance_id)}">
            ${isRunningEntry(selectedEntry) ? '<span class="badge badge-running">실행 중</span>' : ''}
            <span>${esc(trText('App tiles'))} ${registrations.length}</span>
            ${driveSize(state, inst.instance_id, true)}
          </div>
        </div>
      </div>
      ${renderContainerGroupedToolbarHtml(busyAttr, !waitingForProgram, isRunningEntry(selectedEntry))}
    </div>

    <div class="container-areas" role="group" aria-label="${esc(trText('Windows 환경'))}">
      <span class="pinned-environment" translate="no" title="${esc(environmentName(app, inst))}">${esc(environmentName(app, inst))}</span>
      <button type="button" data-area="apps">${esc(trText('App list'))}</button>
      <button type="button" data-area="backups">${esc(trText('Backup and restore'))}</button>
      <button type="button" data-area="storage">${esc(trText('Storage location'))}</button>
      <button type="button" data-area="settings">${esc(trText('Windows 환경 설정'))}</button>
    </div>
    ${libraryDisconnected ? `<div class="action-feedback is-error" role="status" data-testid="container-library-offline">
      <span>${esc(libraryIssue(currentLibrary!))}</span>
      <button type="button" class="btn-sm" data-container-action="refresh-prefix-libraries" data-reconnect-id="${esc(currentLibrary!.id)}"${busyAttr}>${esc(trText('저장 공간 연결'))}</button>
    </div>` : feedbackHtml}

    ${archetypeSpecificHtml}
    <div data-drive-management></div>

    <div class="container-section" data-testid="container-basic-settings" tabindex="-1">
      <div class="section-label">일반 설정</div>
      <p class="environment-scope">${esc(trText('Applies to all apps in this Windows environment.'))}</p>
      <div class="container-settings-shortcuts">${renderEnvironmentSettingsButtons(state, 'container')}</div>
      <div class="container-settings-grid">
        ${isStoreLauncherTarget(app.slug, inst) ? '' : `
        <div class="info-row">
          <span class="info-key">${esc(trText('환경 유형'))}</span>
          <span class="info-val">
            <select class="detail-inline-select" data-container-cfg="game_launcher" data-testid="container-select-game-launcher"${busyAttr}>
              <option value="app"${!cfg.game_launcher ? ' selected' : ''}>${esc(t().archetypes.generalApp)}</option>
              <option value="launcher"${cfg.game_launcher ? ' selected' : ''}>${esc(trText('게임 런처'))}</option>
            </select>
          </span>
        </div>`}
        ${renderDotnetRowHtml(state, inst.instance_id, state.dotnetInstalling || libraryDisconnected ? ' disabled' : removalAttr)}
        <div class="info-row">
          <span class="info-key"><span>그래픽 렌더러</span></span>
          <span class="info-val">
            <select class="detail-inline-select" data-container-cfg="graphics_backend" data-testid="container-select-graphics"${busyAttr}>
              <option value="auto"${appRenderer === 'auto' ? ' selected' : ''}>자동 (권장)</option>
              ${offersDxmt(appRenderer) ? '<option value="dxmt" selected>DXMT</option>' : ''}
              <option value="wined3d"${appRenderer === 'wined3d' ? ' selected' : ''}>WineD3D (문제 해결용)</option>
            </select>
          </span>
        </div>
        <div class="info-row-hint" data-testid="container-graphics-arm64-hint">자동이 게임에 맞는 그래픽 방식을 고릅니다. 게임이 제대로 그려지지 않을 때만 바꾸세요.</div>
        <div class="info-row">
          <span class="info-key">${esc(trText('Open web links in'))}</span>
          <span class="info-val">
            <select class="detail-inline-select" data-container-cfg="link_browser" data-testid="container-select-link-browser"${busyAttr}>
              ${linkBrowserChoices(cfg).map(({ id, name, selected }) =>
                `<option value="${esc(id)}"${selected ? ' selected' : ''}${name ? ' translate="no"' : ''}>${esc(name || trText('Mac default browser'))}</option>`).join('')}
            </select>
          </span>
        </div>
        <div class="info-row-hint">${esc(trText('If signing in to a game fails in Safari, choose another browser such as Chrome.'))}</div>
        <div class="info-row">
          <span class="info-key"><span>macOS 게임 모드</span></span>
          <span class="info-val">
            <label class="container-toggle-label">
              <input type="checkbox" role="switch" data-container-toggle="game_mode" data-testid="container-toggle-gamemode"${cfg.game_mode ? ' checked' : ''}${busyAttr}>
              <span>실행 중 CPU 및 GPU 우선순위 확보</span>
            </label>
          </span>
        </div>
      </div>
    </div>

    <details class="advanced-disclosure container-advanced"${advOpenAttr} data-testid="container-advanced-toggle">
      <summary>고급 설정</summary>
      <div class="app-detail-slug container-advanced-ids"><span>ID:</span> <code translate="no">${esc(inst.instance_id)}</code> · <span>환경:</span> <code translate="no">${esc(inst.env_id ?? 'default')}</code></div>
      <div class="advanced-disclosure-body">
        ${state.bridge.getShaderCache ? `<div class="info-row" data-testid="container-shader-cache-row">
          <span class="info-key">셰이더 캐시</span>
          <span class="info-val">
            <span data-shader-cache-size>…</span>
            <button type="button" class="btn-sm" data-action="clear-shader-cache" data-testid="container-clear-shader-cache"${busyAttr}>비우기</button>
          </span>
        </div>
        <div class="info-row-hint">게임이 다시 만들기 때문에 비운 뒤 처음 실행할 때 잠시 끊길 수 있습니다.</div>` : ''}
        <div class="section-label">성능 및 호환성</div>
        <div class="container-settings-grid">
          <div class="info-row">
            <span class="info-key"><span>스레드 동기화</span></span>
            <span class="info-val">
              <select class="detail-inline-select" data-container-cfg="sync_mode" data-testid="container-select-sync"${busyAttr}>
                <option value="msync"${cfg.sync_mode === 'msync' ? ' selected' : ''}>MSync (권장)</option>
                <option value="none"${cfg.sync_mode !== 'msync' ? ' selected' : ''}>사용 안 함</option>
              </select>
            </span>
          </div>
          ${processorRows(cfg, busyAttr)}
          <div class="info-row" data-testid="container-graphics-memory-row">
            <span class="info-key">그래픽 메모리</span>
            <span class="info-val">
              ${renderGraphicsMemoryControl({ value: cfg.graphics_memory, macGb: cfg.mac_memory_gb, testid: 'container-select-graphics-memory', disabled: busyAttr })}
            </span>
          </div>
          <p class="detail-hint">게임이 텍스처 품질을 정할 때 참고합니다. '많이'는 더 선명할 수 있지만 다른 앱이 느려질 수 있습니다. 게임을 다시 열면 적용됩니다. 게임마다 다르게 하려면 앱 보관함에서 그 게임의 설정을 여세요.</p>
          <div class="info-row" data-testid="container-shader-memory-row">
            <span class="info-key">셰이더 메모리</span>
            <span class="info-val">
              <select class="detail-inline-select" data-container-cfg="shader_memory_limit" data-testid="container-select-shader-memory"${busyAttr}>
                <option value="all"${shaderMemory.choice === 'all' ? ' selected' : ''}>모두</option>
                <option value="first"${shaderMemory.choice === 'first' ? ' selected' : ''}>가장 느린 것만</option>
                <option value="limit"${shaderMemory.choice === 'limit' ? ' selected' : ''}>한도 지정</option>
              </select>
              <input class="installer-path-input" type="number" min="1" max="9999999" step="1" inputmode="numeric" data-container-shader-memory-mib data-testid="container-shader-memory-mib" aria-label="셰이더 메모리 한도 (MiB)" placeholder="MiB" value="${esc(shaderMemory.mib)}" style="width:110px${shaderMemory.choice === 'limit' ? '' : ';display:none'}"${busyAttr}>
            </span>
          </div>
          <p class="detail-hint" data-testid="container-shader-memory-hint">더 많이 불러올수록 끊김이 줄지만 메모리를 더 씁니다. 메모리가 8GB인 Mac은 한도를 두는 것이 좋습니다.</p>
          <p class="detail-hint" role="alert" data-container-shader-memory-error data-testid="container-shader-memory-error" style="color:var(--red);display:none">셰이더 메모리 한도는 1부터 9999999까지의 정수(MiB)로 입력하세요. 저장하지 않았습니다.</p>
          <div class="info-row" data-testid="container-map-controllers-row">
            <span class="info-key">게임 컨트롤러 매핑</span>
            <span class="info-val">
              <label class="container-toggle-label">
                <input type="checkbox" role="switch" data-container-toggle="map_controllers" data-testid="container-toggle-map-controllers"${mapControllersOn ? ' checked' : ''}${busyAttr}>
                <span>게임패드를 Xbox 컨트롤러 배치로 연결</span>
              </label>
            </span>
          </div>
          <p class="detail-hint" data-testid="container-map-controllers-hint">커뮤니티 SDL 컨트롤러 데이터베이스로 버튼을 맞춥니다. 버튼이 엉뚱하게 눌리면 끄세요.</p>
          <div class="info-row">
            <span class="info-key"><span>루트 인증서 호환</span></span>
            <span class="info-val">
              <label class="container-toggle-label">
                <input type="checkbox" role="switch" data-container-toggle="korean_account_support" data-testid="container-toggle-korean"${koreanSupportOn ? ' checked' : ''}${busyAttr}>
                <span>추가 루트 인증서 설치 (DigiCert Trusted Root G4)</span>
              </label>
            </span>
          </div>
          <div class="info-row">
            <span class="info-key"><span>네트워크 프록시 자동 감지 끔</span></span>
            <span class="info-val">
              <label class="container-toggle-label">
                <input type="checkbox" role="switch" data-container-toggle="proxy_direct" data-testid="container-toggle-proxy-direct"${proxyDirectOn ? ' checked' : ''}${busyAttr}>
                <span>네트워크 연결 지연 방지</span>
              </label>
            </span>
          </div>
          <div class="info-row" data-testid="container-app-vcruntime-row">
            <span class="info-key">Visual C++ 파일</span>
            <span class="info-val">
              <label class="container-toggle-label">
                <input type="checkbox" role="switch" data-container-toggle="app_vcruntime" data-testid="container-toggle-app-vcruntime"${appVcruntimeOn ? ' checked' : ''}${busyAttr}>
                <span>게임에 들어 있는 파일 사용</span>
              </label>
            </span>
          </div>
          <p class="detail-hint">게임이 창을 띄우지 못하고 멈추면 켜 보세요. 앱을 다시 열면 적용됩니다.</p>
          <div data-environment-rows hidden></div>
        </div>

        <div class="container-locations">
        <div class="section-label">${esc(trText('Windows 환경 저장 위치'))}</div>
        <div class="path-picker-row prefix-location-row">
          <span>${esc(currentLibrary
            ? libraryLabel(currentLibrary) + (currentLibrary.connected ? '' : ` (${trText('미연결')})`)
            : inst.prefix_path_override ?? trText('이 Mac (기본 위치)'))}</span>
          <select class="detail-inline-select" data-prefix-library aria-label="${esc(trText('외장 드라이브 선택'))}"${prefixMoveDisabled}>
            <option value="">${esc(trText('외장 드라이브 선택'))}</option>
            ${otherLibraries.map((library) => `<option value="${esc(library.id)}"${library.connected ? '' : ' disabled'}>${esc(libraryLabel(library) + ' · ' + (library.connected ? formatBytes(library.freeBytes ?? 0) : trText('미연결')))}</option>`).join('')}
          </select>
          <button type="button" class="btn-sm" data-container-action="move-prefix" disabled>${esc(trText('이동…'))}</button>
          ${inst.prefix_path_override ? `<button type="button" class="btn-sm" data-container-action="restore-prefix"${prefixMoveDisabled}>${esc(trText('기본 위치로 이동'))}</button>` : ''}
          <button type="button" class="btn-sm" data-container-action="refresh-prefix-libraries"${busyAttr}>${esc(trText('새로고침'))}</button>
          <button type="button" class="btn-sm" data-container-action="manage-prefix-libraries"${busyAttr}>${esc(trText('라이브러리 관리…'))}</button>
          ${state.bridge.storageBundles ? `<button type="button" class="btn-text" data-container-action="manage-bundles"${busyAttr}>${esc(trText('Storage bundles'))}…</button>` : ''}
        </div>
        <p class="storage-line-note">${esc(trText(otherLibraries.length === 0 && !currentLibrary
          ? '먼저 라이브러리 관리에서 드라이브를 연결하세요.'
          : '앱을 종료한 뒤 옮기세요. 설치된 앱도 함께 옮겨집니다.'))}</p>

        <div class="drive-section-heading">
          <h3 class="section-label">${esc(trText('Windows에 표시되는 드라이브'))}</h3>
          <button type="button" class="btn-sm" data-action="open-external-drives-modal" data-testid="container-open-external-drives-btn"${busyAttr}>${esc(trText('Windows 드라이브 연결'))}…</button>
        </div>
        <p class="storage-line-note">${esc(trText('Letters in the same row open the same folder. Add a folder below for this environment only.'))}</p>
        <div class="container-drives-list" data-testid="container-drives-list">
          <div data-testid="windows-drives">${driveRows || `<div class="envs-empty">${esc(trText('연결된 추가 드라이브가 없습니다.'))}</div>`}</div>
        </div>
        ${driveLetters.length ? `<div class="path-picker-row drive-add-row" style="margin-top:8px">
          <select class="detail-inline-select" data-drive-letter-select data-testid="container-drive-letter" aria-label="드라이브 문자"${busyAttr}>
            ${letterTaken ? '<option value="" selected disabled>선택…</option>' : ''}
            ${driveLetters.map((l) => `<option value="${l}"${driveDraft?.letter === l ? ' selected' : ''}>${l}: 드라이브</option>`).join('')}
          </select>
          <input class="installer-path-input" data-drive-path-input data-testid="container-drive-path" aria-label="연결할 Mac 폴더" placeholder="/Volumes/ExternalSSD/Games" value="${esc(driveDraft?.path ?? '')}" autocomplete="off" spellcheck="false"${busyAttr}>
          <button type="button" class="btn-sm" data-container-action="browse-drive"${busyAttr}>선택…</button>
          <button type="button" class="btn-sm" data-container-action="add-drive" data-testid="container-drive-add-btn"${letterTaken ? ' disabled' : busyAttr}>추가</button>
        </div>` : `<p class="storage-line-note">${esc(trText('No drive letters available.'))}</p>`}
        </div>
      </div>
    </details>
  `;

  detailCol.querySelector('[data-drive-management]')?.replaceWith(driveManagement(state, root, selectedEntry, libraryDisconnected, !!emptyDrive));
  wireEnvironmentAreas(root, detailCol, inst.instance_id);
  if (installActivity) detailCol.querySelector('.container-detail-header')?.after(installActivity);
  detailCol.querySelector('[data-environment-name-slot]')?.replaceWith(
    renderNameEditor(state, inst, environmentName(app, inst), root, () => render(root, state), 'environment'),
  );
  const loopbackAliases = renderLoopbackAliases(state, inst.instance_id);
  if (loopbackAliases) detailCol.querySelector('details.container-advanced')?.append(loopbackAliases);
  wireEnvironmentSettingsButtons(detailCol, state, root, inst.instance_id);
  const toolsMenu = detailCol.querySelector<HTMLDetailsElement>('details.container-tools-menu');
  if (toolsMenu) {
    // A choice closes the menu; otherwise render.ts keeps it open across the redraw that follows.
    // Escape and clicks outside are handled once, in start.ts.
    toolsMenu.querySelector('.container-tools-panel')?.addEventListener('click', (ev) => {
      if ((ev.target as Element | null)?.closest('button')) toolsMenu.open = false;
    }, { capture: true });
  }
  detailCol.querySelector<HTMLDetailsElement>('details.container-advanced')?.addEventListener('toggle', (ev) => {
    state.containerAdvancedOpen = (ev.currentTarget as HTMLDetailsElement).open;
  });

  const saveConfigPatch = async (
    patch: Partial<ContainerConfig> & Partial<SetContainerConfigRequest> & { prefix_path_override?: string },
    msg: string
  ) => {
    if (!state.bridge.setContainerConfig) return;
    state.containerBusy = true;
    render(root, state);
    try {
      await state.bridge.setContainerConfig({
        instance_id: inst.instance_id,
        ...patch
      });
      await refreshStateFromBridge(state);
      state.containerActionFeedback = { message: msg, cls: 'is-success' };
    } catch (err) {
      access().explained(state, root, err);
      state.containerActionFeedback = { message: actionFailedMessage('Save Windows environment settings', err), cls: 'is-error' };
    } finally {
      state.containerBusy = false;
      render(root, state);
    }
  };

  detailCol.querySelector('[data-environment-rows]')?.replaceWith(...appParts().flatMap((part) =>
    part.environmentRows?.(state, root, { instance: inst, busy: busyAttr !== '', save: saveConfigPatch }) ?? []));

  const shaderCacheSize = detailCol.querySelector<HTMLElement>('[data-shader-cache-size]');
  if (shaderCacheSize && state.bridge.getShaderCache) {
    const identity = JSON.stringify([inst.instance_id, inst.created_at ?? inst.installed_at]);
    const previous = root.querySelector<HTMLElement>('.containers-page [data-shader-cache-size]');
    shaderCacheSize.dataset.shaderCacheSize = identity;
    if (previous?.dataset.shaderCacheSize === identity) shaderCacheSize.textContent = previous.textContent;
    void state.bridge
      .getShaderCache(inst.instance_id)
      .then((info) => {
        shaderCacheSize.textContent = formatBytes(info.bytes);
      })
      .catch(() => {
        shaderCacheSize.textContent = '—';
      });
  }
  detailCol.querySelector<HTMLButtonElement>('[data-action="clear-shader-cache"]')?.addEventListener('click', async (e) => {
    const btn = e.currentTarget as HTMLButtonElement;
    if (!state.bridge.clearShaderCache) return;
    btn.disabled = true;
    try {
      const info = await state.bridge.clearShaderCache(inst.instance_id);
      if (shaderCacheSize) shaderCacheSize.textContent = formatBytes(info.bytes);
      state.containerActionFeedback = {
        message: `셰이더 캐시를 비웠습니다 (${formatBytes(info.cleared_bytes)}).`,
        cls: 'is-success'
      };
    } catch (err) {
      state.containerActionFeedback = { message: actionFailedMessage('Clear shader cache', err), cls: 'is-error' };
    } finally {
      render(root, state);
    }
  });

  detailCol.querySelectorAll<HTMLSelectElement>('[data-container-cfg]').forEach((sel) => {
    sel.addEventListener('change', () => {
      const key = sel.dataset.containerCfg!;
      const val = sel.value;
      if (key === 'game_launcher') {
        void saveConfigPatch({ game_launcher: val === 'launcher' }, trText('환경 유형을 저장했습니다.'));
      } else if (key === 'graphics_backend') {
        void saveConfigPatch({ graphics_backend: val as GraphicsBackendType }, `3D 그래픽 백엔드가 ${prettyGraphicsBackend(val as GraphicsBackendType)}로 변경되었습니다.`);
      } else if (key === 'sync_mode') {
        void saveConfigPatch({ sync_mode: val as WineSyncMode }, '동기화 모드를 변경했습니다.');
      } else if (key === 'cpu_cores') {
        void saveConfigPatch({ cpu_cores: val as CpuCores }, trText('Saved. It applies the next time you open the app.'));
      } else if (key === 'cpu_clock') {
        void saveConfigPatch({ cpu_clock: val as CpuClock }, trText('Saved. It applies the next time you open the app.'));
      } else if (key === 'close_launcher_after') {
        void saveConfigPatch(
          { close_launcher_after: Number.parseInt(val, 10) || 0 },
          trText('런처 닫기 설정을 저장했습니다. 런처를 다시 열면 적용됩니다.')
        );
      } else if (key === 'link_browser') {
        void saveConfigPatch({ link_browser: val }, trText('Browser saved. It applies the next time you open this environment.'));
      } else if (key === 'shader_memory_limit') {
        const mibInput = detailCol.querySelector<HTMLInputElement>('[data-container-shader-memory-mib]');
        if (val === 'limit') {
          // Nothing is saved until a valid MiB amount is entered.
          if (mibInput) {
            mibInput.style.display = '';
            mibInput.focus();
          }
          return;
        }
        if (mibInput) mibInput.style.display = 'none';
        saveShaderMemoryLimit(val as ShaderMemoryChoice, '');
      }
    });
  });

  wireGraphicsMemoryControl(detailCol, (value) => {
    if (value) void saveConfigPatch({ graphics_memory: value }, trText('그래픽 메모리를 저장했습니다.'));
  });

  const saveShaderMemoryLimit = (choice: ShaderMemoryChoice, mibInput: string) => {
    const limit = shaderMemoryLimitFromInput(choice, mibInput);
    const errorLine = detailCol.querySelector<HTMLElement>('[data-container-shader-memory-error]');
    if (limit === null) {
      // Invalid input is never sent; say so next to the field.
      if (errorLine) errorLine.style.display = '';
      return;
    }
    if (errorLine) errorLine.style.display = 'none';
    void saveConfigPatch({ shader_memory_limit: limit }, '셰이더 메모리 설정을 변경했습니다.');
  };

  detailCol.querySelector<HTMLInputElement>('[data-container-shader-memory-mib]')?.addEventListener('change', (ev) => {
    saveShaderMemoryLimit('limit', (ev.currentTarget as HTMLInputElement).value);
  });

  const install = detailCol.querySelector<HTMLButtonElement>('[data-action="container-dotnet-install"]');
  install?.addEventListener('click', async () => {
    const id = inst.instance_id;
    const reviewed = menuTarget(inst);
    const matches = (candidate?: AppInstance) => !!candidate && candidate.prefix_path_override === prefix
      && menuTarget(candidate) === reviewed && !environmentInUse(state, { ...selectedEntry, instance: candidate });
    const valid = () => state.selectedContainerInstanceId === id && !state.containerBusy && !state.dotnetInstalling
      && detailCol.dataset.environmentArea === 'settings' && matches(current());
    const changed = () => notify(trText('The selected app changed. Reopen its settings.'), 'warning');
    if (!state.bridge.installDotnet || !inst.created_at || !valid()) return changed();
    if (!await confirmDotnet(install, inst, environmentName(app, inst), valid)) return;
    try {
      const { instances } = await state.bridge.getInstances({ currentSettings: true });
      const candidates = instances.filter(item => item.instance_id === id);
      if (!install.isConnected || !valid() || candidates.length !== 1 || !matches(candidates[0])) return changed();
      state.dotnetInstalling = id;
      render(root, state);
      try {
        const info = await installReviewedComponent(state.bridge, inst);
        if (!current()) return;
        state.dotnetByInstance = { ...state.dotnetByInstance, [id]: info };
        if (state.selectedContainerInstanceId === id) {
          state.containerActionFeedback = { message: 'Microsoft .NET Framework를 넣었습니다.', cls: 'is-success' };
        }
      } finally {
        state.dotnetInstalling = undefined;
      }
    } catch (error) {
      if (current() && state.selectedContainerInstanceId === id) {
        state.containerActionFeedback = { message: actionFailedMessage('Microsoft .NET', error), cls: 'is-error' };
      }
    } finally {
      render(root, state);
    }
  });
  if (state.bridge.getDotnet && !state.dotnetByInstance?.[inst.instance_id]) {
    void refreshDotnet(state, inst.instance_id).then(() => {
      if (state.activePage === 'containers' && state.dotnetByInstance?.[inst.instance_id] && state.selectedContainerInstanceId === inst.instance_id) {
        refreshView(root, state);
      }
    });
  }
  detailCol.querySelectorAll<HTMLInputElement>('[data-container-toggle]').forEach((chk) => {
    chk.addEventListener('change', () => {
      const key = chk.dataset.containerToggle!;
      const checked = chk.checked;
      if (key === 'proxy_direct') {
        void saveConfigPatch(
          { proxy_auto_detect: !checked },
          (checked ? 'WPAD 프록시 지연 방지를 켰습니다.' : 'WPAD 프록시 지연 방지를 껐습니다.')
        );
        return;
      }
      void saveConfigPatch(
        { [key]: checked } as Partial<ContainerConfig>,
        (checked ? '설정을 켰습니다.' : '설정을 껐습니다.')
      );
    });
  });

  detailCol.querySelector<HTMLButtonElement>('[data-container-action="launch-primary"]')?.addEventListener('click', (ev) => {
    const btn = ev.currentTarget as HTMLButtonElement;
    void doOpen(state, selectedEntry, root, btn);
  });

  detailCol.querySelector<HTMLButtonElement>('[data-container-action="stop-container"]')?.addEventListener('click', (ev) => {
    const btn = ev.currentTarget as HTMLButtonElement;
    void askAndStop(state, selectedEntry, root, btn);
  });

  detailCol.querySelectorAll<HTMLButtonElement>('[data-container-action="scan-games"]').forEach((btn) => {
    btn.addEventListener('click', () => void scanGames(state, root, inst));
  });
  detailCol.querySelector<HTMLInputElement>('[data-container-drives]')?.addEventListener('change', (event) => {
    void scanGames(state, root, inst, {drives:(event.target as HTMLInputElement).checked});
  });


  detailCol.querySelector<HTMLButtonElement>('[data-action="container-view-log"]')?.addEventListener('click', () => {
    state.containerDiagnosticLogRevealed = true;
    state.containerAdvancedOpen = true;
    state.liveLogDrawerOpen = true;
    void refreshLiveDiagnosticLogs(state, root);
    render(root, state);
    const panel = root.querySelector<HTMLElement>('[data-testid="container-diagnostic-log-output"]');
    panel?.scrollIntoView?.({ behavior: 'smooth', block: 'nearest' });
  });

  detailCol.querySelector<HTMLButtonElement>('[data-action="container-open-log-finder"]')?.addEventListener('click', (ev) => {
    const logPath = (ev.currentTarget as HTMLButtonElement).dataset.logPath ?? '';
    if (logPath && state.bridge.openInFinder) {
      void state.bridge.openInFinder(logPath);
    }
  });

  wireReport(detailCol, state, root, () => ({
    instanceId: inst.instance_id,
    appName: selectedEntry.app.name,
    errorSummary: state.containerActionFeedback?.message,
  }));

  const draftKey = JSON.stringify([workspace(state), inst.instance_id, inst.env_id, inst.created_at ?? inst.installed_at]);
  let drafts = utilityDrafts.get(state);
  if (!drafts) utilityDrafts.set(state, drafts = new Map());
  const utilityArgs = detailCol.querySelector<HTMLInputElement>('[data-container-utility-args]');
  if (utilityArgs) {
    utilityArgs.value = drafts.get(draftKey) ?? '';
    utilityArgs.addEventListener('input', () => {
      utilityArgs.setCustomValidity('');
      if (utilityArgs.value) drafts.set(draftKey, utilityArgs.value);
      else drafts.delete(draftKey);
    });
  }

  detailCol.querySelectorAll<HTMLButtonElement>('[data-container-utility]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      const utility = btn.dataset.containerUtility ?? '';
      if (!utility || state.containerBusy || !state.bridge.runContainerUtility) return;
      const lowerUtil = utility.trim().toLowerCase();
      const addsProgram =
        lowerUtil === 'run_installer' ||
        lowerUtil === 'run_program' ||
        lowerUtil === 'add_program' ||
        lowerUtil.startsWith('exe:') ||
        lowerUtil.startsWith('url:');
      if (access().refusal(state, root, { slug: selectedEntry.app.slug, instance: inst }) || (addsProgram && access().refusal(state, root, {}))) return;
      const argumentsText = utilityArgs?.value ?? '';
      const usesArgs = ['run_installer', 'run_program', 'add_program'].includes(lowerUtil);
      const argumentsForProgram = usesArgs ? splitInstallerArgs(argumentsText) : [];
      if (!argumentsForProgram) {
        utilityArgs?.setCustomValidity(trText('Close all quotes and remove empty arguments.'));
        utilityArgs?.reportValidity();
        return;
      }
      if (lowerUtil === 'stop') {
        if (!await confirmQuit(quitTitle(environmentName(selectedEntry.app, inst)))) return;
        const now = state.entries.find(e => e.instance?.instance_id === inst.instance_id)?.instance;
        if (!now || now.status !== inst.status || lifecycleKey(now, true) !== lifecycleKey(inst, true)) {
          notify('The selected app changed. Reopen its settings.', 'warning');
          return;
        }
      }
      state.containerBusy = true;
      state.containerActionFeedback = undefined;
      render(root, state);
      try {
        const res = await state.bridge.runContainerUtility({
          instance_id: inst.instance_id, utility,
          ...((addsProgram || lowerUtil === 'stop') && inst.created_at ? { expected_created_at: inst.created_at } : {}),
          ...(lowerUtil === 'stop' ? lifecycleGuard(inst, true) : {}),
          ...(argumentsForProgram.length ? { arguments: argumentsForProgram } : {}),
        });
        if (res.status === 'cancelled') return;
        if (usesArgs && res.added !== false && drafts.get(draftKey) === argumentsText) drafts.delete(draftKey);
        if (lowerUtil === 'stop') {
          selectedEntry.session = {
            phase: 'stopped',
            instanceId: inst.instance_id,
            message: trText('Windows apps in this environment were stopped.')
          };
        }
        await refreshStateFromBridge(state).catch(() => undefined);
        state.containerDiagnosticLogRevealed = false;
        notifyContainerUtilityResult(lowerUtil, res, environmentName(selectedEntry.app, inst), state, inst);
      } catch (err) {
        if (access().explained(state, root, err)) return;
        if (isWineTool(lowerUtil)) {
          const subject = [environmentName(selectedEntry.app, inst), btn.textContent?.trim()].filter(Boolean).join(' · ');
          if (/\b(?:timeout|timed out)\b/i.test(String(err))) {
            notify('No response yet. Check the open windows before trying again.', 'warning', { subject });
          } else {
            notify(actionFailedMessage('Windows environment action', err, { showLogPath: false }), 'error', { subject });
          }
          return;
        }
        const action = lowerUtil === 'stop' ? 'Stop' : 'Windows environment action';
        state.containerActionFeedback = { message: actionFailedMessage(action, err), cls: 'is-error' };
      } finally {
        state.containerBusy = false;
        render(root, state);
      }
    });
  });

  detailCol.querySelectorAll<HTMLButtonElement>('[data-installed-program]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      const programs = state.containerInstalledPrograms?.[inst.instance_id] ?? [];
      const program = programs[Number(btn.dataset.installedProgram)];
      if (!program || !state.bridge.runContainerUtility) return;
      if (access().refusal(state, root, {})) return;
      state.containerBusy = true;
      state.containerActionFeedback = undefined;
      render(root, state);
      try {
        const res = await state.bridge.runContainerUtility({
          instance_id: inst.instance_id,
          utility: 'add_program', expected_created_at: inst.created_at,
          ...(program.exe ? { installed_exe: program.exe } : { start_folder: program.folder_host_path }),
        });
        if (res.status === 'cancelled') return;
        state.containerInstalledPrograms = {
          ...state.containerInstalledPrograms,
          [inst.instance_id]: programs.filter((p) => p !== program),
        };
        await refreshStateFromBridge(state).catch(() => undefined);
        notifyContainerUtilityResult('add_program', res, environmentName(selectedEntry.app, inst), state, inst);
      } catch (err) {
        access().explained(state, root, err);
        state.containerActionFeedback = { message: actionFailedMessage('Add program', err), cls: 'is-error' };
      } finally {
        state.containerBusy = false;
        render(root, state);
      }
    });
  });

  detailCol.querySelectorAll<HTMLInputElement>('[data-game-direct]').forEach((box) => {
    box.addEventListener('change', async () => {
      const regId = box.dataset.gameDirect ?? '';
      const registration = registrations.find(reg => reg.id === regId);
      if (!registration || !state.bridge.setContainerGameOverride) return;
      const direct = box.checked;
      box.disabled = true;
      try {
        await state.bridge.setContainerGameOverride({
          instance_id: inst.instance_id,
          registration_id: registration.id,
          ...gameOverrideGuard(inst, registration),
          prefer_direct_exe: direct
        });
        await refreshStateFromBridge(state);
        state.containerActionFeedback = {
          message: direct
            ? trText('이 게임은 이제 런처 없이 exe로 실행합니다. 로그인이 필요한 게임은 켜지지 않을 수 있습니다.')
            : trText('이 게임은 이제 Epic 런처를 거쳐 실행합니다.'),
          cls: 'is-success'
        };
      } catch (err) {
        state.containerActionFeedback = { message: actionFailedMessage('Update game override', err), cls: 'is-error' };
      }
      render(root, state);
    });
  });

  detailCol.querySelectorAll<HTMLSelectElement>('[data-game-renderer]').forEach((sel) => {
    sel.addEventListener('change', async () => {
      const regId = sel.dataset.gameRenderer ?? '';
      const val = sel.value as GraphicsBackendType | '';
      const registration = registrations.find(reg => reg.id === regId);
      if (!registration || !state.bridge.setContainerGameOverride) return;
      try {
        await state.bridge.setContainerGameOverride({
          instance_id: inst.instance_id,
          registration_id: registration.id,
          ...gameOverrideGuard(inst, registration),
          graphics_backend: val
        });
        await refreshStateFromBridge(state);
        state.containerActionFeedback = {
          message: '이 게임의 그래픽 설정을 저장했습니다.',
          cls: 'is-success'
        };
      } catch (err) {
        access().explained(state, root, err);
        state.containerActionFeedback = { message: actionFailedMessage('Update game override', err), cls: 'is-error' };
      }
      render(root, state);
    });
  });

  wireProgramMenus(layout, detailCol);

  detailCol.querySelectorAll<HTMLButtonElement>('[data-program-settings]').forEach(btn => {
    btn.onclick = () => {
      if (!btn.isConnected || state.containerBusy || state.driveDeleting) return;
      if (!current()) return notify(trText('The selected app changed. Reopen its settings.'), 'warning');
      const id = btn.dataset.programSettings;
      openSearchItem(state, root, { entry: selectedEntry, regId: id === primary || !inst.registrations?.length ? undefined : id });
    };
  });

  detailCol.querySelectorAll<HTMLButtonElement>('[data-game-shortcut]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      if (!state.bridge.runContainerUtility || !btn.isConnected || state.containerBusy || state.driveDeleting) return;
      const regId = btn.dataset.gameShortcut ?? '';
      const registration = registrations.find(reg => reg.id === regId);
      if (!registration || !current()) return notify(trText('The selected app changed. Reopen its settings.'), 'warning');
      const regLabel = btn.dataset.gameLabel ?? '';
      const remove = btn.dataset.removeShortcut;
      const registered = inst.registrations?.length ? regId : undefined;
      const reviewed = menuTarget(inst, registered);
      const matches = (candidate?: AppInstance) =>
        !!candidate && !!reviewed && reviewed === menuTarget(candidate, registered) &&
        candidate.prefix_path_override === prefix && (candidate.primary_registration_id ?? 'main') === primary &&
        (registered ? candidate.registrations?.filter(item => item.id === registered).length === 1 : !candidate.registrations?.length) &&
        !environmentInUse(state, { ...selectedEntry, instance: candidate });
      if (remove) {
        if (remove === 'library' && (regId === primary || !inst.registrations?.length)) return;
        const menu = btn.closest('details');
        const accepted = await reviewOperation(state, btn, inst.instance_id,
          trText(remove === 'library' ? 'Remove from library' : 'Remove Mac shortcut'),
          [registration.path, qualifiers.get(regId), trText('The app and its files stay on disk.')].filter(Boolean).join('\n'),
          registration.label || regId, () => matches(current()));
        if (!accepted) {
          menu?.querySelector('summary')?.focus({preventScroll:true});
          return;
        }
        if (state.containerBusy || !current()) return;
      }
      const utility = remove === 'library' ? 'remove_program'
        : `${remove === 'mac' ? 'remove' : 'create'}_mac_shortcut:${regId}:${regLabel}`;
      state.containerBusy = true;
      state.containerActionFeedback = undefined;
      render(root, state);
      try {
        if (remove) {
          const { instances } = await state.bridge.getInstances({ currentSettings: true });
          const live = instances.filter(item => item.instance_id === inst.instance_id);
          if (live.length !== 1 || !matches(live[0]) || !matches(current()) ||
              state.selectedContainerInstanceId !== inst.instance_id) {
            return notify(trText('The selected app changed. Reopen its settings.'), 'warning');
          }
        }
        const result = await state.bridge.runContainerUtility({
          instance_id: inst.instance_id,
          utility,
          ...(remove ? { registration_id: regId, ...gameOverrideGuard(inst, registration) } : {}),
        });
        if (remove === 'mac' && (result.removed === false || result.message === 'No Mac shortcut found.')) {
          return notify(trText('No Mac shortcut found.'), 'info');
        }
        if (result.status === 'cancelled') return;
        await refreshStateFromBridge(state).catch(() => undefined);
        notify(trText(remove === 'library' ? 'Removed from library.' : remove === 'mac' ? 'Mac shortcut removed.' : 'Mac shortcut created.'), 'success');
      } catch (err) {
        notify(actionFailedMessage(remove ? 'Remove shortcut' : 'Create Mac shortcut', err, { showLogPath: false }), 'error');
      } finally {
        state.containerBusy = false;
        render(root, state);
      }
    });
  });

  detailCol.querySelectorAll<HTMLButtonElement>('[data-game-launch]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      const regId = btn.dataset.gameLaunch ?? '';
      if (state.bridge.launchContainerMetal) {
        state.containerActionFeedback = undefined;
        btn.disabled = true;
        await launchRegistration(state, selectedEntry, root, regId);
      } else {
        void doOpen(state, selectedEntry, root, btn);
      }
    });
  });

  const movePrefix = async (libraryID: string) => {
    if (!state.bridge.setContainerConfig) return;
    try {
      state.containerBusy = true;
      state.containerActionFeedback = { message: trText('Windows 환경을 복사하고 검증하는 중입니다…'), cls: '' };
      render(root, state);
      const result = await state.bridge.setContainerConfig({
        instance_id: inst.instance_id,
        move_prefix_to_library: libraryID,
      });
      if (state.snapshots) delete state.snapshots[inst.instance_id];
      await refreshStateFromBridge(state);
      state.containerActionFeedback = {
        message: result.source_removed === false
          ? trText('Windows 환경을 옮겼습니다. 원본 폴더를 정리하지 못해 기존 위치에 남아 있습니다.')
          : trText('Windows 환경을 옮겼습니다.'),
        cls: 'is-success',
      };
    } catch (err) {
      state.containerActionFeedback = { message: actionFailedMessage('Move Windows environment', err), cls: 'is-error' };
    } finally {
      state.containerBusy = false;
      render(root, state);
    }
  };
  const prefixLibrarySelect = detailCol.querySelector<HTMLSelectElement>('[data-prefix-library]');
  const movePrefixButton = detailCol.querySelector<HTMLButtonElement>('[data-container-action="move-prefix"]');
  prefixLibrarySelect?.addEventListener('change', () => {
    if (movePrefixButton) movePrefixButton.disabled = !prefixLibrarySelect.value || !!prefixMoveDisabled;
  });
  movePrefixButton?.addEventListener('click', () => {
    if (prefixLibrarySelect?.value) void movePrefix(prefixLibrarySelect.value);
  });
  detailCol.querySelector('[data-container-action="restore-prefix"]')?.addEventListener('click', () => void movePrefix(''));
  detailCol.querySelectorAll('[data-container-action="refresh-prefix-libraries"]').forEach((button) => {
    button.addEventListener('click', () => void refreshExternalDrives(state, root, button.getAttribute('data-reconnect-id') ?? undefined));
  });
  detailCol.querySelector('[data-container-action="manage-prefix-libraries"]')?.addEventListener('click', () => {
    void openExternalDrivesModal(state, root, 'storage');
  });
  detailCol.querySelector('[data-container-action="manage-bundles"]')?.addEventListener('click', () => {
    state.activePage = 'system';
    state.settingsCategory = 'bundles';
    void refreshBundles(state, root);
  });

  detailCol.querySelector<HTMLButtonElement>('[data-action="open-external-drives-modal"]')?.addEventListener('click', () => {
    void openExternalDrivesModal(state, root, 'mappings');
  });

  const driveSelect = detailCol.querySelector<HTMLSelectElement>('[data-drive-letter-select]');
  const drivePath = detailCol.querySelector<HTMLInputElement>('[data-drive-path-input]');
  const addDrive = detailCol.querySelector<HTMLButtonElement>('[data-container-action="add-drive"]');
  const rememberDrive = () => {
    if (!driveSelect || !drivePath || !addDrive) return;
    state.containerDriveDraft = { instanceId: inst.instance_id, letter: driveSelect.value, path: drivePath.value };
    addDrive.disabled = state.containerBusy || !driveLetters.includes(driveSelect.value);
  };
  driveSelect?.addEventListener('change', rememberDrive);
  drivePath?.addEventListener('input', rememberDrive);
  detailCol.querySelector<HTMLButtonElement>('[data-container-action="browse-drive"]')?.addEventListener('click', async () => {
    if (!state.bridge.selectFolder) return;
    const res = await state.bridge.selectFolder();
    if (!res || res.cancelled || !res.path) return;
    if (!drivePath || !driveSelect || state.selectedContainerInstanceId !== inst.instance_id) return;
    state.containerDriveDraft = { instanceId: inst.instance_id, letter: driveSelect.value, path: res.path };
    if (drivePath.isConnected) drivePath.value = res.path;
    else render(root, state);
  });

  addDrive?.addEventListener('click', async () => {
    if (!state.bridge.addContainerDrive) return;
    const letter = driveSelect?.value;
    if (!letter || !driveLetters.includes(letter)) return;
    const hostPath = drivePath?.value.trim() ?? '';
    if (!hostPath) {
      state.containerActionFeedback = { message: '연결할 macOS 호스트 폴더 경로를 입력하거나 선택하세요.', cls: 'is-error' };
      render(root, state);
      return;
    }
    state.containerBusy = true;
    render(root, state);
    try {
      await state.bridge.addContainerDrive({
        instance_id: inst.instance_id,
        letter,
        host_path: hostPath
      });
      state.containerDriveDraft = undefined;
      await refreshStateFromBridge(state);
      state.containerActionFeedback = undefined;
      notify('외장 드라이브가 연결되었습니다.', 'success', { subject: `${letter}:` });
    } catch (err) {
      state.containerActionFeedback = { message: actionFailedMessage('Add drive mount', err), cls: 'is-error' };
    } finally {
      state.containerBusy = false;
      render(root, state);
    }
  });

  detailCol.querySelectorAll<HTMLButtonElement>('[data-drive-remove]').forEach((btn) => {
    const letter = btn.dataset.driveRemove ?? '';
    const path = drives.find(d => d.letter === letter)?.host_path;
    const matches = () => current()?.container_config?.drive_mounts?.some(d => d.letter === letter && d.host_path === path) === true;
    btn.addEventListener('click', async () => {
      if (!letter || !path || !btn.isConnected || !state.bridge.removeContainerDrive || state.containerBusy || state.driveDeleting) return;
      if (!matches()) return notify(trText('The selected app changed. Reopen its settings.'), 'warning');
      if (!await reviewOperation(state, btn, inst.instance_id, trText('연결 해제'),
        trText('All apps in this environment will lose access to this drive. The folder and its files stay on disk.'),
        `${letter}: → ${path}`, matches)) return;
      if (!matches() || state.containerBusy) return;
      state.containerBusy = true;
      render(root, state);
      try {
        await state.bridge.removeContainerDrive({
          instance_id: inst.instance_id,
          expected_path: path,
          expected_created_at: inst.created_at,
          letter
        });
        await refreshStateFromBridge(state);
        state.containerActionFeedback = undefined;
        notify('External drive disconnected.', 'success', { subject: `${letter}:` });
      } catch (err) {
        state.containerActionFeedback = { message: actionFailedMessage('Remove drive mount', err), cls: 'is-error' };
      } finally {
        state.containerBusy = false;
        render(root, state);
      }
    });
  });

  layout.append(detailCol);
  wrap.append(layout);
  return wrap;
}

// Place the menu inside its scrolling pane so the taskbar never covers an action.
function wireProgramMenus(layout: HTMLElement, detail: HTMLElement): void {
  const place = () => {
    const menu = detail.querySelector<HTMLDetailsElement>('details.quick-menu[open]');
    const list = menu?.querySelector<HTMLElement>('.quick-menu-list');
    if (!menu || !list) return;
    const pane = layout.getBoundingClientRect();
    const anchor = menu.getBoundingClientRect();
    const above = anchor.top - pane.top - 8;
    const below = pane.bottom - anchor.bottom - 8;
    const up = below < list.scrollHeight + 2 && above > below;
    list.classList.toggle('above', up);
    list.style.maxHeight = Math.max(0, up ? above : below) + 'px';
    list.style.right = Math.min(0, anchor.right - pane.left - 6 - list.offsetWidth) + 'px';
  };
  const resized = typeof ResizeObserver === 'function' ? new ResizeObserver(place) : undefined;
  detail.addEventListener('toggle', event => {
    const menu = event.target;
    if (!(menu instanceof HTMLDetailsElement) || !menu.classList.contains('quick-menu')) return;
    if (menu.open) {
      place();
      resized?.observe(layout);
    } else if (!detail.querySelector('details.quick-menu[open]')) resized?.disconnect();
  }, true);
  const header = detail.querySelector<HTMLElement>('.container-detail-header');
  const tabs = detail.querySelector<HTMLElement>('.container-areas');
  const update = () => {
    if (header && tabs) tabs.classList.toggle('is-pinned', header.getBoundingClientRect().bottom <= layout.getBoundingClientRect().top);
    place();
  };
  layout.addEventListener('scroll', update, { passive: true });
}

/** Keep one set of live controls. Narrow the full view to backups or storage
 * without dropping pending edits, or listing snapshots until requested. */
function wireEnvironmentAreas(root: HTMLElement, detail: HTMLElement, id: string): void {
  const previous = root.querySelector<HTMLElement>('[data-environment-area]');
  const backups = detail.querySelector<HTMLDetailsElement>('[data-testid="drive-snapshots"]');
  const advanced = detail.querySelector<HTMLElement>('.container-advanced .advanced-disclosure-body')!;
  const locations = advanced.querySelector<HTMLElement>('.container-locations')!;
  if (backups) backups.id = `backups-${id}`;
  else detail.querySelector('[data-area="backups"]')?.remove();
  const buttons = detail.querySelectorAll<HTMLButtonElement>('.container-areas button');
  const select = (area: string) => {
    detail.dataset.environmentArea = area;
    for (const button of buttons) button.setAttribute('aria-pressed', String(button.dataset.area === area));
    if (area === 'backups' && backups) backups.open = true;
    // The storage tab owns these rows only while visible. Leave the user's
    // Advanced disclosure in its original state when changing tabs.
    const host = area === 'storage' ? detail : advanced;
    if (locations.parentElement !== host) host.append(locations);
  };
  detail.dataset.environmentId = id;
  const area = previous?.dataset.environmentId === id ? previous.dataset.environmentArea : undefined;
  select(area && (area !== 'backups' || backups) ? area : 'apps');
  for (const button of buttons) {
    button.addEventListener('click', () => {
      button.focus({ preventScroll: true });
      select(button.dataset.area!);
      if (button.dataset.area !== 'backups' && backups) backups.open = false;
      if (button.dataset.area === 'settings') {
        const section = detail.querySelector<HTMLElement>('[data-testid="container-basic-settings"]')!;
        section.focus({ preventScroll: true });
        section.scrollIntoView({ block: 'nearest' });
      }
    });
  }
}
