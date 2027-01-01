import { steps, callbacks } from './setupSteps.json';

type Plan = {guidance:string; callbacks:string[]; openAfterSetup?:boolean};
const plans: Record<string, Plan | null> = steps;
const scripts: Record<string, string> = callbacks;
export const openAfterSetup = (id:string) => plans[id]?.openAfterSetup === true;
export const recommended = (id:string) => plans[id] !== null;

// The portable worker reads only declarations. A full script also receives
// the callbacks selected by the bundled Luau plan.
export function setupCode(id:string) {
  return plans[id]?.guidance ?? '';
}

export function officialScript(id:string, source:string) {
  const plan = plans[id];
  if (!plan) return source;
  return [source.trim(), ...plan.callbacks.map(key=>scripts[key])].join('\n');
}
