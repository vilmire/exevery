import type { ResourceUsage } from '../bridge/types';

export type UsageKind = 'cpu' | 'memory' | 'gpu';

export interface UsageMeter {
  kind: UsageKind;
  /** Phrase key of the label. */
  label: 'CPU' | 'Memory' | 'GPU (whole Mac)';
  /** The figure itself, shown on hover and read by assistive technology. */
  value: string;
  /** How full the meter is, 0 to 1. */
  fraction: number;
}

const clamp = (value: number): number => Math.max(0, Math.min(1, value));

/** The meters for a set of Windows processes, in the order shown. One that
 *  has not been measured yet is left out rather than shown empty: CPU needs a
 *  second reading, and not every Mac reports GPU load. The CPU figure is a
 *  share of one core, as Activity Monitor shows it, so several busy threads
 *  read above 100%; the meter is that against all of the Mac's cores. GPU load
 *  exists for the whole Mac only, so it is passed in apart and only where the
 *  whole Mac is what is being shown. */
export function usageMeters(usage: ResourceUsage | undefined, gpuPercent?: number): UsageMeter[] {
  if (!usage?.ok || usage.process_count <= 0) return [];
  const meters: UsageMeter[] = [];
  if (typeof usage.cpu_percent_x10 === 'number') {
    const percent = usage.cpu_percent_x10 / 10;
    meters.push({
      kind: 'cpu', label: 'CPU',
      value: `${percent >= 10 ? Math.round(percent) : percent.toFixed(1)}%`,
      fraction: clamp(percent / (100 * Math.max(usage.cpu_cores ?? 1, 1))),
    });
  }
  const mib = usage.memory_bytes / (1024 * 1024);
  meters.push({
    kind: 'memory', label: 'Memory',
    value: mib >= 1024 ? `${(mib / 1024).toFixed(1)} GB` : `${Math.round(mib)} MB`,
    fraction: usage.memory_total_bytes ? clamp(usage.memory_bytes / usage.memory_total_bytes) : 0,
  });
  if (typeof gpuPercent === 'number') {
    meters.push({ kind: 'gpu', label: 'GPU (whole Mac)', value: `${Math.round(gpuPercent)}%`, fraction: clamp(gpuPercent / 100) });
  }
  return meters;
}
