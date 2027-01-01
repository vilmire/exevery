import { trText } from '../i18n';

// Both reviews show the same AppData scope, in the order the scanner reads it.
export function scanFolderNotice(scan?: string) {
  const folders: string[] = [];
  for (const line of scan?.split('\n') ?? []) {
    const text = line.trim();
    if (!text) continue;
    if (!text.startsWith('--')) break;
    const match = /^--\s*appdata:\s*(.+)$/.exec(text);
    if (match) folders.push(match[1].replace(/\/+$/, ''));
  }
  if (folders.length) return trText('This recipe reads these app data folders to find games:') + ' ' + folders.join(', ');
}

// Portable declarations from a checked installation script. No paths are
// searched. Backgrounds are resolved by the shell after registration.
export function installationOption(line:string) {
  if (line === 'choose_program("ask")') return ['choose_program','ask'] as const;
  if (line === 'shortcut("ask")') return ['shortcut','ask'] as const;
  const name = /^name\("([\p{L}\p{M}\p{N} _.,!()+-]{1,70})"\)$/u.exec(line);
  if (name && name[1].trim() === name[1]) return ['name',name[1]] as const;
  const image = /^background\("((?:[\p{L}\p{M}\p{N}_()+-][\p{L}\p{M}\p{N} _().+-]{0,63}\/){0,6}[\p{L}\p{M}\p{N}_()+-][\p{L}\p{M}\p{N} _().+-]{0,79}\.(?:png|jpe?g|webp))"\)$/iu.exec(line);
  if (image && new TextEncoder().encode(image[1]).length <= 320) return ['background',image[1]] as const;
}

export function installationOptions(source?:string) {
  const values:Partial<Record<'name'|'background'|'shortcut'|'choose_program',string>> = {};
  for (const line of source?.trim().split('\n') ?? []) {
    const option = installationOption(line);
    if (option) values[option[0]] = option[1];
  }
  return values;
}
