import { access } from './access';
import { applyDomLocalization, getLocale, t, trText } from '../i18n';
import { toFriendlyError } from '../runtime/errorCopy';
import { splitLaunchArgs } from '../runtime/communityRecommendation';
import type { EnvRecord } from '../bridge/types';
import {
  UNIFIED_INSTALL_STAGE_LABELS,
  UNIFIED_INSTALL_STAGE_ORDER,
  runtimeInstallStageLabels,
  type ObservedInstallStage,
  type UnifiedInstallStageName,
} from '../runtime/progress';
import { type AppEntry, type AppState } from './state';
import { actionFailedMessage, esc, setFeedback } from './uiKit';
import { notify } from './notifications';
import { doOpen, refreshEntryInstance } from './lifecycle';
import { renderOpeningProgress } from './sidebar';
import { render } from './render';

// ── Install progress ─────────────────────────────────────────────────────────

export const installStageOrder = UNIFIED_INSTALL_STAGE_ORDER;

export type InstallStageName = UnifiedInstallStageName;

export const installStageLabels: Record<InstallStageName, string> = UNIFIED_INSTALL_STAGE_LABELS;

function installStageStepNumber(stage: InstallStageName): number {
  return installStageOrder.indexOf(stage) + 1;
}

export function installProgressMessage(stage: InstallStageName, fallbackMessage?: string): string {
  const total = installStageOrder.length;
  const step = installStageStepNumber(stage);
  const label = installStageLabels[stage];
  const detail = fallbackMessage?.trim();
  return `Stage ${step}/${total}: ${label}${detail ? ` — ${detail}` : '…'}`;
}

interface InstallProgressTracker {
  close(): void;
  /** The latest stage the bridge reported; names where an install failed. */
  lastStage(): InstallStageName | undefined;
}

export function trackInstallProgress(
  state: AppState,
  targetId: string,
  fb: HTMLElement,
  entry?: AppEntry,
  root?: HTMLElement
): InstallProgressTracker {
  if (!state.bridge.subscribeEvents) {
    return { close() {}, lastStage: () => undefined };
  }
  // The shell-http custom installer polls its own job status. Profile
  // installs use the authenticated progress events from the shell.
  if (state.bridge.mode === 'shell-http' && !entry) {
    return { close() {}, lastStage: () => undefined };
  }
  let lastStage: InstallStageName | undefined;
  const subscription = state.bridge.subscribeEvents((event) => {
    if (event.type !== 'action.progress') return;
    if (event.action !== 'install') return;
    if (event.target && event.target !== targetId) return;
    const stage = event.stage;
    if (stage && entry && root && state.bridge.mode === 'shell-http'
      && Object.prototype.hasOwnProperty.call(runtimeInstallStageLabels, stage)) {
      const observed = stage as ObservedInstallStage;
      lastStage = observed === 'running_installer' ? 'running_installer' : 'preparing';
      const stages = entry.observedInstallStages ??= [];
      if (!stages.includes(observed)) stages.push(observed);
      entry.observedInstallBytes = event.runtime_bytes;
      render(root, state);
      return;
    }
    if (!stage || !installStageOrder.includes(stage as InstallStageName)) return;
    const stageName = stage as InstallStageName;
    lastStage = stageName;
    if (entry) {
      entry.installStage = stageName;
      entry.installMessage = event.message;
      if (root) {
        const host = root.querySelector<HTMLElement>(`[data-testid="detail-install-progress-${entry.app.slug}"]`);
        if (host) {
          host.innerHTML = renderOpeningProgress(entry);
          applyDomLocalization(host, getLocale());
        }
      }
    }
    setFeedback(fb, installProgressMessage(stageName, event.message), 'is-loading');
  });
  return {
    close() {
      subscription.close();
    },
    lastStage() {
      return lastStage;
    }
  };
}

export function installFailedMessage(stage: InstallStageName | undefined, error: unknown): string {
  const { summary, action, logPath } = toFriendlyError(error);
  const head = stage ? `Install failed at "${trText(installStageLabels[stage])}".` : 'Install failed.';
  const parts = [`${trText(head)} ${summary}`];
  if (action) parts.push(action);
  parts.push(logPath ? `${t().failure.logLabel}: ${logPath}` : t().failure.seeDiagnostics);
  return parts.join(' ');
}

// ── Actions ──────────────────────────────────────────────────────────────────

export async function doInstall(state: AppState, entry: AppEntry, root: HTMLElement, btn: HTMLButtonElement, fb: HTMLElement): Promise<void> {
  const envId = root.querySelector<HTMLSelectElement>(`[data-install-env="${entry.app.slug}"]`)?.value.trim() || 'default';
  const instanceId = envId === 'default' ? `${entry.app.slug}.default` : `${entry.app.slug}.${envId}`;
  const installerPath = root.querySelector<HTMLInputElement>(`[data-installer-slug="${entry.app.slug}"]`)?.value.trim();
  if ((entry.app.installer_download || entry.app.installer_source === 'user_supplied') && !installerPath) {
    setFeedback(fb, 'Installer path is required for this profile before install.', 'is-error');
    return;
  }
  const refusal = access().refusal(state, root, { slug: entry.app.slug, instance: entry.instance });
  if (refusal) {
    setFeedback(fb, refusal, 'is-error');
    return;
  }

  const options = { ...entry.installOptions };
  if (options.library && !state.prefixLibraries?.some(l => l.id === options.library && l.connected)) {
    setFeedback(fb, trText('미연결'), 'is-error');
    return;
  }
  btn.disabled = true;
  btn.textContent = trText('Installing…');
  entry.installStage = 'preparing';
  entry.installMessage = undefined;
  entry.observedInstallStages = undefined;
  entry.observedInstallBytes = undefined;
  entry.progressStartedAtMs = Date.now();
  const host = root.querySelector<HTMLElement>(`[data-testid="detail-install-progress-${entry.app.slug}"]`);
  if (host) {
    host.innerHTML = renderOpeningProgress(entry);
    applyDomLocalization(host, getLocale());
  }
  setFeedback(fb, `Stage 1/${installStageOrder.length}: ${installStageLabels.preparing}…`, 'is-loading');
  const tracker = trackInstallProgress(state, instanceId, fb, entry, root);
  try {
    await state.bridge.installApp({
      profile_slug: entry.app.slug,
      instance_id: instanceId,
      ...(options.library ? {prefix_library: options.library} : {}),
      ...(installerPath ? { installer_path: installerPath } : {}),
      ...(envId && envId !== 'default' ? { env_id: envId } : {})
    });
    await refreshEntryInstance(state, entry, instanceId);
    entry.installStage = undefined;
    entry.installMessage = undefined;
    entry.observedInstallStages = undefined;
    entry.observedInstallBytes = undefined;
    entry.progressStartedAtMs = undefined;
    entry.actionFeedback = entry.instance
      ? { message: 'Installed. You can open it now.', cls: 'is-success' }
      : { message: 'Install completed, but the installed app is not visible yet. Refresh and try again.', cls: 'is-error' };
    entry.installOptions = undefined;
    if (entry.instance?.instance_id === instanceId && entry.instance.status === 'installed') {
      // The installer has completed. A follow-up failure must never offer a reinstall.
      let stage = 'Create Mac shortcut';
      try {
        if (entry.instance?.instance_id === instanceId && options.shortcut && state.bridge.runContainerUtility) {
          await state.bridge.runContainerUtility({ instance_id: instanceId, utility: 'create_mac_shortcut' });
          notify(trText('Mac shortcut created.'), 'success');
        }
        if (entry.instance?.instance_id === instanceId && options.start) {
          stage = 'Launch executable';
          await doOpen(state, entry, root, btn);
        }
      } catch (error) {
        entry.actionFeedback = { message: actionFailedMessage(stage, error), cls: 'is-error' };
        notify(entry.actionFeedback.message, 'error');
      }
    }
    render(root, state);
  } catch (error) {
    entry.installStage = undefined;
    entry.installMessage = undefined;
    entry.observedInstallStages = undefined;
    entry.observedInstallBytes = undefined;
    entry.progressStartedAtMs = undefined;
    const hostAfterErr = root.querySelector<HTMLElement>(`[data-testid="detail-install-progress-${entry.app.slug}"]`);
    if (hostAfterErr) hostAfterErr.innerHTML = '';
    access().explained(state, root, error);
    setFeedback(fb, installFailedMessage(tracker.lastStage(), error), 'is-error');
  } finally {
    tracker.close();
    btn.disabled = false;
    btn.textContent = 'Install';
  }
}

export async function chooseProfileInstallerFile(state: AppState, slug: string, root: HTMLElement, fb: HTMLElement,
  download?: {filename: string; url: string}): Promise<void> {
  if (!state.bridge.selectFile) {
    setFeedback(fb, 'Native file selection is unavailable in this mode.', 'is-error');
    return;
  }
  const result = await selectNativePath(async () => {
    if (download) {
      const choice = await state.bridge.downloadInstaller!(download);
      if (!('local' in choice)) return choice;
      if (!root.isConnected) return { cancelled: true, path: '' };
    }
    return state.bridge.selectFile!();
  }, fb);
  if (!result || result.cancelled) return;
  const input = root.querySelector<HTMLInputElement>(`[data-installer-slug="${slug}"]`);
  if (input) input.value = result.path;
}

export function renderEnvPickerHtml(envs: EnvRecord[], slug: string): string {
  if (envs.length === 0) return '';
  // With a single environment there is no choice to show, but the install still
  // reads the id from here.
  if (envs.length === 1) {
    return `<input type="hidden" data-install-env="${esc(slug)}" value="${esc(envs[0].id)}">`;
  }
  const options = envs.map((env) => {
    const named = env.label?.trim();
    // Show the id only when the label adds something to it.
    const label = named && named.toLowerCase() !== env.id.toLowerCase()
      ? `${esc(named)} (${esc(env.id)})`
      : esc(named || env.id);
    const selected = env.id === 'default' ? ' selected' : '';
    return `<option value="${esc(env.id)}"${selected}>${label}</option>`;
  }).join('');
  return `
    <label class="installer-path-label" for="install-env-${esc(slug)}">Environment</label>
    <select id="install-env-${esc(slug)}" class="installer-path-input" data-install-env="${esc(slug)}">
      ${options}
    </select>
  `;
}

export function attachProfileInstallerDropZone(
  dropZone: HTMLElement | null,
  root: HTMLElement,
  slug: string,
  fb: HTMLElement
): void {
  if (!dropZone) return;
  dropZone.addEventListener('dragover', (event) => {
    event.preventDefault();
    dropZone.classList.add('is-dragging');
  });
  dropZone.addEventListener('dragleave', () => {
    dropZone.classList.remove('is-dragging');
  });
  const applyPath = (path: string) => {
    const input = root.querySelector<HTMLInputElement>(`[data-installer-slug="${slug}"]`);
    if (input) input.value = path;
    setFeedback(fb, `Installer set: ${path}`, 'is-success');
  };
  dropZone.addEventListener('drop', (event) => {
    event.preventDefault();
    dropZone.classList.remove('is-dragging');
    const path = pathFromDragEvent(event);
    if (path) applyPath(path);
  });
  // The shell's drop event is page-wide: react only when this drop zone is
  // under the pointer.
  const nativeHandler = (event: Event) => {
    const detail = (event as CustomEvent<{ path: string; x: number; y: number }>).detail;
    if (!detail?.path) return;
    const target = document.elementFromPoint(detail.x, detail.y);
    if (!target || !dropZone.contains(target)) return;
    dropZone.classList.remove('is-dragging');
    applyPath(detail.path);
  };
  window.addEventListener('exevery:file-drop', nativeHandler);
  queueMicrotask(() => {
    const observer = new MutationObserver(() => {
      if (!document.contains(dropZone)) {
        observer.disconnect();
        window.removeEventListener('exevery:file-drop', nativeHandler);
      }
    });
    observer.observe(document.body, { childList: true, subtree: true });
  });
}

export async function selectNativePath(
  select: () => Promise<{ cancelled: boolean; path: string }>,
  fb: HTMLElement
): Promise<{ cancelled: boolean; path: string } | null> {
  try {
    return await select();
  } catch (error) {
    setFeedback(fb, actionFailedMessage('Path selection', error), 'is-error');
    return null;
  }
}

function filePathFromDrop(file: File | null | undefined): string {
  if (!file) return '';
  const withPath = file as File & { path?: string; webkitRelativePath?: string };
  return withPath.path || withPath.webkitRelativePath || '';
}

/**
 * The file path of a drop: the Chromium-only `File.path` where there is one,
 * else the `text/uri-list` that WebKit sends for Finder drags
 * ("file:///Users/..."), decoded.
 */
export function pathFromDragEvent(event: DragEvent): string {
  const file = event.dataTransfer?.files.item(0);
  const direct = filePathFromDrop(file);
  if (direct) return direct;
  const uriList = event.dataTransfer?.getData('text/uri-list')
    ?? event.dataTransfer?.getData('text/plain')
    ?? '';
  const firstLine = uriList.split(/\r?\n/).find((line) => line && !line.startsWith('#')) ?? '';
  if (firstLine.startsWith('file://')) {
    try {
      const url = new URL(firstLine);
      return decodeURIComponent(url.pathname);
    } catch {
      return '';
    }
  }
  return '';
}

export function looksLikeWindowsInstaller(path: string): boolean {
  return /\.(exe|msi|bat|cmd)$/i.test(path);
}

export function customInstanceId(displayName: string): string {
  const slug = displayName
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 40) || 'custom-app';
  return `${slug}.${Date.now()}`;
}

export function splitInstallerArgs(value: string): string[] | undefined {
  return splitLaunchArgs(value);
}
