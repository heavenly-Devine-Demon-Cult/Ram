import type { APIRoute } from 'astro';
import { extractHeadings, getDocsSorted, stripMarkdown } from '@/lib/docs';
import type { SearchEntry } from '@/features/search/search';

export const GET: APIRoute = async () => {
  const docs = await getDocsSorted();
  const entries: SearchEntry[] = docs.map((doc) => ({
    title: doc.data.title,
    description: doc.data.description,
    section: doc.data.section,
    href: `/documentation/${doc.id}`,
    headings: extractHeadings(doc.body ?? ''),
    text: stripMarkdown(doc.body ?? ''),
  }));

  return new Response(JSON.stringify(entries), {
    headers: { 'Content-Type': 'application/json; charset=utf-8' },
  });
};
