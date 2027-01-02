import type { AppInstance } from '../bridge/types';
import type { AppState } from './state';
import { environmentInUse } from './appModel';
import { panelTarget } from './panelTarget';
import { makeBtn } from './uiKit';
import { notify } from './notifications';
import { trText } from '../i18n';

export function registeredPrograms(instance?: AppInstance): string {
  const names = instance?.registrations?.map(row => row.label).filter(Boolean) ?? [];
  return names.slice(0, 4).join(', ') + (names.length > 4 ? '…' : '');
}

export function confirmDotnet(source: HTMLButtonElement, instance: AppInstance, title: string, valid: () => boolean) {
  const count = instance.registrations?.length;
  const scope = [trText('Applies to all apps in this Windows environment.'), count ? `${trText('App tiles')} (${count})` : '', registeredPrograms(instance)].filter(Boolean).join(' ');
  return confirmOperation(source, title, trText('Microsoft .NET Framework 넣기'), scope, valid, false);
}

// A menu disappears on selection. Its button on the tile stays mounted for focus
// and refresh checks, but the confirmation must avoid the original click.
export type ReviewSource = HTMLButtonElement | {button: HTMLButtonElement; rect: DOMRect};

/** A separate decision belongs to the visible view and installation that requested it. */
export function reviewOperation(
  state: AppState, source: ReviewSource, id: string, action: string, warning: string, scope?: string,
  extraValid: () => boolean = () => true,
): Promise<boolean> {
  const entry = () => state.entries.find(item => item.instance?.instance_id === id);
  const instance = entry()?.instance;
  const matches = instance ? panelTarget(state, instance) : () => !entry();
  const page = state.activePage;
  const path = instance?.prefix_path_override;
  const name = instance?.environment_name || instance?.display_name || id;
  const valid = () => {
    const current = entry();
    return state.activePage === page && matches() && extraValid()
      && (current?.instance?.environment_name || current?.instance?.display_name || id) === name
      && current?.instance?.prefix_path_override === path && !state.driveDeleting
      && (!current || !environmentInUse(state, current));
  };
  const title = [action, name, scope].filter(Boolean).join(' · ');
  return confirmOperation(source, title, action, warning, valid);
}

// Replacing the source would cancel even a still-current decision. Keep the
// source mounted while the bridge continues to update and validate the target.
type Review = { source: HTMLElement; check: () => boolean; repaint?: () => void };
const reviews = new WeakMap<Document, Review>();

export function deferDuringReview(root: HTMLElement, repaint: () => void): boolean {
  const review = reviews.get(document);
  if (!review || !root.contains(review.source) || !review.check()) return false;
  review.repaint = repaint;
  return true;
}

/** The trigger can never double as approval. Only the separate dialog may authorize the action. */
export function confirmOperation(
  origin: ReviewSource, heading: string, action: string, warning: string, current: () => boolean = () => true,
  destructive = true, required?: { box: HTMLElement; input: HTMLInputElement },
): Promise<boolean> {
  const source = origin instanceof HTMLButtonElement ? origin : origin.button;
  const valid = () => source.isConnected && !source.disabled && current();
  if (!valid() || document.querySelector('.operation-review[open]')) return Promise.resolve(false);

  const dialog = document.createElement('dialog');
  dialog.className = 'operation-review';
  dialog.dataset.testid = 'operation-review';
  dialog.setAttribute('aria-labelledby', 'operation-target');
  dialog.setAttribute('aria-describedby', 'operation-scope');
  const title = document.createElement('h2');
  title.id = 'operation-target';
  title.textContent = heading;
  const text = document.createElement('p');
  text.id = 'operation-scope';
  text.textContent = warning;
  const buttons = document.createElement('footer');
  const cancel = makeBtn(trText('Cancel'), 'btn-sm');
  cancel.type = 'button';
  cancel.autofocus = true;
  cancel.dataset.testid = 'operation-cancel';
  const accept = makeBtn(action, destructive ? 'btn-sm btn-destructive' : 'btn-primary');
  accept.type = 'button';
  accept.dataset.testid = 'operation-confirm';
  buttons.append(cancel, accept);
  dialog.append(title, text, buttons);
  if (required) {
    buttons.before(required.box);
    accept.disabled = true;
    required.input.onchange = () => { accept.disabled = !required.input.checked; };
  }

  return new Promise(resolve => {
    const opened = Date.now();
    const finish = (yes: boolean) => {
      if (reviews.get(document) !== review) return;
      reviews.delete(document);
      observer.disconnect();
      dialog.close();
      dialog.remove();
      if (!yes && source.isConnected) source.focus({ preventScroll: true });
      resolve(yes);
      // The caller rechecks the original button after awaiting the decision.
      if (review.repaint) setTimeout(() => {
        if (source.isConnected) review.repaint?.();
      }, 0);
    };
    const check = () => {
      if (valid()) return true;
      finish(false);
      notify('The app or its settings changed. Refresh before trying again.', 'warning');
      return false;
    };
    const review: Review = { source, check };
    reviews.set(document, review);
    const observer = new MutationObserver(check);
    cancel.onclick = () => finish(false);
    dialog.onclose = () => { if (dialog.isConnected) finish(false); };
    dialog.oncancel = e => { e.preventDefault(); finish(false); };
    dialog.addEventListener('keydown', e => {
      // WebKit may skip buttons with Tab when Full Keyboard Access is off.
      if (e.key === 'Tab' && !e.defaultPrevented) {
        e.preventDefault();
        const controls = required ? [required.input, cancel, accept].filter(node => !node.disabled) : [cancel, accept];
        const index = controls.findIndex(node => node === document.activeElement);
        controls[(index + (e.shiftKey ? -1 : 1) + controls.length) % controls.length].focus();
      } else if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        finish(false);
      } else if (e.repeat && (e.key === 'Enter' || e.key === ' ')) {
        e.preventDefault();
        e.stopPropagation();
      }
    }, true);
    accept.onclick = e => {
      if (e.detail > 1 || !dialog.open || (required && !required.input.checked)) return;
      // On narrow screens even the alternate layout can overlap the trigger.
      if (e.detail && Date.now() - opened < 500 && e.clientX >= trigger.left && e.clientX <= trigger.right
        && e.clientY >= trigger.top && e.clientY <= trigger.bottom) return;
      if (check()) finish(true);
    };
    document.body.append(dialog);
    const trigger = origin instanceof HTMLButtonElement ? origin.getBoundingClientRect() : origin.rect;
    dialog.showModal();
    // A second click can have detail=1 if a different control appears under the pointer.
    const confirm = accept.getBoundingClientRect();
    if (trigger.right >= confirm.left && trigger.left <= confirm.right
      && trigger.bottom >= confirm.top && trigger.top <= confirm.bottom) {
      buttons.style.justifyContent = 'flex-start';
      accept.style.order = '-1';
      const shifted = accept.getBoundingClientRect();
      if (shifted.left <= trigger.right && shifted.right >= trigger.left) {
        const box = dialog.getBoundingClientRect();
        const up = trigger.top - shifted.bottom - 8;
        const down = trigger.bottom - shifted.top + 8;
        if (box.top + up >= 8) dialog.style.transform = `translateY(${up}px)`;
        else if (box.bottom + down <= window.innerHeight - 8) dialog.style.transform = `translateY(${down}px)`;
      }
    }
    cancel.focus({ preventScroll: true });
    observer.observe(document.body, { childList: true, subtree: true });
  });
}
