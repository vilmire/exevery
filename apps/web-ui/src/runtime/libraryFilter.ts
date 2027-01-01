export type LibraryFilterChip = 'all' | 'pinned' | 'games' | 'apps' | 'installed' | 'launchers' | 'running';

export interface LibraryFilterChipDefinition {
  id: LibraryFilterChip;
  koLabel: string;
  enLabel: string;
}

export const LIBRARY_FILTER_CHIPS: readonly LibraryFilterChipDefinition[] = [
  { id: 'all', koLabel: '전체', enLabel: 'All' },
  { id: 'pinned', koLabel: 'Favorites', enLabel: 'Favorites' },
  { id: 'games', koLabel: 'Game tiles', enLabel: 'Games' },
  { id: 'launchers', koLabel: '런처', enLabel: 'Launchers' },
  { id: 'apps', koLabel: 'App tiles', enLabel: 'Apps' },
  { id: 'installed', koLabel: '설치됨', enLabel: 'Installed' },
  { id: 'running', koLabel: '실행 중', enLabel: 'Running' },
] as const;

export interface FilterableLibraryItem {
  slug: string;
  name: string;
  isInstalled: boolean;
  isRunning: boolean;
  kind?: string;
  pinned?: boolean;
  isLauncher?: boolean;
  duplicateHidden?: boolean;
}

export function matchesLibraryFilter(
  item: FilterableLibraryItem,
  filter: LibraryFilterChip,
  searchQuery: string
): boolean {
  if (item.duplicateHidden) {
    return false;
  }
  switch (filter) {
    case 'pinned':
      if (!item.pinned) return false;
      break;
    case 'games':
    case 'apps':
    case 'launchers':
      if ((item.kind ?? (item.isLauncher ? 'launchers' : 'apps')) !== filter) return false;
      break;
    case 'installed':
      if (!item.isInstalled) return false;
      break;
    case 'running':
      if (!item.isRunning) return false;
      break;
    case 'all':
    default:
      break;
  }
  const q = searchQuery.trim().toLowerCase();
  if (!q) return true;
  const hayName = item.name.toLowerCase();
  const haySlug = item.slug.toLowerCase();
  return hayName.includes(q) || haySlug.includes(q);
}
