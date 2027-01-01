type TaskbarItem = 'tray' | 'usage';

export function taskbarVisible(item: TaskbarItem): boolean {
  try { return localStorage.getItem('exevery.taskbar.' + item) !== 'hidden'; }
  catch { return true; }
}

export function setTaskbarVisible(item: TaskbarItem, visible: boolean): void {
  try {
    if (visible) localStorage.removeItem('exevery.taskbar.' + item);
    else localStorage.setItem('exevery.taskbar.' + item, 'hidden');
  } catch { /* A read-only web view keeps the default. */ }
}
