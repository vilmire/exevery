export interface BrandConfig {
  productName: string;
  /** The mark, as an SVG of its own size. */
  logo: string;
  /** What Settings says of this edition above the licences, a phrase; none without. */
  about?: string;
}

const TAGLINE = 'Run Windows apps and games on your Mac. No Windows required.';

/** The app as this repository builds it. The icon is the shell's (`ShellIdentity.community`). */
let brand: BrandConfig = {
  productName: 'Exevery Community',
  about: 'This is the Community Edition, built from source.',
  logo: `
    <svg viewBox="100 100 824 824" fill="none" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
      <rect x="100" y="100" width="824" height="824" rx="185" fill="#4C5B69"/>
      <rect x="262" y="292" width="500" height="440" rx="56" stroke="#fff" stroke-width="40"/>
      <path d="M262 396H762" stroke="#fff" stroke-width="40"/>
      <path d="M446 478L612 566L446 654Z" fill="#fff"/>
    </svg>
  `.trim(),
};

/** Another app made with this UI names itself. */
export function setBrand(own: BrandConfig): void {
  brand = own;
}

export const renderBrandLogoSvg = (): string => brand.logo;
export const getBrandAbout = (): string | undefined => brand.about;

let activeBrandName: string | null = null;

/**
 * Resolve the active product brand name.
 * Priority:
 * 1. Explicit runtime override via `setBrandName()`
 * 2. `?brand=` URL query parameter (useful for previews/screenshots)
 * 3. `window.__EXEVERY_BRAND_NAME__` injected by the native macOS shell (`CFBundleDisplayName`)
 * 4. what `setBrand()` gave, or this app's own
 */
export function getBrandName(): string {
  if (activeBrandName) return activeBrandName;
  if (typeof window !== 'undefined') {
    try {
      const param = new URLSearchParams(window.location?.search ?? '').get('brand')?.trim();
      if (param) return param;
    } catch {
      // Ignore URL parsing errors
    }
    const injected = (window as unknown as { __EXEVERY_BRAND_NAME__?: string }).__EXEVERY_BRAND_NAME__?.trim();
    if (injected) return injected;
  }
  return brand.productName;
}

export function setBrandName(name: string | null): void {
  activeBrandName = name ? name.trim() : null;
  if (typeof document !== 'undefined' && activeBrandName) {
    document.title = activeBrandName;
  }
}

export function getBrandTagline(): string {
  return TAGLINE;
}

/**
 * Puts the active brand name in place of the product name, leaving file paths,
 * URLs, environment variables (`EXEVERY_*`) and internal identifiers
 * (`exevery-core`, `exevery_`) as they are.
 */
export function applyBrandText(text: string, brandName: string = getBrandName()): string {
  if (!brandName || (!text.includes('Exevery') && !text.includes('Exevery'))) {
    return text;
  }
  // Only the standalone word, also with a Korean particle after it; not in a path
  // or an identifier such as "ExeveryMacShell". A brand name that starts with the
  // word itself is left alone, because text can pass through here twice. Folders
  // and disk images are called the same in every edition.
  return text.replace(/(?<![/\\])\b(?:Exevery|Exevery)(?![A-Za-z0-9_\\/-]| (?:Storage|Library|Prefixes|Games|Links)\b)/g, (token, offset: number) =>
    text.startsWith(brandName, offset) ? token : brandName);
}
