import messages from './setupMessages.json';
import { getLocale } from '../i18n';

const catalogue: Record<string, Record<string,string>> = messages;

export function setupMessage(text:string, locale:string = getLocale()) {
  const match = Object.values(catalogue).find(row=>row.en === text);
  return { text:match?.[locale] ?? text, known:!!match };
}
