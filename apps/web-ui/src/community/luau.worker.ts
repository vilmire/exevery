import { evaluateEvent } from './installationEventVM';
import { evaluateLauncher } from './launcherVM';
import { evaluate } from './vm';

self.onmessage = async ({ data }) => {
  try {
    self.postMessage(data.installEvent ? await evaluateEvent(data.installEvent) : data.launcher ? await evaluateLauncher(data.launcher) : await evaluate(data));
  } catch {
    self.postMessage(null);
  }
};
self.postMessage('ready');
