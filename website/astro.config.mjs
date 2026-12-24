// @ts-check
import { defineConfig } from 'astro/config';
import mdx from '@astrojs/mdx';
import react from '@astrojs/react';
import tailwindcss from '@tailwindcss/vite';
import { fileURLToPath } from 'node:url';
import { ramGrammar } from './src/lib/ram-grammar.ts';

// GitHub Pages project sites are served from /<repo>. Set BASE_PATH=/Ram in CI.
const base = process.env.BASE_PATH ?? '/';
const site = process.env.SITE_URL ?? 'https://heavenly-devine-demon-cult.github.io';
const cleanBase = base.endsWith('/') ? base.slice(0, -1) : base;

/**
 * Prefix root-relative links inside Markdown/MDX content with the configured
 * base path, so docs links work under GitHub Pages project hosting.
 * @returns {(tree: any) => void}
 */
function rehypeBaseLinks() {
  return (tree) => {
    /** @param {any} node */
    const walk = (node) => {
      if (!node || typeof node !== 'object') return;
      if (
        node.type === 'element' &&
        node.tagName === 'a' &&
        node.properties &&
        typeof node.properties.href === 'string'
      ) {
        const href = node.properties.href;
        if (cleanBase && href.startsWith('/') && !href.startsWith('//')) {
          if (href !== cleanBase && !href.startsWith(`${cleanBase}/`)) {
            node.properties.href = `${cleanBase}${href}`;
          }
        }
      }
      if (Array.isArray(node.children)) node.children.forEach(walk);
    };
    walk(tree);
  };
}

export default defineConfig({
  site,
  base,
  trailingSlash: 'ignore',
  integrations: [mdx(), react()],
  markdown: {
    rehypePlugins: [rehypeBaseLinks],
    shikiConfig: {
      themes: {
        light: 'github-light',
        dark: 'github-dark',
      },
      langs: [ramGrammar],
      wrap: false,
    },
  },
  vite: {
    plugins: [tailwindcss()],
    resolve: {
      alias: {
        // lucide-react's "node" export condition points at CommonJS, which
        // breaks named imports during Node prerendering. Resolve the ESM build.
        'lucide-react': fileURLToPath(
          new URL('./node_modules/lucide-react/dist/esm/lucide-react.mjs', import.meta.url),
        ),
      },
    },
  },
});
