import { installPhaseCopy } from '../runtime/progress';
import type { CustomInstallPhase } from '../bridge/types';
import type { CustomInstallWizardState as Wizard } from '../app/state';
import { trText } from '../i18n';

type Step = 'installed' | 'registered' | 'dotnet' | 'settings' | 'shortcut' | 'failed';
type Trace = { phases: CustomInstallPhase[]; steps: Step[] };
export function begin(w: Wizard) {
  w.recording = { phases: [], steps: [] };
  if (w.installPhase) phase(w, w.installPhase);
}
export function phase(w: Wizard, p: CustomInstallPhase) {
  const phases = w.recording?.phases;
  if (phases && Object.hasOwn(installPhaseCopy, p) && !phases.includes(p) && phases.length < 32) phases.push(p);
}
export function mark(w: Wizard, step: Step) {
  const steps = w.recording?.steps;
  if (steps && !steps.includes(step)) steps.push(step);
}
export type Recording = Trace;
export function showTrace(host: HTMLElement, w: Pick<Wizard, 'recording'>) {
  const trace = w.recording;
  if (!Array.isArray(trace?.steps) || !Array.isArray(trace.phases) || !trace.steps.length) return;
  const text: Record<Step, string> = {
    installed: 'Windows installer finished',
    registered: 'Launch target',
    dotnet: 'Microsoft .NET Framework',
    settings: 'Settings',
    shortcut: 'Mac 바로가기',
    failed: 'Install failed',
  };
  const details = document.createElement('details');
  const title = document.createElement('summary');
  title.textContent = trText('Installation steps');
  const list = document.createElement('ol');
  details.className = 'rule-tools installation-steps';
  for (const value of [...trace.phases.map((p) => installPhaseCopy[p]), ...trace.steps.map((s) => text[s])]) {
    if (typeof value !== 'string') continue;
    const li = document.createElement('li');
    li.textContent = trText(value);
    list.append(li);
  }
  details.append(title, list);
  host.append(details);
}
