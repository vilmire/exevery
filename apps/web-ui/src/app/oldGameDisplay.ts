import type {
  ClassicAspectRatio, ClassicScreenFilter, ClassicWindowMode, ContainerConfig, DdrawWrapperChoice, SetContainerConfigRequest,
} from '../bridge/types';

export type SaveDisplaySettings = (patch: Partial<Omit<SetContainerConfigRequest, 'instance_id'>>, message: string) => Promise<void>;

/** Display settings for old DirectDraw games, offered on every 3D Metal app.
 * Each select starts on the default; nothing here is forced. */
export function renderOldGameDisplaySettingsHtml(cfg: ContainerConfig): string {
  const aspect: ClassicAspectRatio = cfg.classic_aspect_ratio ?? '4:3';
  const winMode: ClassicWindowMode = cfg.classic_window_mode ?? 'windowed';
  const wrapper: DdrawWrapperChoice = cfg.ddraw_wrapper ?? 'auto';
  const filter: ClassicScreenFilter = cfg.classic_screen_filter ?? 'sharp';
  const opt = (value: string, current: string, label: string) =>
    `<option value="${value}"${value === current ? ' selected' : ''}>${label}</option>`;
  const row = (label: string, key: string, testid: string, options: string) => `
            <div class="info-row">
              <span class="info-key">${label}</span>
              <span class="info-val">
                <select class="detail-inline-select" data-detail-classic-cfg="${key}" data-testid="${testid}" aria-label="${label}">${options}</select>
              </span>
            </div>`;
  // Off, the game draws by itself and none of the other rows reach it.
  const off = wrapper === 'off';
  return `
          <p class="detail-hint" data-testid="detail-old-game-hint">${off
            ? '옛 2D 게임이 화면 전체로 늘어나 보입니다.'
            : 'DirectDraw를 쓰는 옛 2D 게임에만 적용됩니다.'}</p>
          <p class="detail-hint">Option + Return switches a game between full screen and a window.</p>
            ${row('화면 보정', 'ddraw_wrapper', 'detail-ddraw-wrapper',
              opt('auto', wrapper, '자동') + opt('on', wrapper, '항상 사용') + opt('off', wrapper, '사용 안 함'))}
            ${off ? '' : row('창 크기', 'classic_window_mode', 'detail-classic-window', renderClassicWindowModeOptions(winMode))
            + row('화면 비율', 'classic_aspect_ratio', 'detail-classic-aspect',
              opt('4:3', aspect, '원본 비율') + opt('integer', aspect, '원본 비율 (정수배 확대)') + opt('stretch', aspect, '화면 채우기'))
            + row('화면 필터', 'classic_screen_filter', 'detail-classic-filter',
              opt('sharp', filter, '원래 픽셀 그대로') + opt('smooth', filter, '부드럽게') + opt('fsr', filter, '윤곽 또렷하게 (FSR)') + opt('xbr', filter, '도트 매끄럽게 (xBR)') + opt('crt', filter, '옛 모니터 (CRT)'))}
      `;
}

/** Wires the selects of renderOldGameDisplaySettingsHtml. */
export function attachOldGameDisplaySettingsHandlers(host: HTMLElement, save: SaveDisplaySettings): void {
  host.querySelectorAll<HTMLSelectElement>('[data-detail-classic-cfg]').forEach((sel) => {
    sel.addEventListener('change', () => {
      const val = sel.value;
      switch (sel.dataset.detailClassicCfg) {
        case 'classic_aspect_ratio':
          return void save({ classic_aspect_ratio: val as ClassicAspectRatio }, '화면 비율을 저장했습니다.');
        case 'classic_window_mode':
          return void save({ classic_window_mode: val as ClassicWindowMode }, '창 크기를 저장했습니다.');
        case 'classic_screen_filter':
          return void save({ classic_screen_filter: val as ClassicScreenFilter }, '화면 필터를 저장했습니다.');
        case 'ddraw_wrapper':
          return void save({ ddraw_wrapper: val as DdrawWrapperChoice }, '화면 보정을 저장했습니다.');
      }
    });
  });
}

/** Window-mode choices for classic games. `windowed_2x` is the older name for
 * the default window and `fullscreen` behaves like `fullscreen_window`, so
 * each shows as the choice it matches. */
function renderClassicWindowModeOptions(mode: ClassicWindowMode): string {
  const current =
    mode === 'windowed_2x' ? 'windowed' : mode === 'fullscreen' ? 'fullscreen_window' : mode;
  const options: Array<[ClassicWindowMode, string]> = [
    ['windowed', '기본 크기'],
    ['windowed_1x', '작게 (원본 픽셀)'],
    ['fullscreen_window', '전체 화면'],
  ];
  return options
    .map(([value, label]) => `<option value="${value}"${current === value ? ' selected' : ''}>${label}</option>`)
    .join('');
}
