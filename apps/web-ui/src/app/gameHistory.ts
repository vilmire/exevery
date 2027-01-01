import { deferredProfile } from './launcherPolicy';
import { productGame, gameTitle, knownHistoryGame } from './gameIdentity';
import type { AppInstance, ContainerUsageResponse, ObservedProduct } from '../bridge/types';
import type { AppState } from './state';
import { launchStage } from './launchedGame';
import { gameKey, gameShelf } from './gameShelf';
import { esc, formatBytes } from './uiKit';
import { trText } from '../i18n';
import { shelfSourceOf } from './shelfSources';

type Run = { game?: string; waitMs?: number; peakMemory?: number; peakCPU?: number; fpsX10?: number; lowX10?: number };
/** One recorded run, for whoever it is reported to. */
export interface RunTicket {
  readonly scope: string;
  child?: boolean;
  ambiguous?: boolean;
  product?: ObservedProduct;
  host?: ContainerUsageResponse['compatibility_host'];
  fps?: number;
  low?: number;
}
/** For an app built on this one that is told of recorded runs. Here they stay on this Mac. */
export interface RunReporter {
  begin(id: string, key: string, scope: 'steam' | 'other'): RunTicket | undefined;
  current(ticket: RunTicket): boolean;
  cancel(id?: string, key?: string): void;
  failed(ticket: RunTicket, instance: AppInstance, registration: string): Promise<void>;
  finish(ticket: RunTicket, instance: AppInstance, registration: string, elapsed: number, launch?: 'started' | 'failed'): Promise<void>;
}
let reporterOf: ((state: AppState) => RunReporter) | undefined;
export const setRunReporter = (make: (state: AppState) => RunReporter): void => { reporterOf = make; };
type Ticket = RunTicket | undefined;
type Active = { ticket?: Ticket; instance: AppInstance; since: number; registration: string; key: string; run: Run; nextSample: number; sampling: boolean };
type Pending = { ticket?: Ticket; key: string; run: Run; since: number; registration: string };
type Launcher = {
  key: string; instance: AppInstance; consent?: Ticket; seen: boolean; next: number; busy: boolean;
  child?: { identity: string; ticket?: Ticket; since: number; run: Run };
};
export const LAUNCHER_GAMES = '@launcher-games';
const storageKey = 'exevery.game-history.v1';
const limit = 10;
// Steam creates the executable registration asynchronously on first play.
// An environment of a registered shelf has one game and may have a helper.
const valid = (n: unknown): n is number => typeof n === 'number' && Number.isFinite(n) && n >= 0;

// Per-game opt-in. An empty run means the process was never confirmed during
// observation. Never infer a crash or playability from a missing observation.
export class GameHistory {
  private rows = new Map<string, Run[]>();
  private launchers = new Map<string, Launcher>();
  private pending = new Map<string, Pending>();
  private active = new Map<string, Active>();

  constructor(private reporter?: RunReporter) {
    try {
      const entries = JSON.parse(localStorage.getItem(storageKey) ?? '{}');
      for (const [key, runs] of Object.entries(entries)) {
        if (!Array.isArray(runs)) continue;
        this.rows.set(key, runs.slice(0, limit).map(r => ({
          waitMs: valid(r?.waitMs) ? r.waitMs : undefined,
          peakMemory: valid(r?.peakMemory) ? r.peakMemory : undefined,
          game: typeof r?.game === 'string' && knownHistoryGame(r.game) ? r.game : undefined,
          lowX10: valid(r?.lowX10) ? r.lowX10 : undefined,
          fpsX10: valid(r?.fpsX10) ? r.fpsX10 : undefined,
          peakCPU: valid(r?.peakCPU) ? r.peakCPU : undefined,
        })));
      }
    } catch { /* This session can still collect measurements. */ }
  }

  private save() {
    try { localStorage.setItem(storageKey, JSON.stringify(Object.fromEntries(this.rows))); }
    catch { /* Keep the in-memory history. */ }
  }
  forgetInstance(id: string) {
    this.reporter?.cancel(id);
    this.launchers.delete(id);
    this.active.delete(id);
    this.pending.delete(id);
    for (const key of this.rows.keys()) {
      if (key.startsWith('[' + JSON.stringify(id) + ',')) this.rows.delete(key);
    }
    this.save();
  }
  enabledForInstance(id: string): boolean {
    return [...this.rows.keys()].some(key => key.startsWith('[' + JSON.stringify(id) + ','));
  }
  runs(key: string): readonly Run[] | undefined { return this.rows.get(key); }
  // The shell reads this snapshot on demand. Never merge games in a
  // launcher's history, or send executable paths or instance identifiers.
  comparisons(instances: AppInstance[]) {
    const result: {id: number; title: string; runs: Run[]}[] = [];
    for (const app of instances) {
      const id = app.instance_id;
      const name = app.app_name_override || app.display_name || app.profile_slug;
      const entries = new Map((app.registrations ?? []).map(r => [r.id, r.label || name]));
      const source = shelfSourceOf(id);
      if (source) entries.set(source.historyKey, name);
      entries.set(LAUNCHER_GAMES, name);
      for (const [registration, label] of entries) {
        const groups = new Map<string, Run[]>();
        for (const row of this.rows.get(gameKey(id, registration)) ?? []) {
          if (!valid(row.fpsX10) || row.fpsX10 === 0) continue;
          if (registration === LAUNCHER_GAMES ? !row.game : !valid(row.waitMs)) continue;
          const key = row.game ?? '';
          const group = groups.get(key) ?? [];
          group.push({fpsX10: row.fpsX10, lowX10: row.lowX10 || undefined,
            peakCPU: row.peakCPU, peakMemory: row.peakMemory, waitMs: row.waitMs});
          groups.set(key, group);
        }
        for (const [identity, runs] of groups) {
          if (runs.length < 2) continue;
          const game = identity ? gameTitle(identity) : label;
          const title = game === name ? name : game + ' · ' + name;
          result.push({id: result.length, title: title.slice(0, 160), runs});
        }
      }
    }
    return result;
  }

  enable(key: string, enabled: boolean) {
    if (enabled) {
      if (!this.rows.has(key)) this.rows.set(key, []);
    } else {
      this.reporter?.cancel(undefined, key);
      this.rows.delete(key);
      for (const [id, l] of this.launchers) if (l.key === key) this.launchers.delete(id);
      for (const [id, p] of this.pending) if (p.key === key) this.pending.delete(id);
      for (const [id, a] of this.active) if (a.key === key) this.active.delete(id);
    }
    this.save();
  }

  // A launcher and a game can be different processes, with no registration
  // for the child. Count a run only after a single identified game presents
  // frames. Keep launcher CPU, timestamps and exit codes out of these rows.
  watchLauncher(instance: AppInstance) {
    const id = instance.instance_id;
    const key = gameKey(id, LAUNCHER_GAMES);
    if (!this.rows.has(key) || this.launchers.has(id) || deferredProfile(instance.profile_slug)) return;
    const watch: Launcher = {key, instance, consent:this.reporter?.begin(id, key, 'other'), seen:false, next:0, busy:false};
    this.launchers.set(id, watch);
    return () => { if (this.launchers.get(id) === watch) this.launchers.delete(id); };
  }

  needsProducts(id: string) {
    const a = this.active.get(id);
    return this.launchers.has(id) || !!(a?.ticket?.scope === 'other' && this.reporter?.current(a.ticket));
  }

  private endChild(watch: Launcher, now: number) {
    const child = watch.child;
    watch.child = undefined;
    if (child?.ticket) void this.reporter?.finish(child.ticket, watch.instance, LAUNCHER_GAMES, now - child.since);
  }

  private async sampleLauncher(id: string, watch: Launcher, read: () => Promise<ContainerUsageResponse>, now: number) {
    if (watch.busy || now < watch.next) return;
    watch.busy = true;
    watch.next = now + 3000;
    try {
      const usage = await read();
      if (this.launchers.get(id) !== watch || !usage.ok || usage.instance_id !== id || !usage.game_products) return;
      const candidates = [...usage.game_products];
      for (const [registration, fps] of Object.entries(usage.display_fps_x10 ?? {})) {
        if (candidates.some(p => p.registration === registration)) continue;
        candidates.push({store:'registration', game_id:'', exe:'', registration, fps,
          low:usage.low_fps_x10?.[registration]});
      }
      const products: ObservedProduct[] = candidates.filter(p => valid(p.fps) && p.fps > 0 && productGame(watch.instance,p)
        && !(p.registration && this.rows.has(gameKey(id, p.registration))));
      if (products.length !== 1) {
        this.endChild(watch, now);
        return;
      }
      const product = products[0];
      const game = productGame(watch.instance, product)!;
      const identity = game.store + '/' + game.game_id;
      if (identity !== watch.child?.identity) {
        this.endChild(watch, now);
        const rows = this.rows.get(watch.key);
        if (!rows) return;
        const run: Run = {game:identity};
        rows.unshift(run);
        rows.splice(limit);
        watch.child = {identity, run, since:now,
          ticket:watch.consent && this.reporter?.current(watch.consent) ? {...watch.consent, child:true} : undefined};
      }
      const {run, ticket} = watch.child;
      if (ticket) {
        ticket.host = usage.compatibility_host;
        ticket.product = product;
        ticket.fps = product.fps;
        ticket.low = product.low;
      }
      if (run.fpsX10 === product.fps && run.lowX10 === product.low) return;
      run.fpsX10 = product.fps;
      run.lowX10 = valid(product.low) ? product.low : undefined;
      this.save();
      return watch.key;
    } catch { /* A failed observation is not an exit. */ }
    finally { watch.busy = false; }
  }

  reject(instance: AppInstance, registration: string, error: unknown) {
    const id = instance.instance_id;
    const p = this.pending.get(id);
    if (!p || p.registration !== registration) return;
    const code = (error as {code?:string})?.code;
    if (!code || !['launch_failed','metal_launch_failed','exevery_core_failed'].includes(code)) return;
    this.pending.delete(id);
    if (p.ticket) void this.reporter?.failed(p.ticket, instance, registration);
  }

  begin(id: string, registration: string, now = performance.now(), steam = deferredProfile(id.split(".")[0]) && id.includes(".") || registration === shelfSourceOf(id)?.historyKey): () => void {
    const key = gameKey(id, registration);
    const runs = this.rows.get(key);
    this.pending.delete(id);
    if (!runs) return () => {};
    const pending: Pending = { ticket: this.reporter?.begin(id, key, steam ? "steam" : "other"), key, run:{}, registration, since:now };
    this.pending.set(id, pending);
    runs.unshift(pending.run);
    runs.splice(limit);
    this.save();
    return () => { if (this.pending.get(id) === pending) this.pending.delete(id); };
  }

  observe(instances: AppInstance[], now = performance.now()) {
    for (const [id, watch] of this.launchers) {
      const current = instances.find(i => i.instance_id === id);
      if (current?.status === 'running') {
        watch.seen = true;
        watch.instance = current;
      } else if (watch.seen) {
        if (current && (current.status === 'installed' || current.status === 'stopped')) this.endChild(watch, now);
        this.launchers.delete(id);
      }
    }
    if (!this.pending.size && !this.active.size) return;
    const confirmed = new Map<string, { key: string; registration: string; instance: AppInstance }>();
    for (const instance of instances) {
      if (instance.status !== 'running' || instance.launch_phase) continue;
      const id = instance.instance_id;
      const active = instance.registrations?.find(r => r.id === instance.active_registration_id);
      if (!active) continue;
      // The primary executable can itself be a standalone game. Only match
      // an actual registration, never a launcher request or pending intent.
      const source = shelfSourceOf(id);
      if (source?.isHelper(active.path)) continue;
      confirmed.set(id, { instance, key: gameKey(id, source?.historyKey ?? active.id), registration: active.id });
    }
    for (const [id, a] of this.active) {
      if (confirmed.get(id)?.registration === a.registration) continue;
      const latest = instances.find(i => i.instance_id === id);
      this.active.delete(id);
      // A missing environment or an incomplete process snapshot isn't an exit.
      if (a.ticket && latest && (latest.status === 'stopped' || latest.status === 'installed'
          || confirmed.has(id))) {
        void this.reporter?.finish(a.ticket, a.instance, a.registration, now - a.since, 'started');
      }
    }
    for (const [id, p] of this.pending) {
      const match = confirmed.get(id);
      if (match?.key === p.key) {
        p.run.waitMs = Math.max(0, Math.round(now - p.since));
        this.active.set(id, { ...match, ticket:p.ticket, since:now, run:p.run, nextSample:0, sampling:false });
        this.save();
      } else {
        if (p.registration === shelfSourceOf(id)?.historyKey && now - p.since < 180_000) continue;
        const stage = launchStage(id, p.registration);
        if (stage === 'pending' || stage === 'delayed') continue;
      }
      this.pending.delete(id);
    }
  }

  // Reuse the taskbar clock. No timer of our own and no requests for idle
  // launchers. A reply from a previous session must never reach a new game.
  async sample(id: string, read: () => Promise<ContainerUsageResponse>, now = performance.now()) {
    const a = this.active.get(id);
    const watch = this.launchers.get(id);
    if (a && watch?.child) this.endChild(watch, now);
    if (!a && watch) return this.sampleLauncher(id, watch, read, now);
    if (!a || a.sampling || now < a.nextSample) return;
    a.sampling = true;
    a.nextSample = now + (a.run.fpsX10 === undefined ? 3_000 : 6_000);
    try {
      const usage = await read();
      if (this.active.get(id) !== a || usage.instance_id !== id || !usage.ok || usage.process_count <= 0) return;
      const r = a.run;
      const previousFPS = r.fpsX10;
      const fps = usage.display_fps_x10?.[a.registration];
      const previousLow = r.lowX10;
      if (valid(fps) && fps > 0) {
        r.fpsX10 = fps;
        const low = usage.low_fps_x10?.[a.registration];
        r.lowX10 = valid(low) && low > 0 ? low : undefined;
      }
      if (a.ticket) {
        const products = usage.game_products?.filter(p => p.registration === a.registration && p.fps === fps);
        if (valid(fps) && fps > 0) {
          const match = products?.length === 1 ? products[0] : undefined;
          const prior = a.ticket.product;
          if (usage.game_products && (!match || usage.game_products.length !== 1 ||
              (prior && (prior.game_id !== match.game_id || prior.store !== match.store)))) {
            a.ticket.ambiguous = true;
          }
          a.ticket.product = match;
        }
        a.ticket.host = usage.compatibility_host;
        a.ticket.fps = r.fpsX10;
        a.ticket.low = r.lowX10;
      }
      const previousCPU = r.peakCPU;
      const previousMemory = r.peakMemory;
      if (valid(usage.cpu_percent_x10)) r.peakCPU = Math.max(r.peakCPU ?? 0, usage.cpu_percent_x10);
      if (valid(usage.memory_bytes)) r.peakMemory = Math.max(r.peakMemory ?? 0, usage.memory_bytes);
      if (previousLow !== r.lowX10 || previousFPS !== r.fpsX10 || previousCPU !== r.peakCPU || previousMemory !== r.peakMemory) {
        this.save();
        return a.key;
      }
    } catch { /* An unavailable measurement stays blank. */ }
    finally { a.sampling = false; }
  }
}

const histories = new WeakMap<object, GameHistory>();
export function gameHistory(state: AppState) {
  let history = histories.get(state);
  if (!history) { history = new GameHistory(reporterOf?.(state)); histories.set(state, history); }
  return history;
}

// An uninstall can be followed by an unrelated install reusing the same id.
// Keep these records when an external drive merely goes offline.
export function forgetGameData(state: AppState, id: string) {
  gameHistory(state).forgetInstance(id);
  gameShelf(state).forgetInstance(id);
}

function summary(history: GameHistory, key: string) {
  const rows = history.runs(key);
  if (!rows?.length) return '';
  if (key.endsWith(JSON.stringify(LAUNCHER_GAMES) + ']')) {
    return '<div class="snapshot-list"><div class="info-row" translate="no"><span></span><span>FPS</span><span>1% low</span></div>'
      + rows.map(r => `<div class="info-row" translate="no"><span>${esc(gameTitle(r.game ?? '—'))}</span><span>${r.fpsX10 ? (r.fpsX10 / 10).toFixed(1) : '—'}</span><span>${r.lowX10 ? (r.lowX10 / 10).toFixed(1) : '—'}</span></div>`).join('') + '</div>';
  }
  const confirmed = rows.filter(r => r.waitMs !== undefined);
  const showLow = rows.some(run => run.lowX10 !== undefined);
  const seconds = (ms: number) => (ms / 1000).toFixed(1) + ' s';
  return `<div class="info-row"><span>${esc(trText('실행 확인'))}</span><strong>${confirmed.length} / ${rows.length}</strong></div>
    <div class="snapshot-list"><div class="info-row"><span>${esc(trText('실행 대기'))}</span><span translate="no">FPS${showLow ? '<small>1% low</small>' : ''}</span><span>CPU</span><span>${esc(trText('Memory'))}</span></div>
    ${rows.map(run => `<div class="info-row" translate="no">
      <span>${run.waitMs === undefined ? '—' : seconds(run.waitMs)}</span>
      <span>${run.fpsX10 === undefined ? '—' : (run.fpsX10 / 10).toFixed(1)}${showLow ? `<small>${run.lowX10 === undefined ? '—' : (run.lowX10 / 10).toFixed(1)}</small>` : ''}</span>
      <span>${run.peakCPU === undefined ? '—' : (run.peakCPU / 10).toFixed(1) + '%'}</span>
      <span>${run.peakMemory === undefined ? '—' : esc(formatBytes(run.peakMemory))}</span></div>`).join('')}</div>`;
}

export function renderGameHistory(state: AppState, key: string): HTMLElement {
  const history = gameHistory(state);
  const section = document.createElement('details');
  section.className = 'advanced-disclosure game-history';
  section.dataset.testid = 'game-history';
  section.innerHTML = `<summary>${esc(trText('실행 및 성능 기록'))}</summary>
    <div class="advanced-disclosure-body">
    <label><input type="checkbox" role="switch"${history.runs(key) ? ' checked' : ''}> ${esc(trText('이 Mac에 최근 실행 요청 10개 기록'))}</label>
    <p class="danger-zone-help">${esc(trText('최신순으로 게임 감지 시간과 Windows 환경 전체의 CPU·메모리 관측 최댓값을 표시합니다. 끄면 기록이 삭제됩니다.'))}</p>
    <p class="danger-zone-help">${esc(trText('FPS는 표시된 프레임의 평균입니다. 측정할 수 없으면 —로 표시됩니다. 기록을 켠 뒤 Windows 환경을 다시 시작하세요.'))}</p>
    <div data-history-body></div></div>`;
  if (key.endsWith(JSON.stringify(LAUNCHER_GAMES) + ']')) {
    section.querySelector('label')!.lastChild!.textContent = ' ' + trText('이 런처에서 식별된 게임의 최근 FPS 기록 10개 보관');
    section.querySelector('p')!.remove();
  }
  const box = section.querySelector('input')!;
  const body = section.querySelector<HTMLElement>('[data-history-body]')!;
  body.dataset.historyBody = key;
  body.innerHTML = summary(history, key);
  box.onchange = () => {
    history.enable(key, box.checked);
    body.innerHTML = summary(history, key);
  };
  return section;
}

export function sampleGameHistory(state: AppState, id: string, read: () => Promise<ContainerUsageResponse>) {
  const history = gameHistory(state);
  void history.sample(id, read).then(key => {
    if (!key) return;
    for (const body of document.querySelectorAll<HTMLElement>('[data-history-body]')) {
      if (body.dataset.historyBody === key) body.innerHTML = summary(history, key);
    }
  });
}
