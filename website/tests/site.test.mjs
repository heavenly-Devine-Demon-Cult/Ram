import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const dist = path.resolve(__dirname, '..', 'dist');
const base = (process.env.BASE_PATH || '/').replace(/\/$/, '');

function rel(file) {
  return path.relative(dist, file);
}

function walk(dir, out = []) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) walk(full, out);
    else out.push(full);
  }
  return out;
}

assert.ok(fs.existsSync(dist), 'dist/ does not exist — run `npm run build` first');

const files = walk(dist);
const htmlFiles = files.filter((file) => file.endsWith('.html'));

const requiredPages = [
  'index.html',
  'download/index.html',
  'playground/index.html',
  'documentation/index.html',
  'documentation/introduction/index.html',
  'documentation/getting-started/index.html',
  'documentation/language-syntax/index.html',
  'documentation/tuples-and-destructuring/index.html',
  'documentation/maps/index.html',
  'documentation/generics/index.html',
  'documentation/traits/index.html',
  'documentation/enums/index.html',
  'documentation/built-in-functions/index.html',
  'documentation/native-compilation/index.html',
  'documentation/troubleshooting/index.html',
  'documentation/tooling/index.html',
  'learn/index.html',
  'learn/first-program/index.html',
  'learn/enums-and-matching/index.html',
  'learn/collections-and-options/index.html',
  'learn/generics-traits-and-closures/index.html',
  'ecosystem/index.html',
  'community/index.html',
  '404.html',
  'docs-index.json',
];

for (const page of requiredPages) {
  assert.ok(fs.existsSync(path.join(dist, page)), `missing built page: ${page}`);
}

// ---- Documentation search index -------------------------------------------
const searchIndex = JSON.parse(fs.readFileSync(path.join(dist, 'docs-index.json'), 'utf8'));
assert.ok(Array.isArray(searchIndex), 'docs-index.json should be an array');
assert.ok(searchIndex.length >= 22, `expected at least 22 docs entries, got ${searchIndex.length}`);

const hrefs = new Set();
for (const entry of searchIndex) {
  assert.ok(entry.title && entry.href && entry.section, 'search entry is missing fields');
  hrefs.add(entry.href);
}

// ---- Internal link checks --------------------------------------------------
function resolveInternal(href) {
  if (!href) return null;
  if (/^(?:[a-z]+:)?\/\//i.test(href) || href.startsWith('mailto:') || href.startsWith('tel:')) {
    return null;
  }
  if (href.startsWith('#')) return null;
  let target = href.split('#')[0].split('?')[0];
  if (!target) return null;
  if (!target.startsWith('/')) return null;
  if (base) {
    if (target === base) target = '/';
    else if (target.startsWith(`${base}/`)) target = target.slice(base.length);
    else return `outside-base:${href}`;
  }
  return target;
}

function fileForTarget(target) {
  const clean = decodeURIComponent(target).replace(/^\/+/, '');
  const candidates = [];
  if (!clean) candidates.push('index.html');
  else {
    candidates.push(clean);
    candidates.push(path.join(clean, 'index.html'));
    if (!path.extname(clean)) candidates.push(`${clean}.html`);
  }
  for (const candidate of candidates) {
    const full = path.join(dist, candidate);
    if (fs.existsSync(full) && fs.statSync(full).isFile()) return full;
  }
  return null;
}

const broken = [];
const checked = new Set();

for (const file of htmlFiles) {
  const html = fs.readFileSync(file, 'utf8');
  const linkPattern = /\b(?:href|src)="([^"]+)"/g;
  let match;
  while ((match = linkPattern.exec(html))) {
    const raw = match[1];
    const target = resolveInternal(raw);
    if (!target) continue;
    const key = `${rel(file)} -> ${raw}`;
    if (checked.has(key)) continue;
    checked.add(key);

    if (target.startsWith('outside-base:')) {
      broken.push(`${key} (link does not include base path ${base})`);
      continue;
    }
    if (!fileForTarget(target)) broken.push(key);
  }
}

assert.deepEqual(broken, [], `broken internal links/assets:\n${broken.join('\n')}`);

// ---- Content checks --------------------------------------------------------
const home = fs.readFileSync(path.join(dist, 'index.html'), 'utf8');
assert.ok(home.includes('Sanskrit within'), 'homepage should include the tagline');
assert.ok(home.includes('speed without'), 'homepage should include the tagline');
assert.ok(home.includes('fib.ram'), 'homepage should include code examples');
assert.ok(home.includes('0.36.0'), 'homepage should show the current version');
assert.ok(home.includes('traits_default.ram'), 'homepage should highlight default trait methods');
assert.ok(home.includes('ram doc'), 'homepage should highlight ram doc');
assert.ok(home.includes('try_to_int'), 'homepage should highlight fallible parsing');

const playground = fs.readFileSync(path.join(dist, 'playground/index.html'), 'utf8');
assert.ok(
  playground.includes('Browser execution is not available yet') ||
    playground.includes('Editor-only preview'),
  'playground should clearly label the editor-only experience',
);
assert.ok(playground.includes('playground-editor') || playground.includes('textarea'), 'playground editor should be rendered');

const tooling = fs.readFileSync(path.join(dist, 'documentation/tooling/index.html'), 'utf8');
assert.ok(tooling.includes('ram doc'), 'tooling docs should cover ram doc');
assert.ok(tooling.includes('editors/vscode'), 'tooling docs should cover the editor extension');
const builtinsDocs = fs.readFileSync(path.join(dist, 'documentation/built-in-functions/index.html'), 'utf8');
assert.ok(builtinsDocs.includes('try_to_int') && builtinsDocs.includes('from_codepoint'), 'builtin docs should include 0.36 helpers');

const docs = fs.readFileSync(path.join(dist, 'documentation/introduction/index.html'), 'utf8');
assert.ok(docs.includes('Beta software'), 'introduction should include the beta notice');
assert.ok(docs.includes('Documentation version'), 'docs should include version selector');
assert.ok(docs.includes('docs-copy-btn') || docs.includes('Copy'), 'docs should include copy affordances');

const theme = home.includes('ram-theme');
assert.ok(theme, 'theme initialisation script should be present');

console.log(`site tests passed: ${htmlFiles.length} pages, ${checked.size} internal links checked, ${searchIndex.length} docs indexed`);
