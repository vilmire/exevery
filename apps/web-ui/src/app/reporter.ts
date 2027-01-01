import type { AppState } from './state';

export interface ReportSubject { instanceId?: string; appName?: string; errorSummary?: string }
/** For an app built on this one that has someone to send a problem to. Without one, the pages offer the log and the report file alone. */
export interface Reporter {
  /** A button that sends what `subject` names when it is pressed. */
  button(state: AppState, testid: string, className: string): string;
  /** What became of the last one. */
  result(state: AppState, testid: string): string;
  send(state: AppState, root: HTMLElement, subject?: ReportSubject): void;
}
let current: Reporter | undefined;
export const setReporter = (reporter: Reporter): void => { current = reporter; };

/** The attribute of the button; `wireReport` finds it by this. */
export const REPORT_ACTION = 'send-support-report';
export const reportButton = (state: AppState, testid: string, className = 'btn-sm btn-primary'): string => current?.button(state, testid, className) ?? '';
export const reportResult = (state: AppState, testid: string): string => current?.result(state, testid) ?? '';
export function wireReport(element: ParentNode, state: AppState, root: HTMLElement, subject?: () => ReportSubject): void {
  element.querySelectorAll<HTMLButtonElement>(`[data-action="${REPORT_ACTION}"]`).forEach((button) =>
    button.addEventListener('click', () => current?.send(state, root, subject?.())));
}
