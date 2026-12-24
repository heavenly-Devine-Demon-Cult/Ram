# RAM Website

The official website and documentation platform for the RAM programming language.
It lives in the same repository as the compiler but builds and deploys
independently.

## Stack

- **Astro** — site architecture, routing and static generation
- **TypeScript** — typed website logic (strict mode)
- **React** — interactive islands only (search, theme toggle, playground UI)
- **Tailwind CSS v4** — design tokens and styling
- **MDX** — documentation, tutorials and examples content
- **Shiki** — build-time syntax highlighting with a custom RAM grammar
- **Lucide** — interface icons

## Commands

Run from `website/`:

```sh
npm install
npm run dev      # local dev server
npm run build    # production build to dist/
npm run preview  # preview the production build
npm run check    # Astro + TypeScript checks
npm test         # verify build output, links and pages
```

## Architecture

```
website/
├── src/
│   ├── components/        # navigation, layout, code, playground, documentation, search
│   ├── layouts/           # BaseLayout, DocsLayout
│   ├── pages/             # index, download, playground, documentation, learn, ecosystem, community
│   ├── content/           # docs/, tutorials/, examples/ (MDX + JSON content collections)
│   ├── features/          # playground runtime contract + highlighter, search, themes, versioning
│   ├── lib/               # site config, URL helpers, RAM Shiki grammar, docs helpers
│   ├── styles/            # design tokens, base styles, code styles
│   └── types/             # shared type declarations
├── public/
├── tests/                 # production output tests (Node test runner)
├── astro.config.mjs
├── package.json
└── tsconfig.json
```

### Key design decisions

- **Static first.** Every page is pre-rendered. React is used only for the
  search dialog, theme toggle, mobile menu, copy buttons and playground.
- **Central configuration.** `src/lib/site.ts` holds project identity, version
  and navigation. `src/styles/global.css` holds the light/dark design tokens.
- **Project-site base paths.** Internal links go through `withBase()` in
  `src/lib/url.ts`. Locally the base is `/`; the deploy workflow sets
  `BASE_PATH=/<repo-name>` for GitHub Pages.
- **No fabricated runtime.** The playground is editor-only until a real
  WebAssembly runtime exists. `src/features/playground/runtime.ts` defines the
  `RamRuntime` contract and `registerRuntime()` hook so a future runtime can be
  added without touching the editor or output components.
- **Version-aware docs.** `src/features/versioning/versions.ts` tracks releases;
  docs frontmatter carries a `version` field.

## Adding a documentation page

1. Add an `.mdx` file under `src/content/docs/` with frontmatter:
   `title`, `description`, `section`, `order` (and optional `version`).
2. It appears automatically in the sidebar, search index and documentation
   overview. Sections are ordered: Getting Started, Language, Reference,
   Toolchain.

## Deployment

`.github/workflows/deploy-website.yml` builds only the website and publishes
`website/dist` to GitHub Pages. In the repository settings, set **Pages → Build
and deployment → Source** to **GitHub Actions**. The Rust CI is untouched.

## Adding a playground example

Add a JSON file under `src/content/examples/` with `title`, `description`,
`language`, `category`, `order`, `tags` and `code`. Examples are real files
copied from the repository's `examples/` directory.
