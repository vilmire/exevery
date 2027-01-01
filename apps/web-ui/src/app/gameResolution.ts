import { gameConfigKey, gameSetting, sharedPrograms, LAUNCHER_EXES } from './gameExe';
import type { ContainerConfig, DisplayResolutionLimit, ExecutableRegistration } from '../bridge/types';
import { DISPLAY_RESOLUTION_LIMITS, DISPLAY_SHARES } from '../bridge/types';
import { trText } from '../i18n';
import { esc } from './uiKit';

/** What the general and the per-game low-latency full screen switch say. */
const LOW_LATENCY_FULLSCREEN_HINT =
  '전체 화면으로 하는 Direct3D 10·11·12 게임이 55 FPS 이상으로 돌 때 반응이 빨라지고, GPU를 조금 더 씁니다. 바꾸면 바로 적용되며, 다른 창이나 Exevery 패널이 열려 있는 동안에는 잠시 멈춥니다.';
const LOW_LATENCY_FULLSCREEN_NOT_HERE =
  '지금 쓰는 화면에서는 적용되지 않습니다. 다른 모니터를 연결하지 않은 Mac 내장 60Hz 화면에서 작동합니다.';

export const lowLatencyFullscreenHint = (cfg: ContainerConfig): string =>
  trText(cfg.low_latency_fullscreen_display === false ? LOW_LATENCY_FULLSCREEN_NOT_HERE : LOW_LATENCY_FULLSCREEN_HINT);

/** A game's own display (ContainerConfig::game_display_limits), the same
 * choice in the game's sheet, the environment's display settings and the
 * overlay. 'default' takes it away. */
export type GameResolution = DisplayResolutionLimit | 'default';

const size = (limit: string): string => limit.replace('x', '×');
const pixels = (text: string | undefined): [number, number] => {
  const [width, height] = (text ?? '').split('x').map(Number);
  return width > 0 && height > 0 ? [width, height] : [0, 0];
};

/** What a share comes to on `display`, as the core and Wine work it out: never
 * under 640×480. The display's own size when nothing is left to take away. */
export function resolutionPixels(limit: string, display?: string): string | undefined {
  if (limit === 'native') return display;
  if (!limit.endsWith('%')) return limit;
  const [width, height] = pixels(display);
  if (!width) return undefined;
  const percent = Math.max(parseInt(limit, 10), Math.ceil(64000 / width), Math.ceil(48000 / height));
  if (percent >= 100) return display;
  const part = (whole: number) => Math.floor(whole * percent / 100) & ~1;
  return `${part(width)}x${part(height)}`;
}

/** "Same as the Mac's screen (2940×1912)": the size a game sees with no limit. */
export function nativeResolutionName(cfg: ContainerConfig | undefined): string {
  const label = trText('Mac 화면과 같게');
  return cfg?.main_display ? `${label} (${size(cfg.main_display)})` : label;
}

/** "75% (2204×1434)", "1920×1080". */
export function resolutionName(limit: string, cfg: ContainerConfig | undefined): string {
  if (limit === 'native') return nativeResolutionName(cfg);
  const shown = limit.endsWith('%') ? resolutionPixels(limit, cfg?.main_display) : undefined;
  return shown ? `${limit} (${size(shown)})` : size(limit);
}

/** A typed "1600x900" or "80%", if the display has room for it. */
export function parseResolution(text: string, display?: string): DisplayResolutionLimit | undefined {
  const typed = text.trim().toLowerCase();
  const share = /^([1-9]\d|100)\s*%$/.exec(typed);
  if (share) return share[1] === '100' ? 'native' : `${Number(share[1])}%`;
  const match = /^([1-9]\d{2,3})\s*[x×*\s]\s*([1-9]\d{2,3})$/.exec(typed);
  if (!match) return undefined;
  const [width, height] = [Number(match[1]), Number(match[2])];
  const [w, h] = pixels(display);
  return width >= 640 && height >= 480 && width <= Math.min(w || 8192, 8192) && height <= Math.min(h || 4320, 4320)
    ? `${width}x${height}` : undefined;
}

/** The choices that do something on this Mac: the engine shows its own size for
 * one larger than the screen. The current choice always stays in the list. */
export function offeredResolutions(cfg: ContainerConfig | undefined, current: string): DisplayResolutionLimit[] {
  const [width, height] = pixels(cfg?.main_display);
  const sizes = DISPLAY_RESOLUTION_LIMITS.filter((limit) => {
    if (limit === 'native') return false;
    if (limit === current || !width) return true;
    const [w, h] = pixels(limit);
    return w <= width && h <= height && limit !== cfg?.main_display;
  });
  // On a small display two shares can come to the same size.
  const seen = new Set<string | undefined>([cfg?.main_display]);
  const shares = DISPLAY_SHARES.filter((share) => {
    const shown = resolutionPixels(share, cfg?.main_display);
    if (share !== current && shown && seen.has(shown)) return false;
    seen.add(shown);
    return true;
  });
  return [...shares, ...sizes];
}

/** Shares of this display first, then the common sizes, grouped by shape: one
 * that differs from the screen's leaves black bars. The last goes on to a field. */
export function renderResolutionPresets(cfg: ContainerConfig | undefined, current: string, guide = false): string {
  const notes: Record<string, string> = guide ? { '75%': trText('균형'), '50%': trText('성능 우선') } : {};
  const option = (limit: string): string =>
    `<option value="${esc(limit)}"${limit === current ? ' selected' : ''}>${esc(resolutionName(limit, cfg))}${notes[limit] ? ' · ' + esc(notes[limit]) : ''}</option>`;
  const wide = (limit: string): boolean => {
    const [w, h] = pixels(limit);
    return Math.abs(w / h - 16 / 9) < 0.02;
  };
  const offered = offeredResolutions(cfg, current);
  const own = current && current !== 'native' && current !== 'default' && !offered.some((limit) => limit === current) ? [current] : [];
  const sizes = offered.filter((limit) => !limit.endsWith('%'));
  const group = (label: string, limits: string[]): string =>
    limits.length ? `<optgroup label="${esc(trText(label))}">${limits.map(option).join('')}</optgroup>` : '';
  return group('Mac 화면 대비 비율', offered.filter((limit) => limit.endsWith('%')))
    + group('MacBook 화면 비율 (16:10)', sizes.filter((limit) => !wide(limit)))
    + group('일반 모니터 비율 (16:9)', sizes.filter(wide))
    + `<optgroup label="${esc(trText('직접 입력'))}">${own.map(option).join('')}<option value="custom">${esc(trText('직접 입력'))}…</option></optgroup>`;
}

export function renderGameResolutionOptions(cfg: ContainerConfig | undefined, exe: string): string {
  const all = cfg?.display_resolution_limit ?? 'native';
  const saved = gameSetting(cfg?.game_display_limits, exe);
  // With no limit on the environment, "default" and "native" are one choice.
  const cur: GameResolution = !saved || (saved === 'native' && all === 'native') ? 'default' : saved;
  const option = (value: string, label: string): string =>
    `<option value="${esc(value)}"${value === cur ? ' selected' : ''}>${esc(label)}</option>`;
  const native = nativeResolutionName(cfg) + (cfg?.main_display ? ' · ' + trText('화질 우선') : '');
  let html = option('default', all === 'native' ? native : `${trText('환경 설정과 같게')} · ${resolutionName(all, cfg)}`);
  if (all !== 'native') html += option('native', native);
  return html + renderResolutionPresets(cfg, cur, true);
}

/** Saves what is chosen in a list of resolutions. "Custom" asks for it first. */
export function wireResolutionSelect(select: HTMLSelectElement, cfg: ContainerConfig | undefined, save: (limit: GameResolution) => void): void {
  let shown = select.value;
  select.addEventListener('change', () => {
    if (select.disabled) return;
    if (select.value !== 'custom') {
      shown = select.value;
      return save(select.value as GameResolution);
    }
    select.value = shown;
    void askResolution(cfg, shown).then((limit) => {
      if (limit && limit !== shown && select.isConnected) save(limit);
    });
  });
}

/** Asks for a size or a share, and says what it comes to while it is typed. */
function askResolution(cfg: ContainerConfig | undefined, current: string): Promise<DisplayResolutionLimit | undefined> {
  const dialog = document.createElement('dialog');
  dialog.className = 'quit-dialog resolution-dialog';
  dialog.dataset.testid = 'resolution-dialog';
  dialog.setAttribute('aria-labelledby', 'resolution-dialog-title');
  const typed = /\d/.test(current) ? size(current) : '';
  dialog.innerHTML = `<form method="dialog" novalidate>
    <h2 id="resolution-dialog-title">${esc(trText('해상도 직접 입력'))}</h2>
    <p id="resolution-dialog-note">${esc(trText('1600×900 같은 크기나 80% 같은 비율을 입력하세요.'))}</p>
    <input class="installer-path-input" name="resolution" type="text" autocomplete="off" spellcheck="false" maxlength="11"
      aria-labelledby="resolution-dialog-title" aria-describedby="resolution-dialog-note resolution-dialog-result" value="${esc(typed)}">
    <p id="resolution-dialog-result" role="status" data-testid="resolution-dialog-result"></p>
    <div class="quit-dialog-actions">
      <button type="button" data-cancel>${esc(trText('Cancel'))}</button>
      <button type="submit" class="is-primary">${esc(trText('저장'))}</button>
    </div></form>`;
  const field = dialog.querySelector('input')!;
  const result = dialog.querySelector('#resolution-dialog-result')!;
  const opener = document.activeElement as HTMLElement | null;
  const read = () => parseResolution(field.value, cfg?.main_display);
  const say = () => {
    const limit = read();
    const most = cfg?.main_display ?? '8192x4320';
    result.textContent = limit ? resolutionName(limit, cfg) : `640×480 – ${size(most)}, 10% – 100%`;
    field.setAttribute('aria-invalid', String(!limit && !!field.value.trim()));
    dialog.querySelector<HTMLButtonElement>('[type="submit"]')!.disabled = !limit;
  };
  return new Promise((resolve) => {
    let answer: DisplayResolutionLimit | undefined;
    field.addEventListener('input', say);
    dialog.querySelector('form')!.addEventListener('submit', (event) => {
      event.preventDefault();
      answer = read();
      if (answer) dialog.close();
    });
    dialog.querySelector('[data-cancel]')!.addEventListener('click', () => dialog.close());
    // Esc would also close what is open behind it.
    dialog.addEventListener('keydown', (event) => event.stopPropagation());
    dialog.addEventListener('close', () => {
      dialog.remove();
      if (opener?.isConnected) opener.focus({ preventScroll: true });
      resolve(answer);
    });
    say();
    document.body.append(dialog);
    dialog.showModal();
    field.focus();
    field.select();
  });
}

/** The games an environment's display settings list: its registered programs,
 * launchers aside, and every other game given a resolution in the overlay. */
export function resolutionGames(cfg: ContainerConfig, regs: ExecutableRegistration[] = []): { exe: string; label: string }[] {
  const games = new Map<string, string>();
  for (const reg of regs) {
    const exe = gameConfigKey(reg.path);
    if (exe && !LAUNCHER_EXES.has(exe)) games.set(exe, reg.label || exe);
  }
  const aliases = new Set([...games.keys()].map(key => key.toLowerCase()));
  for (const exe of Object.keys(cfg.game_display_limits ?? {})) {
    if (!games.has(exe) && !aliases.has(exe)) games.set(exe, exe);
  }
  const shared = sharedPrograms(regs);
  return [...games].filter(([exe]) => !shared.has(exe.toLowerCase())).map(([exe, label]) => ({ exe, label }));
}
