import assert from 'node:assert/strict';
import test from 'node:test';
import { codeBlock } from '../scripts/highlight.mjs';

test('directory trees keep their columns, ordinary shell scripts still wrap on request', () => {
  for (const tree of ['src/\n├── a\n└── b', 'site/\n|-- blog/\n`-- images/', 'root\n+-- src']) {
    assert.match(codeBlock(tree, 'text'), /class="codeblock is-tree has-lines"/);
  }
  assert.match(codeBlock('assets/\n  icons/', 'tree'), /class="codeblock is-tree/);
  const script = codeBlock('echo first\n\necho last', 'bash');
  assert.doesNotMatch(script, /is-tree/);
  assert.equal(script.match(/class="line"/g).length, 3);
});
