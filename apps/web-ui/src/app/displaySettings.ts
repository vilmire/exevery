import type {
  AppInstance, ContainerConfig, ContainerDisplayStatus, MetalFXSharpeningLevel,
  StatsOverlayItem, StatsOverlayPosition, StatsOverlaySize, StatsOverlayState,
} from '../bridge/types';
import { attachDisplayModes, renderDisplayModes } from './displayModes';
import { FPS_CAPS, UNLIMITED_FPS } from './performanceProfile';
import { registrationQualifiers } from './shelfItems';
import { gameConfigKey, displayForProgram, sharedPrograms } from './gameExe';
import { METALFX_SCALES, MAC_READINGS, STATS_OVERLAY_ITEMS } from '../bridge/types';
import { trText } from '../i18n';
import { lowLatencyFullscreenHint, nativeResolutionName, renderGameResolutionOptions, renderResolutionPresets, resolutionGames, wireResolutionSelect } from './gameResolution';
import { attachOldGameDisplaySettingsHandlers, renderOldGameDisplaySettingsHtml, type SaveDisplaySettings } from './oldGameDisplay';
import type { AppState } from './state';
import { esc } from './uiKit';

const MAC_LABELS: Record<typeof MAC_READINGS[number], string> = {
  mac_temperature: 'CPU / GPU 온도',
  mac_gpu_clock: 'GPU 클럭',
  mac_gpu_power: 'GPU 전력',
  mac_ram: '메모리 사용량',
  mac_thermal: '발열 상태',
  mac_cpu_clock: 'CPU 클럭 (P / E)',
  mac_cpu_power: 'CPU / 칩 전력',
  mac_gpu_memory: 'GPU 메모리 사용량',
  mac_swap: '스왑 / 압축 메모리',
  mac_pressure: '메모리 압력',
};

const STATS_OVERLAY_POSITION_LABELS: Record<StatsOverlayPosition, string> = {
  'top-left': '왼쪽 위',
  'top-right': '오른쪽 위',
  'bottom-left': '왼쪽 아래',
  'bottom-right': '오른쪽 아래',
};
const STATS_OVERLAY_SIZE_LABELS: Record<StatsOverlaySize, string> = { small: '작게', medium: '중간', large: '크게' };
const STATS_OVERLAY_ITEM_LABELS: Record<StatsOverlayItem, string> = {
  fps: '프레임 수',
  graph: '프레임 시간 그래프',
  times: '프레임 시간 · 1% low',
  metalfx: 'MetalFX',
  framegen: '프레임 생성',
  load: 'CPU · GPU 사용률',
  engine: '엔진 · 런타임',
};

/** Mac shortcuts offered for the stats overlay: combinations games rarely bind. */
export const STATS_OVERLAY_SHORTCUTS: { value: string; label: string }[] = [
  { value: 'control+option+o', label: '⌃⌥O' },
  { value: 'control+option+h', label: '⌃⌥H' },
  { value: 'control+option+f12', label: '⌃⌥F12' },
  { value: 'command+option+o', label: '⌘⌥O' },
];

/** A desktop shortcut can take the Shift chord before it reaches the game. */
function overlaySettingsShortcuts(shortcut = 'control+option+o', alternate = false): string[] {
  const signs: Record<string, string> = { control: '⌃', ctrl: '⌃', option: '⌥', alt: '⌥', shift: '⇧', command: '⌘', cmd: '⌘' };
  const parts = shortcut.toLowerCase().split('+').map((part) => part.trim());
  const key = (parts.pop() ?? '').toUpperCase();
  const held = new Set(parts.map((part) => signs[part] ?? ''));
  held.add(held.has('⇧') ? '⌘' : '⇧');
  const chord = ['⌃', '⌥', '⇧', '⌘'].filter((sign) => held.has(sign)).join('');
  return alternate && chord === '⌃⌥⇧' ? [chord + key, chord + '⌘' + key] : [chord + key];
}

const ENVIRONMENT_FPS = FPS_CAPS.filter((value) => value !== 'default').map(Number);
const DISPLAY_TABS = [['picture', '화면'], ['frames', '프레임'], ['old-games', '옛 게임']] as const;
export type DisplayTab = (typeof DISPLAY_TABS)[number][0];

export function metalFxMethod(cfg: ContainerConfig) {
  const mfxTemporal = cfg.metalfx_temporal ?? cfg.metalfx;
  return cfg.metalfx ? (mfxTemporal ? 'auto' : 'spatial') : (mfxTemporal ? 'temporal' : 'off');
}

export function renderDisplaySettings(inst: AppInstance, cfg: ContainerConfig, tab: DisplayTab = 'picture'): string {
  const mfxMethod = metalFxMethod(cfg);
  const mfxSharp = cfg.metalfx_sharpening ?? 'low';
  const mfxScale = cfg.metalfx_scale ?? '1.5';
  const displayLimit = cfg.display_resolution_limit ?? 'native';
  const mouselook = cfg.mouselook_always ? 'always' : cfg.mouselook_enabled === false ? 'off' : 'auto';
  const games = resolutionGames(cfg, inst.registrations);
  const shared = sharedPrograms(inst.registrations);
  const labels = registrationQualifiers(inst.instance_id, inst.registrations);
  const files = new Map(inst.registrations?.map(reg => [gameConfigKey(reg.path), labels.get(reg.id)]));
  const fpsLimit = Number(cfg.max_frame_rate ?? 0);
  const highDpiOn = cfg.high_dpi ?? true;
  const shortcuts = overlaySettingsShortcuts(cfg.stats_overlay_shortcut, cfg.overlay_choices_supported);
  return `
    <div class="container-display-status" data-testid="container-display-status" data-surface-created="${esc(inst.created_at ?? '')}" hidden>
      <h3>${esc(trText('지금 게임 화면'))}</h3>
      <p data-display-status-message>${esc(trText('화면 정보를 확인하는 중…'))}</p>
      <dl data-display-status-values hidden>
        <div><dt>${esc(trText('게임 해상도'))}</dt><dd data-display-status-picture></dd></div>
        <div><dt>${esc(trText('게임 업스케일링'))}</dt><dd data-display-status-upscaling></dd></div>
        <div><dt>${esc(trText('화면 맞춤'))}</dt><dd data-display-status-fit></dd></div>
      </dl>
    </div>
    <div class="display-tabs" role="toolbar" aria-label="${esc(trText('화면 설정'))}">
      ${DISPLAY_TABS.map(([id, label]) => `<button type="button" class="library-filter-chip${tab === id ? ' is-active' : ''}" data-display-tab="${id}" data-testid="display-tab-${id}" aria-pressed="${tab === id}">${label}</button>`).join('')}
    </div>
    <div class="container-settings-grid" data-display-panel="picture"${tab === 'picture' ? '' : ' hidden'}>
      <h3 class="section-label">${esc(trText('Applies to all apps in this Windows environment.'))}</h3>
      <div class="info-row">
        <span class="info-key">${esc(trText('환경 전체 해상도'))}</span>
        <span class="info-val">
          <select id="container-display-limit" class="detail-inline-select" data-resolution-choice data-container-cfg="display_resolution_limit" aria-label="${esc(trText('환경 전체 해상도'))}" aria-describedby="container-display-limit-hint">
            <option value="native"${displayLimit === 'native' ? ' selected' : ''}>${esc(nativeResolutionName(cfg))}</option>
            ${renderResolutionPresets(cfg, displayLimit)}
          </select>
        </span>
      </div>
      <p class="detail-hint" id="container-display-limit-hint">${esc(trText('Reopen the app if the resolution does not change.'))}</p>
      ${renderDisplayModes(cfg)}
      <div class="info-row">
        <span class="info-key"><span>${esc(trText('MetalFX 업스케일링'))}</span></span>
        <span class="info-val">
          <select id="container-metalfx-method" class="detail-inline-select" data-container-cfg="metalfx_method" data-testid="container-select-metalfx-method" aria-label="${esc(trText('MetalFX 업스케일링'))}" aria-describedby="container-metalfx-method-hint">
            <option value="auto"${mfxMethod === 'auto' ? ' selected' : ''}>${esc(trText('자동 (권장)'))}</option>
            <option translate="no" value="spatial"${mfxMethod === 'spatial' ? ' selected' : ''}>MetalFX Spatial</option>
            <option translate="no" value="temporal"${mfxMethod === 'temporal' ? ' selected' : ''}>MetalFX Temporal</option>
            <option value="off"${mfxMethod === 'off' ? ' selected' : ''}>${esc(trText('사용 안 함'))}</option>
          </select>
        </span>
      </div>
      <p class="detail-hint" id="container-metalfx-method-hint">${esc(trText(mfxMethod === 'temporal'
        ? 'Temporal을 쓰려면 Windows 환경을 다시 열고 지원 게임에서 업스케일링을 켜세요.'
        : '낮은 해상도로 그린 게임을 더 선명하게 키웁니다. 게임이 이미 Mac 화면 크기로 그리면 달라지지 않습니다.'))}</p>
      ${mfxMethod === 'off' ? '' : `
      <div class="info-row">
        <span class="info-key">${esc(trText('MetalFX 최대 배율'))}</span>
        <span class="info-val">
          <select class="detail-inline-select" data-container-cfg="metalfx_scale" data-testid="container-select-metalfx-scale" aria-label="${esc(trText('MetalFX 최대 배율'))}">
            ${METALFX_SCALES.map((s) => `<option value="${s}"${mfxScale === s ? ' selected' : ''}>${s}×</option>`).join('')}
          </select>
        </span>
      </div>
      <p class="detail-hint" data-testid="container-metalfx-live-hint">${esc(trText('높을수록 선명하지만 GPU를 더 씁니다. Mac 화면보다 크게 키우지는 않습니다. 실행 중인 게임에도 바로 적용됩니다.'))}</p>
      <div class="info-row">
        <span class="info-key"><span>${esc(trText('MetalFX 선명도'))}</span></span>
        <span class="info-val">
          <select class="detail-inline-select" data-container-cfg="metalfx_sharpening" data-testid="container-select-metalfx-sharp" aria-label="${esc(trText('MetalFX 선명도'))}">
            <option value="low"${mfxSharp === 'low' ? ' selected' : ''}>표준</option>
            <option value="high"${mfxSharp === 'high' ? ' selected' : ''}>선명하게</option>
            <option value="off"${mfxSharp === 'off' ? ' selected' : ''}>끔</option>
          </select>
        </span>
      </div>`}
      ${games.length || shared.size ? `
      <h3 class="section-label">${esc(trText('App resolution'))}</h3>
      ${[...shared].map(([name, labels]) => `<p class="detail-hint" data-testid="shared-program"><b translate="no">${esc(name)} · ${esc(labels.join(', '))}</b><br>${esc(trText('These apps share an executable name. Their display settings cannot be changed separately.'))}</p>`).join('')}
      ${games.map(({ exe, label }) => `<label class="info-row" data-testid="container-game-resolution">
        <span class="info-key" translate="no">${esc(label)}${files.get(exe) ? ' · ' + esc(files.get(exe)!) : ''}</span>
        <span class="info-val">
          <select class="detail-inline-select" data-resolution-choice data-game-resolution="${esc(exe)}">${renderGameResolutionOptions(cfg, exe)}</select>
        </span>
      </label>`).join('')}
      ` : ''}
      <p class="detail-hint">${esc(trText('게임 중에 바꾸는 단축키:'))} ${shortcuts.map((key) => `<kbd translate="no">${esc(key)}</kbd>`).join(' / ')}</p>
      <h3 class="section-label">창과 커서</h3>
      <div class="info-row">
        <span class="info-key">커서 가두기</span>
        <span class="info-val">
          <select class="detail-inline-select" data-container-cfg="mouselook" data-testid="container-select-mouselook" aria-describedby="container-mouselook-hint">
            <option value="auto"${mouselook === 'auto' ? ' selected' : ''}>자동 (권장)</option>
            <option value="always"${mouselook === 'always' ? ' selected' : ''}>항상</option>
            <option value="off"${mouselook === 'off' ? ' selected' : ''}>사용 안 함</option>
          </select>
        </span>
      </div>
      <p class="detail-hint" id="container-mouselook-hint">시점을 돌릴 때 Mac 커서가 게임 밖으로 나가면 '항상'을 고르세요. 게임을 다시 열면 적용됩니다.</p>
      ${cfg.low_latency_fullscreen === undefined ? '' : `<label class="info-row">
        <span class="info-key">${esc(trText('저지연 전체 화면'))}</span>
        <span class="info-val container-toggle-label">
          <input type="checkbox" role="switch" data-container-toggle="low_latency_fullscreen" data-testid="container-toggle-low-latency-fullscreen" aria-describedby="container-low-latency-fullscreen-hint"${cfg.low_latency_fullscreen ? ' checked' : ''}>
        </span>
      </label>
      <p class="detail-hint" id="container-low-latency-fullscreen-hint">${esc(lowLatencyFullscreenHint(cfg))}</p>`}
      <label class="info-row">
        <span class="info-key">고해상도 표시</span>
        <span class="info-val container-toggle-label">
          <input type="checkbox" role="switch" data-container-toggle="high_dpi" data-testid="container-toggle-high-dpi" aria-describedby="container-high-dpi-hint"${highDpiOn ? ' checked' : ''}>
        </span>
      </label>
      <p class="detail-hint" id="container-high-dpi-hint" data-testid="container-high-dpi-hint">버튼이 안 보이거나 창 밖에 그려질 때만 끄세요. 끄면 조금 흐려집니다. 앱을 다시 열면 적용됩니다.</p>
    </div>
    <div class="container-settings-grid" data-display-panel="frames"${tab === 'frames' ? '' : ' hidden'}>
      <div class="info-row">
        <span class="info-key">프레임 제한</span>
        <span class="info-val">
          <select class="detail-inline-select" data-container-cfg="max_frame_rate" data-testid="container-select-max-fps">
            ${Array.from(new Set([...ENVIRONMENT_FPS, fpsLimit]))
              .map((fps) => `<option value="${fps}"${fpsLimit === fps ? ' selected' : ''}>${fps === 0 ? '게임 설정대로' : fps === UNLIMITED_FPS ? '제한 없음' : `${fps} FPS`}</option>`)
              .join('')}
          </select>
        </span>
      </div>
      <p class="detail-hint" data-testid="container-max-fps-hint">‘제한 없음’은 게임의 수직 동기화도 풉니다. 열과 배터리 사용이 늘 수 있습니다. 프레임 생성을 켜면 화면 주사율까지만 나옵니다. 앱을 다시 열면 적용됩니다.</p>
      <div class="info-row">
        <span class="info-key">프레임 생성</span>
        <span class="info-val">
          <select class="detail-inline-select" data-container-cfg="frame_generation" data-testid="container-select-frame-generation">
            ${[0, 1, 2, 3, 4]
              .map((n) => `<option value="${n}"${(cfg.frame_generation ?? 0) === n ? ' selected' : ''}>${n === 0 ? '끔' : n === 1 ? '자동 (화면 주사율 채우기)' : `${n}배`}</option>`)
              .join('')}
          </select>
        </span>
      </div>
      <div class="info-row-hint" data-testid="container-frame-generation-hint">게임이 화면 주사율보다 느릴 때 중간 프레임을 만들어 움직임을 부드럽게 보여줍니다. 조작 반응이 눈에 띄게 늦어지고 게임 자체는 더 느려질 수 있어, 빠른 게임보다 느긋한 게임에 맞습니다.</div>
      <h3 class="section-label">성능 표시</h3>
      <div class="info-row">
        <span class="info-key">게임 안에 표시</span>
        <span class="info-val">
          <select class="detail-inline-select" data-container-cfg="stats_overlay" data-testid="container-select-stats-overlay">
            ${(['hidden', 'summary', 'full'] as const)
              .map((s) => `<option value="${s}"${(cfg.stats_overlay ?? 'hidden') === s ? ' selected' : ''}>${s === 'hidden' ? '숨김' : s === 'summary' ? '한 줄 요약' : '전체'}</option>`)
              .join('')}
          </select>
        </span>
      </div>
      <div class="info-row">
        <span class="info-key">단축키</span>
        <span class="info-val">
          <select class="detail-inline-select" data-container-cfg="stats_overlay_shortcut" data-testid="container-select-stats-overlay-shortcut">
            ${STATS_OVERLAY_SHORTCUTS.concat(STATS_OVERLAY_SHORTCUTS.some((k) => k.value === (cfg.stats_overlay_shortcut ?? 'control+option+o')) ? [] : [{ value: cfg.stats_overlay_shortcut ?? '', label: cfg.stats_overlay_shortcut ?? '' }])
              .map((k) => `<option value="${k.value}"${(cfg.stats_overlay_shortcut ?? 'control+option+o') === k.value ? ' selected' : ''}>${k.label}</option>`)
              .join('')}
          </select>
        </span>
      </div>
      <div class="info-row-hint" data-testid="container-stats-overlay-hint">누를 때마다 전체 → 한 줄 요약 → 숨김으로 바뀝니다. Shift를 더해 누르면 게임 안에서 해상도와 MetalFX도 바꿀 수 있습니다.</div>
      <div class="info-row">
        <span class="info-key">표시 위치</span>
        <span class="info-val">
          <select class="detail-inline-select" data-container-cfg="stats_overlay_position" data-testid="container-select-stats-overlay-position">
            ${(Object.keys(STATS_OVERLAY_POSITION_LABELS) as StatsOverlayPosition[])
              .map((p) => `<option value="${p}"${(cfg.stats_overlay_position ?? 'top-left') === p ? ' selected' : ''}>${STATS_OVERLAY_POSITION_LABELS[p]}</option>`)
              .join('')}
          </select>
        </span>
      </div>
      <div class="info-row">
        <span class="info-key">표시 크기</span>
        <span class="info-val">
          <select class="detail-inline-select" data-container-cfg="stats_overlay_size" data-testid="container-select-stats-overlay-size">
            ${(Object.keys(STATS_OVERLAY_SIZE_LABELS) as StatsOverlaySize[])
              .map((s) => `<option value="${s}"${(cfg.stats_overlay_size ?? 'medium') === s ? ' selected' : ''}>${STATS_OVERLAY_SIZE_LABELS[s]}</option>`)
              .join('')}
          </select>
        </span>
      </div>
      <div class="info-row">
        <span class="info-key">배경 진하기</span>
        <span class="info-val">
          <select class="detail-inline-select" data-container-cfg="stats_overlay_background" data-testid="container-select-stats-overlay-background">
            ${[30, 40, 50, 60, 70, 80, 90, 100]
              .map((b) => `<option value="${b}"${(cfg.stats_overlay_background ?? 80) === b ? ' selected' : ''}>${b}%</option>`)
              .join('')}
          </select>
        </span>
      </div>
      <div class="info-row">
        <span class="info-key">표시 항목</span>
        <span class="info-val info-val-checks" data-testid="container-stats-overlay-items">
          ${STATS_OVERLAY_ITEMS.map(
            (i) => `<label class="detail-inline-check"><input type="checkbox" data-stats-overlay-item="${i}"${(cfg.stats_overlay_items ?? STATS_OVERLAY_ITEMS).includes(i) ? ' checked' : ''}> ${STATS_OVERLAY_ITEM_LABELS[i]}</label>`
          ).join(' ')}
        </span>
      </div>
      <div class="info-row">
        <span class="info-key">Mac 상태</span>
        <span class="info-val info-val-checks" data-testid="container-mac-readings">
          ${MAC_READINGS.map((key, index) =>
            `<label class="detail-inline-check"><input type="checkbox" data-stats-overlay-item="${key}"${((cfg.stats_overlay_mac_readings ?? 0) & (1 << index)) ? ' checked' : ''}> ${esc(trText(MAC_LABELS[key]))}</label>`
          ).join(' ')}
        </span>
      </div>
      <div class="info-row">
        <span class="info-key"><span>Apple Metal HUD</span></span>
        <span class="info-val">
          <label class="container-toggle-label">
            <input type="checkbox" role="switch" data-container-toggle="metal_hud" data-testid="container-toggle-metalhud"${cfg.metal_hud ? ' checked' : ''}>
            <span>Apple이 만든 성능 표시를 항상 켜기</span>
          </label>
        </span>
      </div>
    </div>
    <div class="container-settings-grid" data-display-panel="old-games" data-testid="container-old-game-settings"${tab === 'old-games' ? '' : ' hidden'}>
      ${renderOldGameDisplaySettingsHtml(cfg)}
    </div>
  `;
}

export function attachDisplaySettings(
  dialog: HTMLElement,
  instance: AppInstance | string,
  save: SaveDisplaySettings,
  showTab: (tab: DisplayTab) => void,
): void {
  const target = typeof instance === 'string' ? undefined : instance.container_config;
  const display = dialog.querySelector<HTMLSelectElement>('[data-container-cfg="display_resolution_limit"]');
  if (target) attachDisplayModes(dialog, target, save);
  if (display) wireResolutionSelect(display, target, (limit) => {
    if (limit !== 'default') void save({ display_resolution_limit: limit }, trText('최대 해상도를 저장했습니다.'));
  });
  dialog.querySelectorAll<HTMLSelectElement>('[data-game-resolution]').forEach((select) => wireResolutionSelect(select, target, (limit) =>
    void save({ game_display_limit_game: select.dataset.gameResolution, game_display_limit: limit }, trText('게임 해상도를 저장했습니다.'))));

  const tabs = dialog.querySelectorAll<HTMLButtonElement>('[data-display-tab]');
  tabs.forEach((button) => button.addEventListener('click', () => {
    const tab = button.dataset.displayTab as DisplayTab;
    showTab(tab);
    tabs.forEach((other) => {
      other.classList.toggle('is-active', other === button);
      other.setAttribute('aria-pressed', String(other === button));
    });
    dialog.querySelectorAll<HTMLElement>('[data-display-panel]').forEach((panel) => {
      panel.hidden = panel.dataset.displayPanel !== tab;
    });
  }));

  attachOldGameDisplaySettingsHandlers(dialog, save);
  dialog.querySelectorAll<HTMLInputElement>('[data-stats-overlay-item]').forEach((box) => {
    box.addEventListener('change', () => {
      const item = [...STATS_OVERLAY_ITEMS, ...MAC_READINGS].find((key) => key === box.dataset.statsOverlayItem);
      if (!item) return;
      // Other rows may have changed in the game since this dialog opened.
      void save(
        { stats_overlay_item_changes: { [item]: box.checked ? 'on' : 'off' }, stats_overlay_allow_empty: true },
        '성능 표시 항목을 변경했습니다.'
      );
    });
  });
  dialog.querySelector<HTMLInputElement>('[data-container-toggle="metal_hud"]')?.addEventListener('change', (event) => {
    const enabled = (event.currentTarget as HTMLInputElement).checked;
    void save({ metal_hud: enabled }, trText(enabled ? '설정을 켰습니다.' : '설정을 껐습니다.'));
  });
  dialog.querySelector<HTMLInputElement>('[data-container-toggle="low_latency_fullscreen"]')?.addEventListener('change', (event) => {
    const enabled = (event.currentTarget as HTMLInputElement).checked;
    void save({ low_latency_fullscreen: enabled }, trText(enabled ? '설정을 켰습니다.' : '설정을 껐습니다.'));
  });
  dialog.querySelector<HTMLInputElement>('[data-container-toggle="high_dpi"]')?.addEventListener('change', (event) => {
    const enabled = (event.currentTarget as HTMLInputElement).checked;
    void save({ high_dpi: enabled }, trText(enabled ? '설정을 켰습니다.' : '설정을 껐습니다.'));
  });
  dialog.querySelectorAll<HTMLSelectElement>('[data-container-cfg]').forEach((select) => {
    select.addEventListener('change', () => {
      const value = select.value;
      switch (select.dataset.containerCfg) {
        case 'max_frame_rate': {
          const fps = Number.parseInt(value, 10);
          void save(
            { max_frame_rate: Number.isFinite(fps) ? fps : 0 },
            fps === UNLIMITED_FPS ? '프레임 제한을 모두 풀었습니다.' : fps > 0 ? `프레임을 ${fps} FPS로 제한합니다.` : '프레임 제한을 껐습니다.'
          );
          return;
        }
        case 'frame_generation': {
          const n = Number.parseInt(value, 10);
          const multiplier = n >= 1 && n <= 4 ? n : 0;
          void save(
            { frame_generation: multiplier },
            multiplier === 1
              ? '프레임 생성을 자동으로 켰습니다.'
              : multiplier > 0
                ? `프레임 생성을 ${multiplier}배로 켰습니다.`
                : '프레임 생성을 껐습니다.'
          );
          return;
        }
        case 'stats_overlay': {
          const shown: StatsOverlayState = value === 'summary' || value === 'full' ? value : 'hidden';
          void save({ stats_overlay: shown }, '게임 내 성능 표시를 변경했습니다.');
          return;
        }
        case 'stats_overlay_shortcut': {
          void save({ stats_overlay_shortcut: value }, '성능 표시 단축키를 변경했습니다.');
          return;
        }
        case 'stats_overlay_position': {
          const position = (Object.keys(STATS_OVERLAY_POSITION_LABELS) as StatsOverlayPosition[]).find((p) => p === value) ?? 'top-left';
          void save({ stats_overlay_position: position }, `성능 표시 위치를 변경했습니다.`);
          return;
        }
        case 'stats_overlay_size': {
          const size = (Object.keys(STATS_OVERLAY_SIZE_LABELS) as StatsOverlaySize[]).find((s) => s === value) ?? 'medium';
          void save({ stats_overlay_size: size }, '성능 표시 크기를 변경했습니다.');
          return;
        }
        case 'stats_overlay_background': {
          const b = Number.parseInt(value, 10);
          void save(
            { stats_overlay_background: b >= 30 && b <= 100 ? Math.round(b / 10) * 10 : 80 },
            '성능 표시 배경을 변경했습니다.'
          );
          return;
        }
        case 'mouselook':
          void save({ mouselook_enabled: value !== 'off', mouselook_always: value === 'always' }, '커서 가두기를 저장했습니다.');
          return;
        case 'metalfx_method':
          void save({ metalfx: value === 'auto' || value === 'spatial', metalfx_temporal: value === 'auto' || value === 'temporal' },
            trText('MetalFX 방식을 저장했습니다.'));
          return;
        case 'metalfx_sharpening':
          void save({ metalfx_sharpening: value as MetalFXSharpeningLevel }, trText('MetalFX 선명도를 변경했습니다.'));
          return;
        case 'metalfx_scale':
          void save({ metalfx_scale: METALFX_SCALES.find((scale) => scale === value) ?? '1.5' },
            trText('MetalFX 배율을 변경했습니다.'));
      }
    });
  });
}

function displaySize(width?: number | null, height?: number | null): string {
  return width && height ? `${width}×${height}` : trText('확인할 수 없음');
}

/** The core's steps of the picture in words; nothing is worked out here. */
export function pictureSteps({ steps }: ContainerDisplayStatus): { picture: string; upscaling: string; fit: string } {
  const { picture, upscale, fit } = steps ?? {};
  return {
    picture: displaySize(...(picture ?? [])),
    upscaling: upscale ? `${displaySize(upscale[0], upscale[1])} → ${displaySize(upscale[2], upscale[3])}` : trText('끔'),
    fit: fit ? `→ ${displaySize(fit[2], fit[3])}` : trText('끔'),
  };
}

async function readDisplayStatus(bridge: AppState['bridge'], instanceId: string, created?: string) {
  if (!bridge.getContainerSurface) {
    const config = await bridge.getContainerConfig?.(instanceId);
    return config?.ok && config.instance_id === instanceId ? config.display_status : null;
  }
  const surface = await bridge.getContainerSurface(instanceId);
  if (surface.instance_id !== instanceId || (created && surface.created_at !== created)) return null;
  return displayForProgram(surface.display_status, surface.active_program);
}

const displayWatchers = new WeakMap<HTMLElement, object>();

export function watchDisplayStatus(
  element: HTMLElement,
  bridge: AppState['bridge'],
  instanceId: string,
  running: boolean,
): void {
  const message = element.querySelector<HTMLElement>('[data-display-status-message]')!;
  const values = element.querySelector<HTMLElement>('[data-display-status-values]')!;
  const upscaling = element.querySelector<HTMLElement>('[data-display-status-upscaling]')!;
  const picture = element.querySelector<HTMLElement>('[data-display-status-picture]')!;
  const fit = element.querySelector<HTMLElement>('[data-display-status-fit]')!;

  displayWatchers.delete(element);
  element.hidden = !running || !(bridge.getContainerSurface || bridge.getContainerConfig);
  if (element.hidden) return;
  const created = element.dataset.surfaceCreated;
  const watch = {};
  displayWatchers.set(element, watch);
  const current = () => element.isConnected && displayWatchers.get(element) === watch;
  const visible = () => element.ownerDocument.visibilityState !== 'hidden' && element.getClientRects().length > 0;
  const write = (node: HTMLElement, text: string) => {
    if (node.textContent !== text) node.textContent = text;
  };
  const refresh = async (): Promise<void> => {
    if (!visible()) return;
    let status: ContainerDisplayStatus | null | undefined;
    try {
      status = await readDisplayStatus(bridge, instanceId, created);
    } catch {
      // A stopped app or a runtime without a report has no current measurement.
    }
    if (!current() || !visible()) return;
    if (values.hidden !== !status) values.hidden = !status;
    if (message.hidden !== Boolean(status)) message.hidden = Boolean(status);
    if (status) {
      const steps = pictureSteps(status);
      write(upscaling, steps.upscaling);
      write(picture, steps.picture);
      write(fit, steps.fit);
    } else {
      write(message, trText('현재 게임에서 확인된 화면 정보가 없습니다.'));
    }
  };
  const poll = async (): Promise<void> => {
    if (!current()) return;
    await refresh();
    if (current()) window.setTimeout(() => void poll(), 2000);
  };
  queueMicrotask(() => void poll());
}
