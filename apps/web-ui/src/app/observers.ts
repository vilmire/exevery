import type { AppInstance, ContainerLastExit } from '../bridge/types';
import type { AppState, CustomInstallWizardState } from './state';

/** For an app built on this one that follows installations and launches. Nothing here does. */
export interface Observer {
  /** Sends the request to open something. */
  open<T>(state: AppState, app: AppInstance | undefined, registration: string, send: () => Promise<T>): Promise<T>;
  /** The user stopped it. */
  stopped(state: AppState, instanceId: string): void;
  exited(state: AppState, exit: ContainerLastExit): void;
  /** Every reading of the apps. */
  polled(state: AppState, apps: AppInstance[]): void;
  /** The user chose what to install. */
  chosen(wizard: CustomInstallWizardState): void;
  /** What the installation page asks, and what it does with the answer. */
  installOptions(state: AppState, wizard: CustomInstallWizardState): string;
  wireInstall(state: AppState, wizard: CustomInstallWizardState, page: HTMLElement): void;
  installed(state: AppState, wizard: CustomInstallWizardState, success: boolean, app?: AppInstance): void;
  /** In an app's details. */
  panel(state: AppState, app: AppInstance): HTMLElement | undefined;
}
const none: Observer = {
  open: (_state, _app, _registration, send) => send(),
  stopped: () => undefined,
  exited: () => undefined,
  polled: () => undefined,
  chosen: () => undefined,
  installOptions: () => '',
  wireInstall: () => undefined,
  installed: () => undefined,
  panel: () => undefined,
};
let current = none;
export const setObserver = (observer: Observer): void => { current = observer; };
export const observer = (): Observer => current;
