// Popups sit outside the page tree and can be opened without a mouse event.
export function takePopupFocus(owner: 'notice' | 'windows' | 'context' | 'tasks' | HTMLDetailsElement) {
  document.querySelectorAll<HTMLDetailsElement>('details.quick-menu[open]').forEach(menu => {
    if (menu !== owner) menu.open = false;
  });
  document.dispatchEvent(new CustomEvent('exevery-popup', { detail: owner }));
}

export function onOtherPopup(owner: 'notice' | 'windows' | 'context' | 'tasks', close: () => void) {
  if (typeof document === 'undefined') return;
  document.addEventListener('exevery-popup', event => {
    if ((event as CustomEvent).detail !== owner) close();
  });
}
