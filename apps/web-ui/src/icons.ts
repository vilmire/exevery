/** App and category icons: 1.5px-stroke glyphs in the current text colour. */

function escAttr(str: string): string {
  return str.replace(/[&<>"]/g, (c) =>
    ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c] ?? c));
}

export function appPaletteForSlug(_slug: string): {
  bg1: string;
  bg2: string;
  glow: string;
} {
  return {
    bg1: 'var(--surface-alt)',
    bg2: 'var(--surface-alt)',
    glow: 'transparent'
  };
}

export function renderAppVectorGlyph(_slug: string, fallbackMonogram: string): string {
  return `
    <svg class="app-squircle-svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <rect x="4" y="4" width="16" height="16" rx="2.5"/>
      <text x="12" y="14.5" text-anchor="middle" fill="currentColor" stroke="none" font-size="7.5" font-weight="600" font-family="-apple-system, BlinkMacSystemFont, sans-serif">${escAttr(fallbackMonogram)}</text>
    </svg>
  `;
}

export function renderSidebarNavIcon(page: 'library' | 'add' | 'recipes' | 'mine' | 'containers' | 'system'): string {
  switch (page) {
    case 'library':
      return `<svg class="nav-item-icon" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2.5" y="2.5" width="5.2" height="5.2" rx="1.2"/><rect x="10.3" y="2.5" width="5.2" height="5.2" rx="1.2"/><rect x="2.5" y="10.3" width="5.2" height="5.2" rx="1.2"/><rect x="10.3" y="10.3" width="5.2" height="5.2" rx="1.2"/></svg>`;
    case 'add':
      return `<svg class="nav-item-icon" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10 3v14M3 10h14"/></svg>`;
    case 'mine':
      return `<svg class="nav-item-icon" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.55" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10 5Q6 2 2 4v12q4-2 8 1 4-3 8-1V4q-4-2-8 1v12"/></svg>`;
    case 'recipes':
      return `<svg class="nav-item-icon" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="7.5" cy="6" r="3"/><path d="M1.5 17v-1a6 5 0 0 1 12 0v1M13 3.5a3 3 0 0 1 0 5.5m2 2.6c2 .8 3.5 2.5 3.5 5.4"/></svg>`;
    case 'containers':
      return `<svg class="nav-item-icon" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 2.2L15 5.5V12.5L9 15.8L3 12.5V5.5L9 2.2Z"/><path d="M3 5.5L9 8.8L15 5.5M9 8.8V15.8"/></svg>`;
    case 'system':
      return `<svg class="nav-item-icon" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 5H15M3 9H15M3 13H15"/><circle cx="6.5" cy="5" r="1.6" fill="var(--surface)"/><circle cx="11.5" cy="9" r="1.6" fill="var(--surface)"/><circle cx="8" cy="13" r="1.6" fill="var(--surface)"/></svg>`;
  }
}
