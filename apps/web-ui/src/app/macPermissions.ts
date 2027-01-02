import { trText } from '../i18n';
import { helpLink } from './helpLink';
import type { AppPart } from './parts';
import { esc } from './uiKit';

type Permission = string;
type PermissionState = Record<string, boolean>;
type PermissionRow = [id: Permission, title: string, note: string];
interface AdditionalPermissions {
  rows: PermissionRow[];
  category: string;
  label: string;
  aliases: string[];
  iconPath: string;
  help: string;
  cardTitle: string;
  hint: string;
  networkNote: string;
}

// Only the user can check Local Network in System Settings.
function handled(state: PermissionState, id: Permission): boolean {
  return id === 'localNetwork' ? state.localNetworkRequested : state[id];
}
type Handler = { postMessage(message: { action: 'get' | 'ask'; permission?: Permission }): Promise<PermissionState> };

const LATER = 'exevery.ui.permissions-later';

export function macPermissions(options?: AdditionalPermissions): AppPart {
  const rows: PermissionRow[] = [
    ...(options?.rows ?? []),
    ['localNetwork', 'Local Network', options?.networkNote ?? 'Local Network lets games find nearby devices for LAN play.'],
  ];

  function shell(): Handler | undefined {
    return (globalThis as { webkit?: { messageHandlers?: { exeveryPermissions?: Handler } } }).webkit?.messageHandlers?.exeveryPermissions;
  }
  let known: PermissionState | undefined;
  /** The sections on screen: an answer, or a return from System Settings, paints them again. */
  type Place = boolean | 'guide';
  let shown: { section: HTMLElement; card: Place }[] = [];
  /** The start guide's: its steps follow the answer. */
  let changed: (() => void) | undefined;
  let listening = false;
  let requesting = false;
  let batch: { remaining: Permission[]; waiting?: Permission } | undefined;
  let read = 0;
  let networkUnavailable = false;

  function updateButtons(): void {
    for (const { section } of shown) {
      if (!section.isConnected) continue;
      for (const button of section.querySelectorAll<HTMLButtonElement>('[data-allow],[data-request-all]')) {
        button.disabled = requesting;
        if (button.hasAttribute('data-request-all')) {
          button.textContent = trText(batch?.waiting ? 'Continue' : 'Request all');
        }
      }
    }
  }

  // System Settings can outlive the bridge reply. Wait for the current grant or an
  // explicit Continue before opening another pane. Never resume after leaving setup.
  function advance(): void {
    if (!batch || requesting || !known) return;
    if (!shown.some(({ section, card }) => card === 'guide' && section.isConnected && !section.hidden)) {
      batch = undefined;
      return;
    }
    const state = known;
    batch.remaining = batch.remaining.filter(id => !handled(state, id));
    if (!batch.remaining.length) {
      batch = undefined;
      return;
    }
    if (!document.hasFocus() || (batch.waiting && !handled(state, batch.waiting))) return;
    batch.waiting = batch.remaining.shift()!;
    void ask('ask', batch.waiting);
  }

  async function ask(action: 'get' | 'ask', permission?: Permission): Promise<void> {
    if (action === 'ask') {
      if (requesting) return;
      requesting = true;
      updateButtons();
    }
    const ticket = ++read;
    const before = known;
    try {
      const reply = await shell()?.postMessage(permission ? { action, permission } : { action });
      if (action === 'get' && (ticket !== read || before !== known)) return;
      if (reply && before === known && (!before || rows.some(([id]) => handled(before, id) !== handled(reply, id)))) known = reply;
      if (permission === 'localNetwork') networkUnavailable = !reply?.localNetworkRequested;
    } catch {
      if (action === 'ask') batch = undefined;
    } finally {
      if (action === 'ask') requesting = false;
    }
    shown = shown.filter(({ section }) => section.isConnected);
    if (!known) {
      for (const { section, card } of shown) {
        if (card === false) permissionStatus(section, 'Status refresh failed. Try again or open diagnostics.');
      }
      updateButtons();
      return;
    }
    if (known !== before || permission === 'localNetwork') {
      shown.forEach(({ section, card }) => paint(section, card));
      if (known !== before) changed?.();
    }
    advance();
    updateButtons();
  }

  function postponed(): boolean {
    try { return localStorage.getItem(LATER) !== null; } catch { return true; }
  }

  function postponePermissions(): void {
    batch = undefined;
    try { localStorage.setItem(LATER, '1'); } catch { /* private window */ }
  }

  /** For the start guide: `none` without the shell. Put off counts as done. */
  function permissionProgress(): 'none' | 'unknown' | 'todo' | 'done' {
    if (!shell()) return 'none';
    const state = known;
    if (!state) return 'unknown';
    return postponed() || rows.every(([id]) => handled(state, id)) ? 'done' : 'todo';
  }

  /** Tells the start guide when an answer changes something. */
  function watchPermissions(onChange: () => void): void {
    changed = onChange;
    if (!shell()) return;
    listen();
    if (!known) void ask('get');
  }

  function listen(): void {
    if (listening) return;
    listening = true;
    window.addEventListener('focus', () => { if (shown.some(({ section: s }) => s.isConnected)) void ask('get'); });
  }

  function permissionHeading(): string {
    return `<div class="system-section-head"><h2 class="system-section-title settings-group-title"><span>${esc(trText(options?.label ?? 'Local Network'))}</span>${options ? helpLink(options.help) : ''}</h2></div>`;
  }

  function permissionStatus(section: HTMLElement, message: string) {
    section.innerHTML = permissionHeading() + `<p role="status">${esc(trText(message))}</p>`;
  }

  function paint(section: HTMLElement, card: Place): void {
    const state = known;
    if (card === false && !state) {
      section.hidden = false;
      permissionStatus(section, 'Loading…');
      return;
    }
    section.hidden = !state || (card === true && (postponed() || rows.every(([id]) => handled(state, id))));
    if (section.hidden || !state) return;
    const missing = rows.filter(([id]) => !handled(state, id));
    const all = card === 'guide' && missing.length > 1;
    const first = card === 'guide' && !all ? missing[0]?.[0] : undefined;
    const lines = rows.map(([id, title, note]) => {
      const network = id === 'localNetwork';
      const granted = !network && state[id];
      const label = trText(network && state.localNetworkRequested ? 'Check in Settings' : 'Set up');
      const info = network && networkUnavailable ? 'Connect to Wi-Fi or Ethernet and try again.' : note;
      return `<div class="storage-line web-link-line" data-permission="${id}">
        <div class="storage-line-label"><span>${esc(trText(title))}</span><span class="storage-line-note">${esc(trText(info))}</span></div>
        <div class="storage-line-value">
          ${network && state.localNetworkRequested ? `<span class="web-link-status">${esc(trText('Requested'))}</span>` : ''}
          ${granted ? `<span class="web-link-status">${esc(trText('Allowed'))}</span>`
            : `<button type="button" class="btn-sm${id === first ? ' btn-primary' : ''}" data-allow="${id}" aria-label="${esc(`${label} – ${trText(title)}`)}">${esc(label)}</button>`}
        </div>
      </div>`;
    }).join('');
    const later = `<button type="button" class="btn-sm" data-later>${esc(trText('Not now'))}</button>`;
    const help = `<p class="danger-zone-help">${esc(trText(options?.hint ?? 'You can skip this step if you don’t play on a local network.'))}</p>`;
    if (card === 'guide') {
      const request = all ? `<button type="button" class="btn-sm btn-primary" data-request-all>${esc(trText('Request all'))}</button>` : '';
      section.innerHTML = `${help}<div class="start-guide-actions">${request}${later}</div>
        <div class="storage-split">${lines}</div>`;
      return;
    }
    section.innerHTML = `
      ${card ? `<div class="system-section-head"><h2 class="system-section-title">${esc(trText(options?.cardTitle ?? 'Local Network'))}</h2>${later}</div>` : permissionHeading()}
      ${help}
      <div class="storage-split">${lines}</div>`;
  }

  function permissionSection(card: Place = false): HTMLElement {
    const section = document.createElement('section');
    section.className = card === 'guide' ? 'permission-step' : card ? 'permission-card' : 'system-section';
    section.dataset.testid = card === 'guide' ? 'permission-step' : card ? 'permission-card' : 'permission-settings';
    section.hidden = true;
    if (!shell()) return section;
    section.addEventListener('click', (event) => {
      const button = (event.target as HTMLElement).closest<HTMLButtonElement>('[data-allow],[data-later],[data-request-all]');
      if (!button) return;
      if (button.hasAttribute('data-request-all') && !requesting) {
        batch ??= { remaining: rows.map(([id]) => id) };
        batch.waiting = undefined;
        advance();
        updateButtons();
      } else if (button.dataset.allow && !requesting) {
        batch = undefined;
        void ask('ask', button.dataset.allow as Permission);
      } else if (button.hasAttribute('data-later')) {
        postponePermissions();
        section.hidden = true;
        changed?.();
      }
    });
    listen();
    shown.push({ section, card });
    paint(section, card);
    queueMicrotask(() => void ask('get'));
    return section;
  }

  return {
    settingsLinks: () => shell() && options ? [{
      category: options.category, label: options.label, aliases: [...options.aliases, 'Local Network'],
    }] : [],
    settings: () => shell() ? [{
      category: options?.category ?? 'general', label: options?.label, iconPath: options?.iconPath,
      sections: [permissionSection()],
    }] : [],
    setup: {
      id: 'permissions', title: 'Set up Mac permissions (optional)',
      progress: permissionProgress, watch: watchPermissions, postpone: postponePermissions,
      guide: () => permissionSection('guide'), card: () => permissionSection(true),
    },
  };
}
