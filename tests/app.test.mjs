import assert from 'node:assert/strict';
import { test } from 'node:test';
import { filterHistory } from '../src/clipboard.ts';

const items = [
  { id: '1', kind: 'Text', source: 'Notepad', content: 'Tiếng Việt', createdAt: 0, pinned: false },
  { id: '2', kind: 'Code', source: 'Editor', content: 'const examples = [];', createdAt: 0, pinned: true },
];

test('history matches Unicode content, category and source', () => {
  assert.deepEqual(filterHistory(items, 'All', ' TIẾNG VIỆT '), [items[0]]);
  assert.deepEqual(filterHistory(items, 'Code', 'editor'), [items[1]]);
  assert.deepEqual(filterHistory(items, 'Pinned', 'notepad'), []);
  assert.deepEqual(filterHistory(items, 'Pinned', ''), [items[1]]);
});
