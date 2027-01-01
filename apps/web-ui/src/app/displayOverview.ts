import type { AppInstance, ExecutableRegistration } from '../bridge/types';
import { trText } from '../i18n';
import { metalFxMethod } from './displaySettings';
import { openEnvironmentSettings, openMetalFxSettings } from './environmentSettings';
import { gameConfigKey, gameSetting, LAUNCHER_EXES, sharedPrograms } from './gameExe';
import { resolutionName } from './gameResolution';
import { performanceGame, UNLIMITED_FPS } from './performanceProfile';
import type { AppState } from './state';
import { esc } from './uiKit';
import './displayOverview.css';

export function displayOverview(instance: AppInstance, environment: string, reg: ExecutableRegistration, app: boolean, editable: boolean, busy: boolean) {
  const cfg = instance.container_config;
  if (!cfg || !editable) return '';
  const key = gameConfigKey(reg.path);
  const exe = key && !LAUNCHER_EXES.has(key) && !sharedPrograms(instance.registrations).has(key.toLowerCase()) ? key : null;
  const profile = performanceGame(instance, reg);
  const localLimit = exe ? gameSetting(cfg.game_display_limits, exe) : undefined;
  const resolution = localLimit ?? cfg.display_resolution_limit ?? 'native';
  const cap = profile && profile.cap !== 'default' ? Number(profile.cap) : undefined;
  const fps = cap ?? cfg.max_frame_rate ?? 0;
  const latency = exe ? gameSetting(cfg.low_latency_fullscreen_games, exe) : undefined;
  const method = metalFxMethod(cfg);
  const shared = environment + ' · ' + trText('Applies to all apps in this Windows environment.');
  const button = (id: string, name: string, value: string, local = false) => {
    const editsEnvironment = id === 'metalfx' || id === 'overlay';
    const scope = esc(editsEnvironment ? shared : trText('Settings for this app'));
    return `<button type="button" title="${scope}" aria-description="${scope}" data-edit-scope="${editsEnvironment ? 'environment' : 'program'}" data-overview-control="${id}" data-testid="overview-${id}"${busy ? ' disabled' : ''}${id === 'metalfx' ? ' data-edit-metalfx' : ''}>
      <span>${esc(trText(name))}</span><strong>${esc(value)}</strong>
      <small${local ? '' : ' hidden'}>${esc(trText(local ? 'Settings for this app' : 'Environment defaults'))}</small>
    </button>`;
  };
  return `<div class="display-overview" data-testid="display-overview">
    ${exe ? button('resolution', 'Resolution', resolutionName(resolution, cfg), !!localLimit) : ''}
    ${profile ? button('fps', '프레임 제한', fps === UNLIMITED_FPS ? trText('제한 없음') :
      fps ? fps + ' FPS' : trText(app ? 'Use app settings' : '게임 설정대로'), cap !== undefined) : ''}
    ${exe && cfg.low_latency_fullscreen !== undefined ? button('latency', '저지연 전체 화면',
      trText((latency ?? cfg.low_latency_fullscreen) ? '켬' : '끔'), latency !== undefined) : ''}
    ${button('metalfx', 'MetalFX', method === 'auto' ? trText('자동 (권장)') : method === 'off' ? trText('끔') : method === 'spatial' ? 'Spatial' : 'Temporal')}
    ${button('overlay', '성능 표시', trText(cfg.stats_overlay === 'summary' ? '한 줄 요약' : cfg.stats_overlay === 'full' ? '전체' : '숨김'))}
    <span class="overview-scope"><span translate="no">${esc(environment)}</span> · ${esc(trText('Environment defaults'))}</span>
  </div>`;
}

// All changes still go through the controls that own their scope and confirmation.
export function wireDisplayOverview(view: HTMLElement, state: AppState, root: HTMLElement, instance: AppInstance) {
  for (const button of view.querySelectorAll<HTMLButtonElement>('[data-overview-control]')) {
    button.onclick = () => {
      const key = button.dataset.overviewControl;
      if (key === 'metalfx') return openMetalFxSettings(state, root, instance.instance_id, button);
      if (key === 'overlay') {
        if (document.querySelector('.environment-settings-dialog[open]')) return;
        openEnvironmentSettings(state, root, instance.instance_id, 'display', button);
        const dialog = document.querySelector('.environment-settings-dialog[open]');
        dialog?.querySelector<HTMLButtonElement>('[data-display-tab="frames"]')?.click();
        const field = dialog?.querySelector<HTMLElement>('[data-container-cfg="stats_overlay"]');
        field?.focus({preventScroll: true});
        field?.scrollIntoView({block: 'center'});
        return;
      }
      const field = key === 'fps'
        ? view.querySelector<HTMLElement>('[data-game-fps]:enabled') ?? view.querySelector<HTMLElement>('[data-game-profile]')
        : view.querySelector<HTMLElement>(key === 'latency' ? '[data-game-sheet-low-latency-fullscreen]' : '[data-game-sheet-resolution]');
      field?.focus({preventScroll: true});
      field?.scrollIntoView({block: 'center'});
    };
  }
}
