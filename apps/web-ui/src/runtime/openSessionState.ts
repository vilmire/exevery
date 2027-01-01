import type { RuntimeUiPhase } from './runtimeStatusFormatting';

export type LibraryOpenPhase = RuntimeUiPhase;
export type LibrarySessionErrorOperation = 'open' | 'refresh-status' | 'stop-session';

export interface LibrarySessionError {
  operation: LibrarySessionErrorOperation;
  message: string;
}

/** An app's session as the library shows it. A 3D Metal session is keyed `host-metal:<instance id>`. */
export interface LibraryOpenSessionState {
  phase: LibraryOpenPhase;
  instanceId: string;
  sessionId?: string;
  sessionFile?: string;
  message?: string;
  error?: LibrarySessionError;
}

export function withLibrarySessionError(
  state: LibraryOpenSessionState,
  operation: LibrarySessionErrorOperation,
  error: unknown
): LibraryOpenSessionState {
  return {
    ...state,
    error: buildLibrarySessionError(operation, error)
  };
}

function buildLibrarySessionError(
  operation: LibrarySessionErrorOperation,
  error: unknown
): LibrarySessionError {
  return {
    operation,
    message: compactErrorMessage(error)
  };
}

function compactErrorMessage(error: unknown): string {
  const message = error instanceof Error ? error.message : String(error);
  return message
    .replace(/^Error:\s*/i, '')
    .replace(/^shell-http\s+\S+\s+\S+\s+failed\s+\d+\s+[^:]+:\s*/i, '')
    .trim();
}
