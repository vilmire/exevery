import type { ContainerUsageResponse, WindowsTask, WindowsTasks } from '../bridge/types';
import { trText } from '../i18n';
import { onOtherPopup, takePopupFocus } from '../runtime/popup';
import { usageMeters } from '../runtime/resourceUsage';
import { environmentName, isRunningEntry } from './appModel';
import { isPressed, trackPress } from './heldPointer';
import { actionGlyph } from './iconsHtml';
import { launchedGame } from './launchedGame';
import { runningTarget } from './menuTarget';
import { notify, notifyContainerUtilityResult } from './notifications';
import { confirmQuit } from './quitPrompt';
import type { AppEntry, AppState } from './state';
import { actionFailedMessage, esc } from './uiKit';

type Read = (id: string) => Promise<ContainerUsageResponse>;
type Row = { node: HTMLButtonElement; target: string; read?: symbol };
const running = (state: AppState) => state.entries.filter(e => e.instance && isRunningEntry(e));

type SortField = 'name' | 'pid' | 'cpu' | 'private_bytes' | 'state';
type Task = WindowsTask & {cpu?: number};
type Snapshot = WindowsTasks & {processes?: Task[]};

function processKey(task: WindowsTask) {
  return JSON.stringify([task.pid, task.started, task.name]);
}

// Two samples of the same Windows process. One busy core reads as 100%.
function withCpu(data: WindowsTasks, previous?: Snapshot): Snapshot {
  const old = new Map(previous?.session_revision === data.session_revision
    ? previous?.processes?.map(task => [processKey(task),task]) : []);
  return {...data, processes:data.processes?.map(task => {
    const prior = old.get(processKey(task));
    if (!prior || !data.session_revision || !task.started || task.started === '0000000000000000' ||
        prior.sample_ms == null || prior.cpu_100ns == null || task.sample_ms == null || task.cpu_100ns == null ||
        task.sample_ms <= prior.sample_ms || task.cpu_100ns < prior.cpu_100ns) return task;
    return {...task, cpu:(task.cpu_100ns - prior.cpu_100ns) / (task.sample_ms - prior.sample_ms) / 100};
  })};
}

function memoryText(bytes?: number) {
  if (bytes == null) return '—';
  const mib = bytes / 1048576;
  return mib >= 1024 ? `${(mib / 1024).toFixed(1)} GB` : `${mib.toFixed(1)} MB`;
}

function serviceStatus(state?: number) {
  switch (state) {
    case 1: return trText('Stopped');
    case 2: return trText('Starting…');
    case 3: return trText('Stopping…');
    case 4: return trText('Running');
    case 5: case 6: return '…';
    case 7: return trText('Paused');
    default: return '—';
  }
}

// A row represents a Windows environment. Its processes share a runtime and
// cannot be attributed to individual windows by the usage bridge.
class TaskManager {
  private host?: { state: AppState; bar: HTMLElement; usage: HTMLElement };
  private panel?: HTMLElement;
  private rows = new Map<string, Row>();
  private selected?: Row;
  private opener?: HTMLElement;
  private mode: 'processes' | 'services' = 'processes';
  private snapshot?: Snapshot;
  private sort = {
    processes: {field:'name' as SortField, descending:false},
    services: {field:'name' as SortField, descending:false},
  };
  private reading?: symbol;
  private acting?: Row;
  private items = new Map<string, HTMLElement>();

  attach(state: AppState, bar: HTMLElement, usage: HTMLElement) {
    if (this.host?.state !== state || !state.bridge.getContainerWindows) this.close();
    this.host = { state, bar, usage };
    usage.setAttribute('role', 'button');
    usage.setAttribute('aria-label', trText('작업 관리자'));
    usage.tabIndex = 0;
    usage.title = trText('작업 관리자');
    usage.setAttribute('aria-expanded', String(!!this.panel));
    usage.setAttribute('aria-haspopup', 'dialog');
    usage.onclick = () => this.toggle();
    usage.onkeydown = event => {
      if (!event.repeat && (event.key === 'Enter' || event.key === ' ')) {
        event.preventDefault();
        this.toggle();
      }
    };
    bar.oncontextmenu = event => {
      if (event.defaultPrevented || (event.target as Element).closest('button, a, input, [data-tray-target], #sidebar-running')) return;
      event.preventDefault();
      this.toggle();
    };
  }

  close(restore = false) {
    if (!this.panel) return;
    this.panel.remove();
    this.panel = undefined;
    this.selected = undefined;
    this.rows.clear();
    this.clearDetails();
    this.mode = 'processes';
    this.host?.usage.setAttribute('aria-expanded', 'false');
    if (restore) {
      const focus = this.opener?.isConnected ? this.opener : this.host?.usage.querySelector<HTMLElement>('.usage-meter');
      focus?.focus({ preventScroll:true });
    }
    this.opener = undefined;
  }

  toggle(instanceId?: string) {
    if (this.panel) return this.close(true);
    if (!this.host?.bar.isConnected || document.querySelector('dialog[open], [aria-modal="true"]')) return;
    takePopupFocus('tasks');
    const { state, usage } = this.host;
    this.opener = document.activeElement as HTMLElement;
    const panel = document.createElement('section');
    this.panel = panel;
    panel.className = 'task-manager';
    panel.dataset.testid = 'task-manager';
    panel.setAttribute('role', 'dialog');
    panel.setAttribute('aria-label', trText('작업 관리자'));
    panel.tabIndex = -1;
    panel.innerHTML = `<div class="tasks-title"><strong>${esc(trText('작업 관리자'))}</strong>
      <button type="button" class="action-icon panel-close" data-dismiss aria-label="${esc(trText('닫기'))}">${actionGlyph('close', trText('닫기'))}</button></div>
      <div class="tasks-grid tasks-labels"><span>${esc(trText('Windows environment'))}</span>
        <span>${esc(trText('Processes'))}</span><span>CPU</span><span>${esc(trText('Memory'))}</span></div>
      <div class="tasks-list"></div>
      <p class="tasks-empty">${esc(trText('No apps running'))}</p>
      <div class="tasks-detail">
        <div class="tasks-switch">
          <button type="button" data-list="processes">${esc(trText('Processes'))}</button>
          <button type="button" data-list="services">${esc(trText('Services'))}</button>
        </div>
        <div class="tasks-table" role="table">
          <div class="tasks-columns" role="row"></div>
          <div class="tasks-items" role="rowgroup"></div>
        </div>
        <p class="tasks-message" role="status"></p>
      </div>
      <div class="tasks-actions">
        <button type="button" class="btn-sm" data-open-taskmgr>${esc(trText('Windows Task Manager'))} ↗</button>
      </div>`;
    panel.querySelector<HTMLButtonElement>('[data-dismiss]')!.onclick = () => this.close(true);
    panel.querySelector<HTMLButtonElement>('[data-open-taskmgr]')!.onclick = () => void this.openWindowsManager();
    for (const mode of ['processes','services'] as const) {
      panel.querySelector<HTMLButtonElement>(`[data-list="${mode}"]`)!.onclick = () => {
        this.mode = mode;
        this.details();
      };
    }
    const columns = panel.querySelector<HTMLElement>('.tasks-columns')!;
    for (const [field, label] of [['name','Name'], ['pid','PID'], ['cpu','CPU'],
        ['private_bytes','Private memory'], ['state','Status']] as const) {
      const cell = document.createElement('div');
      cell.setAttribute('role','columnheader');
      const button = document.createElement('button');
      button.type = 'button';
      button.dataset.sort = field;
      button.textContent = trText(label);
      if (field === 'private_bytes') button.title = trText('Committed private memory, excluding shared pages and reserved space.');
      if (field === 'cpu') button.title = trText('One fully used CPU core is 100%.');
      button.onclick = () => {
        const sort = this.sort[this.mode];
        sort.descending = sort.field === field ? !sort.descending : field === 'cpu' || field === 'private_bytes';
        sort.field = field;
        this.details();
      };
      cell.append(button);
      columns.append(cell);
    }
    const action = document.createElement('div');
    action.setAttribute('role', 'columnheader');
    columns.append(action);
    trackPress(panel, () => { if (this.panel === panel) this.sync(state); });
    document.body.append(panel);
    usage.setAttribute('aria-expanded', 'true');
    this.sync(state, true, instanceId);
    this.selected?.node.scrollIntoView({block:'nearest'});
    panel.focus({ preventScroll:true });
    void this.sample(state, state.bridge.getContainerUsage);
  }

  private add(entry: AppEntry, target: string): Row {
    const node = document.createElement('button');
    node.type = 'button';
    node.className = 'tasks-grid tasks-row';
    node.dataset.taskId = entry.instance!.instance_id;
    node.innerHTML = '<span class="tasks-name" translate="no"><b></b><small></small></span><span>—</span><span>—</span><span>—</span>';
    const row = { node, target };
    node.onclick = () => {
      if (this.selected === row) return;
      this.clearDetails();
      this.selected = row;
      this.selection();
      void this.refreshTasks();
    };
    return row;
  }

  private selection() {
    for (const row of this.rows.values()) row.node.setAttribute('aria-pressed', String(row === this.selected));
    const open = this.panel!.querySelector<HTMLButtonElement>('[data-open-taskmgr]')!;
    open.hidden = !this.host?.state.bridge.runContainerUtility;
    open.disabled = !this.selected;
    this.panel!.querySelector<HTMLElement>('.tasks-detail')!.hidden = !this.selected;
    this.details();
  }

  sync(state: AppState, initial = false, instanceId?: string) {
    const panel = this.panel;
    if (!panel || this.host?.state !== state || isPressed(panel)) return;
    const list = panel.querySelector<HTMLElement>('.tasks-list')!;
    const entries = running(state);
    for (const [id,row] of this.rows) {
      const entry = entries.find(e => e.instance!.instance_id === id);
      if (entry && runningTarget(entry.instance) === row.target) continue;
      if (this.selected === row) {
        this.selected = undefined;
        this.clearDetails();
      }
      row.node.remove();
      this.rows.delete(id);
    }
    for (const entry of entries) {
      const id = entry.instance!.instance_id;
      let row = this.rows.get(id);
      if (!row) {
        row = this.add(entry, runningTarget(entry.instance)!);
        this.rows.set(id,row);
        list.append(row.node);
      }
      const env = environmentName(entry.app,entry.instance);
      const game = launchedGame(entry.instance)?.registration.label;
      const title = row.node.querySelector('b')!;
      const subtitle = row.node.querySelector('small')!;
      if (title.textContent !== env) title.textContent = env;
      const label = game && game !== env ? game : '';
      if (subtitle.textContent !== label) subtitle.textContent = label;
      row.node.title = [env,label].filter(Boolean).join(' · ');
    }
    if (instanceId) this.selected = this.rows.get(instanceId);
    else if (!this.selected && (initial || this.rows.size === 1)) this.selected = this.rows.values().next().value;
    panel.classList.toggle('is-empty', !this.rows.size);
    this.selection();
  }

  async sample(state: AppState, read?: Read) {
    if (!this.panel || this.host?.state !== state) return;
    this.sync(state);
    void this.refreshTasks();
    if (!read) return;
    await Promise.all([...this.rows].map(async ([id,row]) => {
      const request = row.read = Symbol();
      let value: ContainerUsageResponse | undefined;
      try { value = await read(id); } catch { /* An unavailable metric stays blank. */ }
      if (this.rows.get(id) !== row || row.read !== request ||
          runningTarget(state.entries.find(e => e.instance?.instance_id === id)?.instance) !== row.target) return;
      if (!value?.ok || value.instance_id !== id) value = undefined;
      const meters = usageMeters(value);
      const cells = [value?.process_count, ...['cpu','memory'].map(k => meters.find(m => m.kind === k)?.value)];
      cells.forEach((v,i) => {
        const cell = row.node.children[i+1];
        const text = String(v ?? '—');
        if (cell.textContent !== text) cell.textContent = text;
      });
    }));
  }

  private clearDetails() {
    this.reading = this.snapshot = undefined;
    this.items.clear();
    this.panel?.querySelector('.tasks-items')?.replaceChildren();
  }

  private current(row: Row) {
    if (this.selected !== row || !this.host) return;
    return running(this.host.state).find(e => runningTarget(e.instance) === row.target)?.instance;
  }

  private async refreshTasks() {
    const row = this.selected;
    if (!row || this.reading || this.acting === row) return;
    const instance = this.current(row);
    if (!instance) return;
    const request = this.reading = Symbol();
    let result: WindowsTasks | undefined;
    try { result = await this.host!.state.bridge.getContainerTasks?.(instance.instance_id); }
    catch { /* Hide stale actions on a failed read. */ }
    if (this.reading !== request) return;
    this.reading = undefined;
    const current = this.current(row);
    if (!current) return;
    this.snapshot = result?.ok && result.instance_id === current.instance_id &&
      (!current.active_session_revision || result.session_revision === current.active_session_revision)
      ? withCpu(result, this.snapshot) : {ok:false, status:'failed', instance_id:current.instance_id};
    this.details();
  }

  private details() {
    const panel = this.panel;
    if (!panel || !this.selected || isPressed(panel)) return;
    const data = this.snapshot;
    const service = this.mode === 'services';
    const tasks = data?.ok && (!service || data.services_available) ? data[this.mode] : undefined;
    const message = panel.querySelector<HTMLElement>('.tasks-message')!;
    const text = !data ? trText('Loading…') : !tasks ? trText('Unavailable') : tasks.length ? '' : '—';
    if (message.textContent !== text) message.textContent = text;
    for (const tab of panel.querySelectorAll('button[data-list]')) {
      tab.setAttribute('aria-pressed', String(tab.getAttribute('data-list') === this.mode));
    }
    const table = panel.querySelector<HTMLElement>('.tasks-table')!;
    const sort = this.sort[this.mode];
    table.classList.toggle('is-service', service);
    table.setAttribute('aria-label', trText(service ? 'Services' : 'Processes'));
    for (const button of table.querySelectorAll<HTMLButtonElement>('[data-sort]')) {
      const field = button.dataset.sort;
      const cell = button.parentElement!;
      cell.hidden = service ? field === 'cpu' || field === 'private_bytes' : field === 'state';
      if (field === sort.field) cell.setAttribute('aria-sort', sort.descending ? 'descending' : 'ascending');
      else cell.removeAttribute('aria-sort');
    }
    const ordered: Task[] = [...(tasks ?? [])];
    ordered.sort((a,b) => {
      const left = a[sort.field], right = b[sort.field];
      if (left == null || right == null) return Number(left == null) - Number(right == null);
      const cmp = typeof left === 'string' ? left.localeCompare(String(right), undefined, {numeric:true}) : left - Number(right);
      return (sort.descending ? -cmp : cmp) || a.pid - b.pid;
    });
    const list = panel.querySelector<HTMLElement>('.tasks-items')!;
    const remaining = new Set(this.items.keys());
    const focused = list.contains(document.activeElement) ? document.activeElement as HTMLElement : null;
    const scroll = list.scrollTop;
    let cursor = list.firstElementChild;
    for (const task of ordered) {
      const key = JSON.stringify([this.mode, task.name, task.pid, task.started, data?.session_revision]);
      remaining.delete(key);
      let node = this.items.get(key);
      if (!node) {
        node = document.createElement('div');
        node.className = 'tasks-item';
        node.setAttribute('role','row');
        node.innerHTML = '<span role="cell" translate="no"></span><small role="cell"></small><small role="cell"></small>' +
          (service ? '' : '<small role="cell"></small>') + '<div role="cell"><button type="button"></button></div>';
        const name = node.firstElementChild as HTMLElement;
        name.title = name.textContent = task.name;
        node.children[1].textContent = task.pid ? String(task.pid) : '—';
        const button = node.querySelector('button')!;
        const label = trText(service ? 'Stop service' : 'End task');
        button.textContent = label;
        button.setAttribute('aria-label', `${label} · ${task.name} (PID ${task.pid})`);
        button.onclick = () => void this.end(task, service, label);
        this.items.set(key,node);
      }
      if (node !== cursor) list.insertBefore(node,cursor);
      cursor = node.nextElementSibling;
      const values = service ? [serviceStatus(task.state)] :
        [task.cpu == null ? '—' : `${task.cpu.toFixed(1)}%`, memoryText(task.private_bytes)];
      values.forEach((value,i) => {
        const cell = node.children[i+2];
        if (cell.textContent !== value) cell.textContent = value;
      });
      const button = node.querySelector('button')!;
      button.hidden = !task.allowed || (service && task.state !== 4) || !data?.session_revision ||
        !this.host?.state.bridge.actContainerTask;
      button.disabled = this.acting === this.selected;
    }
    for (const key of remaining) {
      this.items.get(key)?.remove();
      this.items.delete(key);
    }
    if (focused?.isConnected && document.activeElement !== focused) focused.focus({preventScroll:true});
    if (list.scrollTop !== scroll) list.scrollTop = scroll;
  }

  private async end(task: WindowsTask, service: boolean, label: string) {
    const row = this.selected;
    const bridge = this.host?.state.bridge;
    const revision = this.snapshot?.session_revision;
    if (!row || !revision || !bridge?.actContainerTask || this.acting === row) return;
    const valid = () => this.current(row) && this.snapshot?.session_revision === revision &&
      this.snapshot[service ? 'services' : 'processes']?.some(item => item.allowed &&
        item.name === task.name && item.pid === task.pid && item.started === task.started &&
        (!service || item.state === 4));
    const error = 'Task unavailable. Refresh and try again.';
    if (!valid()) return notify(error, 'warning');
    if (!await confirmQuit(`${label} · ${task.name} (PID ${task.pid})`,
      service ? 'Apps that use this service may stop working.' : 'Unsaved changes may be lost.', [], [], label)) return;
    if (!valid()) return notify(error, 'warning');
    this.acting = row;
    this.reading = undefined;
    this.details();
    try {
      const result = await bridge.actContainerTask(this.current(row)!.instance_id, {
        action: service ? 'stop-service' : 'end-task', session_revision:revision,
        name:task.name, pid:task.pid, started:task.started,
      });
      if (!result.ok) notify(error,'warning');
    } catch { notify(error,'error'); }
    finally {
      if (this.acting === row) this.acting = undefined;
      if (this.current(row)) await this.refreshTasks();
    }
  }

  private async openWindowsManager() {
    if (!this.host || !this.selected) return;
    const {state} = this.host;
    const selected = this.selected;
    const entry = running(state).find(e => runningTarget(e.instance) === selected.target);
    this.close(true);
    if (!entry?.instance) return notify('The selected app changed. Reopen its settings.', 'warning');
    if (!state.bridge.runContainerUtility) return;
    const instance = entry.instance;
    try {
      const result = await state.bridge.runContainerUtility({instance_id:instance.instance_id,
        expected_created_at:instance.created_at, utility:'taskmgr'});
      notifyContainerUtilityResult('taskmgr',result,environmentName(entry.app,instance));
    } catch (error) {
      notify(actionFailedMessage('Windows environment action',error),'error');
    }
  }

  outside(target: Element) {
    if (this.panel && !target.closest('dialog, [aria-modal="true"]') && !this.panel.contains(target) && !this.host?.usage.contains(target)) this.close();
  }

  key(event: KeyboardEvent) {
    if (event.defaultPrevented || event.repeat || document.querySelector('dialog[open], [aria-modal="true"]')) return;
    if (event.key === 'Escape' && !event.ctrlKey && !event.shiftKey && this.panel) {
      event.preventDefault();
      this.close(true);
    }
  }
}

export const taskManager = new TaskManager();
onOtherPopup('tasks', () => taskManager.close());
if (typeof document !== 'undefined') {
  document.addEventListener('keydown', event => taskManager.key(event));
  document.addEventListener('mousedown', event => {
    if (event.target instanceof Element) taskManager.outside(event.target);
  });
}
