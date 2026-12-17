import type { CollectionEntry } from 'astro:content';

/** A docs page as Markdown: title, description, body without its comments. */
export const markdown = (page: CollectionEntry<'docs'>) =>
  [`# ${page.data.title}`, '', `> ${page.data.description}`, '', (page.body ?? '').replace(/<!--[\s\S]*?-->\n?/g, '').trim(), ''].join('\n');
