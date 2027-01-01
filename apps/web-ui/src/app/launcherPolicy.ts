import { shell } from './libraryRules.json';
import type { ExecutableRegistration } from '../bridge/types';

export const launcherRegistrations = new Set(shell.clients.flatMap(c => c.registration ? [c.registration] : []));
export const deferredProfile = (slug: string) => shell.clients.some(c => c.deferred && c.id === slug);
export const clientLink = (uri: string) => shell.clients.some(c => c.clientLaunch && uri.toLowerCase().startsWith(c.scheme + '://'));
export const routedRegistration = (id: string) => shell.clients.some(c => (c.clientLaunch || c.directChoice) && id.startsWith(c.prefix));

export function offersDirectLaunch(reg: ExecutableRegistration): boolean {
  const uri = reg.launch_override?.launch_uri?.trim().toLowerCase() ?? '';
  return shell.clients.some(c => c.directChoice && reg.id !== c.registration &&
    (reg.id.startsWith(c.prefix) || uri.startsWith(c.scheme + '://')));
}

export function numberedRegistration(slug: string, registration: string): string | undefined {
  const client = shell.clients.find(c => c.deferred && c.id === slug && registration.startsWith(c.prefix));
  const id = client && registration.slice(client.prefix.length);
  return id && /^[1-9][0-9]{0,9}$/.test(id) ? id : undefined;
}
