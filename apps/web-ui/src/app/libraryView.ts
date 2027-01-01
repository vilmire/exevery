import { getBrandName } from '../brand';
import { decorateTile, libraryOrder, libraryViewControls, orderTiles, recentBanner, type ShelfCard } from './libraryPresentation';
import { belongsToLibrary } from './externalDrives';
import { libraryKind } from './libraryKind';
import { gameKey, gameShelf, primaryTileKey } from './gameShelf';
import { compareEntriesByName, normalizeTitleKey } from './libraryItems';
import { type ShelfSheet, availableSources, isSourceEntry, shelfSources } from './shelfSources';
import { trText } from '../i18n';
import { LIBRARY_FILTER_CHIPS, matchesLibraryFilter } from '../runtime/libraryFilter';
import { renderUnifiedProgressHtml, resolveUnifiedProgress } from '../runtime/progress';
import { type AppEntry, type AppState, openNewCustomInstall } from './state';
import { esc } from './uiKit';
import { actionGlyph, appIconInnerHtml, iconStyleAttr } from './iconsHtml';
import { launchedGame, launchStage } from './launchedGame';
import {
  instanceBadgeLabel,
  isInstallInProgress,
  isOnLibraryShelf,
  resolveAppArchetype,
  isRunningEntry,
  isRuntimeReady,
  openBlockedReason,
  listStatus,
  localizedAppName,
  localizedAppSummary,
  unfinishedInstallLabel,
} from './appModel';
import { firstChoicesHtml, renderStartGuide, wireFirstChoices } from './startGuide';
import { appParts, setupStep } from './parts';
import { renderDiscover } from './discover';
import { renderPlayTips } from './playTips';
import { renderRuntimeCard, runtimeMissing } from './runtimePreparation';
import { showTileContextMenu } from './contextMenu';
import { doOpen, launchRegistration } from './lifecycle';
import { buildEntryProgressInput } from './sidebar';
import { renderCustomInstallPane, renderInstallActivity } from './wizard';
import { renderPreparedApps } from './preparedApps';
import { renderDetail, renderRegistrationSheet } from './detail';
import { render, renderSheet } from './render';
import { dressSheet } from './backgroundSettings';
import { dressCovers } from './libraryArt';
import { type ShelfItem, shelfItems } from './shelfItems';

/** Slug of the app whose panel the last library render showed, so the
 * panel animates in only on open. */
let lastRenderedDetailSlug: string | undefined;

/** Library icon sizes, smallest first; the largest is the default. */
const LIBRARY_ICON_SIZES = ['small', 'medium', 'large'] as const;
type LibraryIconSize = (typeof LIBRARY_ICON_SIZES)[number];
const LIBRARY_ICON_SIZE_KEY = 'exevery.library.iconSize';

export function libraryIconSize(): LibraryIconSize {
  try {
    const saved = localStorage.getItem(LIBRARY_ICON_SIZE_KEY);
    return LIBRARY_ICON_SIZES.find((size) => size === saved) ?? 'large';
  } catch {
    return 'large';
  }
}

function sectionHeading(text: string): HTMLElement {
  const heading = document.createElement('h2');
  heading.className = 'library-section';
  heading.textContent = trText(text);
  return heading;
}

/** The app, or a shelf source's game, whose sheet is open. */
function selectedDetail(state: AppState): { selected?: AppEntry; external?: ShelfSheet } {
  if (!state.libraryDetailOpen) return {};
  // A source's game has its own panel (it has no app entry).
  const external = shelfSources().map((source) => source.selected(state)).find((sheet) => !!sheet);
  if (external) return { external };
  const selected = state.entries.find((e) => e.app.slug === state.selectedSlug);
  if (state.selectedRegId && !selected?.instance?.registrations?.some(reg => reg.id === state.selectedRegId)) {
    state.libraryDetailOpen = false;
    state.selectedRegId = undefined;
    return {};
  }
  return selected?.instance?.profile_slug === 'raw-onboarding' && unfinishedInstallLabel(selected.instance) ? {} : { selected };
}

/** The sheet that floats over the shelf; undefined when none is open. */
function renderSheetFor(state: AppState, root: HTMLElement, items: Map<string, ShelfItem>): HTMLElement | undefined {
  const { selected, external } = selectedDetail(state);
  // It slides in only when it opens, not on every re-render while open.
  const opening = lastRenderedDetailSlug === undefined;
  lastRenderedDetailSlug = selected?.app.slug ?? external?.key;
  if (!lastRenderedDetailSlug) return undefined;
  const sheet = document.createElement('div');
  sheet.className = 'library-detail' + (opening ? ' is-entering' : '');
  sheet.dataset.testid = 'library-detail';
  sheet.setAttribute('role', 'dialog');
  sheet.setAttribute('aria-modal', 'true');
  // Takes focus when it opens (render.ts); which sheet it is, so a switch to
  // another app's sheet counts as a new one.
  sheet.tabIndex = -1;
  sheet.dataset.viewSheet = selected && state.selectedRegId ? `${selected.app.slug}/${state.selectedRegId}` : lastRenderedDetailSlug;
  const closeBar = document.createElement('div');
  closeBar.className = 'library-detail-close';
  closeBar.innerHTML = `<button type="button" class="action-icon panel-close" data-action="library-detail-close" data-testid="library-detail-close">${actionGlyph('close', trText('닫기'))}</button>`;
  closeBar.querySelector<HTMLButtonElement>('[data-action="library-detail-close"]')?.addEventListener('click', () => {
    state.libraryDetailOpen = false;
    renderSheet(root, state);
  });
  if (selected) {
    const registration = state.selectedRegId
      ? selected.instance?.registrations?.find((r) => r.id === state.selectedRegId)
      : undefined;
    sheet.setAttribute('aria-label', registration?.label || localizedAppName(selected.app, selected.instance));
    sheet.append(closeBar, registration ? renderRegistrationSheet(state, selected, registration, root) : renderDetail(state, selected, root));
    const instanceId = selected.instance?.instance_id;
    const category = instanceId ? libraryKind(state, selected, registration) : undefined;
    if (category?.toggle && !sheet.querySelector('.inline-name-form')) {
      const change = document.createElement('button');
      change.type = 'button';
      change.className = 'btn-text library-change-kind';
      change.dataset.testid = 'library-change-kind';
      change.textContent = trText(category.kind === 'apps' ? 'Show as game' : 'Show as app');
      change.onclick = event => {
        if (event.detail > 1 || !change.isConnected) return;
        const live = state.entries.find(entry => entry.instance?.instance_id === instanceId);
        const program = live?.instance?.registrations?.find(r => r.id === registration?.id);
        if (!live || (registration && !program)) return;
        const current = libraryKind(state, live, program);
        if (current.stamp !== category.stamp || current.kind !== category.kind) return;
        current.toggle?.();
        if (state.libraryFilter === category.kind) state.libraryFilter = category.kind === 'apps' ? 'games' : 'apps';
        render(root, state);
        root.querySelector<HTMLButtonElement>('[data-testid=library-change-kind]')?.focus({ preventScroll: true });
      };
      const header = sheet.querySelector('.app-detail-header');
      (header?.querySelector('.app-detail-badges') ?? header)?.append(change);
    }
    dressSheet(state, sheet, instanceId && items.get(registration ? gameKey(instanceId, registration.id) : primaryTileKey(instanceId)));
  } else if (external) {
    sheet.append(closeBar, external.render(root));
    dressSheet(state, sheet, items.get(external.itemKey));
  }
  return sheet;
}

// The dimmed area receives the entire click, even over a launch or quit button.
function mountSheet(split: HTMLElement, sheet: HTMLElement) {
  const backdrop = document.createElement('div');
  backdrop.className = 'library-backdrop';
  backdrop.setAttribute('aria-hidden', 'true');
  backdrop.oncontextmenu = event => event.preventDefault();
  backdrop.onclick = () => sheet.querySelector<HTMLButtonElement>('[data-action="library-detail-close"]')?.click();
  split.append(backdrop, sheet);
}

/** The places of the tiles as they were drawn last; `waiting` when newer data would have moved them. */
const places = new WeakMap<AppState, { view: string; keys: string[]; waiting: boolean }>();
const placeKey = (tile: HTMLElement): string => tile.dataset.filterSlug ?? '';

/**
 * While a sheet is open the tiles behind it stay where they are: what was added
 * or renamed meanwhile takes its place when the sheet closes.
 */
function holdPlaces(state: AppState, grid: HTMLElement, dividers: HTMLElement[], view: string, hold: boolean): void {
  const tiles = [...grid.querySelectorAll<HTMLElement>('.library-tile')];
  const keys = tiles.map(placeKey);
  const last = places.get(state);
  const open = tiles.find((tile) => tile.classList.contains('is-selected'));
  if (!hold || last?.view !== view || (open && !last.keys.includes(placeKey(open)))) {
    places.set(state, { view, keys, waiting: false });
    return;
  }
  const rank = new Map(last.keys.map((key, index) => [key, index]));
  const children = [...grid.children];
  let start = 0;
  for (const before of [...dividers, null]) {
    const end = before ? children.indexOf(before) : children.length;
    const group = children.slice(start, end).filter((el): el is HTMLElement => el.classList.contains('library-tile'));
    start = end + 1;
    group.filter((tile) => rank.has(placeKey(tile)) || void tile.remove())
      .sort((a, b) => rank.get(placeKey(a))! - rank.get(placeKey(b))!)
      .forEach((tile) => grid.insertBefore(tile, before));
  }
  const shown = [...grid.querySelectorAll<HTMLElement>('.library-tile')].map(placeKey);
  last.waiting = shown.length !== keys.length || shown.some((key, index) => key !== keys[index]);
}

/**
 * Opens, switches or closes the sheet over the page that is there; nothing
 * behind it is touched but the mark of the open tile. False when the page has
 * to be drawn anew: a tile that is only there with its sheet, or what waited.
 */
export function updateSheet(state: AppState, root: HTMLElement, split: HTMLElement): boolean {
  const { selected, external } = selectedDetail(state);
  const open = !!selected || !!external;
  if ((selected && !selected.instance) || split.querySelector('.library-tile.is-selected:not(.is-installed)')
    || (!open && places.get(state)?.waiting)) return false;
  const sheet = renderSheetFor(state, root, new Map(open ? shelfItems(state, root).map((item) => [item.key, item]) : []));
  split.querySelector(':scope > .library-backdrop')?.remove();
  split.querySelector(':scope > .library-detail')?.remove();
  split.classList.toggle('has-detail', !!sheet);
  if (sheet) mountSheet(split, sheet);
  split.querySelectorAll<HTMLElement>('.library-tile').forEach((tile) => {
    const opens = tile.querySelector<HTMLElement>('[data-opens-sheet]')?.dataset.opensSheet ?? tile.dataset.filterSlug;
    tile.classList.toggle('is-selected', !!sheet && opens === sheet.dataset.viewSheet);
  });
  root.querySelectorAll<HTMLElement>('#sidebar-running [data-slug]').forEach((chip) => {
    chip.classList.toggle('is-selected', !!selected && chip.dataset.slug === selected.app.slug);
  });
  return true;
}

export function renderLibraryPageMain(state: AppState, root: HTMLElement): HTMLElement {
  const wrap = document.createElement('div');
  wrap.className = 'detail-pane library-page';
  wrap.dataset.testid = 'library-page';

  // Nothing can be added without the runtime, so the pages for adding give way
  // to the library and its card until it is installed.
  const missing = runtimeMissing(state);
  const installing = state.customInstall.step === 'installing';

  if (state.preparedApps && !missing) {
    wrap.append(renderPreparedApps(state, root, state.preparedApps));
    return wrap;
  }

  const source = shelfSources().find((s) => s.id === state.shelfPage);
  if (source && !missing) {
    const header = document.createElement('div');
    header.className = 'page-header';
    header.innerHTML = `
      <div class="page-title" data-view-heading role="heading" aria-level="1" tabindex="-1">${source.pageTitle}</div>
      <div class="page-header-actions">
        <button type="button" class="btn-sm" data-action="${source.id}-refresh">새로 고침</button>
        <button type="button" class="btn-sm" data-action="${source.id}-close">라이브러리로 돌아가기</button>
      </div>
    `;
    header.querySelector<HTMLButtonElement>(`[data-action="${source.id}-close"]`)?.addEventListener('click', () => {
      state.shelfPage = undefined;
      render(root, state);
    });
    header.querySelector<HTMLButtonElement>(`[data-action="${source.id}-refresh"]`)?.addEventListener('click', () => {
      source.refreshPage(state, root);
    });
    wrap.append(header, source.renderPage(state, root));
    return wrap;
  }

  if (state.customInstallOpen && !state.customInstall.recipeDialog && (!missing || installing)) {
    wrap.classList.add('library-install-page');
    wrap.append(renderCustomInstallPane(state, root));
    return wrap;
  }

  const activeFilter = state.libraryFilter ?? 'all';
  const shelf = gameShelf(state);
  const currentSearchQuery = state.librarySearchQuery ?? '';

  const addBlocked = missing ? ' disabled title="Install the Windows runtime in the library first."' : '';
  const header = document.createElement('div');
  header.className = 'page-header';
  header.innerHTML = `
    <div>
      <div class="page-title" data-view-heading role="heading" aria-level="1" tabindex="-1">Library</div>
    </div>
    <div class="page-header-actions">
      <input type="search" class="library-search-input" data-action="library-search" data-testid="library-search-input" aria-label="Search apps" placeholder="Search apps…" value="${esc(currentSearchQuery)}" autocomplete="off" spellcheck="false">
        <button type="button" class="btn-primary" data-action="open-custom-install" data-testid="library-add-custom"${addBlocked}>+ Add Windows app</button>
    </div>
  `;
  header.querySelector<HTMLButtonElement>('[data-action="open-custom-install"]')?.addEventListener('click', () => {
    openNewCustomInstall(state);
    render(root, state);
  });
  wrap.append(header);
  // A new user's steps hold the permission and runtime cards themselves.
  // With the first game on its way, what to know about it takes their place.
  const tips = renderPlayTips(() => render(root, state));
  const guide = tips ? undefined : renderStartGuide(state, root);
  const discover = tips || guide ? undefined : renderDiscover(state, root);
  // The page starts there, also for the keyboard.
  if (guide) header.querySelector('[data-view-heading]')?.removeAttribute('data-view-heading');
  if (tips || guide) wrap.append((tips ?? guide)!);
  // Optional requests belong after the games, never above an installation.
  const optional = !discover && !tips && !guide && !missing;
  const permissions = optional ? setupStep()?.card() : undefined;
  const invite = optional ? appParts().map(part => part.invitation?.(state, root)).find(Boolean) : undefined;
  const runtimeCard = guide ? undefined : renderRuntimeCard(state, root);
  if (runtimeCard) wrap.append(runtimeCard);
  const installActivity = renderInstallActivity(state, root);

  const filterBar = document.createElement('div');
  filterBar.className = 'library-filter-bar';
  filterBar.dataset.testid = 'library-filter-bar';
  filterBar.setAttribute('role', 'toolbar');
  filterBar.setAttribute('aria-label', 'Library filters');
  const chips = [...LIBRARY_FILTER_CHIPS, { id: 'recent', koLabel: '최근 실행' }];
  filterBar.innerHTML = chips.map((chip) => {
    const isActive = chip.id === activeFilter;
    return `<button type="button" class="library-filter-chip${isActive ? ' is-active' : ''}" data-library-filter="${chip.id}" data-testid="library-filter-${chip.id}" aria-pressed="${isActive ? 'true' : 'false'}">${esc(trText(chip.koLabel))}</button>`;
  }).join('');
  const tools = document.createElement('div');
  tools.className = 'library-tools';
  tools.innerHTML = `
      <div class="library-icon-size" role="group" aria-label="${esc(trText('Icon size'))}" data-testid="library-icon-size">
        <button type="button" class="btn-sm" data-action="library-icon-smaller" data-testid="library-icon-smaller" aria-label="${esc(trText('Smaller icons'))}" title="${esc(trText('Smaller icons'))}">−</button>
        <button type="button" class="btn-sm" data-action="library-icon-larger" data-testid="library-icon-larger" aria-label="${esc(trText('Larger icons'))}" title="${esc(trText('Larger icons'))}">+</button>
      </div>
  `;
  tools.prepend(filterBar);

  // The app, or a shelf source's game, whose sheet is open.
  const { selected, external } = selectedDetail(state);

  // The grid, with the sheet over it when one is open.
  const split = document.createElement('div');
  split.className = 'library-split' + (selected || external ? ' has-detail' : '');

  const grid = document.createElement('div');
  grid.className = 'library-grid';
  grid.dataset.testid = 'library-grid';
  grid.dataset.iconSize = libraryIconSize();
  if (installActivity) grid.append(installActivity);
  // In the list, so that it scrolls away and no tile moves when a sheet opens.
  if (discover) grid.append(discover);

  // What a tile is, for its picture.
  const items = new Map(shelfItems(state, root).map((item) => [item.key, item]));
  const cards: ShelfCard[] = [];
  tools.append(libraryViewControls(grid, () => render(root, state), activeFilter === 'recent'));
  grid.append(tools);
  const gamesHeading = sectionHeading('Games');
  const launchersHeading = sectionHeading('Launcher tiles');
  const appsHeading = sectionHeading('App tiles');
  const headings = { games: gamesHeading, launchers: launchersHeading, apps: appsHeading };
  grid.append(gamesHeading, launchersHeading, appsHeading);
  const putTile = (tile: HTMLElement, item?: ShelfItem) => {
    if (item) {
      cards.push({ tile, item });
      tile.dataset.kind = item.kind;
    }
    grid.insertBefore(tile, tile.dataset.kind === 'games' ? launchersHeading : tile.dataset.kind === 'launchers' ? appsHeading : null);
  };

  for (const item of items.values()) {
    const { registration: reg, entry } = item;
    if (!reg || !entry?.instance) continue;
    const running = isRunningEntry(entry);
    const activeRegId = entry.instance.active_registration_id;
    const regLabel = item.title;
    const isRegRunning = running && !entry.instance?.launch_phase && activeRegId === reg.id;
    const key = gameKey(entry.instance.instance_id, reg.id);
    const pinned = shelf.isPinned(key);
    const recent = shelf.recentIndex(key);
    const stage = entry.instance.launch_phase && activeRegId === reg.id
      ? 'pending' : !isRegRunning && launchStage(entry.instance.instance_id, reg.id);
    const subTile = document.createElement('div');
    const isRegSelected = state.libraryDetailOpen && state.selectedSlug === entry.app.slug && state.selectedRegId === reg.id;
    subTile.className = `library-tile is-installed is-subgame-tile${isRegRunning ? ' is-running' : ''}${isRegSelected ? ' is-selected' : ''}`;
    subTile.dataset.testid = `library-subgame-tile-${entry.app.slug}-${reg.id}`;
    subTile.dataset.running = isRegRunning ? 'true' : 'false';
    subTile.dataset.pinned = String(pinned);
    subTile.dataset.filterInstalled = 'true';
    subTile.dataset.filterRunning = isRegRunning ? 'true' : 'false';
    if (recent >= 0) subTile.dataset.recent = String(recent);
    subTile.dataset.filterName = regLabel;
    subTile.dataset.filterSlug = `${entry.app.slug}:${reg.id}`;
    subTile.innerHTML = `
      <div class="library-tile-head">
        <div class="library-tile-icon-wrap">
          <div class="library-tile-icon"${iconStyleAttr(reg.id + '-' + regLabel, entry.instance, reg)}>${appIconInnerHtml(regLabel, reg.icon_data_url, reg.id + '-' + regLabel)}</div>
          ${isRegRunning ? '<span class="dock-running-dot" aria-hidden="true"></span>' : ''}
        </div>
        <div class="library-tile-meta">
          <div class="library-tile-name">${esc(regLabel)}</div>
          ${stage ? `<span class="game-launch-state" data-testid="game-launch-state">${stage === 'unconfirmed' ? '실행 미확인' : '시작 중…'}</span>` : ''}
        </div>
      </div>
      <button type="button" class="tile-more-btn" data-action="subgame-details" data-opens-sheet="${esc(`${entry.app.slug}/${reg.id}`)}" title="이 앱의 모든 설정…" aria-label="Details">⋯</button>
      ${isRegRunning ? '<span class="library-tile-running-badge sr-only">실행 중</span>' : ''}
    `;
    const launchSubGame = async (): Promise<void> => {
      if (!entry.instance) return;
      state.selectedSlug = entry.app.slug;
      if (state.prefixLibraries?.some(library => !library.connected && belongsToLibrary(entry.instance?.prefix_path_override, library))) {
        openSubGameDetail();
        return;
      }
      if (state.bridge.launchContainerMetal) {
        await launchRegistration(state, entry, root, reg.id);
      } else {
        void doOpen(state, entry, root, document.createElement('button'));
      }
    };
    const openSubGameDetail = (): void => {
      state.selectedSlug = entry.app.slug;
      state.selectedRegId = reg.id;
      state.libraryDetailOpen = true;
      renderSheet(root, state);
    };
    // Same as an app tile: a click opens the panel, where each game has its own ▶.
    subTile.addEventListener('click', (e) => {
      const target = e.target as HTMLElement | null;
      if (target?.closest('button')) return;
      openSubGameDetail();
    });
    subTile.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      e.stopPropagation();
      showTileContextMenu(e.clientX, e.clientY, state, entry, root,
        subTile.querySelector<HTMLButtonElement>('.tile-more-btn')!, openSubGameDetail, {
        regId: reg.id,
        regLabel,
        onLaunch: () => {
          void launchSubGame();
        }
      });
    });
    subTile.querySelector<HTMLButtonElement>('[data-action="subgame-details"]')?.addEventListener('click', (e) => {
      e.stopPropagation();
      openSubGameDetail();
    });
    if (!isRegRunning && !stage && entry.session.phase !== 'opening' && !launchedGame(entry.instance) && isRuntimeReady(entry.instance) &&
        !entry.instance.launch_phase && state.bridge.launchContainerMetal && !isInstallInProgress(entry) && !missing) {
      const play = document.createElement('button');
      play.type = 'button';
      play.className = 'library-tile-action';
      play.setAttribute('aria-label', trText('Open'));
      play.addEventListener('click', async event => {
        event.stopPropagation();
        if (play.disabled || entry.session.phase === 'opening' || launchedGame(entry.instance)) return;
        play.disabled = true;
        try { await launchSubGame(); } finally { play.disabled = false; }
      });
      subTile.append(play);
    }
    putTile(subTile, item);
  }
  for (const { tile, itemKey } of availableSources(state).flatMap((s) => s.tiles(state, root))) {
    putTile(tile, items.get(itemKey));
  }

  // Sort installed apps first so the user's ready-to-run apps appear before uninstalled presets
  const sortedEntries = [...state.entries].sort((a, b) => {
    const aInst = a.instance ? 1 : 0;
    const bInst = b.instance ? 1 : 0;
    return bInst - aInst || compareEntriesByName(a, b);
  });

  const renderedMainTitleKeys = new Set<string>();
  for (const entry of sortedEntries) {
    // A template the user has not installed lives in the Add Windows app
    // flow, not on the shelf. It stays while it is busy or open so an
    // install started from that flow keeps its tile and progress.
    if (!isOnLibraryShelf(state, entry) || isSourceEntry(entry)) continue;
    if (entry.instance && shelf.isHidden(entry.instance.instance_id) && !isRunningEntry(entry) && !isInstallInProgress(entry)) continue;
    if (entry.instance?.profile_slug === 'raw-onboarding' && unfinishedInstallLabel(entry.instance)) continue;
    const tile = document.createElement('div');
    const isInstalled = !!entry.instance;
    const running = isRunningEntry(entry);
    // A game's sheet belongs to the game tile, not to its launcher's.
    const isSelected = state.libraryDetailOpen && state.selectedSlug === entry.app.slug && !state.selectedRegId;
    const normKey = normalizeTitleKey(entry.app.name);
    // Only a template gives way to a tile with its name: an installed app
    // always has one, also when another is named the same.
    const isDuplicateTile = !isInstalled && renderedMainTitleKeys.has(normKey);
    renderedMainTitleKeys.add(normKey);
    tile.className = `library-tile${isInstalled ? ' is-installed' : ''}${isSelected ? ' is-selected' : ''}${running ? ' is-running' : ''}`;
    if (isDuplicateTile) {
      tile.dataset.duplicateHidden = 'true';
      tile.style.display = 'none';
    }
    tile.dataset.slug = entry.app.slug;
    tile.dataset.testid = `library-tile-${entry.app.slug}`;
    tile.dataset.running = running ? 'true' : 'false';
    tile.dataset.kind = resolveAppArchetype(entry.app, entry.instance) === 'game-launcher' ? 'launchers' : 'apps';
    tile.dataset.filterInstalled = String(!!entry.instance && !isInstallInProgress(entry) && !unfinishedInstallLabel(entry.instance));
    tile.dataset.filterRunning = running ? 'true' : 'false';
    tile.dataset.filterName = `${localizedAppName(entry.app, entry.instance)} ${entry.app.name}`;
    tile.dataset.filterSlug = entry.app.slug;
    const recent = entry.instance ? shelf.recentIndex(primaryTileKey(entry.instance.instance_id)) : -1;
    if (recent >= 0) tile.dataset.recent = String(recent);
    const badgeInstalled = isInstalled ? `<span class="badge badge-installed">${esc(instanceBadgeLabel(entry.instance, isInstallInProgress(entry)))}</span>` : '';
    const statusText = listStatus(entry.session, entry.instance, isInstallInProgress(entry));
    const tileProgressDesc = resolveUnifiedProgress(buildEntryProgressInput(entry));
    const tileProgressHtml = tileProgressDesc
      ? renderUnifiedProgressHtml(tileProgressDesc, entry.app.slug, 'tile')
      : '';
    // The tile carries Install or Open. An app that runs or starts is quit from
    // its sheet, its menu or the status bar, never by a button on its icon.
    type TilePrimary = {
      label: string;
      action: 'install' | 'open';
      disabled: boolean;
      title?: string;
    };
    let primary: TilePrimary | undefined;
    if (!isInstalled || entry.instance?.status === 'install_failed') {
      primary = {
        label: isInstalled ? 'Reinstall' : 'Install',
        action: 'install',
        disabled: false,
      };
    } else if (!running) {
      const blocked = !entry.instance || !isRuntimeReady(entry.instance) || !entry.app.launchable;
      primary = {
        label: 'Open',
        action: 'open',
        disabled: blocked,
        title: blocked ? openBlockedReason(entry) ?? undefined : undefined,
      };
    }
    tile.innerHTML = `
      <div class="library-tile-head">
        <div class="library-tile-icon-wrap">
          <div class="library-tile-icon"${iconStyleAttr(entry.app.slug, entry.instance)}>${appIconInnerHtml(entry.app.name, entry.instance?.icon_data_url, entry.app.slug)}</div>
          ${running ? '<span class="dock-running-dot" aria-hidden="true"></span>' : ''}
        </div>
        <div class="library-tile-meta">
          <div class="library-tile-name">${esc(localizedAppName(entry.app, entry.instance))}</div>
        </div>
      </div>
      <button type="button" class="tile-more-btn" data-action="library-details" data-testid="library-details-${entry.app.slug}" data-opens-sheet="${esc(entry.app.slug)}" title="설정 및 상세 정보" aria-label="Details"><span class="sr-only">Details</span><span aria-hidden="true">⋯</span></button>
      ${running ? `<span class="library-tile-running-badge sr-only" data-testid="library-running-badge-${esc(entry.app.slug)}">실행 중</span>` : ''}
      ${entry.instance?.profile_slug === 'raw-onboarding' ? '' : `<div class="library-tile-summary">${esc(localizedAppSummary(entry.app))}</div>`}
      <div class="library-tile-badges">${badgeInstalled}</div>
      ${tileProgressHtml}
      <div class="library-tile-foot">
        <span class="library-tile-status">${esc(statusText)}</span>
        <div class="library-tile-actions">
          ${primary ? `<button type="button" class="btn-sm btn-primary library-tile-action" data-action="library-primary" data-primary="${primary.action}" data-testid="library-action-${entry.app.slug}"${primary.disabled ? ' disabled' : ''}${primary.title ? ` title="${esc(primary.title)}"` : ''}>${esc(primary.label)}</button>` : ''}
        </div>
      </div>
    `;
    const openDetail = (): void => {
      state.selectedSlug = entry.app.slug;
      state.selectedRegId = undefined;
      state.libraryDetailOpen = true;
      renderSheet(root, state);
    };
    tile.querySelector<HTMLButtonElement>('[data-action="library-details"]')?.addEventListener('click', (e) => {
      e.stopPropagation();
      openDetail();
    });
    tile.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      e.stopPropagation();
      if (!entry.instance) {
        openDetail();
        return;
      }
      showTileContextMenu(e.clientX, e.clientY, state, entry, root,
        tile.querySelector<HTMLButtonElement>('.tile-more-btn')!, openDetail);
    });
    // A click only opens the app's panel. Installing and opening are the
    // panel's own buttons, so reaching for details never starts anything.
    tile.addEventListener('click', (e) => {
      const target = e.target as HTMLElement | null;
      if (target?.closest('button')) return;
      openDetail();
    });
    const primaryBtn = tile.querySelector<HTMLButtonElement>('[data-action="library-primary"]');
    primaryBtn?.addEventListener('click', (e) => {
      e.stopPropagation();
      if (!primary || primaryBtn.disabled) return;
      state.selectedSlug = entry.app.slug;
      if (primary.action === 'install') {
        // The sheet has the Install button, with everything an install asks.
        openDetail();
      } else {
        void doOpen(state, entry, root, primaryBtn);
      }
    });
    const item = entry.instance && items.get(primaryTileKey(entry.instance.instance_id));
    putTile(tile, item);
  }

  for (const card of cards) decorateTile(root, state, card, () => render(root, state));
  const banner = guide || missing || tips ? undefined : recentBanner(state, cards);
  if (banner) grid.insertBefore(banner, tools);
  dressCovers(state, grid, cards.filter(card => card.item.kind === 'games'));

  // The DOM order matches keyboard traversal as well as the visual order.
  // The installed chip only changes the result while a setup tile is present.
  const installedChip = filterBar.querySelector<HTMLButtonElement>('[data-library-filter="installed"]')!;
  installedChip.hidden = !grid.querySelector('.library-tile[data-filter-installed="false"]:not([data-duplicate-hidden="true"])');
  if (installedChip.hidden && activeFilter === 'installed') state.libraryFilter = 'all';
  const recentTiles = [...grid.querySelectorAll<HTMLElement>('.library-tile[data-recent]')];
  const recentChip = filterBar.querySelector<HTMLButtonElement>('[data-library-filter="recent"]')!;
  recentChip.hidden = !recentTiles.length && activeFilter !== 'recent';
  const order = libraryOrder.read();
  if (activeFilter === 'recent') {
    recentTiles.sort((a, b) => Number(a.dataset.recent) - Number(b.dataset.recent));
    grid.append(...recentTiles);
  } else if (order !== 'type') {
    grid.append(...orderTiles([...grid.querySelectorAll<HTMLElement>('.library-tile')], order));
  } else {
    // Keep pins at the top of their own group, including apps and external games.
    for (const { tile, item } of [...cards].reverse()) {
      if (tile.dataset.pinned !== 'true') continue;
      const heading = headings[item.kind];
      if (tile !== heading.nextElementSibling) grid.insertBefore(tile, heading.nextElementSibling);
    }
  }
  holdPlaces(state, grid, [launchersHeading, appsHeading], activeFilter === 'recent' ? 'recent' : 'all-' + order,
    (!!selected || !!external) && !!root.querySelector('.library-grid'));

  // The last place on the shelf is where the next app goes, so a short
  // library reads as a start rather than as empty space.
  const addTile = document.createElement('button');
  addTile.type = 'button';
  addTile.className = 'library-add-tile';
  addTile.dataset.testid = 'library-add-tile';
  addTile.innerHTML = `
    <span class="library-add-tile-icon" aria-hidden="true">
      <svg viewBox="0 0 24 24" width="30" height="30" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><path d="M12 5v14M5 12h14"/></svg>
    </span>
    <span class="library-add-tile-name">${esc(trText('Windows 앱 추가'))}</span>
  `;
  addTile.addEventListener('click', () => {
    openNewCustomInstall(state);
    render(root, state);
  });
  if (!missing) grid.append(addTile);

  const emptyFilterState = document.createElement('div');
  emptyFilterState.className = 'library-empty-filter-state';
  emptyFilterState.dataset.testid = 'library-empty-filter-state';
  emptyFilterState.hidden = true;
  emptyFilterState.innerHTML = `
    <div class="library-empty-filter-title">${esc(trText('조건에 맞는 앱이 없습니다.'))}</div>
    <div class="library-empty-filter-sub">${esc(trText('검색어나 필터를 변경하거나 초기화해 보세요.'))}</div>
    <button type="button" class="btn-sm btn-primary" data-action="library-reset-filters" data-testid="library-reset-filters">${esc(trText('필터 초기화'))}</button>
  `;
  grid.append(emptyFilterState);

  const emptyLibraryState = document.createElement('div');
  emptyLibraryState.className = 'library-start-apps';
  emptyLibraryState.dataset.testid = 'library-empty-state';
  emptyLibraryState.hidden = true;
  emptyLibraryState.innerHTML = `
    <div class="library-feature library-welcome">
      <div class="feature-label" translate="no">${esc(getBrandName())}</div>
      <h2>${esc(trText('첫 앱을 추가하세요'))}</h2>
      <div class="feature-actions">
        <button type="button" data-welcome-add>＋ ${esc(trText('Add app'))}</button>
      </div>
    </div>
    ${firstChoicesHtml()}
  `;
  emptyLibraryState.querySelector('[data-welcome-add]')?.addEventListener('click', () => {
    openNewCustomInstall(state);
    render(root, state);
  });
  wireFirstChoices(emptyLibraryState, state, root);
  if (!missing && !guide) grid.append(emptyLibraryState);
  const applyLibraryFilterState = (): void => {
    const filter = state.libraryFilter ?? 'all';
    const q = state.librarySearchQuery ?? '';
    filterBar.querySelectorAll<HTMLButtonElement>('[data-library-filter]').forEach((btn) => {
      const isChipActive = btn.dataset.libraryFilter === filter;
      btn.classList.toggle('is-active', isChipActive);
      btn.setAttribute('aria-pressed', isChipActive ? 'true' : 'false');
    });
    let visibleCount = 0;
    const shown = new Set<string>();
    grid.querySelectorAll<HTMLElement>('.library-tile').forEach((tile) => {
      const matched = (filter !== 'recent' || tile.dataset.recent !== undefined) && matchesLibraryFilter(
        {
          slug: tile.dataset.filterSlug ?? tile.dataset.slug ?? '',
          name: `${tile.dataset.filterName ?? ''} ${tile.querySelector('.library-tile-name')?.textContent ?? ''}`,
          isInstalled: tile.dataset.filterInstalled === 'true',
          kind: tile.dataset.kind,
          pinned: tile.dataset.pinned === 'true',
          isRunning: tile.dataset.filterRunning === 'true',
          duplicateHidden: tile.dataset.duplicateHidden === 'true',
        },
        filter === 'recent' ? 'all' : filter,
        q
      );
      tile.style.display = matched ? '' : 'none';
      if (matched) {
        visibleCount++;
        shown.add(tile.dataset.kind ?? 'apps');
      }
    });
    // The whole library has a heading over each kind. A search or a filter mixes
    // them in one run, where every tile takes a card's height.
    const whole = filter === 'all' && q.trim() === '';
    if (banner) banner.hidden = !whole;
    for (const [kind, heading] of Object.entries(headings)) {
      heading.hidden = !whole || shown.size < 2 || order !== 'type' || !shown.has(kind);
    }
    grid.classList.toggle('is-mixed', !whole && shown.has('games') && shown.size > 1);
    const shelfEmpty = grid.querySelectorAll('.library-tile').length === 0;
    // Nothing here yet and nothing can be added: the card is the whole page.
    wrap.classList.toggle('library-start', shelfEmpty && (missing || Boolean(guide)) && !installActivity);
    tools.hidden = shelfEmpty && !installActivity;
    header.classList.toggle('is-empty', shelfEmpty);
    emptyLibraryState.hidden = !shelfEmpty || Boolean(installActivity);
    addTile.hidden = shelfEmpty || filter !== 'all' || q.trim() !== '';
    emptyFilterState.hidden = shelfEmpty || visibleCount > 0;
  };

  const smaller = tools.querySelector<HTMLButtonElement>('[data-action="library-icon-smaller"]');
  const larger = tools.querySelector<HTMLButtonElement>('[data-action="library-icon-larger"]');
  const showIconSize = () => {
    const at = LIBRARY_ICON_SIZES.indexOf(libraryIconSize());
    grid.dataset.iconSize = LIBRARY_ICON_SIZES[at];
    if (smaller) smaller.disabled = at === 0;
    if (larger) larger.disabled = at === LIBRARY_ICON_SIZES.length - 1;
  };
  const stepIconSize = (step: number) => {
    const at = LIBRARY_ICON_SIZES.indexOf(libraryIconSize()) + step;
    const next = LIBRARY_ICON_SIZES[Math.max(0, Math.min(LIBRARY_ICON_SIZES.length - 1, at))];
    try { localStorage.setItem(LIBRARY_ICON_SIZE_KEY, next); } catch { /* kept for this view only */ }
    showIconSize();
  };
  smaller?.addEventListener('click', () => stepIconSize(-1));
  larger?.addEventListener('click', () => stepIconSize(1));
  showIconSize();

  const searchInput = header.querySelector<HTMLInputElement>('[data-action="library-search"]');
  searchInput?.addEventListener('input', (ev) => {
    state.librarySearchQuery = (ev.currentTarget as HTMLInputElement).value;
    applyLibraryFilterState();
  });

  filterBar.querySelectorAll<HTMLButtonElement>('[data-library-filter]').forEach((chipBtn) => {
    chipBtn.addEventListener('click', () => {
      const nextFilter = (chipBtn.dataset.libraryFilter as AppState['libraryFilter']) ?? 'all';
      state.libraryFilter = nextFilter;
      if (activeFilter === 'recent' || nextFilter === 'recent') render(root, state);
      else applyLibraryFilterState();
    });
  });

  emptyFilterState.querySelector<HTMLButtonElement>('[data-action="library-reset-filters"]')?.addEventListener('click', () => {
    state.libraryFilter = 'all';
    state.librarySearchQuery = '';
    if (searchInput) searchInput.value = '';
    if (activeFilter === 'recent') render(root, state);
    else applyLibraryFilterState();
  });

  applyLibraryFilterState();

  for (const card of [permissions, invite]) {
    if (!card) continue;
    card.classList.add('library-optional');
    grid.append(card);
  }
  split.append(grid);

  const sheet = renderSheetFor(state, root, items);
  if (sheet) mountSheet(split, sheet);

  wrap.append(split);
  return wrap;
}
