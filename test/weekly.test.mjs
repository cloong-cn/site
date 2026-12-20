import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { weeklyMarkdown } from '../src/scripts/weekly.mjs';
import vm from 'node:vm';
import { blogHomePage, weeklyPage, WEEKLY } from '../src/templates/blog.mjs';

const source = readFileSync(new URL('../deploy/grok-weekly/Code.gs', import.meta.url), 'utf8');
const part = (mimeType, text) => ({ mimeType, body: { data: Buffer.from(text).toString('base64url') } });
function mock() {
  const config = {
    SENDER: 'sender@example.org', SUBJECT_CONTAINS: 'AI 周报',
    ENDPOINT: 'https://example.org/weekly-testing-only-01/api/import/ai-weekly', TOKEN: 'a'.repeat(64)
  };
  const requests = [], logs = [];
  const letter = (id, from, subject, label = 'label') => ({
    id, labelIds: [label], internalDate: '1767225600000',
    payload: {
      mimeType: 'multipart/mixed', headers: [{ name: 'from', value: from }, { name: 'Subject', value: subject }],
      parts: [
        { ...part('text/plain', '附件'), filename: 'attachment.txt' },
        { mimeType: 'multipart/alternative', parts: [
          part('text/html', '<p>富文本</p>'), part('text/plain', '## 要闻\n内容\nUnsubscribe\nprivate')
        ] }
      ]
    }
  });
  const letters = [
    letter('1', 'Grok <Sender@example.org>', 'Grok AI 周报'),
    letter('2', 'sender@example.org <other@example.org>', 'Grok AI 周报'),
    letter('3', config.SENDER, '别的内容'),
    letter('4', config.SENDER, config.SUBJECT_CONTAINS, 'other')
  ];
  const script = vm.createContext({
    console: { warn: m => logs.push(m), log: m => logs.push(m) },
    LockService: { getScriptLock: () => ({ tryLock: () => true, releaseLock() {} }) },
    PropertiesService: { getScriptProperties: () => ({
      getProperties: () => ({ ...config }), setProperty: (k, value) => { config[k] = value; }
    }) },
    Session: { getScriptTimeZone: () => 'Asia/Shanghai' },
    Utilities: {
      formatDate: (date, zone) => { assert.equal(zone, 'Asia/Shanghai'); return date.toISOString().slice(0, 10); },
      base64DecodeWebSafe: s => Buffer.from(s, 'base64url'), newBlob: data => ({ getDataAsString: () => data.toString() })
    },
    Gmail: { Users: {
      Labels: { list: () => ({ labels: [{ id: 'label', type: 'user', name: 'Grok-AI-Weekly' }] }) },
      Messages: {
        list: (user, options) => {
          assert.equal(user, 'me');
          assert.equal(options.labelIds.join(), 'label');
          assert.equal(options.q, 'newer_than:30d');
          return { messages: letters };
        },
        get: (_, id) => letters.find(m => m.id === id)
      }
    } },
    UrlFetchApp: { fetch(url, options) {
      requests.push({ url, ...options });
      return { getResponseCode: () => 201, getContentText: () => '{"status":"draft"}' };
    } }
  });
  vm.runInContext(source, script);
  return { script, requests, logs, config };
}

test('Gmail dry run, exact matching, plain MIME part and idempotent delivery', () => {
  const { script, config, logs, requests } = mock();
  script.previewWeekly();
  assert.equal(requests.length, 0);
  assert.match(logs[0], /匹配 1 封/);
  script.syncWeekly();
  script.syncWeekly();
  assert.equal(requests.length, 1);
  const r = requests[0];
  assert.equal(r.url, config.ENDPOINT);
  assert.equal(r.headers.Authorization, 'Bearer ' + config.TOKEN);
  assert.equal(r.followRedirects, false);
  assert.deepEqual(JSON.parse(r.payload), { id: 'gmail:1', subject: 'Grok AI 周报', date: '2026-01-01', body: '## 要闻\n内容' });
  assert.doesNotMatch(logs.join(), /内容|@example|private|aaaaaa/);
});

test('HTML-only messages retain headings and sources, drop trackers and active markup', () => {
  const { script } = mock();
  const body = script.content_(part('text/html', '<style>hide</style><h1>研究</h1><p>AI &amp; ML</p><li><a href="https://example.org/?a=1&amp;b=2">来源</a></li><img src="tracker"><script>evil</script>'));
  assert.match(body, /^## 研究\n\nAI & ML/);
  assert.ok(body.includes('- [来源](https://example.org/?a=1&b=2)'));
  assert.doesNotMatch(body, /hide|evil|tracker/);
});

test('unsafe destinations are refused, only acknowledged receipts stop retries', () => {
  const { script, config, requests } = mock();
  const endpoint = config.ENDPOINT;
  config.ENDPOINT = endpoint.replace('https:', 'http:');
  assert.throws(() => script.syncWeekly(), /ENDPOINT/);
  config.ENDPOINT = endpoint;
  const real = script.UrlFetchApp.fetch;
  for (const code of [409, 503, 200]) {
    script.UrlFetchApp.fetch = () => ({ getResponseCode: () => code, getContentText: () => '<html>' });
    assert.throws(() => script.syncWeekly(), /重试/);
    assert.equal(config.IMPORTED_IDS, undefined);
  }
  script.UrlFetchApp.fetch = real;
  script.syncWeekly();
  assert.equal(requests.length, 1);
});

test('series uses the newest issue, escapes mail metadata and keeps a separate blog entrance', () => {
  const ctx = { href: s => s, asset: s => s, files: { 'tz.json': 'tz.json' } }, cfg = { name: 'Test', url: '', blog: {}, links: [] };
  const issue = { title: 'AI 周报 · 2026 第 01 周｜<示例>', date: new Date('2026-01-02'), slug: 'example', description: '<img src=x>' };
  const page = weeklyPage(cfg, ctx, [issue]);
  assert.equal(page.path, WEEKLY);
  assert.match(page.body, /&lt;示例&gt;/);
  assert.doesNotMatch(page.body, /往期回顾|<img src=x>/);
  const empty = blogHomePage(cfg, ctx, [], []).body;
  assert.doesNotMatch(empty, /blog-sections/);
  assert.ok(!empty.includes(WEEKLY));

  const notes = blogHomePage(cfg, ctx, [], [], [issue]).body;
  assert.ok(notes.includes('<a href="/blog/" aria-current="page">技术笔记</a>'));
  assert.ok(notes.includes(`<a href="${WEEKLY}">AI 周报</a>`));
  assert.doesNotMatch(notes, /&lt;示例&gt;/);
  assert.ok(page.body.includes('<a href="/blog/">技术笔记</a>'));
  assert.ok(page.body.includes(`<a href="${WEEKLY}" aria-current="page">AI 周报</a>`));
});


test('weekly archive groups Monday through Sunday across years, newest first', () => {
  const ctx = { href: s => s, asset: s => s, files: { 'tz.json': 'tz.json' } };
  const cfg = { name: 'Test', url: '', blog: {}, links: [] };
  const posts = ['2025-12-29', '2026-01-05', '2026-01-04'].map(day =>
    ({ title: day, slug: day, date: new Date(day + 'T12:00:00') }));
  const html = weeklyPage(cfg, ctx, posts).body;
  assert.equal(html.match(/class="weekly-past"/g).length, 2);
  assert.match(html, /2025-12-29 至 2026-01-04/);
  assert.ok(html.indexOf('/2026-01-05/') < html.indexOf('/2026-01-04/'));
  assert.ok(html.indexOf('/2026-01-04/') < html.indexOf('/2025-12-29/'));
});

test('weekly Markdown handles mail quotes and Grok citations while preserving code', () => {
  const cite = '<grok:render type="render_inline_citation"><argument name="citation_id">42</argument></grok:render>';
  const escaped = cite.replaceAll('<', '&lt;').replaceAll('>', '&gt;');
  assert.equal(weeklyMarkdown('```markdown\n## 新闻\n&gt; 来源' + escaped + '\n```'), '## 新闻\n> 来源〔42〕');
  assert.equal(weeklyMarkdown('消息' + cite), '消息〔42〕');
  const code = '```xml\n' + cite + '\n```\n&lt;script&gt;';
  assert.equal(weeklyMarkdown(code), code);
});
