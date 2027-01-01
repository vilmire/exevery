// The Windows runtime: the library asks the user to install it (a new Mac) or
// update it (an app update brought a new one). It is a large download, so it
// starts only when they press the button, and until it is there no app can be
// added or opened. The status bar shows its progress on every page.

import { esc, formatBytes } from './uiKit';
import type { AppState } from './state';
import type { RuntimePreparation } from '../bridge/types';
import { runtimeInstallPhaseLabels } from '../runtime/progress';
import { applyDomLocalization, getLocale, trText } from '../i18n';
import { refreshView, render } from './render';
import { notify } from './notifications';
import { refreshStateFromBridge } from './sync';
import { handleOpenedOrDroppedFile } from './quickLaunch';

const POLL_MS = 1000;
let following = false;

/** The app's mark, on the start page only (styles.css `.library-start`). */
export const START_MARK = '<img class="start-mark" src="./favicon.svg" alt="" aria-hidden="true">';

/** Nothing can be added or opened: the runtime is known not to be there. */
export function runtimeMissing(state: AppState): boolean {
  return state.runtimePreparation !== undefined && state.runtimePreparation.state !== 'ready';
}

export function runtimePreparationPercent(p: RuntimePreparation | undefined): number | undefined {
  if (p?.state !== 'preparing' || !p.bytes || p.bytes.total <= 0) return undefined;
  return Math.max(0, Math.min(100, Math.floor((p.bytes.completed / p.bytes.total) * 100)));
}

/** Estimate only the transfer in progress. Verification and .NET setup
 * have no byte progress. Drop stale samples after a stall, sleep or resume. */
export function downloadEstimator() {
  let samples: { time: number; bytes: number }[] = [];
  let phase: RuntimePreparation['phase'];
  let total = 0;
  return (p: RuntimePreparation, now = performance.now()): number | undefined => {
    const bytes = p.bytes;
    const last = samples.at(-1);
    if (p.state !== 'preparing' || !canCancel(p) || !bytes || bytes.total <= bytes.completed || bytes.completed < 0) {
      samples = [];
      return;
    }
    if (phase !== p.phase || bytes.total !== total || (last && (bytes.completed < last.bytes || now - last.time > 5000))) {
      samples = [];
    }
    phase = p.phase;
    total = bytes.total;
    samples = samples.filter(sample => now - sample.time <= 10_000);
    samples.push({ time: now, bytes: bytes.completed });
    const first = samples[0];
    const elapsed = now - first.time;
    const received = bytes.completed - first.bytes;
    if (elapsed < 3000 || received <= 0 || !samples.some(s => now - s.time <= 3000 && s.bytes < bytes.completed)) return;
    return Math.ceil((total - bytes.completed) * elapsed / (received * 1000));
  };
}

function progressHtml(p: RuntimePreparation, seconds?: number): string {
  const percent = runtimePreparationPercent(p);
  const label = p.phase ? runtimeInstallPhaseLabels[p.phase] : 'Windows 런타임 준비 중…';
  if (percent === undefined || !p.bytes) return `<span>${esc(label)}</span>`;
  const size = `${formatBytes(p.bytes.completed, 1000)} / ${formatBytes(p.bytes.total, 1000)}`;
  const eta = seconds && seconds > 0 && seconds < 36000 && canCancel(p)
    ? `<span class="runtime-eta"><span>다운로드 남은 시간</span> <span translate="no">≈ ${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}</span></span>` : '';
  return `<span>${esc(label)}</span> <span class="runtime-pct" translate="no">${esc(size)} · ${percent}%</span>${eta}`;
}

/** Only a download can be cancelled; the short steps after it run to their end. */
function canCancel(p: RuntimePreparation): boolean {
  return Boolean(p.phase?.endsWith('_downloading')) && !p.cancelling;
}

/** The status bar's line while it is being installed. */
export function runtimeStatusHtml(state: AppState): string {
  const p = state.runtimePreparation;
  if (p?.state !== 'preparing') return '';
  return `<div class="status-runtime" data-testid="status-runtime" data-runtime-progress>${progressHtml(p)}</div>`;
}

/** The library's card about it; empty when the runtime is there. */
export function runtimeCardHtml(state: AppState): string {
  const p = state.runtimePreparation;
  if (!p || (p.state === 'ready' && (!p.dotnet_missing || dotnetPutOff()))) return '';
  const dotnetOnly = p.state === 'ready';
  const title = dotnetOnly ? 'Microsoft .NET이 없습니다' : p.update ? 'Windows 런타임을 업데이트하세요' : 'Windows 런타임을 설치하세요';
  if (p.state === 'preparing') {
    const percent = runtimePreparationPercent(p);
    return `<section class="runtime-card" data-testid="runtime-card" data-state="preparing">
      ${START_MARK}
      <div class="runtime-card-text">
        <h2>${p.update ? 'Windows 런타임 업데이트 중' : 'Windows 런타임 설치 중'}</h2>
        <p data-runtime-progress>${progressHtml(p, state.runtimeDownloadSeconds)}</p>
        <div class="runtime-bar" aria-hidden="true"><span data-runtime-bar${percent === undefined ? ' class="is-unmeasured"' : ` style="width:${percent}%"`}></span></div>
      </div>
      <button type="button" class="btn-sm" data-runtime-cancel data-testid="runtime-cancel"${canCancel(p) ? '' : ' hidden'}>취소</button>
    </section>`;
  }
  const failed = p.state === 'failed';
  const size = p.needed_bytes
    ? `<p class="runtime-card-size"><span>필요한 저장 공간</span> ${esc(formatBytes(p.needed_bytes, 1000))}</p>`
    : p.download_bytes ? `<p class="runtime-card-size"><span>다운로드 크기</span> ${esc(formatBytes(p.download_bytes, 1000))}</p>` : '';
  const text = dotnetOnly
    ? '일부 Windows 앱에 필요합니다. 없어도 앱을 추가할 수 있습니다.'
    : !failed
    ? 'Windows 앱과 게임을 추가하고 실행하는 데 필요합니다.'
    : p.code === 'runtime_download_not_found'
      ? '다운로드 서버에 이 버전의 Windows 런타임이 없습니다. 나중에 다시 시도하세요.'
    : p.code === 'insufficient_disk_space'
      ? '저장 공간이 부족해 Windows 런타임을 준비하지 못했습니다.'
      : 'Windows 런타임을 준비하지 못했습니다. 인터넷 연결과 저장 공간을 확인한 뒤 다시 시도하세요.';
  return `<section class="runtime-card" data-testid="runtime-card" data-state="${p.state}">
    ${START_MARK}
    <div class="runtime-card-text">
      <h2>${title}</h2>
      <p${failed ? ' class="is-error" role="alert"' : ''}><span>${esc(text)}</span></p>
    </div>
    ${dotnetOnly ? '<button type="button" class="btn-sm" data-dotnet-later data-testid="dotnet-later">나중에</button>' : ''}
    <button type="button" class="btn-primary" data-runtime-install data-testid="runtime-install">${failed ? '다시 시도' : p.update ? '업데이트' : '설치'}</button>
    ${size}
    ${state.bridge?.addRuntimeFile ? runtimeFilesHtml(state) : ''}
  </section>`;
}

const DOTNET_LATER_KEY = 'exevery.dotnet-later';

/** The user chose "Later" for .NET; Settings still has it. */
function dotnetPutOff(): boolean {
  try { return localStorage.getItem(DOTNET_LATER_KEY) === '1'; } catch { return false; }
}

/** Installing from files the user fetched: for a slow or closed connection. */
export function runtimeFilesHtml(state: AppState): string {
  const files = state.runtimeFiles;
  if (!files) return '<button type="button" class="btn-text runtime-files-open" data-runtime-files data-testid="runtime-files-open">직접 받은 파일로 설치…</button>';
  return `<div class="runtime-files" data-testid="runtime-files">
    <p>아래 파일을 받아서 넣으면 다운로드 없이 설치합니다.</p>
    <ul>${files.map((file) => `<li>
      <span translate="no">${esc(file.name)}</span>
      <span class="runtime-file-size">${esc(formatBytes(file.size_bytes, 1000))}</span>
      ${file.ready ? '<span class="runtime-file-ready">넣었습니다</span>'
        : `<a class="btn-sm" href="${esc(file.url)}" target="_blank" rel="noopener noreferrer">받기</a>`}
    </li>`).join('')}</ul>
    ${state.runtimeFileError ? `<p class="is-error" role="alert">${esc(state.runtimeFileError)}</p>` : ''}
    ${files.some((file) => !file.ready) ? '<button type="button" class="btn-sm" data-runtime-file-add data-testid="runtime-file-add">받은 파일 선택…</button>' : ''}
  </div>`;
}

async function loadRuntimeFiles(state: AppState, root: HTMLElement, add: boolean): Promise<void> {
  const { getRuntimeFiles, addRuntimeFile, getRuntimePreparation } = state.bridge;
  state.runtimeFileError = undefined;
  try {
    const response = add ? await addRuntimeFile?.() : await getRuntimeFiles?.();
    state.runtimeFiles = response?.files ?? state.runtimeFiles;
    // The size still to download is on the card.
    if (add && !following) state.runtimePreparation = await getRuntimePreparation?.() ?? state.runtimePreparation;
  } catch (error) {
    const code = typeof error === 'object' && error !== null && 'code' in error ? error.code : undefined;
    state.runtimeFileError = code === 'not_a_needed_file'
      ? '필요한 파일이 아닙니다. 끝까지 받은 파일인지 확인하세요.'
      : code === 'insufficient_disk_space' ? '저장 공간이 부족합니다.' : '파일을 넣지 못했습니다. 다시 시도하세요.';
  }
  render(root, state);
}

/** Only these change while it runs: a page redraw every second would take the
 * focus out of what the user is doing. */
function updateInPlace(root: HTMLElement, p: RuntimePreparation, seconds?: number): void {
  const percent = runtimePreparationPercent(p);
  root.querySelectorAll<HTMLElement>('[data-runtime-progress]').forEach((line) => {
    line.innerHTML = progressHtml(p, line.closest('.runtime-card') ? seconds : undefined);
    applyDomLocalization(line, getLocale());
  });
  root.querySelectorAll<HTMLElement>('[data-runtime-bar]').forEach((bar) => {
    bar.classList.toggle('is-unmeasured', percent === undefined);
    bar.style.width = percent === undefined ? '' : `${percent}%`;
  });
  root.querySelectorAll<HTMLElement>('[data-runtime-cancel]').forEach((button) => { button.hidden = !canCancel(p); });
}

/** Reads how the runtime is doing and follows an install to its end; `install`
 * starts one, and only the user's button passes it. */
export async function followRuntimePreparation(state: AppState, root: HTMLElement, install = false): Promise<void> {
  const { startRuntimePreparation, getRuntimePreparation } = state.bridge;
  if (following || !startRuntimePreparation || !getRuntimePreparation) return;
  following = true;
  let installed = false;
  const estimate = downloadEstimator();
  const onlyDotnet = state.runtimePreparation?.dotnet_missing === true;
  try {
    let next = install ? await startRuntimePreparation() : await getRuntimePreparation();
    for (;;) {
      const before = state.runtimePreparation?.state;
      state.runtimePreparation = next;
      state.runtimeDownloadSeconds = estimate(next);
      if (next.state === before) updateInPlace(root, next, state.runtimeDownloadSeconds);
      else if (install && before !== 'preparing') render(root, state);
      else refreshView(root, state);
      installed = (install || before === 'preparing') && next.state === 'ready';
      if (next.state !== 'preparing') break;
      await new Promise((resolve) => setTimeout(resolve, POLL_MS));
      next = await getRuntimePreparation();
    }
  } catch {
    // The shell did not answer. What was last known stays on screen, with the
    // button when nothing is running.
    if (state.runtimePreparation?.state === 'preparing') {
      state.runtimePreparation = { ...state.runtimePreparation, state: 'failed' };
      refreshView(root, state);
    }
  } finally {
    following = false;
  }
  if (!installed) return;
  const recipe = state.recipeAfterSetup;
  state.recipeAfterSetup = undefined;
  state.runtimeFiles = undefined;
  // .NET alone was asked for, and cancelled.
  if (onlyDotnet && state.runtimePreparation?.dotnet_missing) return;
  notify(onlyDotnet ? 'Microsoft .NET을 준비했습니다.' : 'Windows 런타임을 설치했습니다.', 'success');
  await refreshStateFromBridge(state).catch(() => undefined);
  refreshView(root, state);
  // A file opened before the runtime was there goes on now.
  const file = state.fileAwaitingRuntime;
  state.fileAwaitingRuntime = undefined;
  if (file) await handleOpenedOrDroppedFile(state, root, file);
  else if (recipe && state.activePage === 'library' && !state.customInstallOpen) recipe.resume();
}

/** The card as an element, or undefined when there is nothing to ask. */
export function renderRuntimeCard(state: AppState, root: HTMLElement): HTMLElement | undefined {
  const holder = document.createElement('div');
  holder.innerHTML = runtimeCardHtml(state);
  const card = holder.firstElementChild as HTMLElement | null;
  if (card && state.recipeAfterSetup && runtimeMissing(state)) {
    const pending = document.createElement('p');
    const title = document.createElement('strong');
    title.translate = false;
    title.textContent = state.recipeAfterSetup.name;
    pending.append(title, ' ', trText('Windows 런타임이 준비되면 이 레시피로 설치를 이어갑니다.'));
    card.querySelector('.runtime-card-text')?.append(pending);
  }
  card?.querySelector<HTMLButtonElement>('[data-runtime-install]')?.addEventListener('click', (event) => {
    (event.currentTarget as HTMLButtonElement).disabled = true;
    void followRuntimePreparation(state, root, true);
  });
  card?.querySelector('[data-dotnet-later]')?.addEventListener('click', () => {
    try { localStorage.setItem(DOTNET_LATER_KEY, '1'); } catch { /* it asks again next time */ }
    render(root, state);
  });
  wireRuntimeFiles(card, state, root);
  card?.querySelector<HTMLButtonElement>('[data-runtime-cancel]')?.addEventListener('click', (event) => {
    state.recipeAfterSetup = undefined;
    // The poll that follows the install shows how it ended.
    (event.currentTarget as HTMLButtonElement).hidden = true;
    void state.bridge.cancelRuntimePreparation?.().catch(() => undefined);
  });
  return card ?? undefined;
}

export function wireRuntimeFiles(element: HTMLElement | null, state: AppState, root: HTMLElement): void {
  element?.querySelector('[data-runtime-files]')?.addEventListener('click', () => { void loadRuntimeFiles(state, root, false); });
  element?.querySelector<HTMLButtonElement>('[data-runtime-file-add]')?.addEventListener('click', (event) => {
    (event.currentTarget as HTMLButtonElement).disabled = true;
    void loadRuntimeFiles(state, root, true);
  });
}
