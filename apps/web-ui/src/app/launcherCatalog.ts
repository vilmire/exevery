import catalog from './launcherCatalog.json';

// The filename indicates the Windows installer format on the publisher page.
interface LauncherCatalogEntry {
  id: string;
  name: string;
  downloadPage: string;
  locale?: string;
  startsFromWebsite?: boolean;
  /** Programs of a launcher whose games need the Visual C++ files they ship. */
  appVcruntimePrograms?: string[];
  installer?: { filename: string };
}

export const LAUNCHER_CATALOG: readonly LauncherCatalogEntry[] = catalog;

export function findLauncherCatalogEntry(id?: string): LauncherCatalogEntry | undefined {
  return LAUNCHER_CATALOG.find((launcher) => launcher.id === id);
}

/** The app_vcruntime setting in force: the user's choice, else on for a launcher the catalog names (core decides the same way). */
export function appVcruntimeEnabled(choice: boolean | undefined, programPaths: readonly string[]): boolean {
  if (choice !== undefined) return choice;
  const names = new Set(programPaths.map((path) => path.split(/[\\/]/).pop()!.toLowerCase()));
  return LAUNCHER_CATALOG.some((launcher) => launcher.appVcruntimePrograms?.some((name) => names.has(name.toLowerCase())));
}
