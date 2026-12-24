export interface SearchEntry {
  title: string;
  description: string;
  section: string;
  href: string;
  headings: string[];
  text: string;
}

export interface SearchResult extends SearchEntry {
  score: number;
}

function scoreEntry(entry: SearchEntry, terms: string[]): number {
  const title = entry.title.toLowerCase();
  const section = entry.section.toLowerCase();
  const headings = entry.headings.join(' ').toLowerCase();
  const body = entry.text.toLowerCase();
  let score = 0;

  for (const term of terms) {
    if (!term) continue;
    if (title === term) score += 20;
    else if (title.startsWith(term)) score += 12;
    else if (title.includes(term)) score += 8;
    if (section.includes(term)) score += 3;
    if (headings.includes(term)) score += 4;
    if (entry.description.toLowerCase().includes(term)) score += 3;
    const bodyIndex = body.indexOf(term);
    if (bodyIndex !== -1) score += 1;
  }
  return score;
}

export function searchEntries(entries: SearchEntry[], query: string): SearchResult[] {
  const terms = query
    .toLowerCase()
    .split(/\s+/)
    .map((t) => t.trim())
    .filter(Boolean);
  if (terms.length === 0) return [];

  return entries
    .map((entry) => ({ ...entry, score: scoreEntry(entry, terms) }))
    .filter((entry) => entry.score > 0)
    .sort((a, b) => b.score - a.score || a.title.localeCompare(b.title))
    .slice(0, 12);
}

/** Extract a short plain-text snippet around the first matching term. */
export function extractSnippet(text: string, query: string, length = 140): string {
  const term = query.toLowerCase().split(/\s+/).find(Boolean) ?? '';
  const index = term ? text.toLowerCase().indexOf(term) : -1;
  if (index === -1) return text.slice(0, length).trim() + (text.length > length ? '…' : '');
  const start = Math.max(0, index - 40);
  const snippet = text.slice(start, start + length).trim();
  return `${start > 0 ? '…' : ''}${snippet}${start + length < text.length ? '…' : ''}`;
}
