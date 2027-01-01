import { closeCard, type DiscoverCard } from './app/discover';
import { openHelp } from './app/helpPage';
import { installHelpLinks } from './app/helpLink';
import { offerDisplay, refreshDisplays } from './app/displays';
import { refreshOpenPictureOptions } from './app/detail';
import { updateIcons } from './app/libraryArt';
import { gameShelf } from './app/gameShelf';
import { followRuntimePreparation } from './app/runtimePreparation';
import { createBridgeClientFromBrowser } from './bridge/client';
import { launchedGame } from './app/launchedGame';
import { refreshLiveDiagnosticLogs } from './app/diagnostics';
import { getBrandName, setBrandName, renderBrandLogoSvg } from './brand';
import { navigationHtml } from './app/sidebar';
import { applyAppearance } from './app/settingsPreferences';
import {
  type LocaleInput,
  type LocalePreference,
  initLocale,
  resolveTagToLocale,
  setLocale,
  t,
  trText,
} from './i18n';
import { installDialogFocus, topModal } from './runtime/dialogFocus';
import './styles.css';
import './library.css';
import './startGuide.css';
import './help.css';
import './recipes.css';
import './design.css';
import './designLibrary.css';
import './designSettings.css';
import './designCommunity.css';
import {
  type AppEntry,
  type AppState,
  defaultCustomInstallState,
  readCommunityRecommendationsPreference,
  resetCustomInstall,
} from './app/state';
import { esc } from './app/uiKit';
import {
  chooseBestInstanceForApp,
  customRawAppEntry,
  initSession,
  isRunningEntry,
  isVisibleCustomRawInstance,
} from './app/appModel';
import { installActionHints } from './app/iconsHtml';
import { installQuickMenuDismissal } from './app/contextMenu';
import {
  METRICS_POLL_INTERVAL_MS,
  refreshEnvs,
  refreshRuntimeMetrics,
    refreshShareDir,
  refreshStateFromBridge,
  whenVisible,
  refreshExternalDrives,
} from './app/sync';
import { pathFromDragEvent } from './app/install';
import { reportMemoryGuardStops, reportUnexpectedExit } from './app/lifecycle';
import { metricsSidebarHtml, tickLaunchProgress } from './app/sidebar';
import { refreshInstallLocations } from './app/installOptions';
import { driveSize, sharedSetupSize } from './app/windowsDrives';
import { syncDockProgress } from './app/dockProgress';
import { handleOpenedOrDroppedFile } from './app/quickLaunch';
import { launcherLinkToast } from './app/systemPage';
import { appParts } from './app/parts';
import { workspace } from './community/settingsCopies';
import { reopenRecipeApp } from './community/recipeApplication';
import { previewRecipeFile } from './community/page';
import { refreshView, render, renderSheet, watchRefresh } from './app/render';

// Track keyboard intent before popup navigation consumes Tab.
installActionHints();
installQuickMenuDismissal();
if (typeof document !== 'undefined' && document.body) installDialogFocus();

function renderBootSkeletonShell(root: HTMLElement): void {
  const own = appParts().map((part) => part.bootScreen?.()).find(Boolean);
  if (own) {
    root.innerHTML = own;
    return;
  }
  const nav = t().nav;
  const skeletonTiles = Array.from({ length: 12 })
    .map(
      () => `
      <div class="library-tile is-skeleton" aria-hidden="true">
        <div class="library-tile-head">
          <div class="library-tile-icon-wrap">
            <div class="skeleton-squircle"></div>
          </div>
          <div class="library-tile-meta">
            <div class="skeleton-label"></div>
          </div>
        </div>
      </div>`
    )
    .join('');
  root.innerHTML = `
    <div class="app-window boot-skeleton-window">
      <aside class="sidebar">
        <div class="sidebar-header">
          <div class="sidebar-brand-mark" aria-hidden="true">
            ${renderBrandLogoSvg()}
          </div>
          <div class="sidebar-header-text">
            <div class="app-name">${esc(getBrandName())}</div>
          </div>
        </div>
        <nav class="sidebar-nav" inert>${navigationHtml('library')}</nav>
      </aside>
      <div class="detail-pane library-page">
        <div class="page-header">
          <div><div class="page-title">${esc(nav.library)}</div></div>
        </div>
        <div class="library-split">
          <div class="library-grid">${skeletonTiles}</div>
        </div>
      </div>
    </div>
  `;
}

// ── Bootstrap ────────────────────────────────────────────────────────────────

async function bootstrap(): Promise<void> {
  applyAppearance();
  // Resolve the locale before anything renders, so the first paint is already
  // in the user's language rather than flashing English.
  initLocale();

  const root = document.querySelector<HTMLDivElement>('#app');
  if (!root) throw new Error('missing #app root');

  const bridge = createBridgeClientFromBrowser();
  if (bridge.mode === 'shell-http') {
    renderBootSkeletonShell(root);
  }
  const [catalog, instances] = await Promise.all([bridge.getCatalog(), bridge.getInstances()]);

  const rawApps = instances.instances
    .filter(isVisibleCustomRawInstance)
    .map(customRawAppEntry);
  const apps = [...catalog.apps, ...rawApps];
  const entries: AppEntry[] = apps.map((app) => {
    const instance = chooseBestInstanceForApp(app, instances.instances);
    return {
      app,
      instance,
      session: initSession(instance?.instance_id ?? `${app.slug}.default`, instance),
      actionFeedback: undefined,
    };
  });

  const firstRunning = entries.find((entry) => entry.session.phase === 'opening' || entry.session.phase === 'ready');
  // The selection prefers a running app, then an installed one. Its sheet opens
  // only when the user picks an app.
  const firstInstalled = entries.find((entry) => entry.instance);
  const defaultEntry = firstRunning ?? firstInstalled ?? entries[0];
  const state: AppState = {
    bridge,
    entries,
    selectedSlug: defaultEntry?.app.slug ?? null,
    activePage: 'library',
    customInstallOpen: false,
    libraryDetailOpen: false,
    customInstall: defaultCustomInstallState(),
    communityRecommendationsEnabled: readCommunityRecommendationsPreference(),
  };
  const started = Promise.all(appParts().map((part) => part.start?.(state, root)));
  // The fixtures answer at once; the shell's answers are drawn when they come.
  if (bridge.mode !== 'shell-http') await started;

  if (typeof window !== 'undefined') {
    if (typeof document !== 'undefined') {
      document.title = getBrandName();
    }
    const winAny = window as unknown as {
      __exeveryHelp?: (topic?: string) => void;
      __exeveryDisplays?: () => void;
      __exeveryDisplayOffer?: (id: string, name: string, overGame: boolean) => Record<string, string> | undefined;
      __exeverySetLocale?: (loc: LocalePreference | LocaleInput | string) => void;
      __exeverySetBrand?: (name: string) => void;
    };
    for (const part of appParts()) Object.assign(winAny, part.globals?.(state, root));
    // The shell's Help menu.
    winAny.__exeveryHelp = (topic) => openHelp(state, root, topic || undefined);
    winAny.__exeveryDisplays = () => void refreshDisplays(state, root);
    winAny.__exeveryDisplayOffer = (id, name, overGame) => offerDisplay(state, root, id, name, overGame);
    winAny.__exeverySetLocale = (loc: LocalePreference | LocaleInput | string) => {
      if (loc !== 'auto' && !resolveTagToLocale(loc)) return;
      setLocale(loc, true);
      render(root, state);
    };
    winAny.__exeverySetBrand = (name: string) => {
      setBrandName(name);
      render(root, state);
    };
  }

  // A partial redraw can insert a spinner long after the parent was mounted.
  // Use the document clock so every new ring continues at the same angle.
  root.addEventListener('animationstart', event => {
    if (event.animationName !== 'open-spin' || !(event.target instanceof Element)
        || typeof CSSAnimation === 'undefined') return;
    for (const animation of event.target.getAnimations({ subtree: true })) {
      if (animation instanceof CSSAnimation && animation.animationName === 'open-spin'
          && animation.effect?.getTiming().iterations === Infinity) animation.startTime = 0;
    }
  });
  watchRefresh(root, state);
  gameShelf(state).observe(instances.instances);
  // The first screen does not wait for the displays.
  const displaysKnown = refreshDisplays(state, root);
  let begun = false;
  for (const part of appParts()) begun = begun || await part.begin?.(state, root, displaysKnown) === true;
  if (!begun) render(root, state);

  let initialRuntime = Promise.resolve();
  if (bridge.mode === 'shell-http') {
    const computeSyncFingerprint = (): string =>
      state.entries
        .map((e) => {
          const inst = e.instance;
          // Older listings do not carry a revision. Keep their launch targets
          // distinct even if an installer reuses a registration's name and ID.
          const routes = inst?.registrations?.map(reg => inst.registrations_revision
            ? [reg.id, reg.label]
            : [reg.id, reg.label, reg.path, reg.working_dir, reg.args, reg.launch_override]);
          return JSON.stringify([
            e.app.slug, inst?.instance_id, inst?.env_id, inst?.created_at, inst?.primary_registration_id,
            inst?.active_session_revision, inst?.registrations_revision, routes,
            e.session.phase,
            // A new name has a new place: shown when it comes, not at the next click.
            `${e.app.name}/${e.instance?.app_name_override ?? ''}`,
            e.instance?.status ?? '', inst?.install_phase,
            e.instance?.active_session_id ?? '',
            e.instance?.active_registration_id ?? '',
            // A launcher's game shown as starting until it appears or the intent expires
            launchedGame(e.instance)?.state ?? '',
            // Cleared when the window comes up, while the status stays running.
            e.instance?.launch_phase ?? '',
            // Open is enabled from this.
            e.instance?.runtime_ready === false ? 'rt-off' : 'rt-on',
          ]);
        })
        .join(',');

    let syncInFlight = false;
    // Apps seen running at the last sync, to notice one that has stopped.
    let lastRunningInstances = new Set<string>();
    // Running apps are asked about memory-guard stops every tenth sync (15 s).
    let syncRound = 0;
    // A fresh library has no drive to reconnect. The installer and drive
    // picker request discovery on demand, after the user chooses that flow.
    if (state.entries.some(entry => entry.instance)) void refreshExternalDrives(state, root);
    initialRuntime = followRuntimePreparation(state, root);
    const syncNow = async (): Promise<void> => {
      if (syncInFlight) return;
      syncInFlight = true;
      try {
        const prevFp = computeSyncFingerprint();
        const previous = state.entries.map(entry => entry.instance);
        await refreshStateFromBridge(state);
        // Dismiss an obsolete target before a release could launch its replacement.
        if (state.sheetTargetChanged) renderSheet(root, state);
        const nowRunning = new Set(
          state.entries.filter((e) => e.instance && isRunningEntry(e)).map((e) => e.instance!.instance_id)
        );
        const stopped = [...lastRunningInstances].filter((id) => !nowRunning.has(id));
        lastRunningInstances = nowRunning;
        let reported = false;
        for (const id of stopped) {
          reported = (await reportUnexpectedExit(state, id)) || reported;
        }
        syncRound += 1;
        if (syncRound % 10 === 0 && nowRunning.size > 0) {
          reported = (await reportMemoryGuardStops(state, [...nowRunning])) || reported;
        }
        const nextFp = computeSyncFingerprint();
        if (state.libraryDetailOpen && prevFp === nextFp && !reported) refreshOpenPictureOptions(root);
        if (prevFp !== nextFp || reported) refreshView(root, state);
        else updateIcons(root, state, previous);
      } catch {
        // Ignore transient background refresh errors
      } finally {
        syncInFlight = false;
      }
    };

    setInterval(
      whenVisible(() => {
        void syncNow();
      }),
      1_500
    );

    // Launch progress follows the clock: it moves in place every second, without a
    // re-render, here and on the Dock icon.
    setInterval(() => {
      tickLaunchProgress(state);
      appParts().forEach((part) => part.tick?.(state, root));
      syncDockProgress(state);
    }, 1_000);

    if (typeof window !== 'undefined') {
      window.addEventListener('focus', () => {
        void syncNow();
      });
    }
    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', () => {
        if (document.visibilityState === 'visible') {
          void syncNow();
          }
      });
    }
  }

  // Metrics are polled, the first time at once. A failure is kept in
  // state.runtimeMetricsError and shown in place of the numbers.
  const patchSidebarMetricsInPlace = (diskChanged: boolean): boolean => {
    // Such a screen shows none of these numbers.
    if (state.ownScreen) return true;
    if (diskChanged && state.activePage === 'system' && state.settingsCategory === 'storage') return false;
    if (diskChanged && state.activePage === 'containers') {
      const shared = root.querySelector<HTMLElement>('[data-shared-setup-size]');
      const summary = sharedSetupSize(state);
      if (shared && shared.textContent !== summary) shared.textContent = summary;
      for (const line of root.querySelectorAll<HTMLElement>('[data-drive-size-for]')) {
        const next = driveSize(state, line.dataset.driveSizeFor!, !!line.closest('.container-detail-header'));
        const previous = line.querySelector(':scope > .drive-size');
        if ((previous?.outerHTML ?? '') === next) continue;
        previous?.remove();
        line.insertAdjacentHTML('beforeend', next);
      }
    }
    const existing = root.querySelector<HTMLElement>('[data-testid="sidebar-resource-metrics"]');
    // Without the numbers in the bar only the library draws them again.
    if (!existing) return state.activePage !== 'library';
    const temp = document.createElement('div');
    temp.innerHTML = metricsSidebarHtml(state);
    const nextEl = temp.firstElementChild;
    if (!nextEl) return false;
    if (existing.outerHTML !== nextEl.outerHTML) {
      existing.replaceWith(nextEl);
    }
    return true;
  };

  // Sizing the folders can take longer than the interval, so polls never overlap.
  let pollingMetrics = false;
  const pollMetrics = async (): Promise<void> => {
    if (pollingMetrics) return;
    pollingMetrics = true;
    const disk = () => JSON.stringify([state.runtimeMetrics?.disk, state.runtimeMetricsError]);
    const previousDisk = disk();
    const prevJson = JSON.stringify({ m: state.runtimeMetrics, e: state.runtimeMetricsError });
    await refreshRuntimeMetrics(state);
    pollingMetrics = false;
    const nextJson = JSON.stringify({ m: state.runtimeMetrics, e: state.runtimeMetricsError });
    if (prevJson === nextJson) return;
    if (!patchSidebarMetricsInPlace(previousDisk !== disk())) {
      refreshView(root, state);
    }
  };
  void pollMetrics();
  setInterval(whenVisible(() => {
    if (state.liveLogDrawerOpen && !state.liveLogPaused) void refreshLiveDiagnosticLogs(state, root, true);
  }), 4000);
  setInterval(
    whenVisible(() => {
      void pollMetrics();
    }),
    METRICS_POLL_INTERVAL_MS
  );

  // Environments, polled as often, so that changes made on the command line show
  // up. A failure goes to state.envsError.
  const pollEnvs = async (): Promise<void> => {
    const prevJson = JSON.stringify({ envs: state.envs, e: state.envsError });
    await refreshEnvs(state);
    const nextJson = JSON.stringify({ envs: state.envs, e: state.envsError });
    if (prevJson !== nextJson) {
      refreshView(root, state);
    }
  };
  void pollEnvs();
  const checkLocations = () => { void refreshInstallLocations(state,root); };
  setInterval(whenVisible(checkLocations), 2000);
  window.addEventListener('focus', checkLocations);
  setInterval(
    whenVisible(() => {
      void pollEnvs();
    }),
    METRICS_POLL_INTERVAL_MS
  );

  // The shared folder, polled as often; picks up a settings.json edited by hand.
  const pollShareDir = async (): Promise<void> => {
    const prevJson = JSON.stringify({ s: state.shareDir, e: state.shareDirError });
    await refreshShareDir(state);
    const nextJson = JSON.stringify({ s: state.shareDir, e: state.shareDirError });
    if (prevJson !== nextJson) {
      refreshView(root, state);
    }
  };
  void pollShareDir();
  setInterval(
    whenVisible(() => {
      void pollShareDir();
    }),
    METRICS_POLL_INTERVAL_MS
  );

  // Dropping an .exe or a portable folder anywhere on the window, outside a drop
  // zone such as [data-wizard-drop], starts it or asks what to do with it.
  let dropOverlayEl: HTMLElement | null = null;
  const showDropOverlay = (): void => {
    if (dropOverlayEl) return;
    dropOverlayEl = document.createElement('div');
    dropOverlayEl.className = 'file-drop-overlay';
    dropOverlayEl.dataset.testid = 'file-drop-overlay';
    dropOverlayEl.innerHTML = `
      <div class="file-drop-card">
        <div class="file-drop-icon" aria-hidden="true">
          <svg viewBox="0 0 32 32" fill="none">
            <rect x="4" y="6" width="24" height="20" rx="5" stroke="currentColor" stroke-width="2"/>
            <path d="M16 11V21M16 11L12 15M16 11L20 15" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>
          </svg>
        </div>
        <div class="file-drop-title">${esc(trText('Windows 실행 파일(.exe) 또는 게임 폴더를 여기에 놓으세요'))}</div>
        <div class="file-drop-sub">${esc(trText('앱 보관함에 바로 등록하거나 즉시 실행할 수 있습니다'))}</div>
      </div>
    `;
    document.body.append(dropOverlayEl);
  };
  const hideDropOverlay = (): void => {
    if (dropOverlayEl) {
      dropOverlayEl.remove();
      dropOverlayEl = null;
    }
  };

  window.addEventListener('exevery:file-drag-enter', () => {
    showDropOverlay();
  });
  window.addEventListener('exevery:file-drag-leave', () => {
    hideDropOverlay();
  });
  window.addEventListener('exevery:file-drop', (event: Event) => {
    hideDropOverlay();
    const detail = (event as CustomEvent<{ path: string; x: number; y: number }>).detail;
    if (!detail?.path) return;
    const target = document.elementFromPoint(detail.x, detail.y);
    if (target && (target.closest('[data-wizard-drop]') || target.closest('.installer-drop-zone'))) {
      return;
    }
    void handleOpenedOrDroppedFile(state, root, detail.path);
  });
  window.addEventListener('dragenter', (event) => {
    const target = event.target as HTMLElement | null;
    if (target && (target.closest('[data-wizard-drop]') || target.closest('.installer-drop-zone'))) {
      return;
    }
    if (event.dataTransfer?.types?.includes('Files')) {
      showDropOverlay();
    }
  });
  window.addEventListener('dragleave', (event) => {
    if (event.relatedTarget === null) {
      hideDropOverlay();
    }
  });
  window.addEventListener('dragover', (event) => {
    const target = event.target as HTMLElement | null;
    if (target && (target.closest('[data-wizard-drop]') || target.closest('.installer-drop-zone'))) {
      return;
    }
    event.preventDefault();
  });
  window.addEventListener('drop', (event) => {
    hideDropOverlay();
    const target = event.target as HTMLElement | null;
    if (target && (target.closest('[data-wizard-drop]') || target.closest('.installer-drop-zone'))) {
      return;
    }
    event.preventDefault();
    const path = pathFromDragEvent(event);
    if (path) {
      void handleOpenedOrDroppedFile(state, root, path);
    }
  });
  installHelpLinks((topic, link) => {
    if (link.dataset.discover) closeCard(link.dataset.discover as DiscoverCard);
    openHelp(state, root, topic);
  });
  // Open menus (<details class="container-tools-menu">) close on Escape and on a press outside
  // them. Handled here, once, rather than per render: WebKit does not focus a <summary> that was
  // clicked, so a listener on the menu itself would never hear the key.
  window.addEventListener('pointerdown', (event) => {
    root.querySelectorAll<HTMLDetailsElement>('details.container-tools-menu[open]').forEach((menu) => {
      if (!menu.contains(event.target as Node)) menu.open = false;
    });
  });
  window.addEventListener('keydown', (event) => {
    if (state.ownScreen || event.isComposing || event.defaultPrevented) return;
    if (event.metaKey && !event.altKey && !event.shiftKey && event.key.toLowerCase() === 'k') {
      event.preventDefault();
      if (!topModal()) root.querySelector<HTMLButtonElement>('[data-testid="quick-search-open"]')?.click();
      return;
    }
    if (event.key !== 'Escape') return;
    if (document.querySelector('dialog.wizard-registration-dialog[open], dialog.environment-settings-dialog[open]')) return;
    const openMenu = root.querySelector<HTMLDetailsElement>('details.container-tools-menu[open]');
    if (openMenu) {
      openMenu.open = false;
      openMenu.querySelector<HTMLElement>('summary')?.focus();
      event.preventDefault();
      return;
    }
    if (state.externalDrivesModal?.open) {
      if (!state.externalDrivesModal.busy) {
        state.externalDrivesModal = undefined;
        render(root, state);
      }
      return;
    }
    if (state.exePromptModal) {
      if (!state.exePromptModal.busy) {
        state.exePromptModal = undefined;
        render(root, state);
      }
      return;
    }
    if (state.activePage === 'library' && state.customInstallOpen && state.customInstall.step !== 'installing') {
      resetCustomInstall(state);
      state.customInstallOpen = false;
      render(root, state);
      return;
    }
    if (state.activePage === 'library' && state.libraryDetailOpen) {
      if (state.liveLogDrawerOpen) {
        root.querySelector<HTMLButtonElement>('.live-log-drawer-toggle')?.click();
        return;
      }
      state.libraryDetailOpen = false;
      renderSheet(root, state);
    }
  });

  // Drain files opened via Finder double-click / "Open With Exevery" / Dock drop.
  // A preview can stay open longer than a second app's handoff. Read the
  // next documents promptly, while presenting them in the original order.
  let pollingFiles = false;
  let presenting = Promise.resolve();
  let queued = 0;
  const pollPendingOpenFiles = async (): Promise<void> => {
    if (!state.bridge.getPendingOpenFiles || pollingFiles || queued >= 8) return;
    pollingFiles = true;
    try {
      const pending = await state.bridge.getPendingOpenFiles();
      for (const notice of pending?.launcher_link_notices ?? []) launcherLinkToast(notice);
      if (!pending?.recipe_files?.length && !pending?.files?.length) return;
      // A cold launch can deliver the document before the account is known.
      // Drain the native handoff first, then bind it to the initialized workspace.
      if (pending.recipe_files?.length) await Promise.all([started, state.runtimePreparation ? undefined : initialRuntime]);
      const owner = workspace(state);
      queued++;
      presenting = presenting.then(async () => {
        for (const [index,text] of (pending.recipe_files ?? []).entries()) {
          if (owner !== workspace(state)) return;
          const key = pending.recipe_applications?.[index];
          const application = typeof text === 'string' && typeof key === 'string' &&
            /^com\.exevery\.recipeapp\.[a-z0-9-]{1,63}\.[0-9a-f]{64}$/.test(key) ? key : undefined;
          if (application && typeof text === "string" && await reopenRecipeApp(state,root,application,text)) continue;
          if (owner === workspace(state)) await previewRecipeFile(state,root,text,application);
        }
        for (const path of pending.files ?? []) {
          if (owner !== workspace(state)) return;
          if (typeof path === 'string' && path.trim()) await handleOpenedOrDroppedFile(state,root,path);
        }
      }).catch(() => undefined).finally(() => { queued--; });
    } catch {
      // Ignore on bridges that do not expose /pending-open-files
    } finally {
      pollingFiles = false;
    }
  };
  void pollPendingOpenFiles();
  setInterval(() => {
    void pollPendingOpenFiles();
  }, 1_500);
}

export const startApp = (): Promise<void> => bootstrap().catch((err: unknown) => {
  const root = document.querySelector<HTMLDivElement>('#app');
  if (!root) return;
  const rawMessage = err instanceof Error ? err.message : String(err);
  console.error('EXEVERY_BOOTSTRAP_ERROR', rawMessage);
  const brandName = getBrandName();
  const safeMessage = esc(trText(`Unable to load ${brandName} state. Open diagnostics for details.`));
  const detail = `<details class="boot-diagnostics"><summary>${esc(trText('Developer diagnostics'))}</summary><pre>${esc(rawMessage)}</pre></details>`;
  root.innerHTML = `<div class="boot-error"><h1>${esc(brandName)}</h1><p>${safeMessage}</p>${detail}</div>`;
});
