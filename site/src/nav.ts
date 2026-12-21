/** Docs sidebar: groups and their pages (slug under /docs/), in reading order. */
export const nav: { label: string; items: { slug: string; label: string }[] }[] = [
  {
    label: 'Start',
    items: [
      { slug: '', label: 'Introduction' },
      { slug: 'requirements', label: 'Requirements' },
      { slug: 'installation', label: 'Installation' },
      { slug: 'quick-start', label: 'Quick start' },
      { slug: 'faq', label: 'Questions' },
      { slug: 'troubleshooting', label: 'Troubleshooting' },
    ],
  },
  {
    label: 'Concepts',
    items: [
      { slug: 'concepts/tasks', label: 'Tasks' },
      { slug: 'concepts/threads', label: 'Threads' },
      { slug: 'concepts/agents', label: 'Agents' },
      { slug: 'concepts/spaces', label: 'Spaces' },
      { slug: 'concepts/messaging', label: 'Agents together' },
      { slug: 'concepts/thread-view', label: 'Thread view' },
      { slug: 'concepts/models', label: 'Models' },
    ],
  },
  {
    label: 'Developer experience',
    items: [
      { slug: 'dx/code-quality', label: 'Code quality' },
      { slug: 'dx/code-tab', label: 'Code tab' },
      { slug: 'dx/sequences', label: 'Sequences' },
      { slug: 'dx/review', label: 'Review and checks' },
      { slug: 'dx/merge', label: 'Merge' },
      { slug: 'dx/shortcuts', label: 'Shortcuts' },
      { slug: 'dx/notes', label: 'Notes and aliases' },
    ],
  },
  {
    label: 'Recipes',
    items: [
      { slug: 'recipes', label: 'All recipes' },
      { slug: 'recipes/fix-a-bug', label: 'Fix a bug' },
      { slug: 'recipes/issue-to-merge', label: 'Issue to merge' },
      { slug: 'recipes/second-opinion', label: 'Second opinion' },
      { slug: 'recipes/pr-feedback', label: 'Clear PR feedback' },
      { slug: 'recipes/race', label: 'Race 2 agents' },
      { slug: 'recipes/fan-out', label: 'Fan out a refactor' },
      { slug: 'recipes/audit', label: 'Audit a repo' },
      { slug: 'recipes/prove-a-speedup', label: 'Prove a speedup' },
      { slug: 'recipes/cut-cost', label: 'Cut the cost' },
      { slug: 'recipes/plan-limit', label: 'Plan limit hit' },
      { slug: 'recipes/share-with-team', label: 'Share with your team' },
      { slug: 'recipes/script-a-thread', label: 'Script a thread' },
    ],
  },
  {
    label: 'Coming from',
    items: [
      { slug: 'guides/from-claude-code-in-tmux', label: 'Claude Code in tmux' },
      { slug: 'guides/from-conductor', label: 'Conductor' },
      { slug: 'guides/from-herdr', label: 'herdr' },
      { slug: 'guides/from-desktop-apps', label: 'Desktop apps' },
    ],
  },
  {
    label: 'Guides',
    items: [
      { slug: 'guides/ide', label: 'Your IDE' },
      { slug: 'guides/monorepos', label: 'Monorepos' },
      { slug: 'guides/local-agents', label: 'Local agents (OpenCode)' },
      { slug: 'guides/issue-trackers', label: 'Issue trackers' },
    ],
  },
  {
    label: 'Reference',
    items: [
      { slug: 'reference/cli', label: 'CLI' },
      { slug: 'reference/keys', label: 'Keys' },
      { slug: 'reference/features', label: 'Features by key' },
      { slug: 'reference/configuration', label: 'Configuration' },
      { slug: 'reference/files', label: 'Files' },
    ],
  },
];

export const flat = nav.flatMap((g) => g.items);

export const href = (slug: string) => (slug ? `/docs/${slug}/` : '/docs/');

export const hrefMd = (slug: string) => `/docs/${slug || 'index'}.md`;
