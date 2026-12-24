import { createHighlighter, type Highlighter } from 'shiki';
import { ramGrammar } from './ram-grammar';

let highlighterPromise: Promise<Highlighter> | null = null;

const LANGS = [
  ramGrammar,
  'bash',
  'json',
  'toml',
  'yaml',
  'html',
  'css',
  'javascript',
  'typescript',
  'text',
];

export const SHIKI_THEMES = {
  light: 'github-light',
  dark: 'github-dark',
} as const;

async function getHighlighter(): Promise<Highlighter> {
  if (!highlighterPromise) {
    highlighterPromise = createHighlighter({
      themes: [SHIKI_THEMES.light, SHIKI_THEMES.dark],
      langs: LANGS,
    });
  }
  return highlighterPromise;
}

export function normalizeLanguage(lang: string): string {
  const map: Record<string, string> = {
    sh: 'bash',
    shell: 'bash',
    js: 'javascript',
    ts: 'typescript',
    txt: 'text',
    plaintext: 'text',
  };
  const normalized = lang.toLowerCase();
  return map[normalized] ?? normalized;
}

export async function highlightCode(code: string, lang = 'ram'): Promise<string> {
  const highlighter = await getHighlighter();
  const language = normalizeLanguage(lang);
  const available = highlighter.getLoadedLanguages();
  const resolved = available.includes(language) ? language : 'text';
  return highlighter.codeToHtml(code.replace(/\n$/, ''), {
    lang: resolved,
    themes: SHIKI_THEMES,
    defaultColor: false,
  });
}
