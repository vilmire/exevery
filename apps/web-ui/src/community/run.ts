/// <reference types="vite/client" />
import TemplateWorker from './luau.worker?worker&inline';
import { decode, validateRules, type Choice, type InstallStage } from './rules';

export function runRules(script: string, paths: string[], installer?: string): Promise<Choice> {
  try {
    validateRules(script, installer !== undefined);
    if (paths.length > 4096) throw Error('capacity');
  } catch (e) {
    return Promise.reject(e);
  }
  return runDecision({ script, installer, names: paths.map((path) => path.split(/[\\/]/).pop() ?? '') }, (data) =>
    decode(data, paths.length),
  );
}

export async function installationMessage(script:string, installer:string, stage:InstallStage) {
  if (!script.includes('on.'+stage+'(')) return;
  validateRules(script,true);
  return runDecision({script,installer,stage,names:[]},value=>{
    if (!Array.isArray(value) || value.length!==1 || typeof value[0]!=='string') throw Error('notice');
    return value[0] as string;
  });
}

export function runDecision<T>(input: unknown, read: (value: unknown) => T): Promise<T> {
  return new Promise((resolve, reject) => {
    const worker = new TemplateWorker();
    const stop = () => {
      clearTimeout(timer);
      worker.terminate();
    };
    const fail = () => {
      stop();
      reject(Error('rules'));
    };
    const timer = setTimeout(fail, 4000);
    worker.onerror = fail;
    worker.onmessageerror = fail;
    worker.onmessage = ({ data }) => {
      if (data === 'ready') {
        worker.postMessage(input);
        return;
      }
      stop();
      try {
        resolve(read(data));
      } catch {
        reject(Error('result'));
      }
    };
  });
}
