import type { AppState } from './state';
import { buildEntryProgressInput } from './sidebar';
import { resolveUnifiedProgress } from '../runtime/progress';

/**
 * The percent the Dock icon shows: the furthest-along launch or install in
 * progress, or null when nothing is in progress. Several at once show the
 * one closest to done, which is the one about to need the user.
 */
export function dockProgressPercent(state: AppState): number | null {
  let best: number | null = null;
  for (const entry of state.entries) {
    const desc = resolveUnifiedProgress(buildEntryProgressInput(entry));
    if (!desc || desc.indeterminate) continue;
    const value = Math.max(0, Math.min(100, Math.round(desc.percent)));
    if (best === null || value > best) best = value;
  }
  return best;
}

type DockHandler = { postMessage?: (msg: unknown) => void };

function dockHandler(): DockHandler | undefined {
  const w = globalThis as unknown as {
    webkit?: { messageHandlers?: { exeveryDockProgress?: DockHandler } };
  };
  return w.webkit?.messageHandlers?.exeveryDockProgress;
}

let lastSent: number | null | undefined;

/** Send the Dock progress to the shell when it changed. Outside the shell it does nothing. */
export function syncDockProgress(state: AppState, post: DockHandler | undefined = dockHandler()): void {
  const percent = dockProgressPercent(state);
  if (percent === lastSent) return;
  lastSent = percent;
  post?.postMessage?.({ percent });
}
