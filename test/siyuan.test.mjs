import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import vm from 'node:vm';

const source = await readFile(new URL('../src/scripts/siyuan.js', import.meta.url), 'utf8');
const id = '20261210103001-abcdef1';
function setup(reply) {
  const calls = [];
  const window = {};
  vm.runInNewContext(source, {
    window, AbortController, setTimeout, clearTimeout, fetch: async (url, options) => {
      calls.push({ url, options });
      return reply(url, JSON.parse(options.body));
    },
  });
  const controller = new AbortController();
  const api = window.Site.siyuan;
  return { api, calls, controller, client: api.reader('fixture', controller.signal) };
}

test('document link, title, image, local-only token and code samples', async () => {
  const { calls, client, api } = setup((url, body) => {
    if (url.endsWith('getFile')) {
      assert.equal(body.path, '/data/assets/截图 1.png');
      return new Response('fixture', { headers: { 'Content-Type': 'image/png' } });
    }
    assert.equal(body.id, id);
    return Response.json({ code: 0, data: { hPath: '/笔记/标题', content: '# 标题\n正文' } });
  });
  const result = await client.document('siyuan://blocks/' + id + '?focus=1');
  assert.equal(result.title, '标题');
  assert.equal(result.body, '正文');
  assert.equal((await client.image('assets/截图%201.png')).type, 'image/png');
  assert.deepEqual(calls.map(c => c.url), ['http://127.0.0.1:6806/api/export/exportMdContent','http://127.0.0.1:6806/api/file/getFile']);
  for (const { options } of calls) {
    assert.equal(options.headers.Authorization, 'Token fixture');
    assert.equal(options.redirect, 'error');
    assert.equal(options.credentials, 'omit');
  }
  assert.equal(api.prose('x `x`\n~~~\nx\n~~~', s => s.replaceAll('x','z')), 'z `x`\n~~~\nx\n~~~');
});

test('reject arbitrary URLs and out-of-scope resources before sending requests', async () => {
  const { calls, client, controller } = setup(() => { throw new Error('unexpected request'); });
  await assert.rejects(client.document('https://other.invalid/' + id), /文档/);
  for (const file of ['assets/%2e%2e/secret.jpg', 'assets/sub/../file.png', 'assets/..%5Cx.png', 'assets/private.txt', 'https://other.invalid/test.gif'])
    assert.throws(() => client.image(file), /路径/);
  controller.abort();
  await assert.rejects(client.document(id), /取消/);
  assert.equal(calls.length, 0);
});

test('permission failures and empty documents cannot replace the draft', async () => {
  await assert.rejects(setup(() => new Response('', { status: 403 })).client.document(id), /令牌/);
  await assert.rejects(setup(() => Response.json({ code: 0, data: { content: ' ' } })).client.document(id), /为空/);
});

test('paths with spaces, encoded Unicode, nested parentheses and captions round-trip outside code', () => {
  const { api } = setup();
  const code = '\x60![例](assets/ignore.png)\x60\n~~~md\n![例](assets/example.png)\n~~~';
  const doc = ['![图](assets/山林 (1).png "图注")', '![图](<./assets/小溪 (山(2)).webp>)',
    "<img src='assets/%E5%B1%B1%20(2).jpg'>", '![图](assets/山林 (1).png)', code].join('\n');
  const report = api.review(doc);
  assert.deepEqual([...report.images].map(api.asset), ['/data/assets/山林 (1).png', '/data/assets/小溪 (山(2)).webp', '/data/assets/山 (2).jpg']);
  assert.equal(api.mapImages(doc, url => '/media/' + report.images.indexOf(url)),
    ['![图](/media/0 "图注")', '![图](</media/1>)', "<img src='/media/2'>", '![图](/media/0)', code].join('\n'));
  assert.equal(api.review('![错误](assets/../private.png)').invalid.length, 1);
});

test('unresolved blocks and dynamic queries survive until explicitly handled', async () => {
  const { api, calls, client } = setup(() => Response.json({ code: 0, data: { kramdown: '## 另一篇笔记\n{: id="x"}' } }));
  const raw = '((' + id + '))';
  const doc = ['((' + id + ' "文字"))',raw,raw,'{{SELECT * FROM blocks}}','[附件](assets/文件.pdf)',
    '[笔记](siyuan://blocks/' + id + ')','\x60' + raw + '\x60'].join('\n');
  const first = api.review(doc);
  assert.equal(first.queries, 1);
  assert.equal(first.attachments, 1);
  assert.equal(first.labels, 2);
  assert.deepEqual([...first.pending], [id]);
  assert.ok(first.body.includes(raw));
  assert.ok(api.unresolved(first.body));
  assert.ok(!api.unresolved('\x60' + raw + '\x60'));
  assert.equal(calls.length, 0);
  const resolved = new Map([[id, await client.block(id)]]);
  assert.equal(calls[0].url, 'http://127.0.0.1:6806/api/block/getBlockKramdown');
  assert.equal(api.review(doc, resolved).loaded, 2);
  assert.equal(api.review(raw, resolved).body, '另一篇笔记');
  await assert.rejects(setup(() => Response.json({ code: 0, data: { kramdown: raw } })).client.block(id), /普通短文本/);
  await assert.rejects(client.block('not-a-block'), /文档/);
  assert.equal(calls.length, 1);
});
