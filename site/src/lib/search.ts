/**
 * Docs search: `ctrl+k` / `⌘k` (or the sidebar button) opens a dialog over /docs/search.json,
 * 1 entry per page section. Every typed word must hit (page, heading or text); a hit in the
 * title or heading ranks first.
 */
type Entry = { page: string; heading: string; url: string; text: string };

const MAX = 20;
const escape = (text: string) =>
  text.replace(/[&<>"]/g, (char) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[char]!);

/** TEXT with every WORDS hit in <mark>, HTML-escaped. */
const mark = (text: string, words: string[]) => {
  const pattern = new RegExp(`(${words.map((word) => word.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|')})`, 'gi');

  return text
    .split(pattern)
    .map((part, i) => (i % 2 ? `<mark>${escape(part)}</mark>` : escape(part)))
    .join('');
};

/** About 140 characters of TEXT around its 1st hit of WORDS. */
const snippet = (text: string, words: string[]) => {
  const lower = text.toLowerCase();
  const at = Math.min(...words.map((word) => lower.indexOf(word)).filter((index) => index >= 0), text.length);
  const start = Math.max(0, at - 40);

  return (start ? '…' : '') + text.slice(start, start + 140) + (start + 140 < text.length ? '…' : '');
};

export function search(entries: Entry[], query: string): { entry: Entry; score: number }[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);

  if (!words.length) return [];

  return entries
    .map((entry) => {
      const head = `${entry.page} ${entry.heading}`.toLowerCase();
      const body = entry.text.toLowerCase();

      if (!words.every((word) => head.includes(word) || body.includes(word))) return { entry, score: -1 };

      return { entry, score: words.filter((word) => head.includes(word)).length * 10 - (entry.heading ? 0 : 1) };
    })
    .filter((hit) => hit.score >= 0)
    .sort((a, b) => b.score - a.score)
    .slice(0, MAX);
}

export function initSearch() {
  const dialog = document.querySelector<HTMLDialogElement>('[data-search]');

  if (!dialog) return;

  const input = dialog.querySelector('input')!;
  const list = dialog.querySelector('ul')!;
  let entries: Entry[] | undefined;
  let at = 0;

  if (/Mac|iPhone|iPad/.test(navigator.platform)) {
    document.querySelectorAll('[data-search-key]').forEach((key) => (key.textContent = '⌘k'));
  }

  const select = (index: number) => {
    const rows = list.querySelectorAll('a');

    if (!rows.length) return;

    at = (index + rows.length) % rows.length;
    rows.forEach((row, i) => row.setAttribute('aria-selected', String(i === at)));
    rows[at].scrollIntoView({ block: 'nearest' });
  };

  const render = () => {
    const query = input.value.trim();
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    const hits = search(entries ?? [], query);

    list.innerHTML = hits
      .map(
        ({ entry }) =>
          `<li><a href="${escape(entry.url)}" role="option"><span class="label">${escape(entry.page)}${entry.heading ? ` › ${mark(entry.heading, words)}` : ''}</span><span>${mark(snippet(entry.text, words), words)}</span></a></li>`,
      )
      .join('');

    if (query && !hits.length) list.innerHTML = '<li class="empty">0 results</li>';

    select(0);
  };

  const open = async () => {
    dialog.showModal();
    input.select();
    entries ??= await fetch('/docs/search.json').then((response) => response.json());
    render();
  };

  document.querySelectorAll('[data-search-open]').forEach((button) => button.addEventListener('click', open));
  input.addEventListener('input', render);

  document.addEventListener('keydown', (event) => {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
      event.preventDefault();
      dialog.open ? dialog.close() : open();
    }
  });

  dialog.addEventListener('keydown', (event) => {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      select(at + (event.key === 'ArrowDown' ? 1 : -1));
    } else if (event.key === 'Enter') {
      list.querySelectorAll('a')[at]?.click();
    }
  });

  // a click on the backdrop (the dialog itself, outside its content) closes it
  dialog.addEventListener('click', (event) => event.target === dialog && dialog.close());
  // a link to a section of this page: the dialog must go, the page scrolls
  list.addEventListener('click', () => dialog.close());
}
