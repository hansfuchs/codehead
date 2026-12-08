// DRAFT 2026-11-28: copy by an agent, the owner rewrites it before a deploy
import type { APIRoute } from 'astro';
import { getCollection } from 'astro:content';
import { nav, href } from '../nav';

/** llms.txt: what codehead is, then every docs page with its 1-line description. */
export const GET: APIRoute = async ({ site }) => {
  const pages = new Map((await getCollection('docs')).map((p) => [p.id === 'index' ? '' : p.id, p]));
  const out = [
    '# codehead',
    '',
    '> A terminal UI for coding agents, for Linux and macOS, for developers who do not want to hand over their thinking. codehead runs the agents in your terminal (Claude Code over `claude -p`, Codex over `codex app-server`, others over the Agent Client Protocol), runs your tests, linters and 2 scanners itself after each turn that changed files (the exit code counts, not the agent’s report) and your benchmarks base vs branch when a change touches their paths and before ship, sorts the diff by risk, tracks what you read, and asks before a push when something is open. Agents run in an OS sandbox by default. Apache-2.0, 0 telemetry, 0 account.',
    '',
    `Install: curl -fsSL ${new URL('/install', site)} | sh (1 binary into ~/.local/bin)`,
    'Source: https://github.com/hansfuchs/codehead',
    '',
    `Full text of every page: ${new URL('/llms-full.txt', site)}`,
    '',
  ];

  for (const g of nav) {
    out.push(`## ${g.label}`, '');

    for (const item of g.items) {
      const p = pages.get(item.slug);

      out.push(`- [${item.label}](${new URL(href(item.slug), site)}): ${p?.data.description ?? ''}`);
    }

    out.push('');
  }

  return new Response(out.join('\n'), { headers: { 'Content-Type': 'text/plain; charset=utf-8' } });
};
