import { recipeTab } from '../community/tab';
import { showInstallProgress } from './installProgress';
import { isCommunityOpen, resumeCommunity, openMyRecipes } from '../community/page';
import { SEARCH_ICON, showDestinations, type Destination } from './quickSearch';
import { targetKey } from '../community/recipeDrafts';
import { shelfItems } from './shelfItems';
import { openSearchItem, searchSettings } from './settingsNavigation';
import { refreshBundles } from './storageBundles';
import { appParts } from './parts';
import { canSwitchDisplay, switchDisplay, switchLabel } from './displays';
import { noticeBellHtml, wireNoticeBell } from './notifications';
import { closeTaskbarWindows, toggleTaskbarWindows } from './taskbar';
import { getBrandName, getBrandTagline, renderBrandLogoSvg } from '../brand';
import { renderSidebarNavIcon } from '../icons';
import { type Locale, getLocale, setLocale, t, trText } from '../i18n';
import {
  renderUnifiedProgressHtml,
  resolveUnifiedProgress,
  runtimeInstallStageLabels,
  type ObservedInstallStage,
} from '../runtime/progress';
import { type AppEntry, type AppState, type Page, openNewCustomInstall, resetCustomInstall } from './state';
import { esc, formatGiB } from './uiKit';
import { DISPLAY_ICON_HTML, HELP_ICON_HTML, appIconInnerHtml, iconStyleAttr } from './iconsHtml';
import { openHelp } from './helpPage';
import { launchedGame } from './launchedGame';
import { runtimeMissing, runtimeStatusHtml } from './runtimePreparation';
import {
  dotCls,
  isInstallingEntry,
  isRunningEntry,
  listStatus,
  localizedAppName,
  pendingLaunchPhase,
  isInstallInProgress,
} from './appModel';
import {
  refreshEnvs,
  refreshExternalDrives,
  refreshLauncherCertificates,
  refreshLauncherLinks,
  refreshWebLinks,
  refreshStateFromBridge,
  refreshStorageLocations,
  refreshStorageVolumes,
  refreshWindowsRuntimes,
  refreshDotnet,
} from './sync';
import { dismissStaleMenu, showTileContextMenu } from './contextMenu';
import { askAndStopAll } from './quitPrompt';
import { refreshView, render } from './render';

interface MetricsSidebarLine {
  key: string;
  value: string;
  warn?: boolean;
}

function buildMetricsSidebarLines(state: AppState): MetricsSidebarLine[] {
  // Three lines at most: the readout is meant for a glance.
  if (state.runtimeMetricsError && !state.runtimeMetrics) {
    return [{ key: 'Resources', value: 'unavailable', warn: true }];
  }
  const metrics = state.runtimeMetrics;
  if (!metrics) {
    return [{ key: 'Resources', value: 'loading…' }];
  }

  // CPU: sum the Exevery host processes (the shell and the Wine runners).
  const cpuTenthSum = metrics.processes.host_processes.reduce(
    (acc, p) => acc + p.cpu_percent_x10,
    0
  );
  const cpu = (cpuTenthSum / 10).toFixed(1);

  // RAM: sum of host-process RSS.
  const rssBytes = metrics.processes.host_processes.reduce((acc, p) => acc + p.rss_bytes, 0);
  const ramText = `${formatGiB(rssBytes)} GiB`;

  // Disk: everything Exevery keeps, against the quota when one is set. Past the
  // quota it says by how much rather than showing negative free space.
  const diskTotalGiB = formatGiB(metrics.disk.total_bytes);
  const overQuota = metrics.disk.quota_bytes > 0 && metrics.disk.total_bytes > metrics.disk.quota_bytes;
  const diskText =
    metrics.disk.quota_bytes > 0
      ? overQuota
        ? `${formatGiB(metrics.disk.quota_bytes)} GiB · over by ${formatGiB(metrics.disk.total_bytes - metrics.disk.quota_bytes)} GiB`
        : `${diskTotalGiB} / ${formatGiB(metrics.disk.quota_bytes)} GiB`
      : `${diskTotalGiB} GiB`;
  const diskWarn = overQuota || (metrics.disk.quota_ratio_permille ?? 0) >= 900;

  return [
    { key: 'CPU', value: `${cpu}%` },
    { key: 'RAM', value: ramText },
    { key: 'Disk', value: diskText, warn: diskWarn }
  ];
}

export function metricsSidebarHtml(state: AppState): string {
  const lines = buildMetricsSidebarLines(state);
  return `<div class="metrics-row" data-testid="sidebar-resource-metrics">${lines
    .map(
      (line) =>
        `<div class="metrics-line${line.warn ? ' metrics-warn' : ''}"><span class="metrics-key">${esc(line.key)}</span><span class="metrics-value">${esc(line.value)}</span></div>`
    )
    .join('')}</div>`;
}

export function buildEntryProgressInput(entry: AppEntry) {
  const rawInstall = entry.instance?.profile_slug === 'raw-onboarding';
  const rawPhase = entry.instance?.install_phase;
  const measuredPhase = rawInstall && rawPhase && rawPhase in runtimeInstallStageLabels ? rawPhase as ObservedInstallStage : undefined;
  return {
    slug: entry.app.slug,
    session: entry.session,
    instanceStatus: entry.instance?.status,
    installStage: entry.installStage,
    installMessage: entry.installMessage,
    observedInstallStages: measuredPhase ? [measuredPhase] : entry.observedInstallStages,
    observedInstallBytes: measuredPhase ? entry.instance?.install_runtime_bytes : entry.observedInstallBytes,
    rawInstall,
    readyToFinish: rawPhase === 'ready_to_finish',
    startedAtMs: entry.progressStartedAtMs,
    launchPhase: pendingLaunchPhase(entry.instance),
    launchStartedAtMs: entry.instance?.launch_started_at_ms,
  };
}

/** Advance on-screen 3D Metal launch progress to the current time, in place. */
export function tickLaunchProgress(state: AppState): void {
  if (typeof document === 'undefined') return;
  for (const entry of state.entries) {
    const desc = resolveUnifiedProgress(buildEntryProgressInput(entry));
    if (!desc || desc.workflow !== 'launch' || desc.indeterminate) continue;
    const value = Math.max(0, Math.min(100, Math.round(desc.percent)));
    const slug = CSS.escape(entry.app.slug);
    const roots = document.querySelectorAll<HTMLElement>(
      `[data-testid="open-progress-${slug}"], [data-testid="tile-progress-${slug}"], [data-testid="sidebar-progress-${slug}"]`
    );
    roots.forEach((el) => {
      el.setAttribute('aria-valuenow', String(value));
      el.querySelectorAll<HTMLElement>('.open-progress-fill, .tile-unified-progress-fill, .sidebar-unified-progress-fill')
        .forEach((fill) => { fill.style.width = `${value}%`; });
      el.querySelectorAll<HTMLElement>('.open-progress-value, .tile-progress-pct, .sidebar-progress-pct')
        .forEach((pct) => { pct.textContent = `${value}%`; });
      const elapsed = el.querySelector<HTMLElement>('.open-progress-elapsed');
      if (elapsed) elapsed.textContent = trText(desc.elapsedBadge);
    });
  }
}

export function renderOpeningProgress(entry: AppEntry): string {
  const desc = resolveUnifiedProgress(buildEntryProgressInput(entry));
  if (!desc) return '';
  return renderUnifiedProgressHtml(desc, entry.app.slug, 'banner');
}

// ── Render ───────────────────────────────────────────────────────────────────

type Navigation = Page | 'add' | 'mine';

export function navigationHtml(page: Navigation): string {
  const nav = t().nav;
  const labels = {
    library: trText('Library'), add: trText('Add app'), recipes: trText('Community'), mine: trText('Recipes'),
    containers: nav.containers, system: nav.system,
  };
  return (Object.keys(labels) as (keyof typeof labels)[]).filter(id => id !== 'recipes' || recipeTab()).map(id => {
    const active = id === page;
    const label = esc(labels[id]);
    return `<button type="button" class="nav-item${active ? ' is-active' : ''}" data-nav="${id}" data-testid="nav-${id}" aria-label="${label}" title="${label}"${active ? ' aria-current="page"' : ''}>${renderSidebarNavIcon(id)}<span class="nav-item-label">${label}</span></button>`;
  }).join('');
}

export function renderSidebar(state: AppState, root: HTMLElement): HTMLElement {
  dismissStaleMenu();
  const sidebar = document.createElement('aside');
  sidebar.className = 'sidebar';

  const runningEntries = state.entries.filter(isRunningEntry);
  const installingEntries = state.entries.filter(isInstallingEntry);
  // One app is quit from its own menu; "Quit all" is for several.
  const showStopAll = runningEntries.length > 1;

  const adding = state.activePage === 'library' && (state.customInstallOpen || state.preparedApps || state.shelfPage);
  const navHtml = navigationHtml(adding ? 'add' : state.activePage === 'recipes' && !isCommunityOpen(state) ? 'mine' : state.activePage);

  const runningHtml = runningEntries.length === 0
    ? ''
    : runningEntries.map((entry) => {
        const selected = state.activePage === 'library'
          && state.libraryDetailOpen
          && state.selectedSlug === entry.app.slug
          ? ' is-selected'
          : '';
        const sidebarProgDesc = resolveUnifiedProgress(buildEntryProgressInput(entry));
        const sidebarProgHtml = sidebarProgDesc
          ? renderUnifiedProgressHtml(sidebarProgDesc, entry.app.slug, 'sidebar')
          : '';
        // A launcher running one of its games shows the game, with the launcher as where it runs
        const game = launchedGame(entry.instance);
        const launcherName = localizedAppName(entry.app, entry.instance);
        const rowName = game ? game.registration.label || game.registration.id : launcherName;
        const rowStatus = game && entry.instance?.launch_phase !== 'updating_environment' ? (game.state === 'running' ? 'Running' : 'Starting…') : listStatus(entry.session, entry.instance, isInstallInProgress(entry));
        const rowIcon = game
          ? appIconInnerHtml(rowName, game.registration.icon_data_url ?? entry.instance?.icon_data_url, entry.app.slug)
          : appIconInnerHtml(entry.app.name, entry.instance?.icon_data_url, entry.app.slug);
        const statusHtml = game
          ? `<span>${esc(rowStatus)}</span> · <span data-testid="sidebar-running-via-${esc(entry.app.slug)}">${esc(launcherName)}</span>`
          : esc(rowStatus);
        return `
          <div class="app-list-item${selected}" role="button" tabindex="0" data-slug="${esc(entry.app.slug)}" data-testid="sidebar-running-${esc(entry.app.slug)}"${game ? ` data-game-reg="${esc(game.registration.id)}" data-game-state="${game.state}"` : ''} title="${esc(`${rowName} · ${trText(rowStatus)}${game ? ` · ${launcherName}` : ''}`)}">
            <div class="app-list-icon"${iconStyleAttr(entry.app.slug, entry.instance, game?.registration, true)}>${rowIcon}</div>
            <div class="app-list-meta">
              <div class="app-list-name">${esc(rowName)}</div>
              <div class="app-list-status">${statusHtml}</div>
              ${sidebarProgHtml}
            </div>
            <span class="sidebar-running-trail">
              <span class="status-dot ${dotCls(entry.session, entry.instance, isInstallInProgress(entry))}"></span>
            </span>
          </div>
        `;
      }).join('');

  // Installs get rows of their own: an install is not an app the user opened.
  const installingHtml = installingEntries.map((entry) => {
    const progDesc = resolveUnifiedProgress(buildEntryProgressInput(entry));
    const name = localizedAppName(entry.app, entry.instance);
    return `
          <button type="button" class="app-list-item status-install-chip" aria-haspopup="dialog" data-install-chip="${esc(entry.instance!.instance_id)}" data-slug="${esc(entry.app.slug)}" data-testid="sidebar-installing-${esc(entry.app.slug)}" title="${esc(name + ' · ' + trText(progDesc?.stageLabel ?? 'Installing…'))}">
            <span class="app-list-icon"${iconStyleAttr(entry.app.slug, entry.instance)}>${appIconInnerHtml(entry.app.name, entry.instance?.icon_data_url, entry.app.slug)}</span>
            <span class="app-list-meta">
              <span class="app-list-name">${esc(name)}</span>
              ${progDesc ? renderUnifiedProgressHtml(progDesc, entry.app.slug, 'sidebar') : ''}
            </span>
          </button>
        `;
  }).join('');

  const sidebarFeedbackHtml = state.sidebarActionFeedback
    ? `<div class="sidebar-engine-feedback ${esc(state.sidebarActionFeedback.cls)}" data-testid="sidebar-engine-feedback">${esc(state.sidebarActionFeedback.message)}</div>`
    : '';

  const partButtons = appParts().flatMap((part) => part.buttons ?? []);
  sidebar.innerHTML = `
    <div class="sidebar-header">
      <div class="sidebar-brand-mark" aria-hidden="true">
        ${renderBrandLogoSvg()}
      </div>
      <div class="sidebar-header-text">
        <div class="app-name" data-testid="brand-name" translate="no">${esc(getBrandName())}</div>
        <div class="app-tagline sr-only">${esc(getBrandTagline())}</div>
      </div>
    </div>
    <nav aria-label="${esc(t().nav.navigationLabel)}" class="sidebar-nav" data-testid="sidebar-nav">${navHtml}</nav>
    <div class="sidebar-notices">
      <button type="button" class="top-button" data-testid="quick-search-open" aria-keyshortcuts="Meta+k" title="${esc(trText('Search apps and settings'))} (⌘K)" aria-label="${esc(trText('Search apps and settings'))}">${SEARCH_ICON}</button>
      ${canSwitchDisplay(state) ? `<button type="button" class="top-button switch-display" data-testid="switch-display" aria-label="${esc(switchLabel(state))}" title="${esc(switchLabel(state))}">${DISPLAY_ICON_HTML}</button>` : ''}
      ${partButtons.map(({ id, label, title, icon }) =>
        `<button type="button" class="top-button" data-testid="${id}" aria-label="${esc(trText(label))}" title="${esc(trText(title))}">${icon}</button>`).join('')}
      <button type="button" class="top-button open-help" data-testid="open-help" aria-label="${esc(trText('Help'))}" title="${esc(trText('Help'))}"${state.activePage === 'help' ? ' aria-current="page"' : ''}>${HELP_ICON_HTML}</button>
      ${noticeBellHtml()}
    </div>
    ${runningEntries.length === 0 ? `<span class="taskbar-idle">${esc(trText('No apps running'))}</span>` : `${showStopAll ? `<div class="sidebar-section-label sidebar-section-label-row">
        <button type="button" class="sidebar-clean-pill" data-sidebar-action="clean-metal-tray" data-testid="sidebar-clean-metal-tray" title="실행 중인 모든 Windows 앱과 트레이 아이콘을 종료합니다" aria-label="모두 종료"><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" aria-hidden="true"><path d="M12 3v8"/><path d="M6.3 6.8a8 8 0 1 0 11.4 0"/></svg></button></div>` : ''}
    <div class="sidebar-running" id="sidebar-running">${runningHtml}</div>`}
    ${installingEntries.length === 0 ? '' : `<div class="sidebar-section-label" data-testid="sidebar-installing-label">Installing</div>
    <div class="sidebar-running" data-testid="sidebar-installing">${installingHtml}</div>`}
    <div class="taskbar-spacer"></div>
    ${runtimeStatusHtml(state)}
    <div class="sidebar-footer">
      ${appParts().map((part) => part.foot?.(state) ?? '').join('')}
      ${sidebarFeedbackHtml}
      <div class="sr-only" aria-hidden="true">
        ${metricsSidebarHtml(state)}
      </div>
    </div>
  `;

  wireNoticeBell(sidebar, target => {
    if (target === 'refresh-drives') {
      if (!state.externalDrivesModal?.open && (state.activePage !== 'system' || state.settingsCategory !== 'drives')) {
        navigate('system', 'drives');
      }
      void refreshExternalDrives(state, root);
      return;
    }
    if (typeof target === 'string') return navigate('system', target);
    const item = shelfItems(state, root).find(row =>
      row.instanceId === target.instanceId && row.regId === target.registrationId);
    if (!item) return navigate('library');
    if (target.program) {
      const instance = item.entry?.instance;
      const reg = item.registration;
      if (!instance || !reg || targetKey(state, { instance, reg }) !== target.program) return navigate('library');
    }
    openSearchItem(state, root, item);
  });
  sidebar.querySelector('.switch-display')?.addEventListener('click', () => void switchDisplay(state, root));
  for (const { id, open } of partButtons) sidebar.querySelector(`[data-testid="${id}"]`)?.addEventListener('click', () => open(state, root));
  sidebar.querySelector('[data-testid="open-help"]')?.addEventListener('click', () => openHelp(state, root));
  sidebar.querySelectorAll<HTMLButtonElement>('[data-locale-switch]').forEach((btn) => {
    btn.addEventListener('click', () => {
      const nextLoc = btn.dataset.localeSwitch as Locale | undefined;
      if (!nextLoc || nextLoc === getLocale()) return;
      setLocale(nextLoc, true);
      render(root, state);
    });
  });

  function navigate(page: Navigation, category?: string): void {
    if (page === 'help') return openHelp(state, root);
    if (page === 'mine') return openMyRecipes(state, root);
    if (page === 'recipes') {
      if (!isCommunityOpen(state)) resumeCommunity(state, root);
      return;
    }
    state.preparedApps = undefined;
    state.shelfPage = undefined;
    if (page === 'add' || (page === 'library' && state.activePage === 'library')) {
      state.libraryDetailOpen = false;
    }
    state.activePage = page === 'add' ? 'library' : page;
    if (page === 'library' && state.customInstallOpen && !state.customInstall.recipeDialog
        && (state.customInstall.step === 'drop' || state.customInstall.step === 'confirm')) {
      resetCustomInstall(state);
    }
    if (page === 'add' && !runtimeMissing(state)) openNewCustomInstall(state);
    else state.customInstallOpen = false;
    if (category) state.settingsCategory = category;
    if (page === 'system') {
      void Promise.all([
        refreshEnvs(state),
        refreshWindowsRuntimes(state),
        refreshDotnet(state),
        refreshLauncherLinks(state),
        refreshWebLinks(state),
        refreshLauncherCertificates(state),
        state.settingsCategory === 'bundles' ? refreshBundles(state, root) : undefined,
        state.settingsCategory === 'storage' ? refreshStorageVolumes(state) : undefined,
      ]).then(() => {
        if (state.activePage === 'system') refreshView(root, state);
      });
      if (state.settingsCategory === 'storage') {
        void refreshStorageLocations(state).then(() => {
          if (state.activePage === 'system' && state.settingsCategory === 'storage')
            refreshView(root, state);
        });
      }
    } else if (page === 'containers') {
      void refreshStateFromBridge(state).then(() => {
        if (state.activePage === 'containers') refreshView(root, state);
      });
    }
    render(root, state);
  }

  const links = sidebar.querySelectorAll<HTMLButtonElement>('[data-nav]');
  links.forEach(button => button.addEventListener('click', () => navigate(button.dataset.nav as Navigation)));

  const search = sidebar.querySelector<HTMLButtonElement>('[data-testid="quick-search-open"]');
  search?.addEventListener('click', () => {
    closeTaskbarWindows();
    const rows: Destination[] = Array.from(links, button => ({
      group: 'pages', name: button.getAttribute('aria-label')!,
      keywords: button.dataset.nav === 'recipes' ? t().nav.recipes : '',
      open: () => navigate(button.dataset.nav as Navigation),
    }));
    rows.push({ name: trText('Help'), open: () => openHelp(state, root) });
    const items = shelfItems(state, root);
    showDestinations([...rows, ...searchSettings(state, root, search, items, true)], search);
  });

  sidebar.querySelectorAll<HTMLElement>('#sidebar-running [data-slug]').forEach((chip) => {
    chip.addEventListener('keydown', ev => {
      if (ev.key === 'Enter' || ev.key === ' ') {
        ev.preventDefault();
        chip.click();
      }
    });
    chip.addEventListener('contextmenu', (ev) => {
      ev.preventDefault();
      const entry = state.entries.find((e) => e.app.slug === chip.dataset.slug);
      if (!entry) return;
      const reg = launchedGame(entry.instance)?.registration;
      if (chip.dataset.gameReg !== reg?.id) return;
      showTileContextMenu(ev.clientX, ev.clientY, state, entry, root, chip, () => {
        chip.focus({ preventScroll: true });
        state.selectedSlug = entry.app.slug;
        state.selectedRegId = reg?.id;
        state.customInstallOpen = false;
        state.preparedApps = undefined;
        state.shelfPage = undefined;
        state.activePage = 'library';
        state.libraryDetailOpen = true;
        render(root, state);
      }, reg && { regId: reg.id, regLabel: reg.label || reg.id });
    });
  });

  sidebar.querySelector<HTMLButtonElement>('[data-sidebar-action="clean-metal-tray"]')?.addEventListener('click', () => {
    void askAndStopAll(state, root);
  });

  sidebar.querySelectorAll<HTMLElement>('[data-slug]').forEach((item) => {
    item.addEventListener('click', () => {
      const slug = item.dataset.slug ?? '';
      // A running app's chip in the taskbar opens its windows.
      if (item.closest('#sidebar-running') && toggleTaskbarWindows(state, slug)) return;
      if (item.classList.contains('status-install-chip')) {
        showInstallProgress(state, root, item, () => navigate('library'));
        return;
      }
      state.selectedSlug = slug;
      state.selectedRegId = item.dataset.gameReg;
      state.activePage = 'library';
      state.libraryDetailOpen = true;
      if (state.customInstallOpen && state.customInstall.step !== 'installing') {
        resetCustomInstall(state);
      }
      state.customInstallOpen = false;
      render(root, state);
    });
  });

  return sidebar;
}

/**
 * The status line along the bottom of the window: what is running or
 * installing, Quit All, and the feedback of the last action. The nodes are
 * moved, not copied, so the listeners renderSidebar attached stay.
 */
export function takeStatusBar(sidebar: HTMLElement): HTMLElement {
  const bar = document.createElement('footer');
  bar.className = 'status-bar';
  bar.dataset.testid = 'status-bar';
  for (const selector of [
    '.taskbar-idle',
    '.sidebar-section-label-row',
    '#sidebar-running',
    '[data-testid="sidebar-installing"]',
    '.taskbar-spacer',
    '.status-runtime',
    '.sidebar-footer',
  ]) {
    const node = sidebar.querySelector(selector);
    if (node) bar.append(node);
  }
  // The "Installing" caption has nothing to label once its list has moved.
  sidebar.querySelector('[data-testid="sidebar-installing-label"]')?.remove();
  return bar;
}
