import type { APIRoute } from 'astro';
import { getCollection } from 'astro:content';
import { markdown } from '../../lib/markdown';

/** Each docs page as Markdown: its URL with `.md` (the introduction: /docs/index.md). */
export async function getStaticPaths() {
  return (await getCollection('docs')).map((page) => ({ params: { slug: page.id }, props: { page } }));
}

export const GET: APIRoute = ({ props }) =>
  new Response(markdown(props.page), { headers: { 'Content-Type': 'text/markdown; charset=utf-8' } });
