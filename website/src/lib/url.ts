/**
 * URL helpers that respect Astro's configured `base` path, so the site works
 * both at `/` locally and at `/Ram/` on GitHub Pages project hosting.
 */

export function withBase(path = '/'): string {
  const base = import.meta.env.BASE_URL || '/';
  const cleanBase = base.endsWith('/') ? base.slice(0, -1) : base;
  if (!path || path === '/') return `${cleanBase}/` || '/';
  if (/^(?:[a-z]+:)?\/\//i.test(path) || path.startsWith('#') || path.startsWith('mailto:')) {
    return path;
  }
  const cleanPath = path.startsWith('/') ? path : `/${path}`;
  return `${cleanBase}${cleanPath}`;
}

export function isExternal(href: string): boolean {
  return /^(?:[a-z]+:)?\/\//i.test(href) || href.startsWith('mailto:');
}

/** Normalise a content slug to a URL path relative to the site root. */
export function slugToPath(slug: string): string {
  return slug.replace(/\/index$/, '').replace(/^\/+/, '');
}
