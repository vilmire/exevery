import type { ExeveryBridge } from '../bridge/types';
import { compatibility, type Metadata } from './catalogMeta';
import { trText } from '../i18n';

// Check only mandatory operations. Optional settings never prevent installation.
export function supportsWorkflow(bridge: Partial<ExeveryBridge>, kind: Metadata['kind']) {
  if (!kind) return true;
  if (!bridge.customInstallApp || !bridge.customRegisterLaunchTarget || !bridge.getLaunchCandidates) return false;
  if (kind === 'folder') return !!bridge.listFolderExecutables;
  if (kind === 'launcher')
    return !!(bridge.selectFile && bridge.runContainerUtility && bridge.launchContainerMetal);
  return true;
}
export async function checkLocal(bridge: Partial<ExeveryBridge>, meta?: Metadata) {
  if (!supportsWorkflow(bridge, meta?.kind)) return trText('Unsupported rules');
  let verdict = compatibility(meta);
  if (verdict === 'unknown') {
    const result = await bridge.getHostVersions?.().catch(() => undefined);
    verdict = compatibility(meta, result?.host);
  }
  if (verdict === 'ok') return;
  return trText(
    {
      app: 'App version mismatch',
      runtime: 'Runtime mismatch',
      unknown: 'Version unavailable',
      unsupported: 'Unsupported rules',
    }[verdict],
  );
}
