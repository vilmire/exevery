/**
 * The per-instance "Shader memory" setting (`shader_memory_limit`): how much of
 * the prepared shader pack DXMT loads into memory when a game starts. The pack
 * is ordered slowest pipelines first, and a loaded pack costs about its size in
 * RAM. exevery-core writes it to the pipeline cache's `load.json` each launch.
 *
 * Stored values: "all" (the default), "first" (the slowest pipelines only), or
 * a whole number of MiB from 1 to 9999999 with no leading zero. Core and the
 * shell bridge refuse anything else; a launch would read it as "all".
 */

export type ShaderMemoryChoice = 'all' | 'first' | 'limit';

export const SHADER_MEMORY_LIMIT_DEFAULT = 'all';

const MIB_PATTERN = /^[1-9][0-9]{0,6}$/;

/** The stored form of `raw`, or null when it is not a value core accepts. */
export function normalizeShaderMemoryLimit(raw: unknown): string | null {
  if (typeof raw === 'number') {
    return Number.isInteger(raw) ? normalizeShaderMemoryLimit(String(raw)) : null;
  }
  if (typeof raw !== 'string') return null;
  const value = raw.trim().toLowerCase();
  if (value === 'all' || value === 'first') return value;
  return MIB_PATTERN.test(value) ? value : null;
}

/** Splits a stored value into the UI's choice and MiB field. Anything core
 * would not accept shows as "all", which is what a launch does with it. */
export function shaderMemoryChoiceOf(raw: unknown): { choice: ShaderMemoryChoice; mib: string } {
  const value = normalizeShaderMemoryLimit(raw) ?? SHADER_MEMORY_LIMIT_DEFAULT;
  if (value === 'all' || value === 'first') return { choice: value, mib: '' };
  return { choice: 'limit', mib: value };
}

/** The value to save for a choice and the MiB field, or null when the field
 * does not hold a valid whole number of MiB (nothing should be saved then). */
export function shaderMemoryLimitFromInput(choice: ShaderMemoryChoice, mibInput: string): string | null {
  if (choice === 'all' || choice === 'first') return choice;
  const mib = mibInput.trim();
  return MIB_PATTERN.test(mib) ? mib : null;
}
