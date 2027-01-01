import type { ContainerConfig } from '../bridge/types';
import { trText } from '../i18n';
import { parseResolution, resolutionPixels } from './gameResolution';
import type { SaveDisplaySettings } from './oldGameDisplay';
import { esc } from './uiKit';

const labels = () => ({
  title: trText('게임 메뉴에 해상도 추가'),
  hint: trText('다음 실행부터 게임 메뉴에 선택지가 추가됩니다. 비율은 각 게임에 표시되는 화면 크기를 기준으로 합니다.'),
  large: trText('이 화면보다 커서 표시되지 않음'),
  duplicate: trText('이미 추가됨'),
  saved: trText('해상도 목록을 저장했습니다.'),
});

export function exceedsDisplay(mode:string, cfg:ContainerConfig, limit = cfg.display_resolution_limit ?? 'native') {
  const display = resolutionPixels(limit, cfg.main_display);
  if (!display || mode.endsWith('%')) return false;
  const [w,h] = display.split('x').map(Number);
  const [x,y] = mode.split('x').map(Number);
  return x > w || y > h;
}

function sizeWarning(mode: string, cfg: ContainerConfig, label: string): string {
  const exceptions = Object.entries(cfg.game_display_limits ?? {})
    .filter(([,limit]) => exceedsDisplay(mode, cfg, limit))
    .map(([exe]) => exe);
  if (exceptions.length) return label + ' (' + exceptions.join(', ') + ')';
  return exceedsDisplay(mode, cfg) ? label : '';
}

export function renderDisplayModes(cfg:ContainerConfig) {
  const t = labels();
  const modes = cfg.display_modes ?? [];
  const full = modes.length >= 16;
  return `<div class="info-row extra-modes">
    <label class="info-key" for="extra-mode">${esc(t.title)} · ${modes.length}/16</label>
    <span class="info-val">
      <input class="detail-inline-select" id="extra-mode" data-mode-entry placeholder="1800×1170 / 80%" maxlength="24"
        aria-describedby="mode-guide mode-warning" autocomplete="off" ${full ? 'disabled' : ''}>
      <button type="button" data-mode-add class="btn-sm" disabled>${esc(trText('추가'))}</button>
    </span>
  </div>
  <div class="extra-mode-list">${modes.map((mode,i) => {
    const label = mode.replace('x','×');
    const note = sizeWarning(mode, cfg, t.large);
    const warning = note ? ' · ' + note : '';
    return `<button type="button" class="btn-sm" data-mode-remove="${i}" title="${esc(trText('Remove'))}"
      aria-label="${esc(trText('Remove')+' '+label+warning)}">${esc(label+warning)} ×</button>`;
  }).join('')}</div>
  <p class="detail-hint" id="mode-warning" role="status" hidden></p>
  <p class="detail-hint" id="mode-guide">${esc(t.hint)}</p>`;
}

export function attachDisplayModes(host: HTMLElement, cfg: ContainerConfig, save: SaveDisplaySettings) {
  const field = host.querySelector<HTMLInputElement>('[data-mode-entry]');
  const add = host.querySelector<HTMLButtonElement>('[data-mode-add]');
  const status = host.querySelector<HTMLElement>('#mode-warning');
  if (!field || !add || !status) return;
  const modes = cfg.display_modes ?? [];
  const t = labels();
  const check = () => {
    const mode = parseResolution(field.value);
    const invalid = !mode || mode === 'native';
    const duplicate = !!mode && modes.includes(mode);
    const note = invalid ? (field.value.trim() ? '640×480 – 8192×4320 / 10% – 99%' : '')
      : duplicate ? t.duplicate : sizeWarning(mode, cfg, t.large);
    status.textContent = note;
    status.hidden = !note;
    add.disabled = invalid || duplicate || modes.length >= 16;
    field.setAttribute('aria-invalid', String(invalid && !!field.value.trim()));
    return add.disabled ? undefined : mode;
  };
  field.oninput = check;
  field.onkeydown = event => {
    if (event.key !== 'Enter' || event.isComposing) return;
    event.preventDefault();
    event.stopPropagation();
    if (!event.repeat) add.click();
  };
  add.onclick = () => {
    const mode = check();
    if (mode) void save({ display_modes: [...modes, mode] }, t.saved);
  };
  host.querySelectorAll<HTMLButtonElement>('[data-mode-remove]').forEach(button => {
    button.onclick = () => void save({ display_modes: modes.filter((_,i) => i !== Number(button.dataset.modeRemove)) }, t.saved);
  });
}
