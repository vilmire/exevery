import type { AppInstance } from '../bridge/types';
import { belongsToLibrary } from './externalDrives';
import { notify } from './notifications';
import { installationKey } from './panelTarget';
import { refreshView, render } from './render';
import type { AppState } from './state';
import { refreshStateFromBridge } from './sync';
import { actionFailedMessage } from './uiKit';

export function canScanLibrary(state: AppState, instance: AppInstance) {
  return !!state.bridge.scanContainerGames && !state.prefixLibraries?.some(library =>
    !library.connected && belongsToLibrary(instance.prefix_path_override, library));
}

// Only the drive switch supplies a permission change. Other scans use the saved choice.
export async function scanGames(state: AppState, root: HTMLElement, instance: AppInstance,
                                options: { subject?: string; drives?: boolean } = {}) {
  const { subject, drives } = options;
  const id = instance.instance_id;
  const key = installationKey(state, instance);
  const current = () => state.entries.some(({instance: live}) => live && live.instance_id === id
    && installationKey(state, live) === key && live.prefix_path_override === instance.prefix_path_override);
  if (!state.bridge.scanContainerGames || state.containerBusy || state.driveDeleting ||
      !current() || !canScanLibrary(state, instance)) return;

  const known = new Set(instance.registrations?.map(reg => reg.id));
  const loading = {message:'컨테이너 내부 설치된 게임을 스캔하는 중…', cls:'is-loading'} as const;
  state.containerBusy = true;
  if (subject === undefined) {
    state.containerActionFeedback = loading;
    render(root, state);
  }
  const report = (message: string, success: boolean) => {
    if (subject !== undefined) notify(message, success ? 'success' : 'error', {subject});
    else if (state.containerActionFeedback === loading)
      state.containerActionFeedback = {message, cls:success ? 'is-success' : 'is-error'};
  };
  try {
    const res = await state.bridge.scanContainerGames(id, drives);
    if (!current() || (res.instance_id && res.instance_id !== id)) return;
    if (!res.ok) throw new Error('Scan games');
    await refreshStateFromBridge(state);
    if (!current()) return;
    const installed = res.scan?.installed_programs ?? [];
    state.containerGoneGames = { ...state.containerGoneGames, [id]: res.scan?.gone ?? [] };
    state.containerInstalledPrograms = { ...state.containerInstalledPrograms, [id]: installed };
    // The scanner returns all discoveries, including games already on the shelf.
    const registrations = res.registrations ?? [];
    const added = registrations.filter(reg => !known.has(reg.id) && reg.id !== instance.primary_registration_id).length;
    const message = installed.length
      ? `게임 스캔 완료: ${added}개 신규 발견 (총 ${registrations.length}개 타겟) · 설치된 프로그램 ${installed.length}`
      : `게임 스캔 완료: ${added}개 신규 발견 (총 ${registrations.length}개 타겟)`;
    report(message, true);
  } catch (error) {
    if (current()) report(actionFailedMessage('Scan games', error, {showLogPath:false}), false);
  } finally {
    if (state.containerActionFeedback === loading) state.containerActionFeedback = undefined;
    state.containerBusy = false;
    refreshView(root, state);
  }
}
