// Self-check of the docs search ranking: node src/lib/search.check.ts
import assert from 'node:assert/strict';
import { search } from './search.ts';

const entries = [
  { page: 'Agents', heading: '', url: '/a/', text: 'models and colors' },
  { page: 'Agents', heading: 'Colors', url: '/a/#colors', text: '23 pastels' },
  { page: 'Keys', heading: '', url: '/k/', text: 'the colors of the keys' },
];

assert.deepEqual(search(entries, '').length, 0);
assert.equal(search(entries, 'colors')[0].entry.url, '/a/#colors', 'a heading hit ranks first');
assert.deepEqual(search(entries, 'agents pastels').map((hit) => hit.entry.url), ['/a/#colors'], 'every word must hit');
