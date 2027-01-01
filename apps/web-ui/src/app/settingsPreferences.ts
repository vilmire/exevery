import { trText } from '../i18n';
import { readRecentBanner, setRecentBanner } from './libraryPresentation';
import { toastEnabled, setToastEnabled } from './notifications';
import { taskbarVisible, setTaskbarVisible } from './taskbarPreferences';
import { esc } from './uiKit';

const APPEARANCE = 'exevery.appearance';

function savedAppearance(): string | null {
  try { return globalThis.localStorage?.getItem(APPEARANCE) ?? null; }
  catch { return null; }
}

export function applyAppearance(choice = savedAppearance()): void {
  const html = document.documentElement;
  if (choice === 'light' || choice === 'dark') html.dataset.theme = choice;
  else html.removeAttribute('data-theme');

  // The install and permission panels may run outside this web view.
  const bridge = globalThis as typeof globalThis & {
    webkit?: { messageHandlers?: { exeveryAppearance?: { postMessage(value: string): void } } };
  };
  bridge.webkit?.messageHandlers?.exeveryAppearance?.postMessage(html.dataset.theme ?? 'system');
}

function switchRow(name: string, label: string, checked: boolean, update: (value: boolean) => void): HTMLElement {
  const row = document.createElement('label');
  row.className = 'preference-row';
  row.innerHTML = `<span>${esc(trText(label))}</span>
    <input type="checkbox" role="switch" data-testid="${name}"${checked ? ' checked' : ''}>`;
  const toggle = row.querySelector('input')!;
  toggle.addEventListener('change', () => update(toggle.checked));
  return row;
}

export function appearanceSection(): HTMLElement {
  const section = document.createElement('section');
  section.className = 'system-section preferences-section';
  const choice = document.documentElement.dataset.theme;
  section.innerHTML = `
    <label class="preference-row">
      <span>${esc(trText('Appearance'))}</span>
      <select class="detail-inline-select" data-testid="appearance-select">
        <option value="system">${esc(trText('Auto (System)'))}</option>
        <option value="light"${choice === 'light' ? ' selected' : ''}>${esc(trText('Light'))}</option>
        <option value="dark"${choice === 'dark' ? ' selected' : ''}>${esc(trText('Dark'))}</option>
      </select>
    </label>`;
  const select = section.querySelector('select')!;
  select.addEventListener('change', () => {
    applyAppearance(select.value);
    try {
      if (select.value === 'system') globalThis.localStorage?.removeItem(APPEARANCE);
      else globalThis.localStorage?.setItem(APPEARANCE, select.value);
    } catch { /* The choice still applies to this window. */ }
  });
  section.append(switchRow('recent-banner-toggle', 'Recent app banner', readRecentBanner(), setRecentBanner));
  return section;
}

export function taskbarSection(redraw: () => void): HTMLElement {
  const section = document.createElement('section');
  section.className = 'system-section preferences-section';
  for (const item of ['tray', 'usage'] as const) {
    const label = item === 'tray' ? 'Show Windows tray icons' : 'Show resource usage';
    section.append(switchRow(`taskbar-${item}-toggle`, label, taskbarVisible(item), (value) => {
      setTaskbarVisible(item, value);
      redraw();
    }));
  }
  section.append(switchRow('toast-toggle', 'Show notifications briefly', toastEnabled(), setToastEnabled));
  return section;
}
