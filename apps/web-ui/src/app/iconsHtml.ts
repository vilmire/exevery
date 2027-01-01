import type { AppInstance, ExecutableRegistration } from '../bridge/types';
import { appPaletteForSlug, renderAppVectorGlyph } from '../icons';
import { isPictureUrl } from '../bridge/pictures';
import { esc } from './uiKit';

/** Stop is a small square glyph with a hidden label, not a boxed button. */
const STOP_ICON_HTML =
  '<svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true"><rect x="3.5" y="3.5" width="9" height="9" rx="2" fill="currentColor"/></svg>';
// 1.5px-stroke glyphs for actions. Each button keeps its name for screen
// readers and as a hover title.
const ICON_SVG_ATTRS = 'width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"';
export const PLUS_ICON_HTML = `<svg ${ICON_SVG_ATTRS}><path d="M8 3.5v9M3.5 8h9"/></svg>`;
export const INSTALLER_ICON_HTML = `<svg ${ICON_SVG_ATTRS}><path d="M8 2.5v7M5 6.8l3 2.9 3-2.9"/><path d="M2.8 10.5v1.7c0 .7.6 1.3 1.3 1.3h7.8c.7 0 1.3-.6 1.3-1.3v-1.7"/></svg>`;
export const FOLDER_ICON_HTML = `<svg ${ICON_SVG_ATTRS}><path d="M2.5 4.8c0-.7.6-1.3 1.3-1.3h2.6l1.4 1.5h4.4c.7 0 1.3.6 1.3 1.3v5.4c0 .7-.6 1.3-1.3 1.3H3.8c-.7 0-1.3-.6-1.3-1.3V4.8Z"/></svg>`;
/** A TV or monitor. */
export const DISPLAY_ICON_HTML = '<svg viewBox="0 0 24 18" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2" y="1.500" width="20" height="12.500" rx="1.800"/><path d="M8 17h8"/></svg>';
export const HELP_ICON_HTML = '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="8" cy="8" r="6.5"/><path d="M6.1 6.3a1.9 1.9 0 1 1 2.8 1.7c-.6.3-.9.7-.9 1.3"/><path d="M8 11.3v.01"/></svg>';
export const CONTROLLER_ICON_HTML = '<svg viewBox="0 0 24 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M7 1.5h10c3 0 5 3.4 5.4 8.2.3 3.200-1 4.800-2.500 4.800-2.300 0-2.900-3.500-5-3.500H9.100c-2.100 0-2.700 3.500-5 3.500-1.500 0-2.800-1.600-2.500-4.800C2 4.900 4 1.500 7 1.500Z"/><path d="M6 6.200h3.400M7.700 4.500v3.400M16 4.900v.1M18 7v.1"/></svg>';
/** Icon followed by its name, for actions whose glyph alone is not obvious. */
export function iconLabelContentHtml(icon: string, label: string): string {
  return `${icon}<span>${esc(label)}</span>`;
}

export function stopIconContentHtml(label: string): string {
  return `${STOP_ICON_HTML}<span class="sr-only">${esc(label)}</span>`;
}

function initials(name: string): string {
  const ascii = name.split(/[^A-Za-z0-9]+/).filter(Boolean).slice(0, 2)
    .map((p) => p[0]?.toUpperCase() ?? '').join('');
  if (ascii) return ascii;
  const trimmed = name.trim();
  return trimmed ? Array.from(trimmed).slice(0, 1).join('').toUpperCase() : '?';
}

export function appIconInnerHtml(name: string, iconDataUrl?: string, slug = ''): string {
  if (isPictureUrl(iconDataUrl)) {
    return `<img class="app-pe-icon" src="${esc(iconDataUrl)}" alt="" draggable="false">`;
  }
  return renderAppVectorGlyph(slug || name, initials(name));
}

// Deterministic per-app accent hue + macOS squircle palette so every icon
// in the catalog reads as a distinct macOS app squircle.
function iconHue(slug: string): number {
  let hash = 0;
  for (let i = 0; i < slug.length; i++) {
    hash = (hash * 31 + slug.charCodeAt(i)) | 0;
  }
  return Math.abs(hash) % 360;
}

export function iconStyleAttr(slug: string, instance?: AppInstance, reg?: ExecutableRegistration, fallBackToApp = false): string {
  const p = appPaletteForSlug(slug);
  const binding = instance ? ` data-app-icon="${esc(JSON.stringify([instance.instance_id, reg?.id ?? '', slug, fallBackToApp]))}"` : '';
  return `${binding} style="--icon-hue: ${iconHue(slug)}; --squircle-bg1: ${p.bg1}; --squircle-bg2: ${p.bg2}; --squircle-glow: ${p.glow};"`;
}

const controls = {
  pin: '<path d="M7 2h7v7l-2-1-3 3v3l-7-7h3l3-3Z M5.5 10.5 1.8 14.2"/>',
  link: '<path d="M6 5 8 3a3.5 3.5 0 0 1 5 5l-2 2M5 6 3 8a3.5 3.5 0 0 0 5 5l2-2M6 10l4-4"/>',
  picture: '<rect x="1" y="2" width="14" height="12" rx="2"/><circle cx="5" cy="6" r="1.3"/><path d="m2 12 3-3 2 2 4-4 4 4"/>',
  apps: '<path d="M2 2h4v4H2zM10 2h4v4h-4zM2 10h4v4H2zM10 10h4v4h-4z"/>',
  show: '<path d="M1 8q7-10 14 0-7 10-14 0Z"/><circle cx="8" cy="8" r="2"/>',
  focus: '<rect x="6" y="2" width="8" height="8" rx="1.4"/><path d="M3.5 6H2v8h8v-1.5"/>',
  minimize: '<path d="M3 11h10"/>',
  maximize: '<rect x="3" y="3" width="10" height="10" rx="1"/>',
  restore: '<rect x="2" y="5" width="9" height="9" rx="1"/><path d="M5 3V2h9v9h-1"/>',
  recover: '<rect x="1" y="1" width="14" height="14" rx="2"/><path d="M4 4l2 2m-2 0h2V4m6 8-2-2m0 2v-2h2"/>',
  closeWindow: '<rect x="1" y="2" width="14" height="12" rx="2"/><path d="M6 6l4 4m0-4-4 4"/>',
  close: '<path d="M4 4l8 8m0-8-8 8"/>',
  display: '<rect x="1" y="2" width="14" height="10" rx="1.8"/><path d="M8 12v2M5 14h6"/>',
  keyboard: '<rect x="1" y="3" width="14" height="10" rx="2"/><path d="M4 6h.1M6.7 6h.1M9.3 6h.1M12 6h.1M4 8.5h.1M6.7 8.5h.1M9.3 8.5h.1M12 8.5h.1M6 11h4"/>',
  controller: '<path d="M6 4h4c2-1 3.3.2 4 2l1 5c.4 2-1.7 2.8-3 1.4L10 10.5H6l-2 1.9C2.7 13.8.6 13 1 11l1-5c.7-1.8 2-3 4-2Z"/><path d="M3.7 7H6M4.85 5.85v2.3M10 7.6h.1M12 6.2h.1"/>',
  details: '<circle cx="8" cy="8" r="6.5"/><path d="M8 7.4V11M8 4.7v.15"/>',
  settings: '<path d="M1.5 4h3m3 0h7M1.5 8h7m3 0h3M1.5 12h3m3 0h7"/><circle cx="6" cy="4" r="1.5"/><circle cx="10" cy="8" r="1.5"/><circle cx="6" cy="12" r="1.5"/>',
};

/** The same name is shown on hover, keyboard focus and to assistive technology. */
// A parked pointer must not hide keyboard help. WebKit does not always
// set :focus-visible when a dialog moves focus itself in response to Tab.
export function installActionHints() {
  let keyboard = false;
  const pointer = () => {
    if (!keyboard) return;
    keyboard = false;
    document.documentElement.removeAttribute('data-keyboard-hints');
  };
  window.addEventListener('keydown', event => {
    if (keyboard || !(event.key === 'Tab' || event.key.startsWith('Arrow'))) return;
    keyboard = true;
    document.documentElement.setAttribute('data-keyboard-hints', '');
  }, true);
  window.addEventListener('pointermove', pointer, true);
  window.addEventListener('pointerdown', pointer, true);
}

export function actionHint(label: string): string {
  return `<span class="action-hint">${esc(label)}</span>`;
}

export function actionIcon(icon: keyof typeof controls): string {
  return `<svg ${ICON_SVG_ATTRS}>${controls[icon]}</svg>`;
}

export function actionGlyph(icon: keyof typeof controls, label: string): string {
  return actionIcon(icon) + actionHint(label);
}
