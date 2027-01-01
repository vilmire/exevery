import { LuauState } from 'luau-web';
import { eventHandlers } from './installationCallbacks';

const stages = ['install_check','install_failed','install_cancelled','download_completed'];
export async function evaluateEvent(input:{name:string;handler:string;fields:Record<string,unknown>}) {
  const {name,handler,fields}=input;
  if (!stages.includes(name) || typeof handler!=='string' || handler.length>1024 ||
      eventHandlers(handler.split('\n')).get(name)!==handler) throw Error('handler');
  const state=await LuauState.createAsync();
  try {
    const run=state.loadstring(`local ready, reason, bytes = ...
local message, request = "", false
local function notify(text) message = text end
local install = { request_finish = function() request = true end }
local on = { ${name} = function(callback)
    callback({readyToFinish = ready, reason = reason, bytes = bytes})
end }
${handler}
return message, request`, 'installation event', true);
    return await run(fields.readyToFinish===true, typeof fields.reason==='string'?fields.reason:'',
      typeof fields.bytes==='number' && Number.isSafeInteger(fields.bytes)?fields.bytes:0);
  } finally { state.destroy(); }
}
