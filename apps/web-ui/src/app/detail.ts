import { deferredProfile } from './launcherPolicy';
import { showInstallationRecipe } from '../community/installationRecipe';
import { busyRing } from '../runtime/progress';
import { actionGlyph } from './iconsHtml';
import { appParts } from './parts';
import { askAndStop } from './quitPrompt';
import { reportButton, reportResult, wireReport } from './reporter';
import { observer } from './observers';
import { access } from './access';
import { targetKey } from '../community/recipeDrafts';
import { changeSheet, redrawSheet, sheetEdit, wireSheetFeedback } from './sheetEdits';
import { registrationQualifiers } from './shelfItems';
import { displayOverview, wireDisplayOverview } from './displayOverview';
import { gameOverrideGuard } from './gameOverrideGuard';
import { libraryKind } from './libraryKind';
import { displayEdit } from './displayEdits';
import { gameConfigKey, gameSetting, LAUNCHER_EXES, sharedPrograms } from './gameExe';
import { renderGameDisplayHtml, wireGameDisplay } from './displays';
import { FPS_CAPS, performanceGame, UNLIMITED_FPS } from './performanceProfile';
import { maintenance } from '../community/maintenance';
import { addProfileOptions } from './installOptions';
import { LAUNCHER_GAMES, renderGameHistory } from './gameHistory';
import { gameKey, gameShelf } from './gameShelf';
import { shelfSourceOf } from './shelfSources';
import { inputProgram, renderEnvironmentSettingsButtons, wireEnvironmentSettingsButtons } from './environmentSettings';
import { renderNameEditor } from './appearance';
import { applyDomLocalization, getLocale, t, trText } from '../i18n';
import { gamePanel, panelTitle, reservedRecipeNotice } from '../community/gamePanel';
import { recipeTarget } from '../community/gameSettings';
import { notify } from './notifications';
import {
  argsWithGameArgs,
  buildCommunityApplyRequest,
  gameLaunchArgs,
  launcherOwnsArgs,
  joinLaunchArgs,
  renderCommunityRecommendationHtml,
  splitLaunchArgs,
} from '../runtime/communityRecommendation';
import type {
  CommunityRecommendation,
  AppInstance,
  ExecutableRegistration,
  GraphicsBackendType,
  SetContainerConfigRequest,
  SetContainerGameOverrideRequest,
  PictureScaling,
} from '../bridge/types';
import { type LibraryOpenSessionState } from '../runtime/openSessionState';
import { extractDiagnosticLogDetails, hasFailureRequiringLogLink } from '../runtime/diagnosticLog';
import { renderSupportBundleButtonHtml, renderSupportBundleResultHtml } from '../runtime/supportBundle';
import {
  type AppEntry,
  type AppState,
  type CommunityRecsState,
  WINDOWS_LOCALE_OPTIONS,
} from './state';
import {
  type FeedbackElementWithLogHandler,
  actionFailedMessage,
  esc,
  formatInstalledAt,
  makeBtn,
  programPathLabel,
  setFeedback,
} from './uiKit';
import {
  appIconInnerHtml,
  iconStyleAttr,
} from './iconsHtml';
import {
  environmentName,
  instanceBadgeLabel,
  environmentInUse,
  isStandaloneApp,
  isInstallInProgress,
  isRunningEntry,
  isRuntimeReady,
  isStoreLauncherTarget,
  localizedAppName,
  localizedAppSummary,
  openBlockedReason,
  pendingLaunchPhase,
  offeredGraphicsBackend, offersDxmt,
  phaseClass,
  prettyGraphicsBackend,
  resolveAppArchetype,
  stateLabel,
  subLabel,
} from './appModel';
import { belongsToLibrary, libraryIssue } from './externalDrives';
import { refreshExternalDrives, refreshStateFromBridge, refreshWebLinks } from './sync';
import { deleteScope, renderWebLinksSection } from './systemPage';
import {
  attachProfileInstallerDropZone,
  chooseProfileInstallerFile,
  doInstall,
  renderEnvPickerHtml,
} from './install';
import { renderSnapshotsSection } from './snapshots';
import { bundledProfiles } from '../community/recipes';
import { launcherSetup } from '../community/setup';
import { recordLauncherCertConsent, renderLauncherCertConsentHtml } from './launcherTrust';
import {
  doCleanup,
  doOpen,
  launchRegistration,
  doRefresh,
  doReinstall,
  doRepair,
  doUninstall,
  } from './lifecycle';
import { renderOpeningProgress } from './sidebar';
import {
  doCreateSupportBundle,
    refreshLiveDiagnosticLogs,
  renderLiveLogDrawer,
} from './diagnostics';
import { renderInstanceShareOverride } from './systemPage';
import { helpLink } from './helpLink';
import { refreshView, render } from './render';
import { launchedGame, launchStage } from './launchedGame';
import { renderWindowsPanelHtml, attachWindowsPanel } from './windowsPanel';
import { type GameResolution, lowLatencyFullscreenHint, renderGameResolutionOptions, resolutionName, wireResolutionSelect } from './gameResolution';
import { renderGraphicsMemoryControl, wireGraphicsMemoryControl } from './graphicsMemory';
import { openAppEnvironment, renderAppFileMenu, renderAppShortcutButton, wireAppFileActions } from './contextMenu';

function ensureCommunityRecs(state: AppState, root: HTMLElement, instance: AppInstance): CommunityRecsState | undefined {
  const bridge = state.bridge;
  if (!state.communityRecommendationsEnabled || !bridge.getContainerCommunityRecommendations) return undefined;
  const all = state.communityRecs ?? (state.communityRecs = {});
  // A reused registration ID can now refer to a different title.
  const fetchedFor = (instance.registrations ?? []).map(reg => targetKey(state, { instance, reg }));
  const id = instance.instance_id;
  const cur = all[id];
  if (cur && cur.fetchedFor.length === fetchedFor.length && fetchedFor.every((key, i) => cur.fetchedFor[i] === key)) return cur;
  const next: CommunityRecsState = { status: 'loading', fetchedFor, recs: {} };
  all[id] = next;
  const finish = (result: CommunityRecsState) => {
    if (state.communityRecs !== all || all[id] !== next) return;
    all[id] = result;
    redrawSheet(state, root, fetchedFor);
  };
  void bridge.getContainerCommunityRecommendations(id).then(
    res => finish({ status: 'ready', fetchedFor, source: res.source, recs: res.recommendations ?? {} }),
    () => finish({ ...next, status: 'error' }),
  );
  return next;
}

function gameProfileHtml(instance: AppInstance, reg: ExecutableRegistration, busy: string, app: boolean): string {
  const game = performanceGame(instance, reg);
  if (!game) return '';
  const caps = Array.from(new Set([...FPS_CAPS, game.cap])).map(value => {
    const text = value === 'default' ? trText('환경 설정과 같게') : value === '0' ? trText(app ? 'Use app settings' : '게임 설정대로') : value === String(UNLIMITED_FPS) ? trText('제한 없음') : value;
    return `<option value="${esc(value)}"${value === game.cap ? ' selected' : ''}>${esc(text)}</option>`;
  }).join('');
  return `<label class="game-settings-row"><span>${esc(trText(app ? 'App performance profile' : '게임별 성능 프로필'))}</span>
      <select class="detail-inline-select" data-game-profile${busy}>
        <option value="off"${!game.enabled ? ' selected' : ''}>${esc(trText('환경 설정과 같게'))}</option>
        <option value="on"${game.enabled ? ' selected' : ''}>${esc(trText(app ? 'Use app settings' : '게임별 설정'))}</option>
      </select></label>
    <label class="game-settings-row"><span>${esc(trText('프레임 제한'))}</span>
      <select class="detail-inline-select" data-game-fps${game.enabled ? busy : ' disabled aria-describedby="game-fps-hint"'}>${caps}</select></label>
    ${game.enabled ? '' : `<div class="community-rec-hint" id="game-fps-hint">${esc(trText(app ? 'Select Use app settings to set a frame limit.' : 'Choose Custom above to set a frame limit.'))}</div>`}
    <div class="community-rec-hint">${esc(trText('끄면 설정을 보관합니다. FPS 제한·렌더링 배율·대기열은 실행 환경을 다시 열면 적용됩니다.'))}</div>`;
}

/**
 * This game's own renderer and launch arguments, editable, beside the
 * community card so whatever Apply writes is in plain view.
 */
function renderGameSettingsHtml(state: AppState, entry: AppEntry, reg: ExecutableRegistration): string {
  const instance = entry.instance!;
  const app = libraryKind(state, entry, reg).kind === 'apps';
  const notice = state.bridge.gameRecipe && reservedRecipeNotice({instance, reg});
  const edit = sheetEdit(state, instance, reg);
  const shared = sharedPrograms(instance.registrations).has(gameRenderScaleExe(reg)?.toLowerCase() ?? '');
  const m = t().community;
  const saved = reg.launch_override?.graphics_backend;
  // A per-game renderer the engine does not ship is the app's default.
  const cur = saved && offeredGraphicsBackend(saved) === saved ? saved : '';
  const busy = edit?.busy ? ' disabled' : '';
  const defaultName = prettyGraphicsBackend(instance.container_config?.graphics_backend);
  const opt = (value: string, label: string) =>
    `<option value="${value}"${cur === value ? ' selected' : ''}>${esc(label)}</option>`;
  return `<section class="game-settings" data-testid="game-settings-${esc(reg.id)}">
    <div class="section-label">${esc(app ? trText('Settings for this app') : m.gameSettingsTitle)}</div>
    ${displayOverview(instance, environmentName(entry.app, instance), reg, app, !!state.bridge.setContainerConfig, !!edit?.busy)}
    ${state.bridge.gameRecipe && recipeTarget({ instance, reg }) ? `<details class="advanced-disclosure" data-game-recipes><summary>${esc(panelTitle())}</summary><div data-recipe-host></div></details>` : ''}
    ${notice ? `<small>${esc(notice)}</small>` : ''}
    <div data-picture-options style="display:contents">${pictureOptions(state, instance, reg, busy, app, shared)}</div>
    ${!shared && edit?.undo ?
      `<button type="button" class="btn-text" data-undo-display${busy}>${esc(trText('Undo display change'))}</button>` : ''}
    ${renderGameDisplayHtml(state, instance, reg, busy)}
    <label class="game-settings-row"><span>${esc(m.renderer)}</span>
      <select class="detail-inline-select" data-game-sheet-renderer="${esc(reg.id)}" data-testid="game-settings-renderer-${esc(reg.id)}"${busy}>
        ${opt('', m.rendererDefault(defaultName))}
        ${offersDxmt(cur || undefined, instance.container_config?.graphics_backend) ? opt('dxmt', 'DXMT') : ''}
        ${opt('wined3d', trText('WineD3D (문제 해결용)'))}
      </select>
    </label>
    <div class="community-rec-hint" data-testid="game-settings-renderer-arm64-hint"${app ? ' hidden' : ''}>${esc(trText('자동이 게임에 맞는 그래픽 방식을 고릅니다. 게임이 제대로 그려지지 않을 때만 바꾸세요.'))} ${helpLink('picture')}</div>
    ${launcherOwnsArgs(reg) ? '' : `<label class="game-settings-row"><span>${esc(m.launchArgs)}</span>
      <input type="text" class="installer-path-input" data-game-sheet-args="${esc(reg.id)}" data-testid="game-settings-args-${esc(reg.id)}" value="${esc(joinLaunchArgs(gameLaunchArgs(reg)))}" placeholder="${esc(m.launchArgsPlaceholder)}" autocomplete="off" spellcheck="false"${busy}>
    </label>
    <div class="community-rec-hint">${esc(app ? trText('These arguments apply only to this app.') : m.gameSettingsHint)}</div>
    <div data-args-editor hidden>
      <div role="alert" class="action-feedback is-error" data-args-error></div>
      <button type="button" class="btn-sm" data-args-cancel${busy}>${esc(trText('Cancel'))}</button>
      <button type="button" class="btn-sm btn-primary" data-args-save${busy}>${esc(trText('저장'))}</button>
    </div>`}
    ${shared ? '' : renderGamePerformanceHtml(instance, reg, busy)}
  </section>`;
}

/** The render resolutions below the display's a game can be given, as core
 * accepts them (ContainerConfig::game_render_scales). */
const GAME_RENDER_SCALE_OPTIONS: ReadonlyArray<[number, string]> = [
  [75, '75%'],
  [67, '67%'],
  [50, '50%'],
];

/** The program a game's render resolution is kept under, or null for a
 * launcher or anything that is not an .exe. */
export function gameRenderScaleExe(reg: ExecutableRegistration): string | null {
  const exe = gameConfigKey(reg.path);
  return exe && !LAUNCHER_EXES.has(exe) ? exe : null;
}

/**
 * The display the game sees while it runs: the one resolution setting most
 * people need, so it comes first.
 */
export function renderGameResolutionHtml(instance: AppInstance, reg: ExecutableRegistration, busy: string, last?: GameResolution, app = false): string {
  const exe = gameRenderScaleExe(reg);
  if (!exe) return '';
  const shared = sharedPrograms(instance.registrations).get(exe.toLowerCase());
  if (shared) return `<div class="community-rec-hint" data-testid="shared-program">
    ${esc(trText('These apps share an executable name. Their display settings cannot be changed separately.'))}
    <b translate="no">${esc(exe)} · ${esc(shared.join(', '))}</b></div>`;
  const cfg = instance.container_config;
  const current = gameSetting(cfg?.game_display_limits, exe) ?? cfg?.display_resolution_limit ?? 'native';
  const restore = last && last !== current
    ? `<button type="button" class="btn-text" data-restore-resolution="${esc(last)}" data-testid="restore-resolution"${busy}>
        <span>최근 실행 해상도로 복원</span> · ${esc(resolutionName(last, cfg))}
      </button>` : '';
  return `<label class="game-settings-row"><span>${esc(trText(app ? 'App resolution' : '게임 해상도'))}</span>
      <select class="detail-inline-select" data-resolution-choice data-game-sheet-resolution="${esc(exe)}" data-testid="game-settings-resolution-${esc(reg.id)}"${busy}>
        ${renderGameResolutionOptions(instance.container_config, exe)}
      </select>
    </label>
    <div class="community-rec-hint">${esc(trText(app ? 'Reopen the app if the resolution does not change.' : '낮추면 게임이 빨라지고 화면은 조금 덜 선명해집니다. 크기가 바뀌지 않으면 게임을 다시 여세요.'))}</div>${restore}`;
}

/** Settings few need, folded unless one was changed. */
function renderGamePerformanceHtml(instance: AppInstance, reg: ExecutableRegistration, busy: string): string {
  const exe = gameRenderScaleExe(reg);
  const memory = renderGameGraphicsMemoryHtml(instance, reg, busy);
  if (!exe && !memory) return '';
  const cfg = instance.container_config;
  const changed = reg.launch_override?.graphics_memory !== undefined
    || (exe !== null && (gameSetting(cfg?.game_render_scales, exe) !== undefined || (gameSetting(cfg?.game_d3d11_frame_latencies, exe) ?? 1) !== 1
      || gameSetting(cfg?.low_latency_fullscreen_games, exe) !== undefined
      || gameSetting(cfg?.picture_scaling_games, exe) !== undefined));
  return `<details class="advanced-disclosure" data-testid="game-settings-performance-${esc(reg.id)}"${changed ? ' open' : ''}>
      <summary>${esc(trText('고급 설정'))}</summary>
      <div class="advanced-disclosure-body">
        ${memory}
        ${renderGameRenderScaleHtml(instance, reg, busy)}
        ${renderGamePictureScalingHtml(instance, reg, busy)}
        ${renderGameFrameLatencyHtml(instance, reg, busy)}
      </div>
    </details>`;
}

/**
 * The graphics memory this game alone is told of. Core finds the game by its
 * program, its Steam app id or its install folder; a launcher has none.
 */
export function renderGameGraphicsMemoryHtml(instance: AppInstance, reg: ExecutableRegistration, busy: string): string {
  const ovr = reg.launch_override;
  if (!gameRenderScaleExe(reg) && !ovr?.store_app_id && !ovr?.install_dir) return '';
  const cfg = instance.container_config;
  return `<label class="game-settings-row"><span>${esc(trText('그래픽 메모리'))}</span>
      <span class="graphics-memory-control">${renderGraphicsMemoryControl({
        value: ovr?.graphics_memory,
        inherited: cfg?.graphics_memory ?? 'auto',
        macGb: cfg?.mac_memory_gb,
        testid: `game-settings-graphics-memory-${reg.id}`,
        disabled: busy,
      })}</span>
    </label>
    <div class="community-rec-hint">${esc(trText("게임이 텍스처 품질을 정할 때 참고합니다. '많이'는 더 선명할 수 있지만 다른 앱이 느려질 수 있습니다. 게임을 다시 열면 적용됩니다."))}</div>`;
}

// A game's render resolution. "Full display resolution" is for a game that
// does not declare its DPI awareness and is enlarged; one that does is told so.
// Below that the game renders smaller in a borderless window or a window, and
// MetalFX (when on) upscales it to the display.
function renderGameRenderScaleHtml(instance: AppInstance, reg: ExecutableRegistration, busy: string): string {
  const exe = gameRenderScaleExe(reg);
  if (!exe) return '';
  const cur = gameSetting(instance.container_config?.game_render_scales, exe);
  const declares = gamesDeclareDpi.get(instance.instance_id)?.[exe];
  if (cur === undefined && declares !== false) {
    return declares === undefined ? '' : `<div class="game-settings-row"><span>${esc(trText('렌더 배율'))}</span>
      <span data-testid="game-settings-full-resolution-already-${esc(reg.id)}">${esc(trText('이 게임은 이미 디스플레이 전체 해상도를 씁니다.'))}</span>
    </div>`;
  }
  // Game resolution makes a game smaller in every mode; the percentages stay
  // only where one was chosen, so it can be put back.
  const options: Array<[number | 'default', string]> = [['default', trText('게임 기본값')], [100, trText('디스플레이 전체 해상도')]];
  if (cur !== undefined && cur !== 100) options.push(...GAME_RENDER_SCALE_OPTIONS);
  const hint = cur === undefined || cur === 100
    ? '디스플레이 전체 해상도는 화면이 더 선명해지지만 픽셀이 최대 4배로 늘어, 화면 크기에 맞춰 그리는 게임은 느려집니다. 게임을 다시 열면 적용됩니다.'
    : '화면 크기는 그대로 두고 게임이 그리는 크기만 낮춰 성능을 높입니다. 테두리 없는 창과 창 모드에서만 적용됩니다.';
  return `<label class="game-settings-row"><span>${esc(trText('렌더 배율'))}</span>
      <select class="detail-inline-select" data-game-sheet-render-scale="${esc(exe)}" data-testid="game-settings-render-scale-${esc(reg.id)}"${busy}>
        ${options.map(([value, label]) => `<option value="${value}"${(cur ?? 'default') === value ? ' selected' : ''}>${esc(label)}</option>`).join('')}
      </select>
    </label>
    <div class="community-rec-hint" data-testid="game-settings-render-scale-hint">${esc(trText(hint))}</div>`;
}

/** ContainerConfigResponse::games_declare_dpi by environment. Core reads the
 * programs for it, so it is asked for when a game's sheet opens and not with
 * the library's list. */
const gamesDeclareDpi = new Map<string, Record<string, boolean>>();
/** The games core had no answer for, or is being asked about. */
const gamesDpiAsked = new Set<string>();

async function readGamesDeclareDpi(state: AppState, root: HTMLElement, id: string, exe: string): Promise<void> {
  const key = `${id}/${exe}`;
  if (!state.bridge.getContainerConfig || gamesDpiAsked.has(key)) return;
  gamesDpiAsked.add(key);
  try {
    const found = (await state.bridge.getContainerConfig(id)).games_declare_dpi ?? {};
    gamesDeclareDpi.set(id, found);
    if (found[exe] !== undefined) render(root, state);
  } catch {
    gamesDpiAsked.delete(key); // the row stays away; the next opening asks again
  }
}

/**
 * How a game older than Direct3D 9 is enlarged to the display. The runtime
 * must know the choice; nothing is offered on one that does not.
 */
export function renderGamePictureScalingHtml(instance: AppInstance, reg: ExecutableRegistration, busy: string): string {
  const exe = gameRenderScaleExe(reg);
  const cfg = instance.container_config;
  if (!exe || !cfg?.picture_scaling_supported || cfg.picture_scaling_idle_games?.includes(exe)) return '';
  const cur = gameSetting(cfg.picture_scaling_games, exe) ?? 'default';
  const options = [['default', '환경 설정과 같게'], ['smooth', '부드럽게'], ['sharp', '원래 픽셀 그대로'], ['integer', '원래 픽셀 그대로 (정수배)']] as const;
  return `<label class="game-settings-row"><span>${esc(trText('화면 확대 방식'))}</span>
      <select class="detail-inline-select" data-game-sheet-picture-scaling="${esc(exe)}" data-testid="game-settings-picture-scaling-${esc(reg.id)}"${busy}>
        ${options.map(([value, label]) => `<option value="${value}"${cur === value ? ' selected' : ''}>${esc(trText(label))}</option>`).join('')}
      </select>
    </label>
    <div class="community-rec-hint">${esc(trText('DirectX 7 이하, OpenGL, 2D 게임만 해당합니다. 정수배는 도트 크기가 고르지만 화면 둘레에 검은 여백이 생깁니다. 게임을 다시 열면 적용됩니다.'))}</div>`;
}

function renderGameFrameLatencyHtml(instance: AppInstance, reg: ExecutableRegistration, busy: string): string {
  const exe = gameRenderScaleExe(reg);
  if (!exe) return '';
  const depth = gameSetting(instance.container_config?.game_d3d11_frame_latencies, exe) ?? 1;
  return `<label class="game-settings-row"><span>${esc(trText('D3D11 프레임 큐 깊이'))}</span>
      <select class="detail-inline-select" data-game-sheet-frame-latency="${esc(exe)}"${busy}>
        <option value="1"${depth === 1 ? ' selected' : ''}>${esc(trText('1 (기본값)'))}</option>
        <option value="2"${depth === 2 ? ' selected' : ''}>2</option>
      </select>
    </label>
    <div class="community-rec-hint">${esc(trText('게임을 다시 시작하면 적용됩니다. 2는 프레임을 안정시킬 수 있지만 입력 지연이 늘 수 있습니다.'))}</div>`;
}

function renderGameLowLatencyFullscreenHtml(instance: AppInstance, reg: ExecutableRegistration, busy: string): string {
  const exe = gameRenderScaleExe(reg);
  if (!exe) return '';
  const cfg = instance.container_config;
  if (cfg?.low_latency_fullscreen === undefined) return '';
  const own = gameSetting(cfg.low_latency_fullscreen_games, exe);
  const current = own === undefined ? 'default' : own ? 'on' : 'off';
  const inherited = trText(cfg.low_latency_fullscreen ? '켬' : '끔');
  return `<label class="game-settings-row"><span>${esc(trText('저지연 전체 화면'))}</span>
      <select class="detail-inline-select" data-game-sheet-low-latency-fullscreen="${esc(exe)}" data-testid="game-settings-low-latency-fullscreen-${esc(reg.id)}"${busy}>
        <option value="default"${current === 'default' ? ' selected' : ''}>${esc(`${trText('환경 설정과 같게')} (${inherited})`)}</option>
        <option value="on"${current === 'on' ? ' selected' : ''}>${esc(trText('켬'))}</option>
        <option value="off"${current === 'off' ? ' selected' : ''}>${esc(trText('끔'))}</option>
      </select>
    </label>
    <div class="community-rec-hint">${esc(lowLatencyFullscreenHint(cfg))}</div>`;
}

export async function saveGameGraphicsOption(
  state: AppState,
  root: HTMLElement,
  instance: AppInstance,
  reg: ExecutableRegistration,
  setting: Pick<SetContainerConfigRequest, "display_guard" | "game_performance_game" | "game_performance" | "game_display_limit_game" | "game_display_limit" | "game_render_scale_game" | "game_render_scale" | "game_d3d11_frame_latency_game" | "game_d3d11_frame_latency" | "game_low_latency_fullscreen_game" | "game_low_latency_fullscreen" | "game_picture_scaling_game" | "game_picture_scaling">,
): Promise<void> {
  const write = state.bridge.setContainerConfig;
  if (!write || sharedPrograms(instance.registrations).has(gameRenderScaleExe(reg)?.toLowerCase() ?? '')) return;
  await changeSheet(state, root, instance, reg, async current => {
    // A single field must not reactivate the parked FPS, queue and scale.
    const edit = !setting.display_guard && instance.container_config
      ? displayEdit(instance, instance.container_config, setting, reg) : undefined;
    await write({ instance_id: instance.instance_id, ...(edit?.patch ?? setting) });
    current.undo = edit?.undo;
    return t().community.saved;
  });
}

// An edit belongs to the program and installation where typing began.
// It stays local until saved or cancelled, even when another control redraws the sheet.
const argumentDrafts = new WeakMap<AppState, Map<string, { text: string; original: string }>>();

function pictureOptions(state: AppState, instance: AppInstance, reg: ExecutableRegistration, busy: string, app: boolean, shared: boolean) {
  return `
    ${gameProfileHtml(instance, reg, busy, app)}
    ${renderGameResolutionHtml(instance, reg, busy, gameShelf(state).lastResolution(gameKey(instance.instance_id, reg.id)), app)}
    ${!shared ? renderGameLowLatencyFullscreenHtml(instance, reg, busy) : ''}
  `;
}

function wirePictureOptions(state: AppState, root: HTMLElement, view: HTMLElement, instance: AppInstance, reg: ExecutableRegistration) {
  const resolution = view.querySelector('[data-game-sheet-resolution]')?.closest('label');
  if (resolution) for (const part of appParts()) {
    const row = part.programDisplay?.(state, root, instance, reg, {
      overview: view.closest('.game-settings')?.querySelector<HTMLElement>('.display-overview') ?? null,
    });
    const hint = resolution.nextElementSibling;
    const end = view.querySelector('[data-restore-resolution]') ?? (hint?.matches('.community-rec-hint') ? hint : resolution);
    if (row) end.after(row);
  }
  for (const selector of ['[data-game-profile]', '[data-game-fps]']) {
    view.querySelector<HTMLSelectElement>(selector)?.addEventListener('change', (event) => {
      const game = performanceGame(instance, reg);
      const value = (event.currentTarget as HTMLSelectElement).value;
      const action = value === 'on' || value === 'off' ? value : FPS_CAPS.find(cap => cap === value);
      if (game && action && (selector === '[data-game-profile]' || game.enabled)) void saveGameGraphicsOption(state, root, instance, reg, {
        game_performance_game: game.basename, game_performance: action,
      });
    });
  }
  view.querySelector<HTMLButtonElement>('[data-restore-resolution]')?.addEventListener('click', (e) => {
    const exe = gameRenderScaleExe(reg);
    const last = (e.currentTarget as HTMLButtonElement).dataset.restoreResolution as GameResolution;
    if (!exe || !last) return;
    const inherited = instance.container_config?.display_resolution_limit ?? 'native';
    void saveGameGraphicsOption(state, root, instance, reg, {
      game_display_limit_game: exe, game_display_limit: last === inherited ? 'default' : last,
    });
  });
  const sizes = view.querySelector<HTMLSelectElement>('[data-game-sheet-resolution]');
  if (sizes) wireResolutionSelect(sizes, instance.container_config, (limit) => {
    const exe = sizes.dataset.gameSheetResolution;
    if (exe) void saveGameGraphicsOption(state, root, instance, reg, { game_display_limit_game: exe, game_display_limit: limit });
  });
  view.querySelector<HTMLSelectElement>('[data-game-sheet-low-latency-fullscreen]')?.addEventListener('change', (e) => {
    const sel = e.currentTarget as HTMLSelectElement;
    const exe = sel.dataset.gameSheetLowLatencyFullscreen;
    if (!exe) return;
    void saveGameGraphicsOption(state, root, instance, reg, {
      game_low_latency_fullscreen_game: exe,
      game_low_latency_fullscreen: sel.value as 'on' | 'off' | 'default',
    });
  });
}

const pictureRefresh = new WeakMap<HTMLElement, () => void>();

// A settings-only refresh must leave launch arguments, recipe drafts and the sheet itself intact.
export function refreshOpenPictureOptions(root: HTMLElement) {
  const options = root.querySelector<HTMLElement>('.library-detail [data-picture-options]');
  if (options) pictureRefresh.get(options)?.();
}

function watchPictureOptions(state: AppState, root: HTMLElement, view: HTMLElement, options: HTMLElement, original: AppInstance, reg: ExecutableRegistration) {
  wirePictureOptions(state, root, options, original, reg);
  const key = targetKey(state, {instance: original, reg});
  let previous = JSON.stringify(original.container_config);
  let shownOptions: string | undefined;
  let deferred = false;
  const notice = document.createElement('p');
  notice.className = 'detail-hint';
  notice.setAttribute('role', 'status');
  notice.dataset.pictureChanged = '';
  notice.textContent = trText('The app or its settings changed. Refresh before trying again.');
  const refresh = () => {
    const entry = state.entries.find(e => e.instance?.instance_id === original.instance_id);
    const instance = entry?.instance;
    const current = instance?.registrations?.find(r => r.id === reg.id);
    if (!entry || !instance?.container_config || !current || targetKey(state, {instance, reg: current}) !== key ||
        sheetEdit(state, instance, current)?.busy) return;
    const next = JSON.stringify(instance.container_config);
    if (next === previous && !deferred) return;
    const app = libraryKind(state, entry, current).kind === 'apps';
    const shared = sharedPrograms(instance.registrations).has(gameRenderScaleExe(current)?.toLowerCase() ?? '');
    const template = document.createElement('div');
    template.innerHTML = displayOverview(instance, environmentName(entry.app, instance), current, app, !!state.bridge.setContainerConfig, false);
    for (const button of template.querySelectorAll<HTMLElement>('[data-overview-control]')) {
      const shown = view.querySelector<HTMLElement>(`[data-overview-control="${button.dataset.overviewControl}"]`);
      if (shown && shown.innerHTML !== button.innerHTML) {
        shown.innerHTML = button.innerHTML;
        shown.title = button.title;
      }
    }
    previous = next;
    shownOptions ??= pictureOptions(state, original, reg, '', app, shared);
    const html = pictureOptions(state, instance, current, '', app, shared);
    deferred = html !== shownOptions && options.contains(document.activeElement);
    if (deferred) {
      if (!notice.isConnected) options.after(notice);
      return;
    }
    notice.remove();
    if (html === shownOptions) return;
    shownOptions = html;
    options.innerHTML = html;
    wirePictureOptions(state, root, options, instance, current);
    applyDomLocalization(options, getLocale());
  };
  pictureRefresh.set(options, refresh);
  // The native picker may still be open. Do not commit its old choices over a newer profile.
  options.addEventListener('change', event => {
    if (!deferred) return;
    event.stopImmediatePropagation();
    if (event.target instanceof HTMLElement) event.target.blur();
    refresh();
    notify('The app or its settings changed. Refresh before trying again.', 'warning');
  }, true);
  options.addEventListener('focusout', () => {
    if (deferred) setTimeout(() => { if (options.isConnected) refresh(); }, 0);
  });
}

function wireGameSheetSettings(
  state: AppState,
  root: HTMLElement,
  view: HTMLElement,
  instance: AppInstance,
  reg: ExecutableRegistration,
  rec: CommunityRecommendation | undefined,
): void {
  const m = t().community;
  const base = { instance_id: instance.instance_id, registration_id: reg.id };
  const guard = gameOverrideGuard(instance, reg);
  const saveOverride = (request: SetContainerGameOverrideRequest, success: string) => {
    const write = state.bridge.setContainerGameOverride;
    if (!write) return;
    return changeSheet(state, root, instance, reg, async () => {
      try {
        await write({ ...request, ...guard });
        if (request.args !== undefined) argumentDrafts.get(state)?.delete(targetKey(state, { instance, reg }));
      } catch (error) {
        access().explained(state, root, error);
        throw error;
      }
      return success;
    });
  };
  wireSheetFeedback(state, root, view, instance, reg);
  wireGameDisplay(state, root, view, instance, reg);
  wireDisplayOverview(view, state, root, instance);
  view.querySelector('[data-undo-display]')?.addEventListener('click', () => {
    const undo = sheetEdit(state, instance, reg)?.undo;
    if (undo) void saveGameGraphicsOption(state, root, instance, reg, undo);
  });
  const exe = gameRenderScaleExe(reg);
  if (exe && gamesDeclareDpi.get(instance.instance_id)?.[exe] === undefined) {
    void readGamesDeclareDpi(state, root, instance.instance_id, exe);
  }
  const options = view.querySelector<HTMLElement>('[data-picture-options]');
  if (options) watchPictureOptions(state, root, view, options, instance, reg);
  view.querySelector<HTMLSelectElement>('[data-game-sheet-renderer]')?.addEventListener('change', (e) => {
    const val = (e.currentTarget as HTMLSelectElement).value as GraphicsBackendType | '';
    void saveOverride({ ...base, graphics_backend: val }, m.saved);
  });
  view.querySelector<HTMLSelectElement>('[data-game-sheet-render-scale]')?.addEventListener('change', (e) => {
    const sel = e.currentTarget as HTMLSelectElement;
    const percent = sel.value === 'default' ? 'default' : Number.parseInt(sel.value, 10);
    const exe = sel.dataset.gameSheetRenderScale;
    if (!exe || Number.isNaN(percent)) return;
    void saveGameGraphicsOption(state, root, instance, reg, { game_render_scale_game: exe, game_render_scale: percent });
  });
  view.querySelector<HTMLSelectElement>('[data-game-sheet-picture-scaling]')?.addEventListener('change', (e) => {
    const sel = e.currentTarget as HTMLSelectElement;
    const exe = sel.dataset.gameSheetPictureScaling;
    if (!exe) return;
    void saveGameGraphicsOption(state, root, instance, reg, {
      game_picture_scaling_game: exe,
      game_picture_scaling: sel.value as PictureScaling | 'default',
    });
  });
  view.querySelector<HTMLSelectElement>('[data-game-sheet-frame-latency]')?.addEventListener('change', (e) => {
    const sel = e.currentTarget as HTMLSelectElement;
    const exe = sel.dataset.gameSheetFrameLatency;
    if (!exe) return;
    void saveGameGraphicsOption(state, root, instance, reg, {
      game_d3d11_frame_latency_game: exe,
      game_d3d11_frame_latency: sel.value === '2' ? 2 : 1,
    });
  });
  wireGraphicsMemoryControl(view, (value) => {
    void saveOverride({ ...base, graphics_memory: value }, m.saved);
  });
  const field = view.querySelector<HTMLInputElement>('[data-game-sheet-args]');
  if (field) {
    const key = targetKey(state, { instance, reg });
    let drafts = argumentDrafts.get(state);
    if (!drafts) argumentDrafts.set(state, drafts = new Map());
    const editor = view.querySelector<HTMLElement>('[data-args-editor]')!;
    const error = editor.querySelector<HTMLElement>('[data-args-error]')!;
    const save = editor.querySelector<HTMLButtonElement>('[data-args-save]')!;
    const original = joinLaunchArgs(gameLaunchArgs(reg));
    const paint = () => {
      const draft = drafts.get(key);
      editor.hidden = !draft;
      const stale = draft && draft.original !== original;
      error.textContent = stale ? trText('The app or its settings changed. Refresh before trying again.')
        : draft && !splitLaunchArgs(draft.text) ? trText('Close all quotes and remove empty arguments.') : '';
      save.disabled = field.disabled || !!error.textContent;
    };
    field.value = drafts.get(key)?.text ?? original;
    paint();
    field.oninput = () => {
      if (field.value === original) drafts.delete(key);
      else drafts.set(key, { text: field.value, original: drafts.get(key)?.original ?? original });
      paint();
    };
    editor.querySelector<HTMLButtonElement>('[data-args-cancel]')!.onclick = () => {
      drafts.delete(key);
      field.value = original;
      paint();
      field.focus();
    };
    save.onclick = () => {
      const args = splitLaunchArgs(field.value);
      if (!args || save.disabled || !drafts.has(key)) return;
      void saveOverride({ ...base, args: argsWithGameArgs(reg, args) }, m.saved);
    };
    field.onkeydown = event => {
      if (event.key === 'Enter' && !event.isComposing) {
        event.preventDefault();
        if (!editor.hidden) save.click();
      }
    };
  }
  const panel = view.querySelector<HTMLDetailsElement>('[data-game-recipes]');
  const host = panel?.querySelector<HTMLElement>('[data-recipe-host]');
  panel?.addEventListener('toggle', () => {
    if (panel.open && host && !host.childElementCount) gamePanel(state,root,host,{instance,reg});
  });
  view.querySelector<HTMLButtonElement>('[data-community-apply]')?.addEventListener('click', () => {
    if (!state.communityRecommendationsEnabled || !rec) return;
    const req = buildCommunityApplyRequest(instance.instance_id, reg, rec);
    if (!req) return;
    void saveOverride(req, m.applied);
  });
}

/** Jump within the same sheet. All fields stay mounted, including unsaved arguments. */
function detailNavigation(view: HTMLElement): void {
  const body = view.querySelector<HTMLElement>('.app-detail-body');
  const settings = body?.querySelector<HTMLElement>(':scope > section.game-settings');
  if (!body || !settings) return;
  const nav = document.createElement('div');
  nav.className = 'detail-sections';
  nav.innerHTML = `<button type="button" data-overview aria-current="location">${esc(trText('Overview'))}</button>
    <button type="button" data-graphics>${esc(trText('Display and performance'))}</button>`;
  body.prepend(nav);
  const overview = nav.querySelector<HTMLButtonElement>('[data-overview]')!;
  const graphics = nav.querySelector<HTMLButtonElement>('[data-graphics]')!;
  const select = (atSettings: boolean) => {
    if (atSettings === graphics.hasAttribute('aria-current')) return;
    (atSettings ? overview : graphics).removeAttribute('aria-current');
    (atSettings ? graphics : overview).setAttribute('aria-current', 'location');
  };
  overview.onclick = () => {
    body.scrollTop = 0;
    select(false);
  };
  graphics.onclick = () => {
    body.scrollTop += settings.getBoundingClientRect().top - nav.getBoundingClientRect().bottom - 12;
    select(true);
  };
  const followScroll = () => {
    if (!view.isConnected) return;
    select(body.scrollTop > 0 && (settings.getBoundingClientRect().top <= nav.getBoundingClientRect().bottom + 24 ||
      body.scrollHeight - body.scrollTop - body.clientHeight < 2));
  };
  body.addEventListener('scroll', followScroll, { passive: true });
  // The surrounding sheet restores its scroll position after a redraw.
  queueMicrotask(followScroll);
}

/** Sheet for one app inside an environment — a game under Steam, or a
 * program added to an existing environment. It holds what that app needs:
 * open or stop, and the environment it lives in. */
export function renderRegistrationSheet(
  state: AppState,
  entry: AppEntry,
  reg: ExecutableRegistration,
  root: HTMLElement,
): HTMLElement {
  const instance = entry.instance!;
  const label = reg.label || reg.id;
  const shelf = gameShelf(state);
  const key = gameKey(instance.instance_id, reg.id);
  const running = isRunningEntry(entry) && !instance.launch_phase && instance.active_registration_id === reg.id;
  // Between "open" and the game's process appearing (a launcher may take
  // 20-30 s to sign in and start it), say so instead of offering "open" again.
  const launched = launchedGame(instance);
  // The environment itself (Battle.net) still opening counts too: its games
  // cannot be opened again meanwhile, and the sheet shows the same progress
  // as the status bar.
  const otherGame = !running && launched && launched.registration.id !== reg.id ? launched : undefined;
  const envOpening = !otherGame && entry.session.phase === 'opening';
  const starting = !running && (envOpening || (launched?.state === 'starting' && launched.registration.id === reg.id));
  const stage = !running ? launchStage(instance.instance_id, reg.id) : undefined;
  const delayed = stage === 'delayed' || stage === 'unconfirmed';
  const offline = !running && !starting && state.prefixLibraries?.find(library =>
    !library.connected && belongsToLibrary(instance.prefix_path_override, library));
  const retry = stage === 'unconfirmed' && !envOpening;
  const openingProgress = !running && envOpening ? renderOpeningProgress(entry) : '';
  const otherGameLabel = otherGame ? (otherGame.registration.label || otherGame.registration.id) : '';
  const recsState = ensureCommunityRecs(state, root, instance);
  const communityRec = recsState?.recs[reg.id];
  const communityHtml = communityRec
    ? renderCommunityRecommendationHtml({
        rec: communityRec,
        reg,
        source: recsState?.source,
        messages: t().community,
        busy: !!sheetEdit(state, instance, reg)?.busy,
      })
    : '';
  const view = document.createElement('div');
  view.className = 'app-detail';
  view.dataset.testid = `registration-sheet-${reg.id}`;
  const qualifier = registrationQualifiers(instance.instance_id, instance.registrations).get(reg.id);
  view.innerHTML = `
    <div class="app-detail-header">
      <div class="app-detail-icon"${iconStyleAttr(reg.id + '-' + label, instance, reg)}>${appIconInnerHtml(label, reg.icon_data_url, reg.id + '-' + label)}</div>
      <div data-app-name-slot></div>
      ${qualifier ? `<small class="registration-qualifier" translate="no">${esc(qualifier)}</small>` : ''}
    </div>
    <div class="app-detail-body">
      <div class="session-banner ${running ? 'is-running' : starting ? 'is-starting' : 'is-idle'}" data-testid="registration-sheet-banner">
        <div class="session-banner-left">
          ${starting ? (openingProgress ? '' : busyRing) : '<div class="session-banner-dot"></div>'}
          <div>
            <div class="session-banner-state" role="status">${otherGame ? esc(trText('Another app is using this launcher.')) : offline ? '미연결' : running ? '실행 중' : retry ? '실행 미확인' : starting ? '시작 중…' : '실행 가능'}</div>
            ${stage && !envOpening && !delayed ? '<div class="session-banner-sub">게임 실행을 기다리는 중입니다.</div>' : ''}
            ${running ? '<div class="session-banner-sub">강제 종료 단축키: ⌥⇧⌘Esc</div>' : ''}
            ${otherGame ? `<div class="session-banner-sub" data-testid="registration-sheet-other-game"><span translate="no">${esc(otherGameLabel)}</span> · <span>${otherGame.state === 'starting' ? '시작 중…' : '실행 중'}</span></div>` : ''}
          </div>
        </div>
        <div class="session-banner-actions">
          ${running
            ? `<button type="button" class="btn-sm" data-reg-sheet-action="stop" data-testid="registration-sheet-stop">종료</button>`
            : starting
              ? `<button type="button" class="btn-primary btn-sm" disabled aria-busy="true" data-testid="registration-sheet-starting">열기</button>`
              : offline
                ? `<button class="btn-primary btn-sm" data-testid="game-reconnect">${esc(trText('저장 공간 연결'))}</button>`
              : otherGame
                ? `<button type="button" class="btn-primary btn-sm" disabled data-testid="registration-sheet-open-blocked">열기</button>`
                : `<button type="button" class="btn-primary btn-sm" data-reg-sheet-action="open" data-testid="registration-sheet-open">${retry ? '다시 시도' : '열기'}${access().badge(state, { slug: entry.app.slug, instance })}</button>`}
        </div>
      </div>
      ${openingProgress}
      ${offline ? `<p class="action-feedback is-error" role="status">${esc(libraryIssue(offline))}</p>` : ''}
      ${!offline && delayed && !otherGame ? `<div class="launch-help" data-testid="launch-help">
        <p role="status">${instance.status === 'running' ? '런처에서 로그인이나 업데이트를 기다리는지 확인하세요.' : '아직 실행을 확인하지 못했습니다.'}</p>
        ${renderWindowsPanelHtml(state, instance.instance_id, instance.status === 'running')}
      </div>` : ''}
      ${entry.actionFeedback ? `<div class="action-feedback ${esc(entry.actionFeedback.cls)}">${esc(entry.actionFeedback.message)}</div>` : ''}
      <div class="detail-quick-actions">
        <button type="button" class="action-icon" data-testid="game-pin" aria-pressed="${shelf.isPinned(key)}">${actionGlyph('pin',trText(shelf.isPinned(key) ? '고정 해제' : '상단에 고정'))}</button>
        ${renderAppShortcutButton(state)}${renderAppFileMenu(state)}${renderDetailWebLinksButton(state, instance.instance_id)}
      </div>
      ${environmentRow(state, environmentName(entry.app, instance))}
      ${state.bridge.setContainerGameOverride ? renderGameSettingsHtml(state, entry, reg) : ''}
      ${communityHtml}
    </div>
  `;
  view.querySelector('[data-app-name-slot]')?.replaceWith(
    renderNameEditor(state, instance, label, root, () => render(root, state), 'app', reg.id),
  );
  view.querySelector('[data-testid="game-pin"]')?.addEventListener('click', () => {
    shelf.togglePin(key);
    render(root, state);
  });
  view.querySelector<HTMLButtonElement>('[data-testid="game-reconnect"]')?.addEventListener('click', async (event) => {
    (event.currentTarget as HTMLButtonElement).disabled = true;
    if (offline) await refreshExternalDrives(state, root, offline.id);
  });
  if (!offline && delayed && !otherGame && state.bridge.getContainerWindows) attachWindowsPanel(state, view, instance.instance_id);
  view.querySelector('.app-detail-body')?.append(renderGameHistory(state, key));
  detailNavigation(view);
  wireGameSheetSettings(state, root, view, instance, reg, communityRec);
  view.querySelector<HTMLButtonElement>('[data-reg-sheet-action="open"]')?.addEventListener('click', async (e) => {
    const btn = e.currentTarget as HTMLButtonElement;
    btn.disabled = true;
    if (state.bridge.launchContainerMetal) {
      await launchRegistration(state, entry, root, reg.id);
    } else {
      void doOpen(state, entry, root, btn);
    }
  });
  view.querySelector<HTMLButtonElement>('[data-reg-sheet-action="stop"]')?.addEventListener('click', (e) => {
    void askAndStop(state, entry, root, e.currentTarget as HTMLButtonElement);
  });
  view.querySelector<HTMLButtonElement>('[data-action="detail-open-env-settings"]')?.addEventListener('click', () => {
    openAppEnvironment(state, root, instance.instance_id, reg.id);
  });
  wireAppFileActions(view, state, entry, root, { regId: reg.id, regLabel: label });
  const open = view.querySelector<HTMLButtonElement>('[data-reg-sheet-action="open"]:enabled');
  if (open) for (const part of appParts()) {
    const choice = part.launchChoice?.(state, root, instance, reg.id, label);
    if (choice) open.after(choice);
  }
  wireDetailWebLinks(state, root, view, instance.instance_id);
  wireEnvironmentSettingsButtons(view, state, root, instance.instance_id, reg);
  return view;
}

function environmentRow(state: AppState, name: string): string {
  return `<div class="detail-env-row" data-testid="detail-env-row">
        <span class="detail-env-key">Windows 환경</span>
        <span class="detail-env-val">${esc(name)}</span>
        ${renderEnvironmentSettingsButtons(state, 'detail')}
        <button type="button" class="action-icon" data-action="detail-open-env-settings" data-testid="detail-open-env-settings">${actionGlyph('apps',trText('App list'))}</button>
      </div>`;
}

function renderDetailWebLinksButton(state: AppState, instanceId: string): string {
  return state.bridge.getWebLinks && state.bridge.claimWebLink
    ? `<button type="button" class="action-icon" data-testid="detail-browser-links" aria-expanded="${state.webLinksDetailInstanceId === instanceId}">${actionGlyph('link',trText('브라우저 링크'))}</button>` : '';
}

function wireDetailWebLinks(state: AppState, root: HTMLElement, host: HTMLElement, instanceId: string): void {
  const toggle = host.querySelector<HTMLButtonElement>('[data-testid="detail-browser-links"]');
  if (!toggle) return;
  if (state.webLinksDetailInstanceId === instanceId) {
    toggle.closest('.detail-quick-actions')?.after(renderWebLinksSection(state, root, instanceId));
  }
  toggle.addEventListener('click', () => {
    const opening = state.webLinksDetailInstanceId !== instanceId;
    state.webLinksDetailInstanceId = opening ? instanceId : undefined;
    render(root, state);
    if (opening) void refreshWebLinks(state).then(() => {
      if (state.activePage === 'library' && state.webLinksDetailInstanceId === instanceId)
        refreshView(root, state);
    });
  });
}

export function renderDetail(state: AppState, entry: AppEntry, root: HTMLElement): HTMLElement {
  const { app, instance, session } = entry;

  const view = document.createElement('div');
  view.className = 'app-detail';

  view.innerHTML = `
    <div class="app-detail-header">
      <div class="app-detail-icon"${iconStyleAttr(app.slug, instance)}>${appIconInnerHtml(app.name, instance?.icon_data_url, app.slug)}</div>
      <div class="app-detail-title-copy">
        <div class="app-detail-name" data-app-name-slot>${esc(localizedAppName(app, instance))}</div>
        <div class="app-detail-badges">
          ${instance ? `<span class="badge badge-installed">${esc(instanceBadgeLabel(instance, isInstallInProgress(entry)))}</span>` : ''}
          ${resolveAppArchetype(app, instance) === 'game-launcher' ? `<span class="badge">${esc(trText('게임 런처'))}</span>` : ''}
        </div>
      </div>
    </div>
  `;

  const body = document.createElement('div');
  body.className = 'app-detail-body';
  if (instance) {
    view.querySelector('[data-app-name-slot]')?.replaceWith(
      renderNameEditor(state, instance, localizedAppName(app, instance), root, () => render(root, state), 'app'),
    );
  }

  // Maintenance, snapshots and diagnostics sit in a collapsed disclosure, out
  // of the way of Open and Stop. It is created here so that the sections below
  // can append to it.
  const advanced = document.createElement('details');
  advanced.className = 'advanced-disclosure detail-advanced';
  if (state.advancedDetailOpen) advanced.open = true;
  advanced.dataset.testid = 'advanced-detail-toggle';
  advanced.innerHTML = `<summary>고급 설정</summary>`;
  const advancedBody = document.createElement('div');
  advancedBody.className = 'advanced-disclosure-body';
  advanced.append(advancedBody);
  advanced.addEventListener('toggle', () => {
    state.advancedDetailOpen = advanced.open;
  });

  if (app.warning) {
    const w = document.createElement('div');
    w.className = 'warning-box';
    w.textContent = app.warning;
    body.append(w);
  }

  const feedback = document.createElement('div') as FeedbackElementWithLogHandler;
  feedback.className = 'action-feedback';
  const revealDiagnosticLog = (openLiveDrawer = true): void => {
    state.advancedDetailOpen = true;
    state.diagnosticLogRevealedForSlug = app.slug;
    if (openLiveDrawer) {
      state.liveLogDrawerOpen = true;
      state.liveLogInstanceId = instance?.instance_id;
      state.liveLogEntries = undefined;
      state.liveLogPaused = false;
      const existingDrawer = root.querySelector<HTMLElement>('[data-testid="live-log-drawer"]');
      const nextDrawer = renderLiveLogDrawer(state, root);
      applyDomLocalization(nextDrawer, getLocale());
      if (existingDrawer) {
        existingDrawer.replaceWith(nextDrawer);
      } else {
        root.querySelector<HTMLElement>('.detail-pane')?.append(nextDrawer);
      }
      void refreshLiveDiagnosticLogs(state, root);
    }
    advanced.open = true;
    let logPanel = advancedBody.querySelector<HTMLElement>('[data-testid="diagnostic-log-output"]');
    if (!logPanel) {
      logPanel = document.createElement('div');
      logPanel.className = 'diagnostic-log-panel';
      logPanel.dataset.testid = 'diagnostic-log-output';
      advancedBody.prepend(logPanel);
    }
    const fbMsg = feedback.querySelector('.feedback-message')?.textContent ?? feedback.textContent ?? entry.actionFeedback?.message ?? '';
    const details = extractDiagnosticLogDetails({
      slug: app.slug,
      instanceId: instance?.instance_id ?? `${app.slug}.default`,
      sessionError: session.error,
      feedbackMessage: fbMsg,
    });
    logPanel.innerHTML = `
      <div class="diagnostic-log-head">
        <span class="diagnostic-log-title">${esc(trText('진단 로그'))}</span>
        <div class="diagnostic-log-head-actions">
          ${details.logPath && state.bridge.openInFinder ? `<button type="button" class="btn-sm" data-action="open-diagnostic-log-finder" data-log-path="${esc(details.logPath)}" data-testid="open-log-finder-btn">${esc(trText('로그 폴더 열기'))}</button>` : ''}
          ${reportButton(state, 'diagnostic-panel-send-support-report-btn')}
        </div>
      </div>
      ${reportResult(state, 'diagnostic-panel-support-report-summary')}
      <pre class="diagnostic-log-pre"><code>${esc(details.lines.join('\n'))}</code></pre>
    `;
    logPanel.querySelector<HTMLButtonElement>('[data-action="open-diagnostic-log-finder"]')?.addEventListener('click', (ev) => {
      const p = (ev.currentTarget as HTMLButtonElement).dataset.logPath ?? '';
      if (p && state.bridge.openInFinder) {
        void state.bridge.openInFinder(p);
      }
    });
    wireReport(logPanel, state, root, () => ({
      instanceId: instance?.instance_id ?? `${app.slug}.default`,
      appName: app.name,
      errorSummary: fbMsg || session.error?.message,
    }));
    applyDomLocalization(logPanel, getLocale());
    logPanel.scrollIntoView?.({ behavior: 'smooth', block: 'nearest' });
  };
  feedback.__onViewLog = () => revealDiagnosticLog(true);
  feedback.__addReport = (el) => {
    el.insertAdjacentHTML('beforeend', reportButton(state, 'feedback-send-support-report-btn') + reportResult(state, 'feedback-support-report-result'));
    wireReport(el, state, root, () => ({
      instanceId: instance?.instance_id ?? `${app.slug}.default`,
      appName: app.name,
      errorSummary: entry.actionFeedback?.message ?? session.error?.message,
    }));
  };
  if (entry.actionFeedback) {
    setFeedback(feedback, entry.actionFeedback.message, entry.actionFeedback.cls, { recordNotice: false });
  }
  if (state.diagnosticLogRevealedForSlug === app.slug) {
    revealDiagnosticLog(false);
  }

  if (instance) {
    const isBrokenInstall = instance.status === 'install_failed';
    // The record alone reads as installed while the install still runs.
    const installing = !isBrokenInstall && isInstallInProgress(entry);
    const launchPending = !isBrokenInstall && !installing && session.phase !== 'opening' && !!pendingLaunchPhase(instance);
    const pc = isBrokenInstall ? 'is-error' : installing || launchPending ? 'is-starting' : phaseClass(session);
    const bannerState = instance.launch_phase === 'updating_environment' ? 'Updating Windows environment…'
      : isBrokenInstall ? 'Install failed' : installing ? 'Installing…' : launchPending ? 'Starting…' : stateLabel(session);
    const bannerSub = instance.launch_phase === 'updating_environment' ? '' : isBrokenInstall
      ? 'This install previously failed. Click Reinstall to clean up and try again.'
      : installing || launchPending
        ? ''
        : session.phase === 'ready'
        ? '강제 종료 단축키: ⌥⇧⌘Esc'
        : subLabel(session);
    const banner = document.createElement('div');
    banner.className = 'session-banner ' + pc;
    banner.innerHTML = `
      <div class="session-banner-left">
        <div class="session-banner-dot"></div>
        <div>
          <div class="session-banner-state">${esc(bannerState)}</div>
          ${bannerSub ? `<div class="session-banner-sub">${esc(bannerSub)}</div>` : ''}
          ${session.phase === 'ready' && state.openNotes?.has(instance.instance_id) ? `<div class="session-banner-note" data-testid="open-note">${esc(state.openNotes.get(instance.instance_id)!)}</div>` : ''}
          ${renderOpeningProgress(entry)}
          ${reportResult(state, 'banner-support-report-summary')}
        </div>
      </div>
      <div class="session-banner-actions" id="banner-btns"></div>
    `;

    const btns = banner.querySelector('#banner-btns')!;
    const needsBannerLogLink = hasFailureRequiringLogLink({
      instanceStatus: instance.status,
      sessionPhase: session.phase,
      sessionError: session.error,
      feedbackCls: entry.actionFeedback?.cls,
    });
    if (needsBannerLogLink) {
      const viewLogB = makeBtn(trText('로그 보기'), 'btn-sm btn-view-log');
      viewLogB.dataset.action = 'view-diagnostic-log';
      viewLogB.dataset.testid = 'banner-view-log-btn';
      viewLogB.addEventListener('click', () => revealDiagnosticLog());
      btns.append(viewLogB);

      btns.insertAdjacentHTML('beforeend', reportButton(state, 'banner-send-support-report-btn'));
      wireReport(btns, state, root, () => ({
        instanceId: instance.instance_id,
        appName: app.name,
        errorSummary: entry.actionFeedback?.message ?? session.error?.message ?? bannerSub,
      }));
    }
    if (!installing && (session.phase === 'idle' || session.phase === 'stopped' || session.phase === 'failed')) {
      if (isBrokenInstall) {
        // A failed install cannot be opened: offer Reinstall, which clears the
        // broken prefix first.
        const reinstallB = makeBtn('Reinstall', 'btn-primary');
        reinstallB.title = 'This install previously failed. Click to clean up and try again.';
        reinstallB.addEventListener('click', () => doReinstall(state, entry, root, reinstallB, feedback));
        btns.append(reinstallB);
      } else {
        const b = makeBtn('Open', 'btn-primary');
        b.insertAdjacentHTML('beforeend', access().badge(state, { slug: entry.app.slug, instance }));
        const blockedReason = openBlockedReason(entry);
        b.disabled = blockedReason !== null;
        b.addEventListener('click', () => doOpen(state, entry, root, b));
        btns.append(b);
        if (instance && !blockedReason) for (const part of appParts()) {
          const choice = part.launchChoice?.(state, root, instance, undefined, localizedAppName(app, instance));
          if (choice) btns.append(choice);
        }
        // Say why Open is unavailable.
        if (blockedReason) {
          const reason = trText(blockedReason);
          b.title = reason;
          const note = document.createElement('div');
          note.className = 'session-banner-note';
          note.dataset.testid = 'open-blocked-reason';
          note.textContent = reason;
          banner.querySelector('.session-banner-sub')?.after(note) ??
            banner.querySelector('.session-banner-state')?.after(note);
        }
      }
    } else if (session.phase === 'opening') {
      // While opening, the button is a Cancel: it stops the session when there
      // is one and resets the card either way.
      const cancelB = makeBtn('Cancel', 'btn-text');
      cancelB.title = 'Cancel this open. Resets the UI so you can try again.';
      cancelB.addEventListener('click', () => {
        // Reset first, then stop: the card must not stay on "Starting…" when the
        // stop fails, which is likely for a session that is stuck.
        const sessionFile = entry.session.sessionFile;
        const sessionId = entry.session.sessionId;
        entry.session = {
          phase: 'idle',
          instanceId: entry.session.instanceId,
          message: 'Opening canceled.'
        } as LibraryOpenSessionState;
        render(root, state);
        if ((sessionFile || sessionId) && state.bridge.stopApp) {
          // Best-effort: the app may still be starting, and leaving it
          // running would hold its session.
          void state.bridge
            .stopApp({ session_id: sessionId ?? '', session_file: sessionFile ?? '' })
            .catch(() => undefined);
        }
      });
      btns.append(cancelB);
    } else if (session.phase === 'ready') {
      const stopB = makeBtn(trText('Quit'), 'btn-sm');
      stopB.dataset.testid = 'detail-quit';
      stopB.addEventListener('click', () => void askAndStop(state, entry, root, stopB));
      btns.append(stopB);
    }

    const isSessionActive = session.phase === 'opening' || session.phase === 'ready';
    // Open, Stop and Cancel are in the banner above. Reinstall, Repair and
    // Cleanup go into Advanced; Uninstall has a zone of its own, always visible.
    const advancedActions = document.createElement('div');
    advancedActions.className = 'product-actions advanced-actions';
    const reinstallB = makeBtn(isRuntimeReady(instance) ? 'Reinstall' : 'Reinstall required', 'btn-sm');
    reinstallB.disabled = isSessionActive;
    reinstallB.title = 'Reinstall keeps existing user data and refreshes this app for the current runtime.';
    reinstallB.addEventListener('click', () => doReinstall(state, entry, root, reinstallB, feedback));
    const repairB = makeBtn('Repair', 'btn-sm');
    repairB.disabled = !isRuntimeReady(instance) || isSessionActive;
    repairB.title = isRuntimeReady(instance)
      ? 'Repair reruns the current installed profile repair step.'
      : 'Repair cannot update an older runtime lock. Use Reinstall required.';
    repairB.addEventListener('click', () => doRepair(state, entry, repairB, feedback));
    const cleanupB = makeBtn('Cleanup', 'btn-sm');
    cleanupB.disabled = isSessionActive;
    cleanupB.title = 'Cleanup removes temporary/runtime staging files for this app without deleting the installed instance.';
    cleanupB.addEventListener('click', () => doCleanup(state, entry, cleanupB, feedback));
    advancedActions.append(reinstallB, repairB, cleanupB);
    if (session.phase === 'ready') {
      const refreshB = makeBtn('Refresh', 'btn-sm');
      refreshB.addEventListener('click', () => doRefresh(state, root, refreshB, feedback));
      advancedActions.prepend(refreshB);
    }

    const helpLabel = document.createElement('div');
    helpLabel.className = 'section-label';
    helpLabel.textContent = '도움말 및 진단';
    const helpActions = document.createElement('div');
    helpActions.className = 'product-actions advanced-actions';
    helpActions.dataset.testid = 'detail-help-actions';
    const viewLogAdvancedB = makeBtn(trText('로그 보기'), 'btn-sm');
    viewLogAdvancedB.dataset.testid = 'detail-view-log-btn';
    viewLogAdvancedB.addEventListener('click', () => revealDiagnosticLog());
    helpActions.append(viewLogAdvancedB);
    helpActions.insertAdjacentHTML('beforeend', reportButton(state, 'detail-send-support-report-btn', 'btn-sm'));
    wireReport(helpActions, state, root, () => ({
      instanceId: instance.instance_id,
      appName: app.name,
      errorSummary: entry.actionFeedback?.message ?? session.error?.message,
    }));

    let helpSupportBundleResult: HTMLElement | undefined;
    if (state.bridge.createSupportBundle) {
      const bundleWrap = document.createElement('span');
      bundleWrap.innerHTML = renderSupportBundleButtonHtml({
        creating: state.supportBundleCreatingFor === instance.instance_id,
        testid: 'detail-create-support-bundle-btn',
        className: 'btn-sm',
      });
      const bundleB = bundleWrap.querySelector<HTMLButtonElement>('button');
      if (bundleB) {
        bundleB.addEventListener('click', () => {
          void doCreateSupportBundle(state, root, instance.instance_id);
        });
        helpActions.append(bundleB);
      }
      const outcome = state.supportBundleOutcome;
      if (outcome && outcome.instanceId === instance.instance_id) {
        helpSupportBundleResult = document.createElement('div');
        helpSupportBundleResult.innerHTML = renderSupportBundleResultHtml(outcome, 'detail-support-bundle-summary');
      }
    }

    const dangerZone = document.createElement('div');
    dangerZone.className = 'danger-zone';
    dangerZone.dataset.testid = 'danger-zone';
    const dangerLabel = document.createElement('div');
    dangerLabel.className = 'section-label';
    dangerLabel.textContent = 'Danger zone';
    const uninstallB = makeBtn(
      'Uninstall',
      'btn-destructive'
    );
    uninstallB.disabled = isSessionActive || environmentInUse(state, entry);
    uninstallB.title = 'Uninstall removes this app instance after an explicit user action.';
    uninstallB.addEventListener('click', () => doUninstall(state, entry, root, uninstallB, feedback));
    const dangerHelp = document.createElement('div');
    dangerHelp.className = 'danger-zone-help';
    dangerHelp.textContent = deleteScope(state, instance.instance_id);
    dangerZone.append(dangerLabel, dangerHelp, uninstallB);

    body.append(banner, feedback);

    const detailConvenience = document.createElement('div');
    detailConvenience.className = 'detail-convenience-panel';
    detailConvenience.dataset.testid = `detail-convenience-${app.slug}`;

    const advancedTools = document.createElement('div');
    advancedTools.dataset.testid = `detail-advanced-tools-${app.slug}`;
    // This sheet is about the app only. Installing, scanning and the
    // environment's drives are in its Windows environment settings, reached from
    // the row below.
    detailConvenience.innerHTML = `
      <div class="detail-quick-actions">
        ${renderAppShortcutButton(state)}
        ${renderAppFileMenu(state)}
        ${renderDetailWebLinksButton(state, instance.instance_id)}
      </div>
      ${environmentRow(state, environmentName(app, instance))}
    `;
    wireDetailWebLinks(state, root, detailConvenience, instance.instance_id);
    wireEnvironmentSettingsButtons(detailConvenience, state, root, instance.instance_id, inputProgram(entry));
    detailConvenience.querySelector<HTMLButtonElement>('[data-action="detail-open-env-settings"]')?.addEventListener('click', () => {
      openAppEnvironment(state, root, instance.instance_id);
    });
    wireAppFileActions(detailConvenience, state, entry, root);

    detailConvenience.querySelectorAll<HTMLButtonElement>('[data-detail-launch-reg]').forEach((btn) => {
      btn.addEventListener('click', async () => {
        const regId = btn.dataset.detailLaunchReg ?? '';
        if (state.bridge.launchContainerMetal) {
          await launchRegistration(state, entry, root, regId);
        } else {
          void doOpen(state, entry, root, btn);
        }
      });
    });

    body.append(detailConvenience);
    const primaryId = instance.primary_registration_id ?? 'main';
    const primary = instance.registrations?.find(r => r.id === primaryId);
    if (state.bridge.gameRecipe && primary && recipeTarget({ instance, reg: primary })) {
      const panel = document.createElement('details');
      panel.className = 'advanced-disclosure game-settings';
      const summary = document.createElement('summary');
      summary.textContent = panelTitle();
      const host = document.createElement('div');
      panel.append(summary, host);
      panel.ontoggle = () => {
        if (panel.open && !host.childElementCount) gamePanel(state, root, host, { instance, reg: primary });
      };
      body.append(panel);
    } else if (state.bridge.gameRecipe && primary) {
      const notice = reservedRecipeNotice({ instance, reg: primary });
      if (notice) {
        const hint = document.createElement('small');
        hint.textContent = notice;
        body.append(hint);
      }
    }
    if (!deferredProfile(instance.profile_slug) && !shelfSourceOf(instance.instance_id)
        && (instance.container_config?.game_launcher || isStoreLauncherTarget(entry.app.slug, instance))) {
      body.append(renderGameHistory(state, gameKey(instance.instance_id, LAUNCHER_GAMES)));
    } else if (!isStoreLauncherTarget(entry.app.slug, instance) && instance.registrations?.some(r => r.id === primaryId)) {
      body.append(renderGameHistory(state, gameKey(instance.instance_id, primaryId)));
    }

    const isCustomApp = app.slug.startsWith('raw-onboarding:') || !!instance.relative_executable_path || !!instance.source_folder;
    const registeredExecutable = instance.registrations?.find((item) => item.id === instance.primary_registration_id)?.path;
    const currentLocale = instance.locale || 'auto';
    const localeSelectHtml = state.bridge.setInstanceLocale ? `
      <div class="info-row">
        <span class="info-key">Windows Locale</span>
        <span class="info-val">
          <select class="detail-inline-select" data-action="detail-locale-select" data-testid="detail-locale-select"${isSessionActive ? ' disabled' : ''}>
            ${WINDOWS_LOCALE_OPTIONS.map((o) => `<option value="${esc(o.value)}"${currentLocale === o.value ? ' selected' : ''}>${esc(o.label)}</option>`).join('')}
          </select>
        </span>
      </div>
    ` : '';

    const fontOverride = instance.font_override || '';
    const fontSelectHtml = state.bridge.setInstanceFont && state.bridge.selectFile ? `
      <div class="info-row">
        <span class="info-key">App Font</span>
        <span class="info-val">
          <span data-testid="detail-font-name">${esc(fontOverride ? fontOverride.split('/').pop() ?? fontOverride : 'Default')}</span>
          <button type="button" class="btn-sm" data-action="detail-font-choose" data-testid="detail-font-choose"${isSessionActive ? ' disabled' : ''}>Choose font file…</button>
          ${fontOverride ? `<button type="button" class="btn-sm" data-action="detail-font-reset" data-testid="detail-font-reset"${isSessionActive ? ' disabled' : ''}>Use default</button>` : ''}
        </span>
      </div>
    ` : '';

    const isExePickerOpen = state.detailExePickerOpenFor === instance.instance_id;
    const exeCandidates = state.detailExePickerCandidates ?? [];
    const exePickerHtml = isCustomApp && isExePickerOpen ? `
      <div class="detail-exe-picker" data-testid="detail-exe-picker">
        ${state.detailExePickerLoading ? `<div class="candidate-loading">Scanning folder for .exe files…</div>` : exeCandidates.length > 0 ? `
          <div class="candidate-list folder-exe-list">
            ${exeCandidates.map((c) => {
              const isCurr = instance.relative_executable_path === c.relative_path ? ' is-selected' : '';
              return `
                <button type="button" class="candidate-row${isCurr}" data-detail-pick-exe="${esc(c.relative_path)}">
                  <div class="candidate-name">${esc(c.name)}</div>
                  <div class="candidate-path">${esc(c.relative_path)}</div>
                </button>
              `;
            }).join('')}
          </div>
        ` : `<div class="candidate-empty">Enter the relative .exe path below:</div>`}
        <div class="path-picker-row" style="margin-top:8px">
          <input class="installer-path-input" data-detail-exe-input placeholder="e.g. game.exe" value="${esc(instance.relative_executable_path ?? '')}" autocomplete="off" spellcheck="false">
          <button type="button" class="btn-sm btn-primary" data-action="detail-save-exe">Save</button>
        </div>
      </div>
    ` : '';

    const exeRowHtml = isCustomApp ? `
      <div class="info-row">
        <span class="info-key">Executable</span>
        <span class="info-val detail-exe-val">
          <code data-testid="detail-current-exe" translate="no">${esc(programPathLabel(registeredExecutable ?? instance.relative_executable_path ?? trText('Default')))}</code>
          ${state.bridge.changeInstanceExecutable ? `<button type="button" class="btn-sm" data-action="detail-toggle-exe-picker" data-testid="detail-change-exe"${isSessionActive ? ' disabled' : ''}>${isExePickerOpen ? 'Cancel' : 'Change .exe…'}</button>` : ''}
        </span>
      </div>
      ${exePickerHtml}
    ` : '';

    const sourceFolderRowHtml = instance.source_folder ? `
      <div class="info-row">
        <span class="info-key">Source Folder</span>
        <span class="info-val detail-exe-val">
          <code style="word-break:break-all">${esc(instance.source_folder)}</code>
          ${state.bridge.openInFinder ? `<button type="button" class="btn-sm" data-action="detail-open-source-folder">Reveal</button>` : ''}
        </span>
      </div>
    ` : '';

    // The environment (engine, graphics) is changed from the Windows environment
    // row above.
    const info = document.createElement('div');
    info.innerHTML = `
      <div class="section-label">앱 설정</div>
      ${exeRowHtml}
      ${sourceFolderRowHtml}
      ${localeSelectHtml}
      ${fontSelectHtml}
      ${instance.installed_at ? `<div class="info-row is-meta"><span class="info-key">Installed</span><span class="info-val" data-testid="instance-installed-${esc(app.slug)}">${esc(formatInstalledAt(instance.installed_at))}</span></div>` : ''}
      <div class="info-row is-meta"><span class="info-key">Instance ID</span><span class="info-val">${esc(instance.instance_id)}</span></div>
    `;
    info.querySelector<HTMLSelectElement>('[data-action="detail-locale-select"]')?.addEventListener('change', async (ev) => {
      const sel = ev.currentTarget as HTMLSelectElement;
      const newLoc = sel.value;
      if (!state.bridge.setInstanceLocale) return;
      try {
        await state.bridge.setInstanceLocale(instance.instance_id, newLoc);
        entry.actionFeedback = undefined;
        notify('Windows language setting saved.', 'success');
        await refreshStateFromBridge(state);
      } catch (err) {
        entry.actionFeedback = { message: actionFailedMessage('Update locale', err), cls: 'is-error' };
      }
      render(root, state);
    });
    const setAppFont = async (path: string): Promise<void> => {
      if (!state.bridge.setInstanceFont) return;
      try {
        await state.bridge.setInstanceFont(instance.instance_id, path);
        entry.actionFeedback = { message: 'App font saved. It applies the next time the app opens.', cls: 'is-success' };
        await refreshStateFromBridge(state);
      } catch (err) {
        entry.actionFeedback = { message: actionFailedMessage('Update font', err), cls: 'is-error' };
      }
      render(root, state);
    };
    info.querySelector<HTMLButtonElement>('[data-action="detail-font-choose"]')?.addEventListener('click', async () => {
      if (!state.bridge.selectFile) return;
      const picked = await state.bridge.selectFile();
      if (!picked.cancelled && picked.path) await setAppFont(picked.path);
    });
    info.querySelector<HTMLButtonElement>('[data-action="detail-font-reset"]')?.addEventListener('click', () => {
      void setAppFont('');
    });
    info.querySelector<HTMLButtonElement>('[data-action="detail-open-source-folder"]')?.addEventListener('click', () => {
      if (instance.source_folder && state.bridge.openInFinder) {
        void state.bridge.openInFinder(instance.source_folder);
      }
    });
    info.querySelector<HTMLButtonElement>('[data-action="detail-toggle-exe-picker"]')?.addEventListener('click', async () => {
      if (state.detailExePickerOpenFor === instance.instance_id) {
        state.detailExePickerOpenFor = undefined;
        render(root, state);
        return;
      }
      state.detailExePickerOpenFor = instance.instance_id;
      state.detailExePickerCandidates = undefined;
      if (instance.source_folder && state.bridge.listFolderExecutables) {
        state.detailExePickerLoading = true;
        render(root, state);
        try {
          const resp = await state.bridge.listFolderExecutables(instance.source_folder);
          state.detailExePickerCandidates = resp?.executables ?? [];
        } catch {
          state.detailExePickerCandidates = [];
        } finally {
          state.detailExePickerLoading = false;
        }
      }
      render(root, state);
    });
    const applyExeChange = async (relExe: string): Promise<void> => {
      const trimmed = relExe.trim();
      if (!trimmed || !state.bridge.changeInstanceExecutable) return;
      try {
        await state.bridge.changeInstanceExecutable(instance.instance_id, trimmed);
        state.detailExePickerOpenFor = undefined;
        entry.actionFeedback = undefined;
        notify('Launch executable saved.', 'success');
        await refreshStateFromBridge(state);
      } catch (err) {
        entry.actionFeedback = { message: actionFailedMessage('Change executable', err), cls: 'is-error' };
      }
      render(root, state);
    };
    info.querySelectorAll<HTMLButtonElement>('[data-detail-pick-exe]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const rel = btn.dataset.detailPickExe ?? '';
        void applyExeChange(rel);
      });
    });
    info.querySelector<HTMLButtonElement>('[data-action="detail-save-exe"]')?.addEventListener('click', () => {
      const inp = info.querySelector<HTMLInputElement>('[data-detail-exe-input]');
      if (inp) void applyExeChange(inp.value);
    });
    advancedBody.append(info, advancedTools);

    // The app's own shared folder; most apps follow the global setting.
    const shareOverrideWrap = renderInstanceShareOverride(state, root, instance);

    // Advanced reads from what a person changes on purpose down to what
    // support asks about, with removal last.
    const advLifecycleLabel = document.createElement('div');
    advLifecycleLabel.className = 'section-label';
    advLifecycleLabel.textContent = 'Maintenance';
    advancedBody.append(advLifecycleLabel, advancedActions);
    showInstallationRecipe(advanced, advancedBody, state.bridge, instance);
    const snapshotsSection = renderSnapshotsSection(state, root, instance.instance_id, isSessionActive);
    const observed = observer().panel(state, instance);
    if (observed) body.append(observed);
    const recipePanel = maintenance(state, root, instance, isSessionActive);
    if (recipePanel) {
      body.append(recipePanel);
      if (snapshotsSection) recipePanel.querySelector('details')!.append(snapshotsSection);
    } else if (snapshotsSection) advancedBody.append(snapshotsSection);
    advancedBody.append(helpLabel, helpActions);
    if (helpSupportBundleResult) advancedBody.append(helpSupportBundleResult);
    if (shareOverrideWrap) advancedBody.append(shareOverrideWrap);
    body.append(advanced);

    if (session.phase === 'ready') {
      const statsWrap = document.createElement('div');
      statsWrap.innerHTML = `<div class="section-label">Session</div>`;
      const grid = document.createElement('div');
      grid.className = 'stat-grid';
      grid.innerHTML = `
        <div class="stat-card"><div class="stat-label">State</div><div class="stat-value is-good">${esc('Running')}</div></div>
        <div class="stat-card"><div class="stat-label">Display</div><div class="stat-value is-good">${esc('Connected')}</div></div>
      `;
      statsWrap.append(grid);
      // These repeat the banner in the words support asks for.
      advancedBody.append(statsWrap);
    }
    (isStandaloneApp(entry) ? body : advancedBody).append(dangerZone);
  } else {
    const desc = document.createElement('div');
    desc.style.cssText = 'font-size:var(--ex-fs-base);color:var(--text-secondary);line-height:1.6;margin-bottom:16px';
    desc.textContent = localizedAppSummary(app);
    const installActions = document.createElement('div');
    installActions.className = 'product-actions';
    if (bundledProfiles.has(app.slug)) {
      const install = makeBtn('Install', 'btn-primary');
      install.addEventListener('click', () => void launcherSetup(state, root, app.slug));
      installActions.append(install);
      body.append(desc, installActions, feedback);
      view.append(body);
      return view;
    }
    const installInputs = document.createElement('div');
    installInputs.className = 'installer-inputs';
    if (app.installer_download) {
      installInputs.innerHTML = `
        <div class="path-picker-row">
          <input class="installer-path-input" data-installer-slug="${esc(app.slug)}" readonly aria-label="${esc(trText('Installer file'))}" placeholder="${esc(app.installer_download.filename)}">
          <button type="button" class="btn-sm" data-installer-choose="${esc(app.slug)}">${esc(trText('Choose installer file…'))}</button>
          ${state.bridge.downloadInstaller ? `<button type="button" class="btn-sm" data-profile-download>${esc(trText('받기'))}</button>` : ''}
        </div>
        ${renderEnvPickerHtml(state.envs ?? [], app.slug)}`;
      const download = installInputs.querySelector<HTMLButtonElement>('[data-profile-download]');
      if (download) download.onclick = async () => {
        download.disabled = true;
        try { await chooseProfileInstallerFile(state, app.slug, installInputs, feedback, app.installer_download!); }
        finally { download.disabled = false; }
      };
    } else if (app.installer_source === 'user_supplied') {
      installInputs.innerHTML = `
        <div class="drop-zone" data-installer-drop="${esc(app.slug)}">Drop installer file or folder here</div>
        <details class="installer-path-advanced">
          <summary>Or enter a path</summary>
          <div class="path-picker-row">
            <input id="installer-path-${esc(app.slug)}" class="installer-path-input" data-installer-slug="${esc(app.slug)}" placeholder="/Users/you/Downloads/installer.exe or .zip" autocomplete="off" spellcheck="false">
            <button type="button" class="btn-sm" data-installer-choose="${esc(app.slug)}">Choose…</button>
          </div>
        </details>
        ${renderEnvPickerHtml(state.envs ?? [], app.slug)}
      `;
    } else {
      installInputs.innerHTML = renderEnvPickerHtml(state.envs ?? [], app.slug);
    }
    // A launcher whose browser sign-in needs its certificate trusted asks now.
    installInputs.insertAdjacentHTML('beforeend', renderLauncherCertConsentHtml(state, app.slug));
    addProfileOptions(state, entry, root, installInputs);
    const installB = makeBtn('Install', 'btn-primary');
    installB.insertAdjacentHTML('beforeend', access().badge(state, { slug: entry.app.slug }));
    installB.addEventListener('click', () => {
      recordLauncherCertConsent(installInputs);
      void doInstall(state, entry, root, installB, feedback);
    });
    installInputs
      .querySelector<HTMLButtonElement>(`[data-installer-choose="${entry.app.slug}"]`)
      ?.addEventListener('click', () => chooseProfileInstallerFile(state, entry.app.slug, installInputs, feedback));
    attachProfileInstallerDropZone(
      installInputs.querySelector<HTMLElement>(`[data-installer-drop="${entry.app.slug}"]`),
      installInputs,
      entry.app.slug,
      feedback
    );
    const installProgressHost = document.createElement('div');
    installProgressHost.className = 'detail-install-progress';
    installProgressHost.dataset.testid = `detail-install-progress-${app.slug}`;
    installProgressHost.innerHTML = renderOpeningProgress(entry);
    installActions.append(installB);
    body.append(desc, installInputs, installActions, installProgressHost, feedback);
    // An app has nothing to show in Advanced until it is installed.
    if (advancedBody.childElementCount > 0) body.append(advanced);
  }

  view.append(body);
  return view;
}
