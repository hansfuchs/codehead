import type { CollectionEntry } from 'astro:content';

/** A docs page as Markdown: title, description, body. */
export const markdown = (page: CollectionEntry<'docs'>) =>
  [`# ${page.data.title}`, '', `> ${page.data.description}`, '', (page.body ?? '').trim(), ''].join('\n');
