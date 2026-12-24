import { getCollection, type CollectionEntry } from 'astro:content';

export type DocEntry = CollectionEntry<'docs'>;

export interface DocNavItem {
  slug: string;
  title: string;
  order: number;
}

export interface DocNavSection {
  name: string;
  items: DocNavItem[];
}

const SECTION_ORDER = ['Getting Started', 'Language', 'Reference', 'Toolchain'];

export async function getDocsSorted(): Promise<DocEntry[]> {
  const docs = await getCollection('docs');
  return docs.sort((a, b) => a.data.order - b.data.order);
}

export function buildDocNav(docs: DocEntry[]): DocNavSection[] {
  const sections = new Map<string, DocNavItem[]>();
  for (const doc of docs) {
    const list = sections.get(doc.data.section) ?? [];
    list.push({ slug: doc.id, title: doc.data.title, order: doc.data.order });
    sections.set(doc.data.section, list);
  }

  const names = [...sections.keys()].sort((a, b) => {
    const ai = SECTION_ORDER.indexOf(a);
    const bi = SECTION_ORDER.indexOf(b);
    if (ai !== -1 && bi !== -1) return ai - bi;
    if (ai !== -1) return -1;
    if (bi !== -1) return 1;
    return a.localeCompare(b);
  });

  return names.map((name) => ({
    name,
    items: (sections.get(name) ?? []).sort((a, b) => a.order - b.order),
  }));
}

export function getSurroundingDocs(
  docs: DocEntry[],
  slug: string,
): { prev?: DocEntry; next?: DocEntry } {
  const index = docs.findIndex((doc) => doc.id === slug);
  if (index === -1) return {};
  return {
    prev: index > 0 ? docs[index - 1] : undefined,
    next: index < docs.length - 1 ? docs[index + 1] : undefined,
  };
}

/** Plain-text extraction for the client-side search index. */
export function stripMarkdown(markdown: string): string {
  return markdown
    .replace(/```[\s\S]*?```/g, ' ')
    .replace(/`([^`]*)`/g, '$1')
    .replace(/!\[[^\]]*\]\([^)]*\)/g, ' ')
    .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/^\s{0,3}#{1,6}\s+/gm, '')
    .replace(/^\s*[-*+]\s+/gm, '')
    .replace(/^\s*\d+\.\s+/gm, '')
    .replace(/^\s*>\s?/gm, '')
    .replace(/[*_~|]/g, ' ')
    .replace(/\s+/g, ' ')
    .trim();
}

export function extractHeadings(markdown: string): string[] {
  const headings: string[] = [];
  const pattern = /^#{2,3}\s+(.+)$/gm;
  let match: RegExpExecArray | null;
  while ((match = pattern.exec(markdown))) {
    headings.push(match[1].replace(/[*_`]/g, '').trim());
  }
  return headings;
}
