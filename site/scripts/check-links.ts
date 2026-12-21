/** After `astro build`: every internal link, anchor and file of dist/ exists, every docs page is in the sidebar. */
import { existsSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { Glob } from 'bun';
import { flat, href } from '../src/nav';

const dist = join(import.meta.dir, '../dist');
const site = 'https://codehead.sh';
const vercel = await Bun.file(join(import.meta.dir, '../vercel.json')).json();
const routed = new Set([...vercel.redirects, ...vercel.rewrites].map((route: { source: string }) => route.source));

const pages = new Map<string, string>();
for (const file of new Glob('**/*.{html,txt,md}').scanSync(dist)) {
  pages.set(`/${file}`, await Bun.file(join(dist, file)).text());
}

/** The file of dist/ behind PATH, as the host serves it. */
const served = (path: string) => {
  const file = decodeURIComponent(path.endsWith('/') ? `${path}index.html` : path);
  return existsSync(join(dist, file)) && statSync(join(dist, file)).isFile() ? file : undefined;
};

const errors = new Set<string>();

for (const [from, text] of pages) {
  const links = from.endsWith('.html')
    ? [...text.replace(/<script\b[^>]*>[\s\S]*?<\/script>/g, '').matchAll(/\s(?:href|src|poster)="([^"]+)"/g)].map((match) => match[1])
    : [...text.matchAll(/\]\(([^)\s]+)\)/g)].map((match) => match[1]);

  for (const raw of links) {
    const link = raw.replaceAll('&amp;', '&');
    const url = new URL(link, site + from.replace(/index\.html$/, ''));
    if (url.origin !== site || routed.has(url.pathname)) continue;

    const file = served(url.pathname);

    if (!file) {
      errors.add(`${from}: ${link}: 0 such file`);
      continue;
    }

    const id = decodeURIComponent(url.hash.slice(1));

    if (id && file.endsWith('.html') && !pages.get(file)?.includes(` id="${id}"`)) errors.add(`${from}: ${link}: 0 such heading`);
  }
}

const listed = new Set(flat.map((page) => `${href(page.slug)}index.html`));
for (const [page, text] of pages) {
  // a redirect of astro.config.mjs is a stub page, not docs
  if (text.includes('http-equiv="refresh"')) continue;
  if (page.startsWith('/docs/') && page.endsWith('.html') && !listed.has(page)) errors.add(`${page}: not in src/nav.ts`);
}

if (errors.size) {
  console.error([...errors].sort().join('\n'));
  process.exit(1);
}

console.log(`links ok: ${pages.size} files`);
