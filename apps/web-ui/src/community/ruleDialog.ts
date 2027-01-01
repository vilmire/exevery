import { actionGlyph } from '../app/iconsHtml';
import { trText } from '../i18n';

let sequence = 0;

/** Keep the same controls when the author closes the helper to read the source. */
export function ruleDialog(host: HTMLElement, source: HTMLTextAreaElement, title: string) {
  const dialog = document.createElement('dialog');
  dialog.id = 'recipe-helper-' + (++sequence);
  dialog.className = 'recipe-helper';
  const heading = document.createElement('strong');
  heading.id = dialog.id + '-title';
  heading.textContent = title;
  dialog.setAttribute('aria-labelledby', heading.id);
  const header = document.createElement('header');
  const dismiss = document.createElement('button');
  dismiss.type = 'button';
  dismiss.className = 'action-icon panel-close';
  dismiss.innerHTML = actionGlyph('close', trText('닫기'));
  dismiss.setAttribute('aria-label', trText('닫기'));
  header.append(heading, dismiss);
  const content = document.createElement('div');
  content.className = 'recipe-helper-content';
  dialog.append(header, content);
  host.append(dialog);
  const add = document.createElement('button');
  add.type = 'button';
  add.className = 'btn-sm';
  add.dataset.luauAdd = '';
  add.textContent = '+ ' + trText('추가');
  add.setAttribute('aria-haspopup', 'dialog');
  add.setAttribute('aria-controls', dialog.id);
  function close() {
    if (!dialog.open) return;
    dialog.close();
    source.focus();
  }
  dismiss.onclick = close;
  dialog.oncancel = event => {
    event.preventDefault();
    close();
  };
  add.onclick = () => dialog.showModal();
  return { dialog, content, add, close };
}
