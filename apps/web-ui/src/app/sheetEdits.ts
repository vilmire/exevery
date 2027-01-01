import type { AppInstance, ExecutableRegistration } from '../bridge/types';
import { targetKey } from '../community/recipeDrafts';
import { trText } from '../i18n';
import type { CommunityFeedback } from '../runtime/communityRecommendation';
import { friendlyErrorMessage } from '../runtime/errorCopy';
import type { SettingsPatch } from './parts';
import { render } from './render';
import type { AppState } from './state';
import { refreshStateFromBridge } from './sync';
import { esc } from './uiKit';
import './sheetEdits.css';

export interface SheetEdit {
  busy?: boolean;
  feedback?: CommunityFeedback;
  undo?: SettingsPatch;
}

// The same registration ID may appear in many environments. Keep the route
// and creation time in the key, but never put these local details in the DOM.
const owners = new WeakMap<Element, string>();

export function sheetEdit(state: AppState, instance: AppInstance, reg: ExecutableRegistration) {
  return state.sheetEdits?.get(targetKey(state, { instance, reg }));
}

// A late response must not recreate another app's unfinished form.
export function redrawSheet(state: AppState, root: HTMLElement, keys: string[]): void {
  const active = root.querySelector('.library-detail .app-detail');
  if (!active || keys.includes(owners.get(active) ?? '')) render(root, state);
}

function messageFor(error: unknown): string {
  const detail = error instanceof Error ? error.message : '';
  if (/The (display setting|list of apps|selected app|Windows environment) (?:was removed|changed)\b|Several apps share this executable name/i.test(detail)) {
    return trText('The app or its settings changed. Refresh before trying again.');
  }
  return friendlyErrorMessage(error);
}

export async function changeSheet(
  state: AppState, root: HTMLElement, instance: AppInstance, reg: ExecutableRegistration,
  write?: (edit: SheetEdit) => Promise<string>,
): Promise<void> {
  const key = targetKey(state, { instance, reg });
  const edits = state.sheetEdits ??= new Map<string, SheetEdit>();
  const edit: SheetEdit = edits.get(key) ?? {};
  if (edit.busy) return;
  edits.set(key, edit);
  edit.busy = true;
  edit.feedback = { cls: 'is-info', message: trText(write ? 'Saving…' : 'Refreshing…') };
  render(root, state);
  let saved: string | undefined;
  try {
    saved = await write?.(edit);
    await refreshStateFromBridge(state);
    edit.feedback = saved ? { cls: 'is-success', message: saved } : undefined;
    if (!write) edits.delete(key);
  } catch (error) {
    edit.feedback = { cls: 'is-error', message: saved ? trText('Saved. Refresh to see the latest settings.') : messageFor(error) };
  } finally {
    edit.busy = false;
    redrawSheet(state, root, [key]);
  }
}

/** Keep the outcome below the sheet header when its controls scroll away. */
export function wireSheetFeedback(
  state: AppState, root: HTMLElement, view: HTMLElement, instance: AppInstance, reg: ExecutableRegistration,
): void {
  owners.set(view, targetKey(state, { instance, reg }));
  const feedback = sheetEdit(state, instance, reg)?.feedback;
  if (!feedback) return;
  const error = feedback.cls === 'is-error';
  const bar = document.createElement('div');
  bar.className = 'sheet-feedback';
  bar.innerHTML = `<span class="action-feedback ${feedback.cls}" role="${error ? 'alert' : 'status'}" data-testid="community-rec-feedback">${esc(feedback.message)}</span>`;
  if (error) {
    const refresh = document.createElement('button');
    refresh.className = 'btn-sm';
    refresh.type = 'button';
    refresh.dataset.testid = 'game-settings-refresh';
    refresh.textContent = trText('Refresh');
    refresh.onclick = () => void changeSheet(state, root, instance, reg);
    bar.append(refresh);
  }
  view.insertBefore(bar, view.querySelector('.app-detail-body'));
}
