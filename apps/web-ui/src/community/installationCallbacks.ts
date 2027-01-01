const header = /^on\.(install_check|install_failed|install_cancelled|download_completed)\(function\(event\)$/;
const condition = /^if event\.(?:readyToFinish|reason == "[a-z_]{1,60}"|bytes and event\.bytes > 0) then$/;
const statement = /^(?:install\.request_finish\(\)|notify\("[^"\\\p{Cc}]{1,180}"\))$/u;

// Keep data out of the program. Only a single optional conditional and fixed
// effects are accepted. Check again inside the worker, including stored copies.
export function eventHandlers(lines:string[]) {
  const handlers = new Map<string,string>();
  for (let i=0;i<lines.length;i++) {
    const line=lines[i].trim();
    if (!line) continue;
    const name=header.exec(line)?.[1];
    if (!name || handlers.has(name)) throw Error('event');
    const body=[line];
    const next=()=>lines[++i]?.trim();
    let action=next();
    if (condition.test(action)) {
      body.push(action);
      action=next();
      if (!statement.test(action)) throw Error('action');
      body.push(action);
      action=next();
      if (action==='else') {
        body.push(action);
        action=next();
        if (!statement.test(action)) throw Error('action');
        body.push(action);
        action=next();
      }
      if (action!=='end') throw Error('condition');
    } else if (!statement.test(action)) throw Error('action');
    body.push(action);
    if (next()!=='end)') throw Error('handler');
    handlers.set(name,[...body,'end)'].join('\n'));
  }
  return handlers;
}
