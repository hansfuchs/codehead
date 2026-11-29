import type { APIRoute } from 'astro';
import { flat, href } from '../nav';

/** sitemap.xml: the landing page, the core page and every docs page of the sidebar. */
export const GET: APIRoute = ({ site }) => {
  const urls = ['/', '/core/', ...flat.map((item) => href(item.slug))].map((path) => `  <url><loc>${new URL(path, site)}</loc></url>`);
  const body = `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls.join('\n')}\n</urlset>\n`;
  return new Response(body, { headers: { 'Content-Type': 'application/xml; charset=utf-8' } });
};
