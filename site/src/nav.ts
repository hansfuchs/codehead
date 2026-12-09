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
    ],
  },
  {
    label: 'Concepts',
    items: [
      { slug: 'concepts/tasks', label: 'Tasks' },
      { slug: 'concepts/threads', label: 'Threads' },
      { slug: 'concepts/projects', label: 'Projects' },
      { slug: 'concepts/agents', label: 'Agents' },
      { slug: 'concepts/messaging', label: 'Agents together' },
      { slug: 'concepts/thread-view', label: 'Thread view' },
      { slug: 'concepts/models', label: 'Models' },
    ],
  },
  {
    label: 'Developer experience',
    items: [
      { slug: 'dx/code-quality', label: 'Code quality' },
      { slug: 'dx/flows', label: 'Flows' },
      { slug: 'dx/review', label: 'Review and checks' },
      { slug: 'dx/merge', label: 'Merge' },
      { slug: 'dx/shortcuts', label: 'Shortcuts' },
      { slug: 'dx/notes', label: 'Notes and aliases' },
    ],
  },
  {
    label: 'Guides',
    items: [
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
