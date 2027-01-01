import type { ContainerConfig, CpuClock, CpuCores } from '../bridge/types';
import { trText } from '../i18n';
import { esc } from './uiKit';

/** The user's choice, else the core's default. A value not known here is no choice. */
function inForce<T extends string>(chosen: string | undefined, choices: readonly T[], fallback: T | undefined): T {
  return choices.find((choice) => choice === chosen) ?? fallback ?? choices[0]!;
}

function row(key: string, label: string, options: readonly (readonly [string, string])[], value: string, help: string, disabled: string): string {
  return `<div class="info-row" data-testid="container-${key}-row">
            <span class="info-key">${esc(trText(label))}</span>
            <span class="info-val">
              <select class="detail-inline-select" data-container-cfg="${key}" data-testid="container-select-${key}" aria-label="${esc(trText(label))}"${disabled}>
                ${options.map(([option, name]) => `<option value="${option}"${option === value ? ' selected' : ''}>${esc(trText(name))}</option>`).join('')}
              </select>
            </span>
          </div>
          <p class="detail-hint">${esc(trText(help))}</p>`;
}

/** The two processor rows of an environment's performance and compatibility settings. */
export function processorRows(cfg: Partial<ContainerConfig>, disabled: string): string {
  const cores = inForce<CpuCores>(cfg.cpu_cores, ['actual', 'same'], cfg.cpu_cores_default);
  const clock = inForce<CpuClock>(cfg.cpu_clock, ['actual', 'counter'], cfg.cpu_clock_default);
  return `${row('cpu_cores', 'Processor cores', [['actual', 'As in this Mac'], ['same', 'All the same']], cores,
    'Choose “All the same” if a game is slow or uses only some cores.', disabled)}
          ${row('cpu_clock', 'Processor speed', [['actual', 'As in this Mac'], ['counter', 'Matched to the timer']], clock,
    'Choose “Matched to the timer” if a program runs too fast or too slow.', disabled)}
          <p class="detail-hint">${esc(trText('These apply the next time you open the app.'))}</p>`;
}
