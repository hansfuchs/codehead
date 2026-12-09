import type { APIRoute } from 'astro';
import { getCollection } from 'astro:content';
import { href } from '../../nav';

/** Heading id as Astro's Markdown gives it (github-slugger). shortcut: 0 `-1` suffix for a repeated heading, add it once 2 headings of 1 page share a text. */
const slug = (heading: string) =>
  heading
    .toLowerCase()
    .replace(/[^\p{L}\p{M}\p{N}\p{Pc}\- ]/gu, '')
    .replace(/ /g, '-');

/** Markdown to plain text: 0 comments, tags, link targets, code marks, table pipes. */
const plain = (markdown: string) =>
  markdown
    .replace(/<!--[\s\S]*?-->/g, '')
    .replace(/<[^>]+>/g, ' ')
    .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/^\|?\s*-+\s*\|.*$/gm, '')
    .replace(/[`*|#>]/g, ' ')
    .replace(/\s+/g, ' ')
    .trim();

/** The docs search index: 1 entry per page section (its intro, each `##` / `###`). */
export const GET: APIRoute = async () => {
  const entries: { page: string; heading: string; url: string; text: string }[] = [];

  for (const page of await getCollection('docs')) {
    const url = href(page.id === 'index' ? '' : page.id);
    // a `#` line in a code block is no heading
    const body = (page.body ?? '').replace(/^```[\s\S]*?^```/gm, (block) => block.replace(/^#/gm, ' #'));
    const sections = body.split(/^#{2,3} (.+)$/m);

    entries.push({ page: page.data.title, heading: '', url, text: `${page.data.description} ${plain(sections[0])}` });

    for (let i = 1; i < sections.length; i += 2) {
      entries.push({ page: page.data.title, heading: sections[i].replace(/`/g, ''), url: `${url}#${slug(sections[i])}`, text: plain(sections[i + 1]) });
    }
  }

  return new Response(JSON.stringify(entries), { headers: { 'Content-Type': 'application/json' } });
};
