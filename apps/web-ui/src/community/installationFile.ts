import { eventHandlers } from './installationCallbacks';
import { cleanName, readSource, sourceLimit, valuesOf, type Recipe, type Kind } from './source';

const header = '-- Exevery Luau installation ';

export function installationText(recipe: Recipe) {
  const name = cleanName(recipe.name) || 'Recipe';
  const {kind,source,language,sha256} = recipe;
  const lines = [header + JSON.stringify({name,description:''}), `install.kind("${kind}")`];
  if (sha256) lines.push(`install.sha256("${sha256}")`);
  if (language !== 'auto' && !valuesOf(readSource(source,kind).statements,'language').length)
    lines.push(`language("${language}")`);
  lines.push(source);
  return lines.join('\n');
}

// Read only a single literal source. A web page must never be fetched as an installer.
export function fileDownload(source: string) {
  const matches = [...source.matchAll(/^[ \t]*(?:install\.download_page|(?:install\.)?download)\("([^"\\/:\r\n]+\.(?:exe|msi))",\s*"(https:\/\/[^"\\\s]+)"\)[ \t]*$/gm)];
  if (matches.length !== 1) return;
  const [line,filename,url] = matches[0];
  const links = [...source.matchAll(/^[ \t]*install\.terms\("(https:\/\/[^"\\\s]+)"\)[ \t]*$/gm)];
  if (links.length > 1) return;
  const terms = links[0]?.[1];
  try {
    for (const address of terms ? [url,terms] : [url]) {
      const target = new URL(address);
      if (target.username || target.password || target.hash) return;
    }
    return {line,filename,url,terms,pageOnly:line.trim().startsWith('install.download_page(')};
  } catch { return; }
}

// The host validates the launcher declarations and runs the workflow in
// separate bounded VMs. Only the portable rules go to the client picker.
export function filePlan(from:string) {
  // Published launchers carry their library scan after the callbacks. Keep it
  // separate from the installer rules and the optional drive permission.
  const scanCall = /(?:^|\n)install\.scan\((?:\[==\[\n([\s\S]*?)\]==\]|"(-- [^"\\\n]+)")(, "drives")?\)\s*$/.exec(from);
  const scan = scanCall?.[1] ?? scanCall?.[2];
  if (scanCall && (!scan?.trim() || scan.includes(']==]'))) throw Error('scan');
  const instructions = scanCall ? from.slice(0,scanCall.index) : from;
  const download = fileDownload(instructions);
  const declaration = /^install\.kind\("(installer|folder|launcher)"\)[ \t]*(?:\n|$)/.exec(from);
  const kind = (declaration?.[1] ?? 'launcher') as Kind;
  if ((download || scan) && kind !== 'launcher') throw Error('download');
  const body = instructions.slice(declaration?.[0].length ?? 0);
  const hash = /^install\.sha256\("([a-f0-9]{64})"\) *(?:\n|$)/.exec(body);
  const text = body.slice(hash?.[0].length ?? 0);
  const workflow = /^install\.workflow\(\[\[\n([\s\S]*?)^\]\]\)$/m.exec(text);
  if (workflow && (!workflow[1].trim() || workflow[1].includes(']]'))) throw Error('workflow');
  const flow = workflow ? {script:workflow[1],packages:[]} : undefined;
  let rulesText = workflow ? text.replace(workflow[0],'') : text;
  if (download?.terms) rulesText = rulesText.replace(/^[ \t]*install\.terms\("https:\/\/[^"\\\s]+"\)[ \t]*\n?/m,'');
  if (download?.pageOnly) rulesText = rulesText.replace(download.line,'');
  const lines = rulesText.split('\n');
  const start = lines.findIndex(line=>/^on\.(?:install_check|install_failed|install_cancelled|download_completed)\(/.test(line));
  const handlers = eventHandlers(start < 0 ? [] : lines.splice(start));
  let launcher:string|undefined;
  if (download?.line.trim().startsWith('download(') || (download?.pageOnly && lines.some(line=>line.startsWith('place("')))) {
    const boundary = lines.findIndex(line=>/^on\.\w+\(function\(\) notify\(/.test(line));
    const profile = lines.splice(0,boundary<0 ? lines.length : boundary);
    launcher = profile.join('\n');
    if ((!download.pageOnly && !launcher.includes(download.line)) || !profile.some(line=>line.startsWith('place("'))) throw Error('profile');
    lines.unshift(...profile.filter(line=>/^(?:client|format)\("/.test(line)));
  } else if (download && !download.pageOnly) {
    const i=lines.indexOf(download.line);
    if (i<0) throw Error('download');
    lines.splice(i,1);
  }
  const source=lines.join('\n').trim();
  const rules=readSource(source,kind);
  if (rules.problems.length || (!declaration && !rules.plain)) throw Error('rules');
  return {source,kind,handlers,sha256:hash?.[1],generated:{from,rules:source,download:!!download,flow,launcher,scan,scanDrives:!!scanCall?.[3]}};
}

export function installationFile(text:string) {
  if (!text.startsWith(header)) return;
  const end = text.indexOf('\n');
  if (end < 0) return;
  try {
    const {name,description} = JSON.parse(text.slice(header.length,end));
    if (typeof name !== 'string' || !cleanName(name) || typeof description !== 'string' ||
        header + JSON.stringify({name,description}) !== text.slice(0,end)) return;
    const from = text.slice(end+1);
    if (!from.trim() || new TextEncoder().encode(from).length > sourceLimit || from.includes('\0')) return;
    const {kind,source,generated,sha256}=filePlan(from);
    const recipe: Recipe = {name:cleanName(name),kind,language:'auto',source,sha256};
    return {recipe,generated};
  } catch { return; }
}
