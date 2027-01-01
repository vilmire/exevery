import type { ContainerWindowGuard, ContainerWindowsResponse } from './types';

// Titles, position and focus change during use. A handle alone can be recycled.
export function windowGuard(
  listing: ContainerWindowsResponse | undefined, instanceId: string, target: string,
): ContainerWindowGuard | undefined {
  if (!listing?.ok || listing.instance_id !== instanceId || listing.status !== 'running' || !listing.session_revision) return;
  const matches = listing.windows.filter(row => `window:${row.hwnd}` === target);
  if (matches.length !== 1) return;
  const win = matches[0];
  if (!Number.isInteger(win.pid) || win.pid <= 0 || typeof win.exe !== 'string' || typeof win.class !== 'string') return;
  return { session_revision: listing.session_revision, pid: win.pid, exe: win.exe, class: win.class };
}

export function sameWindowOwner(expected: ContainerWindowGuard | undefined, current: ContainerWindowGuard | undefined): boolean {
  return !!expected && !!current && expected.session_revision === current.session_revision &&
    expected.pid === current.pid && expected.exe === current.exe && expected.class === current.class;
}
