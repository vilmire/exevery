import type { Game } from './gameSettings';

// Match the core's preview without sending local paths or launch links back
// in a command line. A change of route under the same ID invalidates review.
export function targetFields({instance,reg}: Game) {
  const route=reg.launch_override;
  return [instance.instance_id,instance.created_at,reg.id,reg.path,route?.store_app_id,
    route?.launch_uri,route?.epic_catalog_id,route?.prefer_direct_exe,route?.install_dir];
}

export const targetStamp=(game:Game)=>reviewStamp(targetFields(game));

export async function reviewStamp(fields:unknown[]) {
  const bytes=new TextEncoder().encode(JSON.stringify(fields));
  const hash=await crypto.subtle.digest('SHA-256',bytes);
  return Array.from(new Uint8Array(hash),byte=>byte.toString(16).padStart(2,'0')).join('');
}
