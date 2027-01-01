import type { AppInstance } from '../bridge/types';
import { trText } from '../i18n';
import type { AppState } from './state';
import { refreshStateFromBridge } from './sync';
import { actionFailedMessage, esc } from './uiKit';
import { appearanceTarget } from './appearanceTarget';
import { notify } from './notifications';

export function renderNameEditor(
  state: AppState, instance: AppInstance, name: string, root: HTMLElement, renderPage: () => void,
  target: 'app' | 'environment', registrationId?: string,
): HTMLElement {
  const editor = document.createElement('div');
  const { key, guard } = appearanceTarget(state, instance, registrationId, target === 'environment');
  const edits = state.nameEdits ??= new Map();
  editor.className = 'inline-name-editor';
  editor.dataset.testid = `${target}-name-editor`;
  const slot = JSON.stringify([target, instance.instance_id, registrationId]);
  editor.dataset.nameEditor = slot;
  const title = trText(target === 'environment' ? '환경 이름 변경' : '앱 이름과 아이콘 편집');
  const label = trText(target === 'environment' ? 'Windows 환경 이름' : '앱 이름');
  const save = state.bridge.setAppAppearance;
  const draft = edits.get(key);
  const currentEditor = (): HTMLElement | undefined => Array.from(root.querySelectorAll<HTMLElement>('[data-name-editor]'))
    .find((element) => element.dataset.nameEditor === slot && !!guard());
  if (!save || !draft) {
    editor.innerHTML = `<div class="app-detail-name">${esc(name)}</div>${save ? `
      <button type="button" class="icon-btn inline-name-edit-button" data-name-edit aria-label="${esc(title)}" title="${esc(title)}">
        <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m15 5 4 4M4 20l4.5-1 11-11a2.8 2.8 0 0 0-4-4l-11 11L4 20Z"/></svg>
      </button>` : ''}`;
    editor.querySelector('[data-name-edit]')?.addEventListener('click', () => {
      if (!editor.isConnected || !guard()) return;
      edits.set(key, { value: name });
      renderPage();
      const input = currentEditor()?.querySelector<HTMLInputElement>('input');
      input?.focus();
      input?.select();
    });
    return editor;
  }

  const disabled = draft.saving ? ' disabled' : '';
  editor.innerHTML = `<form class="inline-name-form">
    <input class="installer-path-input" aria-label="${esc(label)}" name="display-name" required maxlength="80" value="${esc(draft.value)}"${disabled}>
    <button type="submit" class="btn-sm btn-primary"${disabled}>${esc(trText('저장'))}</button>
    <button type="button" class="btn-sm" data-name-cancel${disabled}>${esc(trText(target === 'app' ? 'Cancel rename' : 'Cancel'))}</button>
    ${target === 'app' ? `<div class="inline-icon-actions">
      <button type="button" class="btn-sm" data-icon-action="choose"${disabled}>${esc(trText('아이콘 선택…'))}</button>
      <button type="button" class="btn-text" data-icon-action="reset"${disabled}>${esc(trText('기본 아이콘 사용'))}</button>
    </div>
    <small class="inline-save-note">${esc(trText('Icon and background changes are saved immediately.'))}</small>` : ''}
    ${draft.error ? `<div class="action-feedback is-error" role="alert">${esc(draft.error)}</div>` : ''}
  </form>`;
  const form = editor.querySelector('form')!;
  const input = form.querySelector('input')!;
  const finish = (): void => {
    if (edits.get(key) === draft) edits.delete(key);
    renderPage();
    currentEditor()?.querySelector<HTMLButtonElement>('[data-name-edit]')?.focus();
  };
  input.addEventListener('input', () => { draft.value = input.value; });
  form.querySelector('[data-name-cancel]')?.addEventListener('click', finish);
  form.addEventListener('keydown', (event) => {
    if (event.key !== 'Escape' || draft.saving) return;
    event.preventDefault();
    event.stopPropagation();
    finish();
  });
  form.querySelectorAll<HTMLButtonElement>('[data-icon-action]').forEach((button) => {
    button.addEventListener('click', async () => {
      const expected = guard();
      if (!expected || draft.saving || !form.isConnected || edits.get(key) !== draft) return;
      const iconAction = button.dataset.iconAction === 'choose' ? 'choose' : 'reset';
      draft.saving = true;
      draft.error = undefined;
      renderPage();
      try {
        const result = await save({ ...expected, instance_id: instance.instance_id, registration_id: registrationId, icon_action: iconAction });
        if (!result.cancelled && !result.ok) throw new Error();
        if (!result.cancelled && guard()) {
          await refreshStateFromBridge(state);
          if (guard()) notify(trText('App icon saved.'), 'success');
        }
      } catch (error) {
        draft.error = actionFailedMessage(iconAction === 'choose' ? '아이콘 선택…' : '기본 아이콘 사용', error);
      } finally {
        draft.saving = false;
        renderPage();
        currentEditor()?.querySelector<HTMLButtonElement>(`[data-icon-action="${iconAction}"]`)?.focus();
      }
    });
  });
  form.addEventListener('submit', async (event) => {
    event.preventDefault();
    const value = draft.value.trim();
    const expected = guard();
    if (!value || !expected || draft.saving || !form.isConnected || edits.get(key) !== draft) return;
    if (value === name) { finish(); return; }
    draft.saving = true;
    draft.error = undefined;
    renderPage();
    try {
      const result = await save({ ...expected, instance_id: instance.instance_id, registration_id: registrationId,
        ...(target === 'environment' ? { environment_name: value } : { name: value }),
      });
      if (!result.ok || result.cancelled) throw new Error();
      await refreshStateFromBridge(state);
      finish();
    } catch (error) {
      draft.saving = false;
      draft.error = actionFailedMessage(title, error);
      renderPage();
      currentEditor()?.querySelector<HTMLInputElement>('input')?.focus();
    }
  });
  return editor;
}
