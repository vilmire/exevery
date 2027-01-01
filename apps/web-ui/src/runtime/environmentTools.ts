import { escapeHtml } from './escapeHtml';

export interface ContainerToolbarItemDef {
  id: string;
  koLabel: string;
  enLabel: string;
  testid: string;
  action?: string;
  utility?: string;
  variant?: 'primary' | 'destructive' | 'default';
}

export interface ContainerToolbarGroupDef {
  id: 'primary' | 'folders' | 'wine';
  koLabel: string;
  enLabel: string;
  testid: string;
  items: readonly ContainerToolbarItemDef[];
}

export const CONTAINER_TOOLBAR_GROUPS: readonly ContainerToolbarGroupDef[] = [
  {
    id: 'primary',
    koLabel: '주요 실행',
    enLabel: 'Primary Actions',
    testid: 'container-utility-group-primary',
    items: [
      {
        id: 'launch-primary',
        koLabel: '열기',
        enLabel: 'Open',
        testid: 'container-launch-primary',
        action: 'launch-primary',
        variant: 'primary',
      },
      {
        id: 'run-exe',
        koLabel: '설치 파일 실행…',
        enLabel: 'Run installer…',
        testid: 'container-util-installer',
        utility: 'run_installer',
      },
      {
        id: 'add-program',
        koLabel: '실행 파일 등록…',
        enLabel: 'Register program…',
        testid: 'container-util-add-program',
        utility: 'add_program',
      },
      {
        id: 'run-program',
        koLabel: 'Run program once…',
        enLabel: 'Run program once…',
        testid: 'container-util-run-program',
        utility: 'run_program',
      },
      {
        id: 'scan-games',
        koLabel: '게임 스캔',
        enLabel: 'Scan Games',
        testid: 'container-toolbar-scan-games',
        action: 'scan-games',
      },
      {
        id: 'stop',
        koLabel: '종료',
        enLabel: 'Stop',
        testid: 'container-util-stop',
        utility: 'stop',
        variant: 'destructive',
      },
    ],
  },
  {
    id: 'folders',
    koLabel: '폴더 열기',
    enLabel: 'Folders',
    testid: 'container-utility-group-folders',
    items: [
      {
        id: 'downloads',
        koLabel: '다운로드 폴더',
        enLabel: 'Downloads',
        testid: 'container-util-downloads',
        utility: 'open_downloads',
      },
      {
        id: 'drive-c',
        koLabel: 'C: 드라이브',
        enLabel: 'Drive C:',
        testid: 'container-util-drive-c',
        utility: 'open_drive_c',
      },
      {
        id: 'program-files',
        koLabel: 'Program Files',
        enLabel: 'Program Files',
        testid: 'container-util-program-files',
        utility: 'open_program_files',
      },
      {
        id: 'appdata',
        koLabel: 'AppData',
        enLabel: 'AppData',
        testid: 'container-util-appdata',
        utility: 'open_appdata',
      },
    ],
  },
  {
    id: 'wine',
    koLabel: 'Wine 도구',
    enLabel: 'Wine Tools',
    testid: 'container-utility-group-wine',
    items: [
      {
        id: 'regedit',
        koLabel: '레지스트리',
        enLabel: 'Registry',
        testid: 'container-util-regedit',
        utility: 'regedit',
      },
      {
        id: 'control',
        koLabel: '제어판',
        enLabel: 'Control Panel',
        testid: 'container-util-control',
        utility: 'control',
      },
      {
        id: 'taskmgr',
        koLabel: '작업 관리자',
        enLabel: 'Task Manager',
        testid: 'container-util-taskmgr',
        utility: 'taskmgr',
      },
      {
        id: 'reboot-wine',
        koLabel: 'Wine 재시작',
        enLabel: 'Reboot Wine',
        testid: 'container-util-reboot-wine',
        utility: 'reboot_wine',
      },
    ],
  },
] as const;

const wineTools = new Set(CONTAINER_TOOLBAR_GROUPS.find(group => group.id === 'wine')!.items.map(item => item.utility));
export const isWineTool = (utility: string) => wineTools.has(utility);

export function renderContainerGroupedToolbarHtml(busyAttr = '', showOpen = true, running = true): string {
  // Keep Stop in Tools when there is no visible session, so an unlisted helper can still be stopped.
  const buttonHtml = (item: ContainerToolbarItemDef, menu: boolean): string => {
    const cls = menu
      ? 'container-tools-item'
      : item.variant === 'primary'
        ? 'btn-primary btn-sm'
        : item.variant === 'destructive'
          ? 'btn-destructive btn-sm'
          : 'btn-sm';
    const dataAttr = item.action
      ? `data-container-action="${escapeHtml(item.action)}"`
      : `data-container-utility="${escapeHtml(item.utility ?? '')}"`;
    return `<button type="button" class="${cls}" ${dataAttr} data-testid="${escapeHtml(item.testid)}"${busyAttr}>${escapeHtml(item.koLabel)}</button>`;
  };
  const isQuick = (item: ContainerToolbarItemDef) => item.variant === 'primary' || (running && item.variant === 'destructive');
  const [primary, ...rest] = CONTAINER_TOOLBAR_GROUPS;

  const quickHtml = `
    <div class="container-utility-group container-utility-quick" data-testid="${escapeHtml(primary.testid)}" data-group-id="${escapeHtml(primary.id)}">
      <span class="container-utility-group-label sr-only">${escapeHtml(primary.koLabel)}</span>
      <div class="container-utility-group-items">${primary.items.filter((item) => isQuick(item) && (showOpen || item.variant !== 'primary')).map((i) => buttonHtml(i, false)).join('')}</div>
    </div>`;
  const menuSections = [
    `<div class="container-tools-section" data-group-id="${escapeHtml(primary.id)}-more">${primary.items
      .filter((i) => !isQuick(i))
      .map((i) => buttonHtml(i, true))
      .join('')}</div>`,
    ...rest.map(
      (group) => `
      <div class="container-tools-section" data-testid="${escapeHtml(group.testid)}" data-group-id="${escapeHtml(group.id)}">
        <span class="container-utility-group-label container-tools-heading">${escapeHtml(group.koLabel)}</span>
        ${group.items.map((i) => buttonHtml(i, true)).join('')}
      </div>`
    ),
  ].join('');
  const menuHtml = `
    <details class="container-tools-menu" data-testid="container-tools-menu">
      <summary class="btn-sm container-tools-trigger" aria-label="도구" title="도구">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="1.8"/><circle cx="12" cy="12" r="1.8"/><circle cx="19" cy="12" r="1.8"/></svg>
      </summary>
      <div class="container-tools-panel">
        <label class="container-tools-section">
          <span class="container-tools-heading">Launch arguments</span>
          <input class="installer-path-input" data-container-utility-args autocomplete="off" spellcheck="false"${busyAttr}>
        </label>
        ${menuSections}
      </div>
    </details>`;

  return `<div class="container-utility-bar container-utility-grouped" data-testid="container-utility-bar">${quickHtml}${menuHtml}</div>`;
}
