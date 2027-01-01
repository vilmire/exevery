export type RuntimeUiPhase = 'idle' | 'opening' | 'ready' | 'stale' | 'stopped' | 'failed';

export interface RuntimeOpeningProgress {
  value: number;
  label: string;
}

/**
 * What an app's launch has reached, in words. A 3D Metal launch reports no
 * stages of its own until its window is on screen; the launch progress bar
 * (progress.resolveUnifiedProgress) follows the clock and the
 * instance's launch phase instead.
 */
export function runtimeOpeningProgress(state: { phase: RuntimeUiPhase }): RuntimeOpeningProgress {
  if (state.phase === 'ready') {
    return { value: 100, label: 'App window is running.' };
  }

  if (state.phase !== 'opening') {
    return { value: 0, label: 'No active app opening request.' };
  }

  return { value: 0, label: 'Preparing Windows environment…' };
}
