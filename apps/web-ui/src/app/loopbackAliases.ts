import { trText } from '../i18n';
import type { AppState } from './state';
import { actionFailedMessage } from './uiKit';

export function renderLoopbackAliases(state: AppState, instanceId: string): HTMLDetailsElement | undefined {
  const { bridge } = state;
  if (!bridge.getLoopbackAliases || !bridge.applyLoopbackAlias) return undefined;
  // Session polling redraws the environment without dismissing the address
  // form or replacing controls awaiting the native approval result.
  state.loopbackAliasEditors ??= new Map();
  const existing = state.loopbackAliasEditors.get(instanceId);
  if (existing) return existing;
  const { getLoopbackAliases, applyLoopbackAlias, saveLoopbackAlias } = bridge;
  const editor = document.createElement('details');
  editor.className = 'advanced-disclosure';
  editor.dataset.testid = 'loopback-aliases';
  const heading = document.createElement('summary');
  heading.textContent = trText('로컬 네트워크 호환성');
  const body = document.createElement('div');
  body.className = 'advanced-disclosure-body loopback-aliases-body';
  const list = document.createElement('div');
  const status = document.createElement('p');
  status.className = 'detail-hint';
  status.setAttribute('role', 'status');
  body.append(list, status);
  editor.append(heading, body);
  let busy = false;
  let previousAddress: string | undefined;
  const form = document.createElement('form');
  form.className = 'appearance-form';
  form.hidden = true;
  const label = document.createElement('label');
  label.textContent = trText('로컬 IPv4 주소');
  const input = document.createElement('input');
  input.type = 'text';
  input.inputMode = 'decimal';
  input.dataset.testid = 'loopback-address-input';
  input.maxLength = 15;
  input.required = true;
  label.append(input);
  const save = document.createElement('button');
  save.type = 'submit';
  save.className = 'btn-sm';
  save.textContent = trText('저장');
  const cancel = document.createElement('button');
  cancel.type = 'button';
  cancel.className = 'btn-text';
  cancel.textContent = trText('취소');
  cancel.addEventListener('click', () => { form.hidden = true; });
  form.append(label, save, cancel);

  function edit(address?: string): void {
    if (busy) return;
    previousAddress = address;
    input.value = address ?? '';
    form.hidden = false;
    input.focus();
  }

  if (saveLoopbackAlias) {
    const add = document.createElement('button');
    add.type = 'button';
    add.className = 'btn-sm';
    add.textContent = trText('주소 직접 추가');
    add.addEventListener('click', () => edit());
    body.insertBefore(add, status);
    body.insertBefore(form, status);
    form.addEventListener('submit', async (event) => {
      event.preventDefault();
      if (busy) return;
      busy = true;
      save.disabled = true;
      status.textContent = '';
      try {
        await saveLoopbackAlias(instanceId, input.value.trim(), previousAddress);
        form.hidden = true;
        await fill();
        status.textContent = trText('주소를 저장했습니다.');
      } catch (error) {
        status.textContent = actionFailedMessage(trText('로컬 IPv4 주소'), error);
      } finally {
        busy = false;
        save.disabled = false;
      }
    });
  }

  async function fill(): Promise<void> {
    const { addresses } = await getLoopbackAliases(instanceId);
    const rows = addresses.map(({ address, active, saved }) => {
      const row = document.createElement('div');
      row.className = 'info-row';
      const name = document.createElement('span');
      name.className = 'info-key';
      name.textContent = address;
      const value = document.createElement('span');
      value.className = 'info-val';
      if (active) {
        const activeLabel = document.createElement('span');
        activeLabel.textContent = trText('활성');
        value.append(activeLabel);
      } else {
        const apply = document.createElement('button');
        apply.type = 'button';
        apply.className = 'btn-sm';
        apply.textContent = trText('로컬 주소 추가');
        apply.setAttribute('aria-label', `${apply.textContent} ${address}`);
        apply.addEventListener('click', async () => {
          if (busy) return;
          busy = true;
          apply.disabled = true;
          status.textContent = trText('macOS 관리자 인증을 기다리는 중…');
          try {
            const result = await applyLoopbackAlias(instanceId, address);
            if (!result.cancelled) await fill();
            status.textContent = result.cancelled
              ? trText('로컬 주소 추가를 취소했습니다.')
              : trText('주소를 추가했습니다. 이 환경의 앱을 다시 실행하세요.');
          } catch (error) {
            status.textContent = actionFailedMessage(trText('로컬 주소 추가'), error);
          } finally {
            busy = false;
            apply.disabled = false;
          }
        });
        value.append(apply);
      }
      if (saved && saveLoopbackAlias) {
        const editButton = document.createElement('button');
        editButton.type = 'button';
        editButton.className = 'btn-text';
        editButton.textContent = trText('주소 편집');
        editButton.setAttribute('aria-label', `${editButton.textContent} ${address}`);
        editButton.addEventListener('click', () => edit(address));
        value.append(editButton);
      }
      row.append(name, value);
      return row;
    });
    list.replaceChildren(...rows);
    if (addresses.length === 0) {
      const note = document.createElement('p');
      note.className = 'detail-hint';
      note.textContent = trText('이 환경에서 추가로 요청한 로컬 주소가 없습니다.');
      list.append(note);
    } else if (addresses.some(({ active }) => !active)) {
      const note = document.createElement('p');
      note.className = 'detail-hint';
      note.textContent = trText('이 주소는 이 Mac 안에서만 사용되며 재부팅하면 해제됩니다.');
      list.append(note);
    }
  }

  editor.addEventListener('toggle', () => {
    if (!editor.open || busy) return;
    status.textContent = '';
    void fill().catch((error) => {
      status.textContent = actionFailedMessage(trText('로컬 네트워크 호환성'), error);
    });
  });
  state.loopbackAliasEditors.set(instanceId, editor);
  return editor;
}
