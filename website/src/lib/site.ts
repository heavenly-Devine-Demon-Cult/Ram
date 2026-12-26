/**
 * Central site configuration. Every page, navigation element and layout reads
 * from here so project identity, links and version info have one source of truth.
 */

export const SITE = {
  name: 'RAM',
  fullName: 'RAM Programming Language',
  tagline: 'Sanskrit within, speed without.',
  description:
    'RAM is an independent, general-purpose programming language written in Rust. Sanskrit-derived keywords, English aliases, a tree-walking interpreter and a native C backend.',
  version: '0.36.0',
  repoOwner: 'heavenly-Devine-Demon-Cult',
  repoName: 'Ram',
  repoUrl: 'https://github.com/heavenly-Devine-Demon-Cult/Ram',
  releasesUrl: 'https://github.com/heavenly-Devine-Demon-Cult/Ram/releases',
  issuesUrl: 'https://github.com/heavenly-Devine-Demon-Cult/Ram/issues',
  discussionsUrl: 'https://github.com/heavenly-Devine-Demon-Cult/Ram/discussions',
  license: 'MIT',
  author: 'RAM contributors',
} as const;

export interface NavItem {
  label: string;
  href: string;
  description?: string;
  external?: boolean;
}

export const PRIMARY_NAV: NavItem[] = [
  { label: 'Documentation', href: '/documentation', description: 'Language reference and guides' },
  { label: 'Learn', href: '/learn', description: 'Tutorials and exercises' },
  { label: 'Playground', href: '/playground', description: 'Write RAM in the browser' },
  { label: 'Download', href: '/download', description: 'Install and build' },
  { label: 'Ecosystem', href: '/ecosystem', description: 'Tools, libraries and the roadmap' },
  { label: 'Community', href: '/community', description: 'Contribute and report issues' },
];

export const FOOTER_NAV: { heading: string; items: NavItem[] }[] = [
  {
    heading: 'Language',
    items: [
      { label: 'Documentation', href: '/documentation' },
      { label: 'Getting Started', href: '/documentation/getting-started' },
      { label: 'Language Syntax', href: '/documentation/language-syntax' },
      { label: 'Built-in Functions', href: '/documentation/built-in-functions' },
      { label: 'Examples', href: '/documentation/examples' },
    ],
  },
  {
    heading: 'Learn',
    items: [
      { label: 'Tutorials', href: '/learn' },
      { label: 'Playground', href: '/playground' },
      { label: 'Download', href: '/download' },
      { label: 'Roadmap', href: '/ecosystem#roadmap' },
    ],
  },
  {
    heading: 'Project',
    items: [
      { label: 'GitHub', href: SITE.repoUrl, external: true },
      { label: 'Releases', href: SITE.releasesUrl, external: true },
      { label: 'Issues', href: SITE.issuesUrl, external: true },
      { label: 'Community', href: '/community' },
    ],
  },
];
