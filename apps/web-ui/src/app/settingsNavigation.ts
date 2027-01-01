import { t, trText } from '../i18n';
import { environmentName, supportsSnapshots } from './appModel';
import { appParts, settingsPanel } from './parts';
import { panelTarget } from './panelTarget';
import { environmentSettingsTitles, inputProgram, inputSettingsKinds, openEnvironmentSettings, openMetalFxSettings } from './environmentSettings';
import { render } from './render';
import { shelfItems, type ShelfItem } from './shelfItems';
import type { AppState } from './state';
import { SEARCH_ICON, showDestinations, type Destination } from './quickSearch';
import { esc } from './uiKit';

// Keep the individual pages addressable from search and help.
const categorySets = (extra: string[][]): string[][] => [
  ['general', 'taskbar', 'support'], ['shortcuts', 'controllers'], ...extra,
  ['storage', 'bundles', 'drives'], ['launchers'], ['assistant'], ['privacy'], ['license'],
];

type Category = { id: string; label: string; iconPath?: string };

export function settingsMenu(groups: Category[], current: string, select: (id: string) => void) {
  const nav = document.createElement('nav');
  nav.className = 'settings-categories';
  nav.dataset.testid = 'settings-categories';
  nav.setAttribute('aria-label', t().nav.system);
  const picker = document.createElement('select');
  picker.className = 'settings-picker';
  picker.dataset.testid = 'settings-picker';
  picker.setAttribute('aria-label', t().nav.system);
  picker.addEventListener('change', () => select(picker.value));
  const tabs = document.createElement('div');
  tabs.className = 'settings-subpages';
  const extra = appParts().flatMap(part => part.settingsGroup ?? []);
  const categories = categorySets(extra.map(group => group.pages));
  const sets = [...categories, ...groups.filter(g => !categories.some(ids => ids.includes(g.id))).map(g => [g.id])];
  const subtitles: Record<string, string> = {
    storage: 'Usage and cleanup', bundles: 'Windows 환경 저장 위치',
  };
  const pageName = (page: Category) => trText(subtitles[page.id] ?? page.label);
  const titles: Record<string, string> = {
    shortcuts: 'Input', storage: 'Storage & drives',
    ...Object.fromEntries(extra.map(group => [group.pages[0], group.title])),
  };
  for (const ids of sets) {
    const pages = ids.flatMap(id => groups.filter(g => g.id === id));
    if (!pages.length) continue;
    const first = pages[0];
    const combined = pages.length > 1;
    const name = trText(combined && titles[first.id] ? titles[first.id] : first.label);
    const active = pages.some(g => g.id === current);
    const button = (page: Category, sidebar: boolean) => {
      const item = document.createElement('button');
      item.type = 'button';
      item.className = 'settings-category';
      item.innerHTML = settingsIcon(page.id, page.iconPath) + '<span></span>';
      item.querySelector('span')!.textContent = sidebar ? name : pageName(page);
      item.classList.toggle('is-active', sidebar ? active : page.id === current);
      if (page.id === current) item.setAttribute('aria-current', 'page');
      if (sidebar || page !== first) {
        item.dataset.settingsCategory = page.id;
        item.dataset.testid = 'settings-category-' + page.id;
      } else {
        item.dataset.testid = 'settings-overview-' + page.id;
      }
      item.addEventListener('click', () => select(page.id));
      return item;
    };
    const main = button(first, true);
    if (combined) {
      main.title = pages.map(pageName).join(' · ');
      if (active && first.id !== current) main.setAttribute('aria-current', 'location');
    }
    nav.append(main);
    const section = combined ? document.createElement('optgroup') : undefined;
    if (section) {
      section.label = name;
      picker.append(section);
    }
    const row = document.createElement('div');
    row.hidden = !active;
    for (const page of pages) {
      const option = document.createElement('option');
      option.textContent = pageName(page);
      option.value = page.id;
      option.selected = page.id === current;
      (section ?? picker).append(option);
      if (combined) row.append(button(page, false));
    }
    if (combined) tabs.append(row);
  }
  return { nav, tabs, picker };
}

const paths: Record<string, string> = {
  general: 'M3 6h5m4 0h9M3 12h10m4 0h4M3 18h4m4 0h10 M12 6a2 2 0 1 0-4 0 2 2 0 1 0 4 0M17 12a2 2 0 1 0-4 0 2 2 0 1 0 4 0M11 18a2 2 0 1 0-4 0 2 2 0 1 0 4 0',
  support: 'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M9.5 9a2.5 2.5 0 1 1 4 2c-1 .7-1.5 1-1.5 2.5M12 17h.01',
  taskbar: 'M3 5h18v14H3zM3 14h18M6 16.5h1m3 0h1m6 0h1',
  controllers: 'M7 6h10q3 0 4 5l1 6q-1 4-5 0l-2-2H9l-2 2q-4 4-5 0l1-6q1-5 4-5M6 11h4m-2-2v4m7-1h.2m2-2h.2',
  storage: 'M3 14l3-9h12l3 9v5H3zM3 14h18M6 16.5h1m3 0h1',
  bundles: 'M12 3 2 8l10 5 10-5-10-5ZM2 12l10 5 10-5M2 16l10 5 10-5',
  drives: 'M3 5h7l2 3h9v11H3zM3 10h18',
  launchers: 'M9 15l6-6M8 10l-3 3a4.2 4.2 0 0 0 6 6l3-3M10 8l3-3a4.2 4.2 0 0 1 6 6l-3 3',
  license: 'M3 5h18v14H3zM3 10h18M6 15h4',
};

export function settingsIcon(id: string, iconPath?: string): string {
  return `<svg width="19" height="19" aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="${esc(iconPath ?? paths[id] ?? paths.general)}"/></svg>`;
}

/** Read names after the translation pass. Resolve each destination again
 * when chosen, since the page can refresh while the search dialog is open. */
export function settingsDestinations(root: HTMLElement): Destination[] {
  const rows: Destination[] = [];
  for (const section of root.querySelectorAll<HTMLElement>('[data-settings-section]')) {
    if (section.hidden) continue;
    const category = section.closest<HTMLElement>('[data-settings-group]')!;
    const group = category.querySelector('.settings-group-title')?.textContent?.trim() ?? '';
    const heading = section.querySelector('.system-section-title, summary')?.textContent?.trim();
    const preferences = [...section.querySelectorAll<HTMLElement>('.preference-row')];
    const items = preferences.length ? preferences : [section];
    for (const [index, item] of items.entries()) {
      const name = (preferences.length ? item.querySelector('span')?.textContent : heading) || group;
      rows.push({
        name,
        detail: group === name ? undefined : group,
        keywords: item.textContent ?? '',
        open() {
          const button = root.querySelector<HTMLButtonElement>(`[data-settings-category="${category.dataset.settingsGroup}"]`);
          if (!button) return;
          if (button.getAttribute('aria-current') !== 'page') button.click();
          const target = root.querySelector<HTMLElement>(`[data-settings-section="${section.dataset.settingsSection}"]`);
          if (!target) return;
          const control = preferences.length ? target.querySelectorAll<HTMLElement>('.preference-row input, .preference-row select')[index] : undefined;
          if (!control) target.tabIndex = -1;
          (control ?? target).focus({ preventScroll: true });
          highlightDestination(control ?? target);
        },
      });
    }
  }
  return rows;
}

export function openSearchItem(state: AppState, root: HTMLElement, item: Pick<ShelfItem, 'entry' | 'regId' | 'sheetSlug'>): void {
  const slug = item.sheetSlug ?? item.entry?.app.slug;
  if (!slug) return;
  state.selectedSlug = slug;
  state.selectedRegId = item.regId;
  state.libraryDetailOpen = true;
  state.activePage = 'library';
  state.shelfPage = undefined;
  state.preparedApps = undefined;
  state.customInstallOpen = false;
  render(root, state);
}

function revealControl(root: ParentNode, selector: string) {
  const control = root.querySelector<HTMLElement>(selector);
  if (!control) return;
  for (let parent = control.parentElement; parent; parent = parent.parentElement) {
    if (parent instanceof HTMLDetailsElement) parent.open = true;
  }
  control.focus({ preventScroll: true });
  highlightDestination(control);
}

/** Shared by the top bar and Settings. Build a lightweight index, then
 * resolve the current control when chosen, even after a background redraw. */
export function searchSettings(state: AppState, root: HTMLElement, trigger: HTMLElement, items = shelfItems(state, root), includeApps = false): Destination[] {
  const rows: Destination[] = [];
  const add = (category: string, label: string, control?: string, aliases: string[] = []) => {
    rows.push({
      name: trText(label), detail: t().nav.system, keywords: aliases.map(word => trText(word)).join(' '),
      open() {
        const link = root.querySelector<HTMLButtonElement>(`[data-settings-category="${category}"]`);
        if (link) {
          if (link.getAttribute('aria-current') !== 'page') link.click();
        } else {
          state.settingsCategory = category;
          root.querySelector<HTMLButtonElement>('[data-nav="system"]')?.click();
        }
        const target = root.querySelector<HTMLElement>(control ? `[data-testid="${control}"]` : `[data-settings-category="${category}"]`);
        const visible = target?.offsetWidth ? target : root.querySelector<HTMLElement>('.settings-picker');
        visible?.focus({ preventScroll: true });
        if (visible) highlightDestination(visible);
      },
    });
  };
  add('general', t().system.languageTitle, 'system-locale-select');
  add('general', 'Appearance', 'appearance-select', ['Dark', 'Light', 'Auto (System)']);
  add('general', 'Recent app banner', 'recent-banner-toggle');
  if (state.bridge.setContainerConfig && state.entries.some(e => availableForDisplay(e.instance?.status))) {
    for (const [label, scope] of [['Choose an app', 'app'], ['Environment defaults', 'environment']]) {
      rows.push({
        name: trText(label), detail: trText('Display and input'),
        open() { pickDisplayScope(state, root, trigger, scope === 'app'); },
      });
    }
  }
  add('general', 'Show pictures behind the details of games and apps', 'library-art-toggle', ['Background picture']);
  add('general', 'Ask before quitting an app', 'quit-confirm-toggle');
  add('support', 'Show the start guide', 'settings-open-start-guide', ['시작하기', 'Start guide']);
  add('drives', '드라이브 및 폴더');
  add('storage', 'Storage');
  if (state.bridge.storageBundles) add('bundles', 'Storage locations');
  if (state.bridge.getContainerCommunityRecommendations || state.bridge.claimWebLink || state.bridge.claimLauncherLink) add('launchers', '런처');
  add('taskbar', 'Taskbar and notifications');
  add('taskbar', 'Show notifications briefly', 'toast-toggle', ['Notification settings']);
  add('taskbar', 'Show resource usage', 'taskbar-usage-toggle');
  add('taskbar', 'Show Windows tray icons', 'taskbar-tray-toggle');
  for (const part of appParts()) {
    for (const { category, label, aliases } of part.settingsLinks?.(state) ?? []) add(category, label, undefined, aliases);
  }
  for (const row of settingsDestinations(root)) {
    const existing = rows.find(candidate => candidate.name === row.name);
    if (!existing) rows.push(row);
    else existing.keywords += ' ' + (row.keywords ?? '');
  }

  const aliases = new Map<string, string[]>();
  // Older records need a complete registration snapshot. Share one per environment.
  const inputTargets = new Map(state.entries.flatMap(({ instance }) =>
    instance ? [[instance.instance_id, panelTarget(state, instance)] as const] : []));
  const graphics = [
    { terms: [trText('Resolution'), trText('Graphics'), trText('게임 해상도')], selector: '[data-game-sheet-resolution]' },
    { terms: [trText('저지연 전체 화면'), trText('Low latency'), 'low latency'], selector: '[data-game-sheet-low-latency-fullscreen]' },
    { terms: [trText('프레임 제한'), 'FPS'], selector: '[data-game-fps]:enabled' },
  ];
  for (const item of items) {
    const names = aliases.get(item.instanceId) ?? [];
    names.push(item.title);
    aliases.set(item.instanceId, names);
    if (!item.sheetSlug && !item.entry) continue;
    const created = item.entry?.instance?.created_at;
    const subject = item.title;
    const detail = item.source || trText('Library');
    const current = () => shelfItems(state, root).find(row =>
      row.key === item.key && row.stamp === item.stamp && row.entry?.instance?.created_at === created);
    const instance = item.entry?.instance;
    const program = item.entry && inputProgram(item.entry, item.registration);
    if (instance && !item.external) for (const part of appParts()) {
      for (const link of part.programLinks?.(state, root, instance, item.regId, subject) ?? []) {
        rows.push({
          onlyWhenSearching: true, name: link.name, subject, terms: link.terms,
          detail: [subject, item.source].filter(Boolean).join(' · '),
          open() { if (current()) link.open(); },
        });
      }
    }
    if (state.bridge.setContainerConfig && !item.external && instance && program) {
      const valid = inputTargets.get(instance.instance_id);
      for (const kind of inputSettingsKinds) {
        if (!settingsPanel(kind)) continue;
        rows.push({
          onlyWhenSearching: true, name: trText(environmentSettingsTitles[kind]), subject,
          detail: [subject, item.source, trText('Settings for this app')].filter(Boolean).join(' · '),
          open() {
            if (!valid?.() || !current()) return;
            openEnvironmentSettings(state, root, instance.instance_id, kind, trigger, program);
          },
        });
      }
    }
    if (includeApps || item.regId) rows.push({
      group: 'apps', onlyWhenSearching: !includeApps,
      name: subject, detail,
      terms: item.regId ? graphics.flatMap(g => g.terms).join(' ') : undefined,
      keywords: !item.regId && item.kind === 'apps' ? trText('Resolution') : undefined,
      open(query) {
        const found = current();
        if (!found) return;
        openSearchItem(state, root, found);
        const lower = query.normalize().toLowerCase();
        const jump = graphics.find(g => g.terms.some(term => lower.includes(term.normalize().toLowerCase())));
        if (!jump || lower === subject.normalize().toLowerCase()) return;
        const button = root.querySelector<HTMLButtonElement>('.library-detail [data-graphics]');
        if (!button) return;
        button.click();
        const sheet = root.querySelector<HTMLElement>('.library-detail')!;
        revealControl(sheet, sheet.querySelector(jump.selector) ? jump.selector : '[data-game-profile]');
      },
    });
  }
  for (const entry of state.entries) {
    const instance = entry.instance;
    if (!instance) continue;
    const id = instance.instance_id;
    const subject = environmentName(entry.app, instance);
    const detail = t().nav.containers + ' · ' + subject;
    const keywords = aliases.get(id)?.join(' ');
    const current = () => state.entries.find(e =>
      e.instance?.instance_id === id && e.instance.created_at === instance.created_at)?.instance;
    if (state.bridge.setContainerConfig) {
      rows.push({
        name: 'MetalFX', detail, subject, keywords, terms: trText('MetalFX upscaling'),
        open() { if (current()) openMetalFxSettings(state, root, id, trigger); },
      });
      const display = (label: string, selector: string, terms: string, frames = false) => {
        rows.push({
          onlyWhenSearching: true, name: trText(label), detail, subject, terms, keywords,
          open() {
            if (!current()) return;
            openEnvironmentSettings(state, root, id, 'display', trigger);
            const dialog = document.querySelector<HTMLDialogElement>('.environment-settings-dialog[open]');
            if (!dialog) return;
            if (frames) dialog.querySelector<HTMLButtonElement>('[data-display-tab="frames"]')?.click();
            revealControl(dialog, selector);
          },
        });
      };
      display('성능 표시', '[data-container-cfg="stats_overlay"]', [trText('Performance overlay'), 'overlay'].join(' '), true);
      display('프레임 제한', '[data-container-cfg="max_frame_rate"]', 'FPS', true);
      if (instance.container_config?.low_latency_fullscreen !== undefined)
        display('저지연 전체 화면', '[data-container-toggle="low_latency_fullscreen"]', [trText('Low latency'), 'low latency'].join(' '));
      if ((instance.registrations?.length ?? 0) > 1 || instance.container_config?.game_launcher)
        display('환경 전체 해상도', '#container-display-limit', trText('Resolution'));
      const valid = inputTargets.get(id);
      for (const kind of inputSettingsKinds) {
        rows.push({
          onlyWhenSearching: true, name: trText(environmentSettingsTitles[kind]), subject,
          detail: [detail, trText('Environment defaults')].join(' · '),
          keywords: settingsPanel(kind) ? undefined : keywords,
          open() { if (valid?.()) openEnvironmentSettings(state, root, id, kind, trigger); },
        });
      }
    }
    if (state.bridge.listSnapshots && supportsSnapshots(instance.prefix_path_override)) rows.push({
      name: trText('Backup and restore'), detail, subject, keywords,
      open() {
        const target = current();
        if (!target || !supportsSnapshots(target.prefix_path_override)) return;
        state.selectedContainerInstanceId = id;
        state.containerActionFeedback = undefined;
        root.querySelector<HTMLButtonElement>('[data-nav="containers"]')?.click();
        const button = root.querySelector<HTMLButtonElement>('[data-area="backups"]');
        if (button?.closest<HTMLElement>('[data-environment-id]')?.dataset.environmentId !== id) return;
        button.click();
        button.focus();
      },
    });
  }
  return rows;
}

const availableForDisplay = (status?: string) => status === 'installed' || status === 'running' || status === 'stopped';

// Pick a scope before showing any controls that could affect several apps.
export function displayScopeSection(state: AppState, root: HTMLElement): HTMLElement {
  const section = document.createElement('section');
  section.className = 'system-section';
  section.hidden = !state.bridge.setContainerConfig || !state.entries.some(e => availableForDisplay(e.instance?.status));
  if (section.hidden) return section;
  section.innerHTML = `<div class="system-section-head">
    <h2 class="system-section-title">${esc(trText('Display and input'))}</h2>
    <div class="scope-actions">
      <button class="btn-sm" type="button" data-testid="scope-app" aria-haspopup="dialog">${esc(trText('Choose an app'))}</button>
      <button class="btn-sm" type="button" data-testid="scope-environment" aria-haspopup="dialog">${esc(trText('Environment defaults'))}</button>
    </div></div>`;
  const app = section.querySelector<HTMLButtonElement>('[data-testid=scope-app]')!;
  const shared = section.querySelector<HTMLButtonElement>('[data-testid=scope-environment]')!;
  app.onclick = () => pickDisplayScope(state, root, app, true);
  shared.onclick = () => pickDisplayScope(state, root, shared, false);
  return section;
}

function pickDisplayScope(state: AppState, root: HTMLElement, trigger: HTMLElement, single: boolean) {
  if (single) {
    const items = shelfItems(state, root).filter(row => availableForDisplay(row.entry?.instance?.status));
    showDestinations(items.map(item => ({
      name: item.title, detail: item.source,
      open() {
        const current = shelfItems(state, root).find(row => row.key === item.key && row.stamp === item.stamp);
        if (!current || !availableForDisplay(current.entry?.instance?.status)) return;
        openSearchItem(state, root, current);
        root.querySelector<HTMLButtonElement>('.library-detail [data-graphics]')?.click();
      },
    })), trigger, trText('Choose an app'));
  } else {
    const rows: Destination[] = [];
    for (const { app, instance } of state.entries) {
      if (!instance || !availableForDisplay(instance.status)) continue;
      const { instance_id: id, created_at } = instance;
      rows.push({
        name: environmentName(app, instance), detail: instance.display_name,
        open() {
          const current = state.entries.find(row => row.instance?.instance_id === id)?.instance;
          if (current && current.created_at === created_at && availableForDisplay(current.status))
            openEnvironmentSettings(state, root, id, 'display', trigger);
        },
      });
    }
    showDestinations(rows, trigger, trText('Environment defaults'));
  }
}

export function settingsFinder(root: HTMLElement, state: AppState): HTMLElement {
  const button = document.createElement('button');
  button.className = 'btn-sm settings-finder';
  button.type = 'button';
  button.dataset.testid = 'settings-search';
  button.setAttribute('aria-haspopup', 'dialog');
  const label = trText('Search settings');
  button.innerHTML = `${SEARCH_ICON}<span>${esc(label)}</span>`;
  button.addEventListener('click', () => showDestinations(searchSettings(state, root, button), button, label));
  return button;
}

function highlightDestination(target: HTMLElement): void {
  target.scrollIntoView({ block: 'center' });
  if (!globalThis.matchMedia?.('(prefers-reduced-motion: reduce)').matches) {
    target.animate?.([{ boxShadow: 'var(--search-highlight)' }, { boxShadow: 'none' }],
      { duration: 1400, easing: 'ease-out' });
  }
}
