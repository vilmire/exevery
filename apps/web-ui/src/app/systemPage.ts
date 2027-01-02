import { refreshBundles, renderStorageBundles } from './storageBundles';
import { getBrandAbout } from '../brand';
import { appParts } from './parts';
import { appearanceSection, taskbarSection } from './settingsPreferences';
import { displayScopeSection, settingsFinder, settingsMenu } from './settingsNavigation';
import { renderDisplaysSection } from './displays';
import { forgetGameData } from './gameHistory';
import {
  LOCALE_OPTIONS,
  type LocaleInput,
  type LocalePreference,
  getLocale,
  getLocalePreference,
  setLocale,
  t,
  trText,
} from '../i18n';
import { friendlyErrorMessage } from '../runtime/errorCopy';
import { followRuntimePreparation } from './runtimePreparation';
import type { AppInstance, LauncherCertificatesInfo, StorageImageChange, StorageLocation, WindowsRuntimeUserFile } from '../bridge/types';
import { type AppState, setCommunityRecommendationsPreference } from './state';
import {
  actionFailedMessage,
  esc,
  formatBytes,
  formatVolumeBytes,
  setSettingsFeedback,
  settingsFeedbackHTML,
  showToast,
} from './uiKit';
import { gameShelf } from './gameShelf';
import { environmentInUse, isRunningEntry, isInstallInProgress, localizedAppName, unfinishedInstallLabel } from './appModel';
import { isSourceEntry } from './shelfSources';
import {
  refreshRuntimeMetrics,
  refreshShareDir,
  refreshStateFromBridge,
  refreshStorageLocations,
  refreshStorageVolumes,
  refreshWindowsRuntimes,
} from './sync';
import { renderExternalDrivesSection, sharedFolderDrives } from './externalDrives';
import {
  doCreateEnv,
  doDeleteEnv,
} from './runtimeActions';
import { confirmOperation, registeredPrograms, reviewOperation } from './operationReview';
import { lifecycleGuard, lifecycleKey } from './lifecycleGuard';
import { refreshLiveDiagnosticLogs } from './diagnostics';
import { libraryArtSection } from './backgroundSettings';
import { quitSettingsSection } from './quitPrompt';
import { openHelp } from './helpPage';
import { openStartGuide } from './startGuide';
import { refreshView, render } from './render';

export function renderSystemPage(state: AppState, root: HTMLElement): HTMLElement {
  const wrap = document.createElement('div');
  wrap.className = 'detail-pane system-page';
  wrap.dataset.testid = 'system-page';

  const header = document.createElement('div');
  header.className = 'page-header';
  header.innerHTML = `
    <div>
      <div class="page-title" data-view-heading role="heading" aria-level="1" tabindex="-1">${esc(t().nav.system)}</div>
    </div>
  `;
  wrap.append(header);

  const body = document.createElement('div');
  body.className = 'page-body system-body';
  // Everyday settings first. Host and environment internals stay available
  // under one disclosure.
  const advanced = document.createElement('details');
  advanced.className = 'advanced-disclosure settings-advanced';
  advanced.dataset.testid = 'settings-advanced';
  advanced.innerHTML = `<summary>고급 설정</summary>`;
  const advancedBody = document.createElement('div');
  advancedBody.className = 'advanced-disclosure-body';
  // Shared environments from before each app had its own; a new user has none.
  advanced.hidden = !state.envs?.length;
  if (!advanced.hidden) advancedBody.append(renderEnvsSection(state, root));
  advanced.append(advancedBody);

  // Settings groups, one shown at a time, chosen from a short list as macOS's
  // System Settings does. Every section is still rendered (the others are
  // hidden), so a link to one only picks its group.
  const fromParts = appParts().flatMap((part) => part.settings?.(state, root) ?? []);
  const added = (group: string): HTMLElement[] => fromParts.filter(({ category, label }) => category === group && !label).flatMap(({ sections }) => sections);
  const allGroups: Array<{ id: SettingsCategory; label: string; iconPath?: string; sections: HTMLElement[] }> = [
    { id: 'general', label: '일반', sections: [renderLanguageSection(state, root), appearanceSection(), displayScopeSection(state, root), libraryArtSection(), quitSettingsSection(), renderDisplaysSection(state, root), ...added('general'), advanced] },
    { id: 'taskbar', label: trText('Taskbar and notifications'), sections: [taskbarSection(() => render(root, state))] },
    { id: 'support', label: '도움말 및 진단', sections: [renderHelpSection(state, root), renderOpenSourceNoticesSection(state, root)] },
    ...fromParts.filter(({ label }) => label).map(({ category, label, iconPath, sections }) => ({ id: category, label: label!, iconPath, sections: [...sections, ...added(category)] })),
    { id: 'storage', label: 'Storage', sections: [renderStorageSection(state, root)] },
    { id: 'bundles', label: trText('Storage locations'), sections: [renderStorageBundles(state, root)] },
    { id: 'drives', label: '드라이브 및 폴더', sections: [renderShareDirSection(state, root), renderExternalDrivesSection(state, root)] },
    { id: 'launchers', label: '런처', sections: [renderLauncherLinksSection(state, root), renderWebLinksSection(state, root), renderCommunityRecommendationsSection(state)] },
  ];
  const groups = allGroups.filter((g) => g.sections.some((s) => !s.hidden));
  const current = groups.some((g) => g.id === state.settingsCategory) ? state.settingsCategory! : 'general';

  const { nav, tabs, picker } = settingsMenu(groups, current, id => {
    if (id === current) return;
    body.scrollTop = 0;
    state.settingsCategory = id;
    if (state.bundles && !state.bundles.busy) {
      if (!state.bundles.draft?.name) state.bundles.draft = undefined;
      state.bundles.transfer = undefined;
    }
    if (id === 'bundles') void refreshBundles(state, root);
    else if (id === 'storage') void updateStorageVolumes(state, root);
    else render(root, state);
    const compact = root.querySelector<HTMLElement>('.settings-picker');
    const selected = root.querySelector<HTMLElement>('[data-settings-category][aria-current="page"]');
    (compact?.offsetWidth ? compact : selected)?.focus({ preventScroll: true });
  });
  const panel = document.createElement('div');
  panel.className = 'settings-panel';
  panel.append(tabs);
  for (const g of groups) {
    const groupEl = document.createElement('div');
    groupEl.className = 'settings-group';
    groupEl.dataset.settingsGroup = g.id;
    groupEl.hidden = g.id !== current;
    const heading = g.sections.find(section => !section.hidden)?.querySelector('.system-section-title');
    if (heading && trText(heading.textContent?.trim() ?? '') === trText(g.label)) {
      heading.classList.add('settings-group-title');
    } else {
      const title = document.createElement('h2');
      title.className = 'settings-group-title';
      title.textContent = g.id === 'launchers' ? trText('Launcher links and recommendations') : g.label;
      groupEl.append(title);
    }
    g.sections.forEach((section, index) => { section.dataset.settingsSection = `${g.id}-${index}`; });
    groupEl.append(...g.sections);
    panel.append(groupEl);
  }
  header.append(picker, settingsFinder(root, state));
  body.classList.add('settings-layout');
  body.append(nav, panel);
  wrap.append(body);
  return wrap;
}

function renderCommunityRecommendationsSection(state: AppState): HTMLElement {
  const section = document.createElement('section');
  section.className = 'system-section';
  section.hidden = !state.bridge.getContainerCommunityRecommendations;
  if (section.hidden) return section;
  const { settingsTitle, settingsToggle, settingsHelp } = t().community;
  section.innerHTML = `
    <div class="system-section-head">
      <h2 class="system-section-title">${esc(settingsTitle)}</h2>
    </div>
    <div class="storage-split">
      <label class="storage-line">
        <span class="storage-line-label">
          <input type="checkbox" role="switch" data-testid="community-recommendations-toggle" aria-describedby="community-recommendations-help"${state.communityRecommendationsEnabled ? ' checked' : ''}>
          <span>${esc(settingsToggle)}</span>
        </span>
      </label>
      <div id="community-recommendations-help" class="storage-line-note">${esc(settingsHelp)}</div>
    </div>`;
  const toggle = section.querySelector<HTMLInputElement>('input')!;
  toggle.addEventListener('change', () => setCommunityRecommendationsPreference(state, toggle.checked));
  return section;
}

export type SettingsCategory = 'general' | 'storage' | 'bundles' | 'drives' | 'launchers' | (string & {});

/** Opens Settings on one group (from a banner or the status bar). */
export function openSettingsCategory(state: AppState, category: SettingsCategory): void {
  state.activePage = 'system';
  state.settingsCategory = category;
}

/**
 * Links Windows apps registered (a website's "GAME START" opening
 * `neople://…`): each with the environment it opens in, and a button to let
 * macOS open it with Exevery.
 */
export function renderWebLinksSection(state: AppState, root: HTMLElement, instanceId?: string): HTMLElement {
  const section = document.createElement('section');
  section.className = 'system-section';
  section.dataset.testid = 'web-links-section';
  const claim = state.bridge.claimWebLink;
  const read = state.bridge.getWebLinks;
  if (!claim || !read) {
    section.hidden = true;
    return section;
  }
  // One row per environment: an app often registers several schemes
  // (Battle.net: blizzard.uri.*, heroes, starcraft), and they open together.
  const links = state.webLinks?.links ?? [];
  const feedbackKey = instanceId ? `web-links:${instanceId}` : 'web-links';
  const groups = new Map<string, { name: string; links: typeof links }>();
  for (const link of links) {
    for (const inst of link.instances) {
      if (instanceId && inst.instance_id !== instanceId) continue;
      const g = groups.get(inst.instance_id) ?? { name: inst.display_name, links: [] };
      g.links.push(link);
      groups.set(inst.instance_id, g);
    }
  }
  const rows = [...groups.entries()]
    .map(([environmentId, g]) => {
      const pending = g.links.filter((l) => !l.handled_by_exevery);
      const other = pending.find((l) => l.handler_name)?.handler_name;
      const status = pending.length === 0
        ? trText('Exevery가 엽니다')
        : other
          ? trText(`지금은 ${other}에서 엽니다`)
          : trText('아직 여는 앱이 없습니다');
      const action = pending.length === 0
        ? ''
        : `<button type="button" class="btn-sm" data-web-link-claim="${esc(pending.map((l) => l.scheme).join(' '))}" data-testid="web-link-claim-${esc(environmentId)}">${esc(trText('Exevery로 열기'))}</button>`;
      return `
        <div class="storage-line web-link-line" data-testid="web-link-${esc(environmentId)}">
          <span class="storage-line-label"><span class="web-link-name" translate="no">${esc(g.name)}</span><span class="storage-line-note" translate="no">${esc(g.links.map((l) => l.scheme + '://').join(' '))}</span></span>
          <span class="storage-line-value"><span class="web-link-status">${esc(status)}</span>${action}</span>
        </div>`;
    })
    .join('');
  section.innerHTML = `
    <div class="system-section-head">
      <h2 class="system-section-title">브라우저 링크</h2>
      <div class="system-section-sub">Connect links registered by Windows apps so they can open from your browser.</div>
    </div>
    ${rows ? `<div class="storage-split">${rows}</div>` : '<div class="storage-line-note">No registered browser links found.</div>'}
    <form class="path-picker-row" data-web-link-form>
      <input type="text" class="installer-path-input" aria-label="Browser link address" placeholder="Browser link address" name="scheme" autocapitalize="off" autocomplete="off" spellcheck="false" required value="${esc(state.webLinkDraft?.instanceId === instanceId ? state.webLinkDraft?.scheme ?? '' : '')}">
      <button type="submit" class="btn-sm">Connect link</button>
      <button type="button" class="btn-sm" data-web-link-rescan>Scan again</button>
    </form>
    ${settingsFeedbackHTML(state, feedbackKey, 'web-links-feedback')}
  `;
  async function claimLinks(schemes: string[], button: HTMLButtonElement): Promise<void> {
    if (!schemes.length || !claim) return;
    button.disabled = true;
    try {
      for (const scheme of schemes) state.webLinks = await claim(scheme);
      state.webLinkDraft = undefined;
      setSettingsFeedback(state, feedbackKey, '');
    } catch (error) {
      setSettingsFeedback(state, feedbackKey, actionFailedMessage('Connect web links', error), 'is-error');
    }
    render(root, state);
  }
  section.querySelectorAll<HTMLButtonElement>('[data-web-link-claim]').forEach((btn) => {
    btn.addEventListener('click', () => {
      void claimLinks((btn.dataset.webLinkClaim ?? '').split(' ').filter(Boolean), btn);
    });
  });
  const form = section.querySelector<HTMLFormElement>('[data-web-link-form]');
  const input = form?.querySelector<HTMLInputElement>('input');
  const readScheme = (): string => /^([a-z][a-z0-9+.-]*)(?::|$)/i.exec(input?.value.trim() ?? '')?.[1]?.toLowerCase() ?? '';
  input?.addEventListener('input', () => {
    state.webLinkDraft = { instanceId, scheme: readScheme() };
  });
  form?.addEventListener('submit', (event) => {
    event.preventDefault();
    const scheme = readScheme();
    if (!scheme || !links.some((link) => link.scheme === scheme && (!instanceId || link.instances.some((item) => item.instance_id === instanceId)))) {
      setSettingsFeedback(state, feedbackKey, trText('This address has not been registered by a Windows app here.'), 'is-error');
      render(root, state);
      return;
    }
    const button = form.querySelector<HTMLButtonElement>('button[type="submit"]');
    if (button) void claimLinks([scheme], button);
  });
  section.querySelector<HTMLButtonElement>('[data-web-link-rescan]')?.addEventListener('click', async (event) => {
    if (!read) return;
    (event.currentTarget as HTMLButtonElement).disabled = true;
    try {
      state.webLinks = await read();
      setSettingsFeedback(state, feedbackKey, '');
    } catch (error) {
      setSettingsFeedback(state, feedbackKey, actionFailedMessage('Scan again', error), 'is-error');
    }
    render(root, state);
  });
  return section;
}

function renderLauncherLinksSection(state: AppState, root: HTMLElement): HTMLElement {
  const section = document.createElement('section');
  section.className = 'system-section';
  section.dataset.testid = 'launcher-links-section';
  const info = state.launcherLinks;
  const certificates = state.bridge.trustLauncherCertificate
    ? state.launcherCertificates?.certificates.filter(c => c.status !== 'not_found') ?? [] : [];
  const registered = state.webLinks?.launcher_schemes;
  const linksByLauncher = info && state.bridge.claimLauncherLink ? info.links : [];
  const launchers = [...new Set(linksByLauncher
    .filter(link => registered ? registered.includes(link.scheme) : !state.bridge.getWebLinks)
    .map(link => link.launcher))];
  if (!launchers.length && !certificates.length && !info?.addresses?.length) {
    section.hidden = true;
    return section;
  }
  const rows = launchers
    .map((launcher) => {
      const links = (info?.links ?? []).filter((l) => l.launcher === launcher);
      const ours = links.every((l) => l.handled_by_exevery);
      const other = links.find((l) => !l.handled_by_exevery && l.handler_name)?.handler_name;
      const status = ours
        ? trText('Exevery가 엽니다')
        : other
          ? trText(`지금은 ${other}에서 엽니다`)
          : trText('아직 여는 앱이 없습니다');
      const action = ours
        ? ''
        : `<button type="button" class="btn-sm" data-launcher-claim="${esc(links[0].scheme)}" data-testid="launcher-link-claim-${esc(links[0].scheme)}"${info?.can_claim ? '' : ' disabled'}>${esc(trText('Exevery로 열기'))}</button>`;
      return `
        <div class="storage-line web-link-line" data-testid="launcher-link-${esc(links[0].scheme)}">
          <span class="storage-line-label">${esc(launcher)}</span>
          <span class="storage-line-value"><span class="web-link-status" data-testid="launcher-link-status-${esc(links[0].scheme)}">${esc(status)}</span>${action}</span>
        </div>`;
    })
    .join('');
  section.innerHTML = `
    <div class="system-section-head">
      <h2 class="system-section-title">런처 링크</h2>
      <div class="system-section-sub">브라우저에서 끝나는 로그인을 Windows 런처로 돌려보냅니다.</div>
    </div>
    ${rows ? `<div class="storage-split">${rows}</div>` : ''}
    ${!rows || !info || info.can_claim ? '' : `<div class="storage-line-note">개발 빌드에서는 바꿀 수 없습니다. 배포판 앱에서 설정하세요.</div>`}
    ${certificates.length ? launcherCertificatesHTML(certificates) : ''}
    ${info?.addresses?.length ? `
      <h3 class="system-section-title">${esc(trText('로컬 네트워크 호환성'))}</h3>
      <div class="storage-split" data-testid="launcher-addresses">
        ${info.addresses.map(({launcher,address,active}) => `
          <div class="storage-line">
            <span class="storage-line-label">${esc(launcher)}</span>
            <span class="storage-line-value">${esc(address)} · ${esc(trText(active ? '활성' : '실행 시 관리자 승인 필요'))}</span>
          </div>`).join('')}
      </div>` : ''}
  `;
  section.querySelectorAll<HTMLButtonElement>('[data-launcher-claim]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      const scheme = btn.dataset.launcherClaim ?? '';
      if (!scheme || !state.bridge.claimLauncherLink) return;
      btn.disabled = true;
      try {
        state.launcherLinks = await state.bridge.claimLauncherLink(scheme);
      } catch (error) {
        showToast(actionFailedMessage('Launcher links', error), 'error');
      }
      render(root, state);
    });
  });
  section.querySelectorAll<HTMLButtonElement>('[data-launcher-cert-trust]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      const id = btn.dataset.launcherCertTrust ?? '';
      if (!id || !state.bridge.trustLauncherCertificate) return;
      btn.disabled = true;
      try {
        state.launcherCertificates = await state.bridge.trustLauncherCertificate(id);
      } catch (error) {
        showToast(actionFailedMessage('Sign-in certificates', error), 'error');
      }
      render(root, state);
    });
  });
  return section;
}

/**
 * Launcher certificates: a launcher whose browser sign-in posts back to its
 * own loopback HTTPS server (Battle.net) made a certificate only Windows
 * trusts, so Safari drops the result. Trusting it on this Mac is the user's
 * call: it changes their keychain, and macOS asks for their password.
 */
function launcherCertificatesHTML(certificates: LauncherCertificatesInfo['certificates']): string {
  const rows = certificates
    .map((cert) => {
      const status = trText(cert.status === 'trusted' ? '신뢰함' : '아직 신뢰하지 않음');
      const action =
        cert.status === 'untrusted'
          ? `<button type="button" class="btn-sm" data-launcher-cert-trust="${esc(cert.id)}" data-testid="launcher-cert-trust-${esc(cert.id)}">${esc(trText('신뢰하기'))}</button>`
          : '';
      return `
        <div class="storage-line" data-testid="launcher-cert-${esc(cert.id)}" title="${esc(cert.hostname)}">
          <span class="storage-line-label">${esc(cert.launcher)}</span>
          <span class="storage-line-value"><span data-testid="launcher-cert-status-${esc(cert.id)}">${esc(status)}</span> ${action}</span>
        </div>`;
    })
    .join('');
  return `
    <div class="system-section-head" data-testid="launcher-certificates">
      <h3 class="system-section-title">${esc(trText('로그인 인증서'))}</h3>
      <div class="system-section-sub">${esc(trText('Safari 같은 Mac 브라우저가 런처로 로그인 결과를 보낼 수 있도록, 런처가 만든 인증서를 이 Mac에서 신뢰합니다. 그 런처 주소에만 적용되고, macOS가 암호를 묻습니다.'))}</div>
    </div>
    <div class="storage-split">${rows}</div>
  `;
}

/**
 * What happened to a launcher link macOS handed Exevery, as a toast: the
 * user is in their browser, and this is the only word they get.
 */
export function launcherLinkToast(event: { status?: string; launcher?: string }): void {
  const launcher = typeof event.launcher === 'string' ? event.launcher : 'Launcher';
  switch (event.status) {
    case 'forwarded':
      showToast(trText(`${launcher}: 링크를 넘겼습니다.`));
      break;
    case 'launching':
      showToast(trText(`${launcher}: 실행하는 중입니다. 준비되면 링크를 넘깁니다.`));
      break;
    case 'no_handler':
      showToast(trText(`${launcher}: 이 링크를 받을 Windows 앱이 설치되어 있지 않습니다.`), 'error');
      break;
    case 'failed':
      showToast(trText(`${launcher}: 링크를 넘기지 못했습니다.`), 'error');
      break;
  }
}

function renderHelpSection(state: AppState, root: HTMLElement): HTMLElement {
  const section = document.createElement('section');
  section.className = 'system-section';
  section.dataset.testid = 'help-section';
  section.innerHTML = `
    <div class="system-section-head">
      <h2 class="system-section-title">도움말 및 진단</h2>
      <div class="system-section-sub">문제가 생겼을 때 로그를 확인하거나 지원팀에 리포트를 보냅니다.</div>
    </div>
    <div class="settings-row-actions">
      <button type="button" class="btn-sm" data-testid="settings-open-help">${esc(trText('Open Help'))}</button>
      <button type="button" class="btn-sm" data-action="open-start-guide" data-testid="settings-open-start-guide">${esc(trText('Show the start guide'))}</button>
      <button type="button" class="btn-sm" data-action="open-diagnostics" data-testid="settings-open-diagnostics">진단 로그 열기</button>
    </div>
  `;
  section.querySelector('[data-testid="settings-open-help"]')!.addEventListener('click', () => openHelp(state, root));
  section.querySelector('[data-action="open-start-guide"]')?.addEventListener('click', () => openStartGuide(state, root));
  section.querySelector<HTMLButtonElement>('[data-action="open-diagnostics"]')?.addEventListener('click', () => openDiagnosticLog(state, root));
  return section;
}

export function openDiagnosticLog(state: AppState, root: HTMLElement): void {
  state.liveLogDrawerOpen = true;
  state.liveLogInstanceId = undefined;
  state.liveLogEntries = undefined;
  state.liveLogPaused = false;
  void refreshLiveDiagnosticLogs(state, root);
  render(root, state);
}

function renderOpenSourceNoticesSection(state: AppState, root: HTMLElement): HTMLElement {
  const section = document.createElement('section');
  section.className = 'system-section open-source-notices-section';
  section.dataset.testid = 'open-source-notices-section';

  const isOpen = state.openSourceNoticesOpen === true;
  const isLoading = state.openSourceNoticesLoading === true;
  const btnLabel = isOpen ? '오픈소스 라이선스 고지 닫기' : '오픈소스 라이선스 고지 보기';

  const bodyHtml = isOpen
    ? isLoading
      ? `<div class="envs-empty" data-testid="open-source-notices-loading">불러오는 중…</div>`
      : state.openSourceNoticesError
        ? `<div class="action-feedback is-error" data-testid="open-source-notices-error">${esc(state.openSourceNoticesError)}</div>`
        : `
          ${state.openSourceNoticesPath ? `<div class="info-row" style="margin-top:8px"><span class="info-key">File</span><span class="info-val"><code>${esc(state.openSourceNoticesPath)}</code></span></div>` : ''}
          <pre class="open-source-notices-pre" data-testid="open-source-notices-content" style="margin-top:10px;max-height:360px;overflow:auto;padding:12px;border-radius:8px;background:var(--surface-2, rgba(0,0,0,0.06));font-size:var(--ex-fs-sm);line-height:1.5;white-space:pre-wrap;word-break:break-word"><code>${esc(state.openSourceNoticesMarkdown ?? '')}</code></pre>
        `
    : '';

  const about = getBrandAbout();
  section.innerHTML = `
    <div class="system-section-head">
      <h2 class="system-section-title">오픈소스 라이선스 고지</h2>
      ${about ? `<div class="system-section-sub" data-testid="edition-about">${esc(trText(about))}</div>` : ''}
      <div class="system-section-sub">포함된 오픈소스 구성 요소(FEX-Emu, Wine, DXMT 등)의 라이선스 고지입니다.</div>
    </div>
    <div class="product-actions" style="margin-top:8px">
      <button type="button" class="btn-sm" data-action="toggle-open-source-notices" data-testid="open-source-notices-toggle"${isLoading ? ' disabled' : ''}>${esc(btnLabel)}</button>
    </div>
    ${bodyHtml}
  `;

  section.querySelector<HTMLButtonElement>('[data-action="toggle-open-source-notices"]')?.addEventListener('click', async () => {
    if (state.openSourceNoticesOpen) {
      state.openSourceNoticesOpen = false;
      render(root, state);
      return;
    }
    state.openSourceNoticesOpen = true;
    if (!state.openSourceNoticesMarkdown && state.bridge.getOpenSourceNotices) {
      state.openSourceNoticesLoading = true;
      state.openSourceNoticesError = undefined;
      render(root, state);
      try {
        const res = await state.bridge.getOpenSourceNotices();
        state.openSourceNoticesMarkdown = res.markdown;
        state.openSourceNoticesPath = res.path ?? null;
      } catch (err) {
        state.openSourceNoticesError = friendlyErrorMessage(err);
      } finally {
        state.openSourceNoticesLoading = false;
      }
    }
    render(root, state);
  });

  return section;
}

function renderLanguageSection(state: AppState, root: HTMLElement): HTMLElement {
  const section = document.createElement('section');
  section.className = 'system-section language-section';
  section.dataset.testid = 'language-section';

  const curLoc = getLocale();
  const curPref = getLocalePreference();
  const optionsHtml = LOCALE_OPTIONS.map((opt) => {
    const displayLabel = opt.code === 'auto' ? trText('Auto (System)', curLoc) : opt.label;
    return `<option value="${opt.code}"${curPref === opt.code ? ' selected' : ''}>${esc(displayLabel)}</option>`;
  }).join('');

  section.innerHTML = `
    <div class="system-section-head">
      <h2 class="system-section-title">${esc(t().system.languageTitle)}</h2>
      <div class="system-section-sub">${esc(t().system.languageSub)}</div>
    </div>
    <select class="detail-inline-select language-picker-select" data-system-locale-select data-testid="system-locale-select" aria-label="${esc(t().system.languageTitle)}">
      ${optionsHtml}
    </select>
  `;

  section.querySelector<HTMLSelectElement>('[data-system-locale-select]')?.addEventListener('change', (ev) => {
    const nextLoc = (ev.target as HTMLSelectElement).value as LocalePreference | LocaleInput;
    if (!nextLoc || nextLoc === getLocalePreference()) return;
    setLocale(nextLoc, true);
    render(root, state);
  });

  return section;
}

/** Whether Storage is on screen: on the settings page, or on a screen of its own that has it. */
const showsStorage = (state: AppState): boolean =>
  (state.activePage === 'system' || !!state.ownScreen) && state.settingsCategory === 'storage';

// A review starts before the asynchronous plan. A late response must never
// restore approval after leaving Storage, refreshing disks or editing a draft.
const imageReviews = new WeakMap<AppState, { image: StorageLocation; controller: AbortController }>();

function cancelImageReview(state: AppState): void {
  imageReviews.get(state)?.controller.abort();
  imageReviews.delete(state);
  state.storageImageConfirmation = undefined;
}

export function checkStorageReview(state: AppState): void {
  const review = imageReviews.get(state);
  if (!review) return;
  const maintenance = state.storageImageMaintenance;
  if (!showsStorage(state) || !state.storageLocations?.includes(review.image)
    || state.storageLocationsLoading || !maintenance || maintenance.busy || maintenance.recovery
    || review.image.image_volumes?.some(v => maintenance.hostingExeveryMounts?.includes(v.mount_path))) {
    cancelImageReview(state);
  }
}

function refreshStorageView(state: AppState, root: HTMLElement): void {
  if (showsStorage(state)) refreshView(root, state);
}

function updateStorageVolumes(state: AppState, root: HTMLElement, refresh = false): void {
  cancelImageReview(state);
  const redraw = () => refreshStorageView(state, root);
  if (!state.storageVolumesLoading) void refreshStorageVolumes(state).then(redraw);
  if (!state.storageLocationsLoading) void refreshStorageLocations(state, refresh).then(redraw);
  render(root, state);
}

const STORAGE_LOCATION_LABELS: Record<StorageLocation['category'], string> = {
  app: 'Exevery app',
  'app-data': 'App data',
  cache: 'Cache',
  runtime: 'Windows runtime',
  environments: 'Windows environments',
  windows: 'Shared Windows setup',
  games: 'Registered game files',
  'disk-image': 'Disk image',
};

function renderVolumeLocations(state: AppState, mount: string, locations: StorageLocation[]): string {
  if (!state.storageLocations) {
    const status = state.storageLocationsError ? 'Storage usage is unavailable.' : 'Reading Exevery locations…';
    return `<p class="storage-volume-note">${esc(trText(status))}</p>`;
  }
  if (!locations.length) return '';
  const measured = locations.flatMap(({ bytes }) => bytes == null ? [] : [bytes]);
  const total = measured.reduce((sum, bytes) => sum + bytes, 0);
  return `
    <details class="storage-location-details" data-storage-mount="${esc(mount)}"${state.openStorageVolumes?.has(mount) ? ' open' : ''}>
      <summary>
        <span>${esc(trText('Estimated Exevery usage'))}</span>
        <strong data-testid="exevery-drive-usage">${measured.length ? esc(formatVolumeBytes(total)) : '—'}</strong>
      </summary>
      <ul class="storage-location-list">
        ${locations.map(({ category, path, bytes }) => `<li>
          <span>${esc(trText(STORAGE_LOCATION_LABELS[category]))}</span>
          <strong>${bytes == null ? '—' : esc(formatVolumeBytes(bytes))}</strong>
          <code translate="no">${esc(path)}</code>
        </li>`).join('')}
      </ul>
      <p class="storage-line-note">${esc(trText('Measured for tracked folders. Shared APFS blocks and untracked files may be outside this figure.'))}</p>
      ${measured.length < locations.length ? `<p class="storage-line-note">${esc(trText('Some folders could not be measured.'))}</p>` : ''}
    </details>`;
}

const storageImageHostingExevery = 'Exevery is running from this image or keeps its settings here. Quit Exevery before changing this image.';

function renderStorageImage(state: AppState, image: StorageLocation, byMount: Map<string, StorageLocation[]>): string {
  const key = image.path;
  const volumes = image.image_volumes ?? [];
  const name = volumes[0]?.mount_path.split('/').pop() || key.split('/').pop();
  const maintenance = state.storageImageMaintenance;
  const hostsExevery = volumes.some(({ mount_path }) => maintenance?.hostingExeveryMounts?.includes(mount_path));
  const disabled = !maintenance || maintenance.busy || state.storageImageAction || maintenance.recovery || state.storageLocationsLoading;
  const draft = state.storageImageDrafts?.[key] ?? (
    volumes.length === 1 ? String(Math.ceil(volumes[0].total_bytes / 1e6) / 1000) : ''
  );
  return `
    <article class="storage-image" data-testid="storage-image">
      <div class="storage-image-head">
        <div>
          <div class="storage-image-kind">${esc(trText('Disk image'))}</div>
          <h4 translate="no">${esc(name ?? key)}</h4>
        </div>
        <div class="storage-image-host">
          <span>${esc(trText('Size on this drive'))}</span>
          <strong data-testid="exevery-drive-images">${image.bytes == null ? '—' : esc(formatVolumeBytes(image.bytes))}</strong>
        </div>
      </div>
      <p class="storage-volume-note">${esc(trText('macOS opens this file as a separate volume where Exevery can store apps and games.'))}</p>
      ${volumes.map(({ mount_path, total_bytes, free_bytes }) => `
        <div class="storage-image-capacity">
          ${volumes.length > 1 ? `<span class="storage-image-mount" translate="no">${esc(mount_path)}</span>` : ''}
          <div><span>${esc(trText('Free inside image'))}</span><strong data-testid="storage-image-free">${esc(formatVolumeBytes(free_bytes))}</strong></div>
          <div><span>${esc(trText('Image capacity limit'))}</span><strong data-testid="storage-image-limit">${esc(formatVolumeBytes(total_bytes))}</strong></div>
          <div class="storage-volume-bar" aria-hidden="true"><span style="width: ${(total_bytes - free_bytes) / total_bytes * 100}%"></span></div>
        </div>`).join('')}
      <details class="storage-image-details" data-storage-mount="${esc(key)}"${state.openStorageVolumes?.has(key) ? ' open' : ''}>
        <summary data-testid="storage-image-manage">${esc(trText('Manage disk image'))}</summary>
        <code class="storage-image-path" translate="no">${esc(key)}</code>
        <p class="storage-volume-note">${esc(trText('Deleting the image file deletes everything inside it, including apps, games, and saves.'))}</p>
        <div class="storage-image-actions">
          ${state.bridge.revealStorageImage ? `<button type="button" class="btn-sm" data-storage-action="reveal" data-path="${esc(key)}">${esc(trText('Show image in Finder'))}</button>` : ''}
          ${state.bridge.openInFinder ? volumes.map(({ mount_path }) => `<button type="button" class="btn-sm" data-storage-action="browse" data-path="${esc(mount_path)}"
            ${volumes.length > 1 ? `aria-label="${esc(trText('Open files inside image'))} · ${esc(mount_path)}"` : ''}>${esc(trText('Open files inside image'))}</button>`).join('') : ''}
        </div>
        ${hostsExevery ? `<p class="storage-volume-note" data-testid="storage-image-hosting-exevery">${esc(trText(storageImageHostingExevery))}</p>`
          : state.bridge.changeStorageImage ? `
          <dl class="storage-image-help">
            <div>
              <dt>${esc(trText('Change image capacity'))}</dt>
              <dd>${esc(trText('Set the maximum capacity. The image grows to that limit as you add files and uses space on this drive.'))}</dd>
              ${!maintenance || maintenance.canResize ? `
                <form class="storage-image-resize" data-storage-resize data-path="${esc(key)}">
                  <label>
                    <span>${esc(trText('New capacity in GB'))}</span>
                    <input type="number" min="0.001" step="0.001" required value="${esc(draft)}" data-testid="storage-image-capacity-input"${disabled ? ' disabled' : ''}>
                  </label>
                  <button type="submit" class="btn-primary btn-sm" data-testid="storage-image-resize"${disabled ? ' disabled' : ''}>${esc(trText('Apply capacity'))}</button>
                </form>` : `<p class="storage-volume-note">${esc(trText('This macOS version does not support disk image resizing.'))}</p>`}
            </div>
            <div>
              <dt>${esc(trText('Return space to the drive'))}</dt>
              <dd>${esc(trText('Delete files you no longer need from inside the image first. Exevery can then return unused space to the drive. The amount recovered can vary.'))}</dd>
              <button type="button" class="btn-sm" data-storage-action="compact" data-path="${esc(key)}" data-testid="storage-image-compact"${disabled ? ' disabled' : ''}>${esc(trText('Reclaim space'))}</button>
            </div>
          </dl>
          <p class="storage-volume-note">${esc(trText('Close apps and files using this volume first. Exevery reconnects it after the operation.'))}</p>
          ${state.storageImageConfirmation?.change.path === key ? `
            <div class="storage-volume-note" role="group" aria-label="Confirm disk image change" data-testid="storage-image-confirmation">
              <p>${esc(trText('Exevery will temporarily disconnect these volumes and reconnect them at their original locations.'))}</p>
              ${state.storageImageConfirmation.change.operation === 'resize' ? `<p>${esc(trText('Change image capacity'))} · ${esc(formatVolumeBytes(state.storageImageConfirmation.change.sizeBytes))}</p>` : ''}
              ${state.storageImageConfirmation.images.length ? `<ul>${state.storageImageConfirmation.images
                .map(({ mountPath }) => `<li translate="no">${esc(mountPath)}</li>`).join('')}</ul>` : ''}
              <button type="button" class="btn-primary btn-sm" data-storage-action="confirm-change" data-testid="storage-image-confirm-change" data-path="${esc(key)}">Disconnect and continue</button>
              <button type="button" class="btn-sm" data-storage-action="cancel-change" data-path="${esc(key)}">Cancel</button>
            </div>` : ''}
          ${state.storageImageAction?.path === key ? `<p role="status" data-testid="storage-image-progress">${esc(trText('Managing disk image…'))}</p>` : ''}
        ` : ''}
        ${volumes.map(({ mount_path }) => renderVolumeLocations(state, mount_path, byMount.get(mount_path) ?? [])).join('')}
      </details>
    </article>`;
}

function renderVolumeContents(state: AppState, mount: string, byMount: Map<string, StorageLocation[]>): string {
  const locations = byMount.get(mount) ?? [];
  if (state.storageLocations && !locations.length) {
    return `<p class="storage-volume-note">${esc(trText('No tracked Exevery folders on this drive.'))}</p>`;
  }
  return renderVolumeLocations(state, mount, locations.filter(({ category }) => category !== 'disk-image'))
    + locations.filter(({ category }) => category === 'disk-image').map((image) => renderStorageImage(state, image, byMount)).join('');
}

function renderStorageSection(state: AppState, root: HTMLElement): HTMLElement {
  const section = document.createElement('section');
  section.className = 'system-section';
  section.dataset.testid = 'storage-section';
  const volumes = state.storageVolumes ?? [];
  const byMount = new Map<string, StorageLocation[]>();
  for (const location of state.storageLocations ?? []) {
    const rows = byMount.get(location.mount_path) ?? [];
    rows.push(location);
    byMount.set(location.mount_path, rows);
  }
  const imageMounts = new Set((state.storageLocations ?? []).flatMap((entry) => entry.image_volumes?.map((volume) => volume.mount_path) ?? []));
  const physicalVolumes = volumes.filter(({ mountPath }) => !imageMounts.has(mountPath));
  const cards = physicalVolumes.map(({ id, name, mountPath, totalBytes, freeBytes }) => {
    const usedBytes = totalBytes - freeBytes;
    const imageBytes = Math.min(usedBytes, (byMount.get(mountPath) ?? [])
      .filter(({ category }) => category === 'disk-image')
      .reduce((bytes, image) => bytes + (image.bytes ?? 0), 0));
    return `
      <div class="storage-volume" data-testid="storage-volume-${esc(id)}">
        <h3>${id === 'mac' ? esc(trText('Mac 저장 공간')) : `<span translate="no">${esc(name)}</span>`}</h3>
        <div class="storage-volume-bar" aria-hidden="true">
          <span style="width: ${(usedBytes - imageBytes) / totalBytes * 100}%"></span>
          ${imageBytes ? `<span class="storage-image-band" style="width: ${imageBytes / totalBytes * 100}%"></span>` : ''}
        </div>
        <dl class="storage-volume-capacities">
          <div><dt>${esc(trText('Total capacity'))}</dt><dd data-testid="storage-capacity-total">${esc(formatVolumeBytes(totalBytes))}</dd></div>
          <div><dt>${esc(trText('Used space'))}</dt><dd data-testid="storage-capacity-used">${esc(formatVolumeBytes(usedBytes))}</dd></div>
          <div><dt>${esc(trText('Free space'))}</dt><dd data-testid="storage-capacity-free">${esc(formatVolumeBytes(freeBytes))}</dd></div>
        </dl>
        ${renderVolumeContents(state, mountPath, byMount)}
      </div>`;
  }).join('');
  const displayedMounts = new Set(physicalVolumes.map(({ mountPath }) => mountPath));
  const extraMounts = [...byMount.keys()].filter((mount) => !displayedMounts.has(mount) && !imageMounts.has(mount)).map((mount) => `
    <div class="storage-volume">
      <h3 translate="no">${esc(mount)}</h3>
      ${renderVolumeContents(state, mount, byMount)}
    </div>`).join('');
  const status = state.storageVolumesError ? 'Storage usage is unavailable.' : 'Reading storage usage…';
  section.innerHTML = `
    <div class="system-section-head storage-volume-head">
      <h2 class="system-section-title">저장 공간</h2>
      ${state.bridge.storageBundles ? `<button type="button" class="btn-sm" data-testid="storage-locations">${esc(trText('Storage locations'))}…</button>` : ''}
      ${state.bridge.getStorageVolumes ? `<button type="button" class="btn-sm" data-testid="storage-volumes-refresh"
        aria-disabled="${Boolean(state.storageVolumesLoading || state.storageLocationsLoading || state.storageImageAction)}">${esc(trText('새로고침'))}</button>` : ''}
    </div>
    ${state.storageImageMaintenance?.recovery ? `
      <div class="storage-cleanup-entry" role="status">
        <div>
          <h3>${esc(trText('Disk image needs to reconnect'))}</h3>
          <code translate="no">${esc(state.storageImageMaintenance.recovery.path)}</code>
        </div>
        <button type="button" class="btn-sm" data-storage-action="reconnect" data-path="${esc(state.storageImageMaintenance.recovery.path)}"
          ${state.storageImageAction || state.storageImageMaintenance.busy ? ' disabled' : ''}>${esc(trText('Reconnect image'))}</button>
      </div>` : ''}
    <div class="storage-volumes" data-testid="storage-volumes" aria-busy="${Boolean(state.storageVolumesLoading)}">
      ${cards || `<p class="system-section-sub" role="status">${esc(trText(status))}</p>`}
      ${extraMounts}
    </div>
    <div class="storage-cleanup-entry">
      <div>
        <h3>${esc(trText('Free up space'))}</h3>
        <p>${esc(trText('For an individual game, uninstall it from its launcher. For a Windows app and its local data, review installed apps below.'))}</p>
      </div>
      <button type="button" class="btn-sm" data-storage-action="cleanup" data-testid="storage-go-cleanup">${esc(trText('Manage installed apps'))}</button>
    </div>
    <details class="advanced-disclosure" data-testid="storage-details"${state.storageDetailsOpen ? ' open' : ''}>
      <summary data-testid="storage-details-summary">${esc(trText('Exevery storage details'))}</summary>
      <div class="storage-details-body"></div>
    </details>`;
  section.querySelector('[data-testid="storage-locations"]')?.addEventListener('click', () =>
    root.querySelector<HTMLButtonElement>('[data-settings-category="bundles"]')?.click());
  section.querySelector('[data-testid="storage-volumes-refresh"]')?.addEventListener('click', () => {
    if (!state.storageImageAction && !state.storageVolumesLoading && !state.storageLocationsLoading) {
      updateStorageVolumes(state, root, true);
    }
  });
  section.querySelectorAll<HTMLDetailsElement>('details[data-storage-mount]').forEach((details) => {
    const mount = details.dataset.storageMount ?? '';
    details.addEventListener('toggle', () => {
      if (!details.isConnected) return;
      const open = state.openStorageVolumes ??= new Set();
      if (details.open) open.add(mount);
      else {
        open.delete(mount);
        if (imageReviews.get(state)?.image.path === mount) {
          cancelImageReview(state);
          details.querySelector('[data-testid="storage-image-confirmation"]')?.remove();
        }
      }
    });
  });
  const details = section.querySelector<HTMLDetailsElement>('[data-testid="storage-details"]')!;
  details.addEventListener('toggle', () => {
    if (details.isConnected) state.storageDetailsOpen = details.open;
  });
  renderStorageDetails(details.querySelector<HTMLElement>('.storage-details-body')!, state, root);
  section.querySelectorAll<HTMLFormElement>('[data-storage-resize]').forEach((form) => {
    const path = form.dataset.path ?? '';
    const input = form.querySelector<HTMLInputElement>('input')!;
    input.addEventListener('input', () => {
      if (!input.isConnected) return;
      (state.storageImageDrafts ??= {})[path] = input.value;
      if (imageReviews.get(state)?.image.path === path) {
        cancelImageReview(state);
        form.closest('details')?.querySelector('[data-testid="storage-image-confirmation"]')?.remove();
      }
    });
    form.addEventListener('submit', (event) => {
      event.preventDefault();
      if (!form.isConnected || !form.closest('details')?.open || !input.validity.valid) return;
      (state.storageImageDrafts ??= {})[path] = input.value;
      const sizeBytes = Math.round(input.valueAsNumber * 1e9);
      if (Number.isSafeInteger(sizeBytes) && sizeBytes > 0) {
        void confirmStorageImageChange(state, root, { operation: 'resize', path, sizeBytes });
      }
    });
  });
  section.querySelectorAll<HTMLButtonElement>('[data-storage-action]').forEach((button) => {
    const displayedReview = state.storageImageConfirmation;
    button.addEventListener('click', async (event) => {
      if (!button.isConnected || !showsStorage(state) || event.detail > 1) return;
      const path = button.dataset.path ?? '';
      try {
        switch (button.dataset.storageAction) {
          case 'cleanup': {
            details.open = true;
            state.storageDetailsOpen = true;
            const target = details.querySelector<HTMLElement>('#storage-installed-apps') ?? details.querySelector('summary');
            target?.scrollIntoView({ block: 'start' });
            target?.focus({ preventScroll: true });
            return;
          }
          case 'reveal':
            await state.bridge.revealStorageImage?.(path);
            break;
          case 'browse':
            await state.bridge.openInFinder?.(path, false);
            break;
          case 'compact':
            await confirmStorageImageChange(state, root, { operation: 'compact', path });
            break;
          case 'confirm-change': {
            checkStorageReview(state);
            const confirmation = state.storageImageConfirmation;
            const panel = button.closest('details');
            const input = panel?.querySelector<HTMLInputElement>('[data-storage-resize] input');
            if (!confirmation || confirmation !== displayedReview || confirmation.change.path !== path
              || !panel?.open || (confirmation.change.operation === 'resize'
                && (!state.storageImageMaintenance?.canResize || !input?.validity.valid
                  || Math.round(input.valueAsNumber * 1e9) !== confirmation.change.sizeBytes))) {
              cancelImageReview(state);
              render(root, state);
              return;
            }
            cancelImageReview(state);
            await changeStorageImage(state, root, { ...confirmation.change, approvedImages: confirmation.images });
            break;
          }
          case 'cancel-change':
            cancelImageReview(state);
            render(root, state);
            break;
          case 'reconnect':
            await changeStorageImage(state, root, { operation: 'reconnect', path });
            break;
        }
      } catch (error) {
        showToast(friendlyErrorMessage(error), 'error');
      }
    });
  });
  return section;
}

async function confirmStorageImageChange(
  state: AppState, root: HTMLElement, change: Exclude<StorageImageChange, { operation: 'plan' }>,
): Promise<void> {
  if (!state.bridge.changeStorageImage || state.storageImageAction || state.storageImageMaintenance?.busy) return;
  const image = state.storageLocations?.find(row => row.category === 'disk-image' && row.path === change.path);
  if (!image || !showsStorage(state) || state.storageLocationsLoading) return;
  cancelImageReview(state);
  const controller = new AbortController();
  imageReviews.set(state, { image, controller });
  document.addEventListener('keydown', event => {
    if (event.key !== 'Escape' || event.defaultPrevented || document.querySelector('dialog[open], [data-notice-panel], [role=menu]:not([hidden])')) return;
    event.preventDefault();
    event.stopPropagation();
    cancelImageReview(state);
    render(root, state);
  }, { signal: controller.signal, capture: true });
  state.storageImageAction = { operation: 'plan', path: change.path };
  render(root, state);
  try {
    const { ok, mountedImages } = await state.bridge.changeStorageImage(state.storageImageAction);
    checkStorageReview(state);
    if (controller.signal.aborted) return;
    if (!ok || !mountedImages?.length || mountedImages[0].path !== change.path
      || mountedImages.some(row => !row.mountPath || !row.identity)) throw new Error('storage_image_nested_open');
    state.storageImageConfirmation = { change, images: mountedImages };
  } catch (error) {
    if (controller.signal.aborted) return;
    cancelImageReview(state);
    showToast(storageImageError(error), 'error');
  } finally {
    state.storageImageAction = undefined;
    if (showsStorage(state)) render(root, state);
  }
}

async function changeStorageImage(
  state: AppState, root: HTMLElement, change: Exclude<StorageImageChange, { operation: 'plan' }>,
): Promise<void> {
  if (!state.bridge.changeStorageImage || state.storageImageAction || state.storageImageMaintenance?.busy) return;
  cancelImageReview(state);
  state.storageImageAction = change;
  render(root, state);
  let message: string;
  let failed = false;
  try {
    const result = await state.bridge.changeStorageImage(change);
    if (change.operation === 'resize') {
      delete state.storageImageDrafts?.[change.path];
      message = trText('Image capacity updated.');
    } else if (change.operation === 'compact') {
      message = result.reclaimedBytes == null ? trText('Space recovery completed.')
        : result.reclaimedBytes > 0 ? `${trText('Space returned to drive')} ${formatVolumeBytes(result.reclaimedBytes)}`
          : trText('No additional space could be recovered.');
    } else {
      message = trText('Disk image reconnected.');
    }
  } catch (error) {
    failed = true;
    message = storageImageError(error);
  }
  // Locations include the reattached image's capacity and maintenance status.
  // Don't report success or offer another resize with the pre-change values.
  state.storageImageAction = undefined;
  await Promise.all([refreshStorageVolumes(state), refreshStorageLocations(state, true)]);
  showToast(message, failed ? 'error' : 'success');
  if (showsStorage(state)) render(root, state);
}

function storageImageError(error: unknown): string {
  const detail = String(error);
  const messages: Record<string, string> = {
    storage_image_nested_open: 'Mounted disk images changed. Review the list and try again.',
    storage_image_in_use: 'Close apps and files using this volume, then try again.',
    storage_image_busy: 'Wait for the current Exevery operation to finish.',
    storage_image_unsupported: 'This image or macOS version does not support this operation.',
    storage_image_hosting_exevery: storageImageHostingExevery,
    storage_image_size_invalid: 'Choose a capacity that can hold the files in the image.',
    storage_image_reconnect_required: 'Reconnect the image from Storage before retrying.',
    storage_image_requires_power: 'Connect your Mac to power before reclaiming space.',
    storage_image_operation_failed: 'macOS could not complete the operation. Check drive space and power, then try again.',
    storage_image_unavailable: 'Reconnect the drive and refresh Storage.',
  };
  const code = Object.keys(messages).find((value) => detail.includes(value));
  if (code === 'storage_image_in_use' && error instanceof Error
    && 'serverMessage' in error && typeof error.serverMessage === 'string') {
    return trText(error.serverMessage);
  }
  return code ? trText(messages[code]) : friendlyErrorMessage(error);
}

function storageMeasurements(state: AppState): string {
  const metrics = state.runtimeMetrics;
  if (!metrics || state.runtimeMetricsError) {
    return `<p class="system-section-sub" role="status">${esc(trText(state.runtimeMetricsError ? 'Storage usage is unavailable.' : 'Reading storage usage…'))}
      ${state.runtimeMetricsError ? `<button type="button" class="btn-sm" data-testid="storage-metrics-retry">${esc(trText('Try again'))}</button>` : ''}</p>`;
  }

  const disk = metrics.disk;
  const layerByLabel = new Map(disk.layers.map((l) => [l.label, l]));
  const runtimeBytes = layerByLabel.get('runtimes')?.bytes ?? 0;
  const windowsBaseBytes = disk.windows_base_bytes ?? 0;
  const instances = disk.instances ?? [];
  const appBytes = instances.reduce((total, instance) => total + (instance.exclusive_bytes ?? 0), 0);
  const storageSegments = [
    { kind: 'runtime', label: 'Windows runtime', bytes: runtimeBytes },
    { kind: 'base', label: 'Shared Windows setup', bytes: windowsBaseBytes },
    { kind: 'apps', label: 'App-only storage', bytes: appBytes },
  ].filter(({ bytes }) => Number.isFinite(bytes) && bytes > 0);
  const measuredBytes = storageSegments.reduce((total, segment) => total + segment.bytes, 0);
  const volumeBreakdown = measuredBytes > 0 ? `
    <section class="storage-split storage-breakdown" aria-labelledby="storage-breakdown-title" data-testid="storage-breakdown">
      <h3 id="storage-breakdown-title">${esc(trText('Measured storage breakdown'))}</h3>
      <div class="storage-breakdown-bar" aria-hidden="true">
        ${storageSegments.map(({ kind, bytes }) => `<span class="storage-segment storage-segment-${kind}" data-storage-kind="${kind}" style="flex-grow: ${bytes / measuredBytes * 100}"></span>`).join('')}
      </div>
      <ul class="storage-breakdown-legend">
        ${storageSegments.map(({ kind, label, bytes }) => `<li data-storage-kind="${kind}">
          <span class="storage-swatch storage-segment-${kind}" aria-hidden="true"></span>
          <span>${esc(trText(label))}</span>
          <strong>${esc(formatBytes(bytes))}</strong>
        </li>`).join('')}
      </ul>
      ${runtimeBytes > 0 ? `<p class="storage-line-note">${esc(trText('한 번 내려받아 모든 앱이 공유합니다.'))}</p>` : ''}
      ${instances.some((instance) => instance.exclusive_bytes == null) ? `<p class="storage-line-note">${esc(trText('Some apps have no separate measurement and are omitted from the bar.'))}</p>` : ''}
    </section>` : '';

  const names = new Map<string, number>();
  for (const e of state.entries) if (e.instance) {
    const name = localizedAppName(e.app, e.instance).trim().toLowerCase();
    names.set(name, (names.get(name) ?? 0) + 1);
  }
  const rows = instances
    .map((inst) => {
      const entry =
        state.entries.find((e) => e.instance?.instance_id === inst.instance_id) ??
        state.entries.find((e) => e.app.slug === inst.instance_id.split('.')[0]);
      const name = entry ? localizedAppName(entry.app, entry.instance) : inst.instance_id;
      const variant = inst.instance_id.split('.').slice(1).join('.');
      const installStatus = entry?.instance && unfinishedInstallLabel(entry.instance);
      const sub = installStatus
        ? `<div class="storage-row-sub storage-row-incomplete">${esc(trText(installStatus))}</div>`
        : inst.incomplete
        ? `<div class="storage-row-sub storage-row-incomplete">${esc(t().confirm.incompleteInstall)}</div>`
        : variant && variant !== 'default'
          ? `<div class="storage-row-sub">${esc(variant)}</div>`
          : '';
      const id = inst.instance_id;
      const exact = entry?.instance?.instance_id === id ? entry : undefined;
      const idle = exact && !isRunningEntry(exact) && !isInstallInProgress(exact) && exact.session.phase !== 'opening';
      const cache = state.shaderReview?.get(id);
      const canClear = (cache?.bytes ?? 0) > 0;
      const hidden = gameShelf(state).isHidden(id);
      const old = Date.parse(exact?.instance?.updated_at ?? '') < Date.now() - 90 * 86400_000;
      const size = inst.exclusive_bytes ?? inst.bytes;
      const sizeLabel = inst.exclusive_bytes == null ? 'Folder size' : 'Space used only by this app';
      const breakdown = [
        old ? trText('Not updated in 90 days') : '',
        exact && (names.get(name.trim().toLowerCase()) ?? 0) > 1 ? trText('Same name in another environment') : '',
        inst.exclusive_bytes != null && inst.bytes !== size ? `${trText('Folder size')} ${formatBytes(inst.bytes)}` : '',
        inst.windows_files_bytes ? `${trText('Windows files')} ${formatBytes(inst.windows_files_bytes)}` : '',
        inst.installer_bytes ? `${trText('Saved installer')} ${formatBytes(inst.installer_bytes)}` : '',
      ].filter(Boolean).join(' · ');
      return `
        <div class="storage-row" data-testid="storage-app-${esc(inst.instance_id)}">
          <div class="storage-row-main">
            <div class="storage-row-name">${esc(name)}</div>
            ${sub}
            ${idle && !isSourceEntry(exact) ? `<button class="btn-text" data-toggle-shelf="${esc(id)}">${esc(trText(hidden ? 'Show in library' : 'Hide and keep files'))}</button>` : ''}
            ${idle && state.bridge.getShaderCache && state.bridge.clearShaderCache ? `<div class="storage-row-sub">
              <button class="btn-text" data-review-cache="${esc(id)}" ${cache?.busy ? 'disabled' : ''}>${esc(trText(canClear ? '비우기' : 'Check cache size'))}</button>
              <span role="status">${cache?.busy ? '…' : cache?.error ? esc(cache.error) : cache?.bytes != null ? esc(trText('셰이더 캐시') + ' · ' + formatBytes(cache.bytes)) : ''}</span>
              ${canClear ? `<div>${esc(trText('게임이 다시 만들기 때문에 비운 뒤 처음 실행할 때 잠시 끊길 수 있습니다.'))}</div>` : ''}
            </div>` : ''}
            ${breakdown ? `<div class="storage-row-sub">${esc(breakdown)}</div>` : ''}
          </div>
          <div class="storage-row-end">
            <div class="storage-row-size" data-testid="storage-size-label"><strong>${esc(formatBytes(size))}</strong><span>${esc(trText(sizeLabel))}</span></div>
            ${exact ? `<button type="button" class="btn-sm" data-storage-environment="${esc(inst.instance_id)}">View environment</button>` : ''}
            <button type="button" class="btn-sm btn-destructive" data-action="storage-delete"
                    data-instance-id="${esc(inst.instance_id)}"
                    data-testid="storage-delete-${esc(inst.instance_id)}"${(exact && environmentInUse(state, exact)) || state.driveDeleting ? ' disabled' : ''}>${esc(trText('Delete app and data'))}</button>
          </div>
        </div>`;
    })
    .join('');

  return `
    <section class="storage-installed" aria-labelledby="storage-installed-apps">
      <h3 id="storage-installed-apps" class="section-label" tabindex="-1">${esc(trText('Windows environments'))}</h3>
      <p class="storage-line-note">${esc(trText('Deleting an app can also remove games and saves stored inside its Windows environment.'))}</p>
      ${settingsFeedbackHTML(state, 'storage-delete', 'storage-delete-feedback')}
      ${instances.length === 0 ? `<div class="storage-empty">설치된 앱이 없습니다.</div>` : rows}
    </section>
    <p class="storage-line-note">${esc(trText('Windows environments can share files on APFS. Folder size includes shared files.'))}</p>

    ${volumeBreakdown}

    <div class="storage-summary">
      <div class="storage-total">${esc(formatBytes(disk.total_bytes))}<span class="storage-total-label"> ${esc(trText('Folder sizes for the storage limit'))}</span></div>
      <div class="storage-quota-edit">
        <label class="storage-quota-label" for="storage-quota-gb">${esc(trText('Exevery install limit'))}</label>
        <input id="storage-quota-gb" class="storage-quota-input" type="text" inputmode="numeric" autocomplete="off"
               data-testid="storage-quota-input"
               value="${esc(state.quotaDraft?.text ?? (disk.quota_bytes > 0 ? String(Math.round(disk.quota_bytes / 1024 ** 3)) : ''))}"
               placeholder="none">
        <span class="storage-quota-unit">GB</span>
        <button type="button" class="btn-sm" data-action="storage-quota-save" data-testid="storage-quota-save">저장</button>
        <span class="storage-quota-hint">${disk.quota_bytes > 0
          ? 'Installs are refused past this. 0 removes it.'
          : 'No limit set. Enter a number to add one.'}</span>
      </div>
      ${settingsFeedbackHTML(state, 'disk-quota', 'storage-quota-feedback')}
    </div>`;
}

function renderStorageDetails(section: HTMLElement, state: AppState, root: HTMLElement): void {
  section.innerHTML = storageMeasurements(state) + renderWindowsRuntimesRow(state)
    + renderWindowsRuntimeUserFilesRow(state) + renderDotnetRow(state);
  const retryWindows = section.querySelector<HTMLButtonElement>('[data-testid="storage-runtimes-retry"]');
  retryWindows?.addEventListener('click', async () => {
    retryWindows.disabled = true;
    await refreshWindowsRuntimes(state);
    if (showsStorage(state)) render(root, state);
  });
  const retry = section.querySelector<HTMLButtonElement>('[data-testid="storage-metrics-retry"]');
  retry?.addEventListener('click', async () => {
    retry.disabled = true;
    await refreshRuntimeMetrics(state);
    if (showsStorage(state)) render(root, state);
  });

  section.querySelectorAll<HTMLButtonElement>('[data-toggle-shelf]').forEach(button => {
    button.onclick = () => {
      const id = button.dataset.toggleShelf!;
      const shelf = gameShelf(state);
      shelf.setHidden(id, !shelf.isHidden(id));
      state.libraryDetailOpen = false;
      render(root, state);
    };
  });
  section.querySelectorAll<HTMLButtonElement>('[data-review-cache]').forEach(button => {
    const id = button.dataset.reviewCache!;
    const clear = (state.shaderReview?.get(id)?.bytes ?? 0) > 0;
    button.onclick = async () => {
      const review = state.shaderReview ??= new Map();
      if (review.get(id)?.busy || !button.isConnected) return;
      review.set(id, { busy:true });
      render(root, state);
      try {
        const result = await (clear ? state.bridge.clearShaderCache!(id) : state.bridge.getShaderCache!(id));
        if (!result.ok || result.instance_id !== id) throw new Error(trText('Storage usage is unavailable.'));
        review.set(id, { busy:false, bytes:result.bytes });
        if (clear) {
          await refreshRuntimeMetrics(state);
          updateStorageVolumes(state, root, true);
        }
      } catch (err) { review.set(id, {busy:false, error:friendlyErrorMessage(err)}); }
      render(root, state);
    };
  });
  section.querySelectorAll<HTMLButtonElement>('[data-storage-environment]').forEach((button) => {
    button.addEventListener('click', () => {
      state.selectedContainerInstanceId = button.dataset.storageEnvironment;
      state.activePage = 'containers';
      render(root, state);
    });
  });
  section.querySelectorAll<HTMLButtonElement>('[data-action="storage-delete"]').forEach((button) => {
    button.addEventListener('click', () => {
      const instanceId = button.dataset.instanceId;
      if (instanceId) void deleteFromStorage(state, root, instanceId, button);
    });
  });

  section.querySelector<HTMLButtonElement>('[data-testid="dotnet-get"]')?.addEventListener('click', (event) => {
    event.preventDefault();
    (event.currentTarget as HTMLButtonElement).disabled = true;
    void followRuntimePreparation(state, root, true);
  });
  const dotnetToggle = section.querySelector<HTMLInputElement>('[data-testid="dotnet-toggle"]');
  dotnetToggle?.addEventListener('change', () => {
    void saveDotnet(state, root, dotnetToggle.checked, dotnetToggle);
  });
  const getPacks = section.querySelector<HTMLButtonElement>('[data-download-runtimes]');
  if (getPacks) getPacks.onclick = async () => {
    const info = state.windowsRuntimes;
    const urls = info?.packs.filter(p => p.common && !p.ready).flatMap(p => p.urls ?? []);
    const current = () => getPacks.isConnected && info === state.windowsRuntimes;
    if (!urls?.length || !await confirmOperation(getPacks, trText('자주 쓰는 Windows 런타임'), trText('받기'), urls.join('\n'), current) || !current()) return;
    getPacks.disabled = true;
    try { await state.bridge.downloadWindowsRuntimes!(); }
    catch { state.windowsRuntimesError = true; }
    finally { getPacks.disabled = false; }
  };
  const runtimesToggle = section.querySelector<HTMLInputElement>('[data-testid="windows-runtimes-toggle"]');
  if (runtimesToggle) {
    runtimesToggle.addEventListener('change', () => {
      void saveWindowsRuntimes(state, root, runtimesToggle.checked, runtimesToggle);
    });
  }

  section.querySelector<HTMLButtonElement>('[data-action="windows-runtime-user-file-add"]')?.addEventListener('click', () => {
    void addWindowsRuntimeUserFile(state, root);
  });
  section.querySelectorAll<HTMLButtonElement>('[data-action="windows-runtime-user-file-remove"]').forEach((button) => {
    const file = state.windowsRuntimes?.user_files?.find(f => f.name === button.dataset.name && f.arch === button.dataset.arch);
    button.addEventListener('click', event => {
      if (file && event.detail <= 1) void removeWindowsRuntimeUserFile(state, root, button, file);
    });
  });

  const quotaInput = section.querySelector<HTMLInputElement>('[data-testid="storage-quota-input"]');
  const quotaSave = section.querySelector<HTMLButtonElement>('[data-action="storage-quota-save"]');
  if (quotaInput && quotaSave) {
    if (!state.bridge.setDiskQuotaGB) {
      // An older shell has no route for it: say so instead of failing on click.
      quotaSave.disabled = true;
      quotaInput.disabled = true;
      quotaSave.title = 'This version of the Exevery app cannot change the limit.';
    } else {
      const original = state.runtimeMetrics?.disk.quota_bytes ?? 0;
      quotaInput.disabled = quotaSave.disabled = !!state.savingQuota;
      quotaInput.addEventListener('input', () => {
        if (quotaInput.isConnected && !state.savingQuota) {
          state.quotaDraft = { text: quotaInput.value, original };
          setSettingsFeedback(state, 'disk-quota', '');
          section.querySelector('[data-testid="storage-quota-feedback"]')?.remove();
        }
      });
      quotaSave.addEventListener('click', event => {
        if (event.detail > 1 || !quotaSave.isConnected || state.savingQuota) return;
        void saveDiskQuota(state, root, quotaInput.value, original);
      });
    }
  }
}

const changingRuntimes = new WeakSet<AppState>();

function renderWindowsRuntimesRow(state: AppState): string {
  const info = state.windowsRuntimes;
  if (state.windowsRuntimesError && !info) {
    return `<p class="system-section-sub" role="status">${esc(trText('Common Windows runtimes failed.'))}
      <button type="button" class="btn-sm" data-testid="storage-runtimes-retry">${esc(trText('Try again'))}</button></p>`;
  }
  if (!info || !state.bridge.setWindowsRuntimesEnabled) return '';
  const common = info.packs.filter(p => p.common !== false);
  const ready = common.length > 0 && common.every(p => p.ready);
  const status = !info.enabled ? '' : ready ? 'Downloaded' : 'Not downloaded yet';
  return `
    <div class="storage-split" data-testid="windows-runtimes-row">
      <label class="storage-line">
        <span class="storage-line-label">
          <input type="checkbox" role="switch" data-testid="windows-runtimes-toggle"${changingRuntimes.has(state) ? ' disabled' : ''}${info.enabled ? ' checked' : ''}>
          <span>자주 쓰는 Windows 런타임</span>
        </span>
        <span class="storage-line-value" data-testid="windows-runtimes-status">${esc(status)}</span>
      </label>
      ${info.enabled && !ready && state.bridge.downloadWindowsRuntimes && common.some(p => p.urls?.length)
        ? `<button type="button" class="btn-sm" data-download-runtimes>${esc(trText('받기'))}</button>` : ''}
      <div class="storage-line-note">Visual C++ 6 (MFC42), downloaded from Microsoft and given to every app. Older Windows apps expect it to be there.</div>
    </div>`;
}

/**
 * Microsoft .NET Framework 4.8 in every new app, in place of Wine Mono:
 * downloaded from Microsoft once and kept as a base new apps are copied
 * from. Some .NET programs (launchers' sign-in helpers, protected tools) do
 * not run on Wine Mono.
 */
function renderDotnetRow(state: AppState): string {
  const info = state.dotnet;
  if (!info || !state.bridge.setDotnetEnabled) return '';
  const status = !info.enabled ? '' : info.base_ready ? '준비됨' : info.downloads_ready ? '준비 중' : '없음';
  return `
    <div class="storage-split" data-testid="dotnet-row">
      <label class="storage-line">
        <span class="storage-line-label">
          <input type="checkbox" role="switch" data-testid="dotnet-toggle"${info.enabled ? ' checked' : ''}>
          <span>새 앱에 Microsoft .NET Framework 넣기</span>
        </span>
        <span class="storage-line-value" data-testid="dotnet-status">${esc(status)}</span>
        ${info.enabled && !info.base_ready && state.runtimePreparation?.state === 'ready' ? '<button type="button" class="btn-sm" data-testid="dotnet-get">받기</button>' : ''}
      </label>
      <div class="storage-line-note">새로 추가하는 앱에 Microsoft .NET Framework 4.8을 넣어 둡니다. 처음 한 번 Microsoft에서 받아 준비해 두고(약 170MB), 그 뒤로는 앱을 추가할 때 바로 들어갑니다. 끄면 Wine Mono를 씁니다. 이미 있는 앱은 Windows 환경 화면에서 넣을 수 있습니다.</div>
    </div>`;
}

async function saveDotnet(state: AppState, root: HTMLElement, enabled: boolean, toggle: HTMLInputElement): Promise<void> {
  if (!state.bridge.setDotnetEnabled) return;
  toggle.disabled = true;
  try {
    state.dotnet = await state.bridge.setDotnetEnabled(enabled);
    showToast(enabled ? '켰습니다.' : '껐습니다. 이미 넣은 앱은 그대로 둡니다.');
  } catch (error) {
    showToast(actionFailedMessage('Microsoft .NET', error), 'error');
  } finally {
    toggle.disabled = false;
    render(root, state);
  }
}

/**
 * DLLs a real Windows carries that have no download Exevery can point at, such
 * as Visual Basic 6's language resources. The user adds them from their own
 * Windows or an app's installer; core gives them to every app where Wine has no
 * such file.
 */
function renderWindowsRuntimeUserFilesRow(state: AppState): string {
  const info = state.windowsRuntimes;
  if (!info) return '';
  const busy = changingRuntimes.has(state);
  const canAdd = state.bridge.addWindowsRuntimeUserFile && state.bridge.selectFile;
  const files = info.user_files ?? [];
  const list = files.length
    ? files
        .map(
          (f) => `
        <div class="storage-line" data-testid="windows-runtime-user-file">
          <span class="storage-line-label"><code>${esc(f.name)}</code> <span class="muted">(${esc(f.arch)})</span></span>
          <span class="storage-line-value">
            <button type="button" class="btn-sm" data-action="windows-runtime-user-file-remove" data-name="${esc(f.name)}" data-arch="${esc(f.arch)}"
              ${busy || !state.bridge.removeWindowsRuntimeUserFile || !/^[a-f0-9]{64}$/.test(f.sha256) ? 'disabled' : ''}>제거</button>
          </span>
        </div>`
        )
        .join('')
    : '<div class="storage-line-note" data-testid="windows-runtime-user-files-empty">추가한 파일이 없습니다.</div>';
  return `
    <div class="storage-split" data-testid="windows-runtime-user-files-row">
      <div class="storage-line">
        <span class="storage-line-label"><span>직접 추가한 런타임 파일</span></span>
        <span class="storage-line-value">
          <button type="button" class="btn-sm" data-action="windows-runtime-user-file-add" data-testid="windows-runtime-user-file-add"${!canAdd || busy ? ' disabled' : ''}>DLL 파일 추가…</button>
        </span>
      </div>
      <div class="storage-line-note">DLLs a real Windows has that Exevery cannot download, such as vb6ko.dll for Visual Basic 6 apps in Korean. Add them from your own Windows or an app's installer. Every app gets them; Wine's own files are never replaced.</div>
      ${list}
    </div>`;
}

async function addWindowsRuntimeUserFile(state: AppState, root: HTMLElement): Promise<void> {
  if (!state.bridge.selectFile || !state.bridge.addWindowsRuntimeUserFile || changingRuntimes.has(state)) return;
  changingRuntimes.add(state);
  try {
    const picked = await state.bridge.selectFile();
    if (picked.cancelled || !picked.path || !showsStorage(state)) return;
    state.windowsRuntimes = await state.bridge.addWindowsRuntimeUserFile(picked.path);
    showToast('Added. Apps get it the next time they open.');
  } catch (error) {
    showToast(actionFailedMessage('Add runtime file', error), 'error');
  } finally {
    changingRuntimes.delete(state);
    if (showsStorage(state)) render(root, state);
  }
}

async function removeWindowsRuntimeUserFile(
  state: AppState,
  root: HTMLElement,
  button: HTMLButtonElement,
  { name, arch, sha256 }: WindowsRuntimeUserFile,
): Promise<void> {
  if (!state.bridge.removeWindowsRuntimeUserFile) return;
  const current = () => showsStorage(state) && !changingRuntimes.has(state)
    && !!button.closest('details')?.open && !!state.windowsRuntimes?.user_files?.some(file =>
      file.name === name && file.arch === arch && file.sha256 === sha256);
  if (!await confirmOperation(button, `${name} · ${arch}`, trText('Remove'), trText('Remove this shared DLL for all apps? Apps that already received a copy keep it.'), current)
    || !current()) return;
  changingRuntimes.add(state);
  button.disabled = true;
  try {
    state.windowsRuntimes = await state.bridge.removeWindowsRuntimeUserFile(name, arch, sha256);
    showToast('Removed. Apps that already have it keep it.');
  } catch (error) {
    showToast(actionFailedMessage('Remove runtime file', error), 'error');
    await refreshWindowsRuntimes(state);
  } finally {
    changingRuntimes.delete(state);
    if (showsStorage(state)) render(root, state);
  }
}

async function saveWindowsRuntimes(
  state: AppState,
  root: HTMLElement,
  enabled: boolean,
  toggle: HTMLInputElement
): Promise<void> {
  if (!state.bridge.setWindowsRuntimesEnabled || changingRuntimes.has(state)) {
    toggle.checked = !!state.windowsRuntimes?.enabled;
    return;
  }
  changingRuntimes.add(state);
  toggle.disabled = true;
  try {
    state.windowsRuntimes = await state.bridge.setWindowsRuntimesEnabled(enabled);
    // Turning off does not reach into apps that already have the files.
    showToast(enabled ? 'Turned on. Downloading from Microsoft in the background.' : 'Turned off. Apps that already have it keep it.');
  } catch (error) {
    showToast(actionFailedMessage('Common Windows runtimes', error), 'error');
  } finally {
    changingRuntimes.delete(state);
    toggle.disabled = false;
    if (showsStorage(state)) render(root, state);
  }
  // The download runs in the shell; follow it until it lands.
  for (let i = 0; enabled && i < 30 && !state.windowsRuntimes?.packs.every((p) => p.ready); i++) {
    await new Promise((resolve) => setTimeout(resolve, 2000));
    await refreshWindowsRuntimes(state);
    refreshStorageView(state, root);
  }
}

function renderShareDirSection(state: AppState, root: HTMLElement): HTMLElement {
  const section = document.createElement('section');
  section.className = 'system-section share-dir-section';
  section.dataset.testid = 'share-dir-page';
  const info = state.shareDir;
  // Not fetched yet and failed are different states.
  const effective = info?.effective
    ?? (state.shareDirLoaded ? 'Unavailable' : 'Loading…');
  const overrideCount = state.entries.filter((e) => (e.instance?.share_dir_override ?? '').trim().length > 0).length;
  const overrideNote = overrideCount > 0
    ? `<div class="share-dir-foot">${esc(trText('별도 공유 폴더는 각 Windows 환경의 고급 설정에서 확인할 수 있습니다.'))}</div>`
    : '';
  const isUserSet = (info?.share_dir ?? '').trim().length > 0;
  const windowsSharePath = 'C:\\ExeveryShare';
  section.innerHTML = `
    <div class="system-section-head">
      <h2 class="system-section-title">공유 폴더</h2>
      <div class="system-section-sub">${esc(trText('Mac과 Windows 앱이 같은 파일을 읽고 쓸 수 있는 폴더입니다.'))}</div>
    </div>
    <div class="share-dir-card">
      <div class="share-dir-row">
        <div class="share-dir-label">${esc(trText('Mac에서'))}</div>
        <div class="share-dir-value" data-testid="share-dir-effective">${esc(effective)}</div>
      </div>
      <div class="share-dir-row">
        <div class="share-dir-label">${esc(trText('Windows에서'))}</div>
        <code class="share-dir-value" data-testid="share-dir-windows-path">${esc(windowsSharePath)}</code>
      </div>
      <p class="share-dir-foot">${esc(trText('Finder에서 이 폴더에 파일을 넣은 뒤 Windows 파일 탐색기나 앱의 파일 열기 창에 위 경로를 입력하세요. 폴더를 변경하면 Windows 앱을 다시 실행할 때 적용됩니다.'))}</p>
      <p class="share-dir-foot">${esc(trText('별도 폴더를 지정하지 않은 Windows 환경에서 이 폴더를 사용합니다. 파일을 수정하거나 삭제하면 양쪽에 반영됩니다.'))}</p>
      <div class="share-dir-actions">
        <button type="button" class="btn-sm" data-share-dir-action="open" ${info ? '' : 'disabled'}>Finder에서 보기</button>
        <button type="button" class="btn-sm" data-share-dir-action="copy">${esc(trText('Windows 경로 복사'))}</button>
        <button type="button" class="btn-sm" data-share-dir-action="change">변경…</button>
        ${isUserSet ? '<button type="button" class="btn-sm" data-share-dir-action="reset">기본값 복원</button>' : ''}
      </div>
      ${state.shareDirError
        ? `<div class="share-dir-error" data-testid="share-dir-error">${esc(state.shareDirError)}</div>`
        : ''}
      ${overrideNote}
    </div>
  `;

  section.querySelector<HTMLButtonElement>('[data-share-dir-action="copy"]')?.addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(windowsSharePath);
      showToast(trText('Windows 경로를 복사했습니다.'), 'success');
    } catch {
      showToast(trText('Windows 경로를 선택해서 복사해 주세요.'), 'error');
    }
  });
  section.querySelector<HTMLButtonElement>('[data-share-dir-action="open"]')?.addEventListener('click', () => {
    if (!info) return;
    state.bridge.openInFinder?.(info.effective, info.source === 'default').catch((err) => {
      showToast(actionFailedMessage('Open in Finder', err), 'error');
    });
  });
  wireShareChange(section, state, root);
  section.append(sharedFolderDrives(state, root));
  return section;
}

// An open native picker can outlive its original sheet and even its installation.
function wireShareChange(host: HTMLElement, state: AppState, root: HTMLElement, instance?: AppInstance): void {
  const key = instance ? lifecycleKey(instance, false) : undefined;
  const prior = instance?.share_dir_override ?? '';
  const created = instance?.created_at;
  const fallback = state.shareDir?.effective;
  const page = () => JSON.stringify([state.activePage, state.settingsCategory, state.libraryDetailOpen,
    state.selectedSlug, state.selectedRegId, state.ownScreen]);
  const initial = page();
  const current = () => {
    if (page() !== initial || fallback !== state.shareDir?.effective) return false;
    if (!instance) return true;
    const item = state.entries.find(entry => entry.instance?.instance_id === instance.instance_id)?.instance;
    return !!created && !!item && lifecycleKey(item, false) === key && (item.share_dir_override ?? '') === prior;
  };
  const buttons = host.querySelectorAll<HTMLButtonElement>(instance
    ? '[data-share-override-action]' : '[data-share-dir-action="change"],[data-share-dir-action="reset"]');
  buttons.forEach(button => {
    button.disabled = !!state.changingShare;
    button.addEventListener('click', async event => {
      if (event.detail > 1 || state.changingShare || !host.isConnected) return;
      const reset = button.dataset.shareOverrideAction === 'clear' || button.dataset.shareDirAction === 'reset';
      const stale = () => showToast('The app or its settings changed. Refresh before trying again.', 'error');
      if (!current()) return stale();
      state.changingShare = true;
      buttons.forEach(b => b.disabled = true);
      try {
        let value = '';
        if (!reset) {
          if (!state.bridge.selectFolder) return showToast('Folder selection is unavailable in this mode.', 'error');
          const result = await state.bridge.selectFolder();
          if (!result || result.cancelled || !result.path?.trim()) return;
          value = result.path;
        }
        if (!current()) return stale();
        if (instance) {
          if (!created || !state.bridge.setInstanceShareDirOverride) return stale();
          await state.bridge.setInstanceShareDirOverride(instance.instance_id, value, {
            expected_created_at: created, expected_override: prior,
          });
          showToast(value ? 'Override set.' : 'Override cleared.');
        } else {
          if (!state.bridge.setShareDir) return showToast('Shared folder is read-only in this mode.', 'error');
          await state.bridge.setShareDir(value);
          showToast(value ? `Shared folder set to ${value}` : 'Shared folder reset to default.');
        }
        await refreshShareDir(state);
        await refreshStateFromBridge(state);
      } catch (err) {
        showToast(actionFailedMessage(instance ? 'Update override' : 'Update shared folder', err), 'error');
      } finally {
        state.changingShare = false;
        render(root, state);
      }
    });
  });
}

function hasMovedDrive(state: AppState, instanceId: string): boolean {
  return state.entries.some(e => e.instance?.instance_id === instanceId && e.instance.prefix_path_override)
    || !!state.runtimeMetrics?.disk.instances?.some(i => i.instance_id === instanceId && i.has_external_prefix);
}

/** Estimated app space from the last metrics report. Moved prefixes live on a separate volume. */
export function reclaimableBytes(state: AppState, instanceId: string): number | undefined {
  const instance = state.runtimeMetrics?.disk.instances?.find((inst) => inst.instance_id === instanceId);
  if (!instance || hasMovedDrive(state, instanceId)) return undefined;
  return instance.exclusive_bytes ?? instance.reclaimable_bytes;
}

export function deleteScope(state: AppState, instanceId: string): string {
  return trText(hasMovedDrive(state, instanceId)
    ? 'Files in this app’s Exevery folder, including games and saves, will be deleted. The moved C: drive will be kept.'
    : 'This deletes the entire C: drive, including games and saves stored on it.');
}

export function deleteConfirmMessage(state: AppState, instanceId: string, name: string): string {
  const bytes = reclaimableBytes(state, instanceId);
  const inst = state.entries.find((entry) => entry.instance?.instance_id === instanceId)?.instance;
  const programs = registeredPrograms(inst);
  const scope = deleteScope(state, instanceId);
  const names = programs ? ' ' + programs : '';
  const base = name + ' · ' + scope + names;
  return bytes !== undefined ? `${base} ${t().confirm.freesSpace(formatBytes(bytes))}` : base;
}

/**
 * Storage's "Delete completely": the same remove-everything uninstall the app
 * page runs, reachable for every folder the metrics report counts — including
 * an install that died before it had a record, which the app list cannot show.
 */
async function deleteFromStorage(
  state: AppState,
  root: HTMLElement,
  instanceId: string,
  button: HTMLButtonElement
): Promise<void> {
  if (state.driveDeleting) return;
  const entry = state.entries.find((e) => e.instance?.instance_id === instanceId);
  if (entry && environmentInUse(state, entry)) return;
  // Same lookup as the row, so the warning names what the row shows.
  const named = entry ?? state.entries.find((e) => e.app.slug === instanceId.split('.')[0]);
  const name = entry?.instance?.environment_name || (named ? localizedAppName(named.app, named.instance) : instanceId);
  const guard = entry?.instance ? lifecycleGuard(entry.instance, false) : { expect_unrecorded: true };
  if (!await reviewOperation(state, button, instanceId, trText('Delete app and data'), deleteConfirmMessage(state, instanceId, name), entry?.instance ? undefined : name)) return;
  state.driveDeleting = instanceId;
  const estimatedRemovedBytes = reclaimableBytes(state, instanceId);
  button.disabled = true;
  try {
    await state.bridge.uninstallApp({ instance_id: instanceId, ...guard });
    forgetGameData(state, instanceId);
    await Promise.all([refreshRuntimeMetrics(state), refreshStorageVolumes(state)]);
    void refreshStorageLocations(state).then(() => refreshStorageView(state, root));
    await refreshStateFromBridge(state).catch(() => undefined);
    setSettingsFeedback(state, 'storage-delete', '');
    showToast(
      estimatedRemovedBytes !== undefined
        ? t().confirm.deletedFreed(formatBytes(estimatedRemovedBytes))
        : 'Uninstall completed. The app is available to install again.'
    );
  } catch (error) {
    showToast(actionFailedMessage('Uninstall', error), 'error');
  } finally {
    state.driveDeleting = undefined;
  }
  render(root, state);
}

async function saveDiskQuota(state: AppState, root: HTMLElement, raw: string, original: number): Promise<void> {
  if (!state.bridge.setDiskQuotaGB || state.savingQuota) return;
  const text = raw.trim();
  const gb = Number(text);
  // Number inputs report an empty string for incomplete exponents. Only an
  // explicit zero should ever remove a limit.
  if (!/^\d+$/.test(text) || !Number.isSafeInteger(gb * 1024 ** 3)) {
    setSettingsFeedback(state, 'disk-quota', 'Enter a whole number of gigabytes, or 0 for no limit.', 'is-error');
    render(root, state);
    return;
  }
  const current = state.runtimeMetrics?.disk.quota_bytes;
  if (current === undefined || current !== (state.quotaDraft?.original ?? original)) {
    setSettingsFeedback(state, 'disk-quota', 'The install limit changed. Check the new limit and edit your entry again.', 'is-error');
    render(root, state);
    return;
  }
  state.savingQuota = true;
  setSettingsFeedback(state, 'disk-quota', '');
  render(root, state);
  try {
    await state.bridge.setDiskQuotaGB(gb);
    state.quotaDraft = undefined;
    await refreshRuntimeMetrics(state);
    showToast(gb === 0 ? 'Storage limit removed.' : `Storage limit set to ${gb} GB.`);
  } catch (err) {
    showToast(actionFailedMessage('Save storage limit', err), 'error');
  } finally {
    state.savingQuota = false;
    render(root, state);
  }
}

export function renderInstanceShareOverride(state: AppState, root: HTMLElement, instance: AppInstance): HTMLElement | null {
  if (!state.bridge.setInstanceShareDirOverride) return null;
  const wrap = document.createElement('div');
  wrap.className = 'share-override-block';
  const override = (instance.share_dir_override ?? '').trim();
  const fallback = state.shareDir?.effective ?? '';
  wrap.innerHTML = `
    <div class="section-label">공유 폴더</div>
    <div class="info-row">
      <span class="info-key">${esc(trText('Mac에서'))}</span>
      <span class="info-val" data-testid="instance-share-effective-${esc(instance.instance_id)}">${esc(override || fallback || '(default)')}</span>
    </div>
    <div class="info-row">
      <span class="info-key">${esc(trText('Windows에서'))}</span>
      <code class="info-val">C:\\ExeveryShare</code>
    </div>
    ${override ? `<div class="info-row"><span class="info-key">구분</span><span class="info-val">override</span></div>` : ''}
    <div class="product-actions">
      <button type="button" class="btn-sm" data-share-override-action="set">${override ? 'Change override…' : 'Override…'}</button>
      ${override ? '<button type="button" class="btn-sm" data-share-override-action="clear">Clear override</button>' : ''}
    </div>
  `;
  wireShareChange(wrap, state, root, instance);
  return wrap;
}

function renderEnvsSection(state: AppState, root: HTMLElement): HTMLElement {
  const section = document.createElement('section');
  section.className = 'system-section envs-section';
  section.dataset.testid = 'envs-page';

  const envs = state.envs ?? [];
  const inFlight = state.envsActionInFlight;
  const feedback = state.envsActionFeedback;

  // ── Simple list ───────────────────────────────────────────────────────
  // Names and how many apps each holds; creating and deleting are behind the
  // Advanced toggle below.
  const simpleEnvsHtml = envs.length === 0
    ? `<div class="envs-empty">아직 불러온 환경이 없습니다.</div>`
    : envs.map((env) => {
        const refCount = env.instance_ids?.length ?? 0;
        const refsLabel = refCount === 0 ? 'no apps installed' : `${refCount} app${refCount === 1 ? '' : 's'} installed`;
        const isDefault = env.id === 'default';
        const protectedHint = isDefault
          ? `<div class="env-simple-card-foot">protected — cannot be removed</div>`
          : '';
        const label = env.label?.trim()
          ? esc(env.label)
          : isDefault ? 'Default environment' : esc(env.id);
        return `
          <div class="env-simple-card" data-testid="env-simple-card-${esc(env.id)}" data-env-id="${esc(env.id)}">
            <div class="env-simple-card-head">
              <div class="env-simple-card-id" translate="no">${esc(env.id)}</div>
              <div class="env-simple-card-label">${label}</div>
            </div>
            <div class="env-simple-card-body">${esc(refsLabel)}</div>
            ${protectedHint}
          </div>
        `;
      }).join('');

  // ── Advanced disclosure body ──────────────────────────────────────────
  const advancedOpenAttr = state.advancedEnvsOpen ? ' open' : '';
  const rowsHtml = envs.length === 0
    ? `<div class="envs-empty">아직 환경이 없습니다. 환경을 만들면 앱을 별도의 Wine 프리픽스에 설치할 수 있습니다.</div>`
    : envs.map((env) => {
        const refCount = env.instance_ids?.length ?? 0;
        const refsLabel = refCount === 0 ? 'no apps installed' : `${refCount} app${refCount === 1 ? '' : 's'} installed`;
        const refsTitle = env.instance_ids?.length ? env.instance_ids.join(', ') : '';
        const canDelete = env.id !== 'default' && refCount === 0 && !inFlight;
        const deleteBtn = env.id === 'default'
          ? `<span class="env-row-locked" title="The default env cannot be deleted.">protected</span>`
          : `<button type="button" class="btn-sm btn-destructive" data-action="env-delete" data-env-id="${esc(env.id)}" data-testid="env-delete-${esc(env.id)}"${canDelete ? '' : ' disabled'}>삭제</button>`;
        return `
          <div class="env-row" data-env-id="${esc(env.id)}">
            <div class="env-row-meta">
              <div class="env-row-id" translate="no">${esc(env.id)}</div>
              <div class="env-row-label">${esc(env.label ?? '')}</div>
              <div class="env-row-refs" title="${esc(refsTitle)}">${esc(refsLabel)}</div>
            </div>
            ${deleteBtn}
          </div>
        `;
      }).join('');
  const feedbackHtml = feedback
    ? `<div class="envs-feedback ${esc(feedback.cls)}" data-testid="envs-feedback">${esc(feedback.message)}</div>`
    : (state.envsError
        ? `<div class="envs-feedback is-error" data-testid="envs-feedback">${esc(state.envsError)}</div>`
        : '');
  const createDisabled = inFlight ? 'disabled' : '';

  section.innerHTML = `
    <div class="system-section-head">
      <h2 class="system-section-title">환경 (Prefix)</h2>
      <div class="system-section-sub">Windows 앱이 설치되는 독립된 공간입니다.</div>
    </div>
    <div class="envs-simple-list" data-testid="envs-simple-list">${simpleEnvsHtml}</div>
    ${state.envsError ? `<div class="envs-feedback is-error" data-testid="envs-error">${esc(state.envsError)}</div>` : ''}
    <details class="advanced-disclosure"${advancedOpenAttr} data-testid="advanced-envs-toggle">
      <summary>고급 환경 설정</summary>
      <div class="advanced-disclosure-body">
        <div class="section-label">새 환경 만들기</div>
        <div class="envs-create">
          <input type="text" class="envs-create-id installer-path-input" data-testid="envs-create-id" aria-label="env id (e.g. kr-finance)" placeholder="env id (e.g. kr-finance)" ${createDisabled} />
          <input type="text" class="envs-create-label installer-path-input" data-testid="envs-create-label" aria-label="display name (optional)" placeholder="display name (optional)" ${createDisabled} />
          <button type="button" class="btn-sm" data-action="env-create" data-testid="envs-create-submit" ${createDisabled}>환경 생성</button>
        </div>
        ${feedbackHtml}
        <div class="section-label">전체 환경 목록</div>
        <div class="envs-list" data-testid="envs-list">${rowsHtml}</div>
      </div>
    </details>
  `;

  // Keep the disclosure open across the periodic refresh.
  const adv = section.querySelector<HTMLDetailsElement>('details.advanced-disclosure');
  adv?.addEventListener('toggle', () => {
    state.advancedEnvsOpen = adv.open;
  });

  section.querySelector<HTMLButtonElement>('[data-action="env-create"]')?.addEventListener('click', () => {
    const idInput = section.querySelector<HTMLInputElement>('.envs-create-id');
    const labelInput = section.querySelector<HTMLInputElement>('.envs-create-label');
    const id = idInput?.value.trim() ?? '';
    const label = labelInput?.value.trim() ?? '';
    void doCreateEnv(root, state, id, label || undefined);
  });
  section.querySelectorAll<HTMLButtonElement>('[data-action="env-delete"]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      const id = btn.dataset.envId;
      if (!id || id === 'default') return;
      const current = () => btn.isConnected && !state.envsActionInFlight &&
        !!state.envs?.some(env => env.id === id && !env.instance_ids?.length);
      const warning = trText(`Delete env "${id}"? This removes the overlay directory.`);
      if (!await confirmOperation(btn, id, trText('삭제'), warning, current) || !current()) return;
      void doDeleteEnv(root, state, id);
    });
  });

  return section;
}
