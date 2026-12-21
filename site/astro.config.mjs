// @ts-check
import { defineConfig } from 'astro/config';

export default defineConfig({
  site: 'https://codehead.sh',
  trailingSlash: 'always',
  redirects: { '/docs/dx/flows/': '/docs/dx/sequences/' },
  markdown: {
    shikiConfig: { theme: 'catppuccin-mocha', wrap: false },
  },
});
