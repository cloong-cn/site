// Each release is complete. Only borrow immutable files from the previous release.
// The Markdown cache is private, bounded to one build, and replaced atomically.
import { readFile, writeFile, mkdir, rename } from 'node:fs/promises';
import { linkSync, unlinkSync, readFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import path from 'node:path';

export async function incremental({ root, out, previous, dependencies }) {
  const cache = path.join(process.env.SITE_CACHE_DIR || path.join(root, '.cache'), 'articles.json');
  const hash = createHash('sha256').update(process.version);
  for (const file of dependencies) hash.update(await readFile(file));
  const version = hash.digest('hex');
  let last = {};
  try {
    const data = JSON.parse(await readFile(cache, 'utf8'));
    if (data.version === version) last = data.entries || {};
  } catch { /* missing or incomplete cache */ }
  const entries = Object.create(null);
  const seriesKeys = new WeakMap();
  let hits = 0, reused = 0, pages = 0;
  const digest = value => createHash('sha256').update(JSON.stringify(value)).digest('hex');
  return {
    article(file, body, render) {
      const key = createHash('sha256').update(body).digest('hex');
      const old = last[file];
      if (old?.key === key && typeof old.html === 'string' && Array.isArray(old.notes)) {
        hits++;
        return entries[file] = { ...old, page: undefined };
      }
      return entries[file] = { key, ...render() };
    },
    // Include all visible cross-post dependencies. Never cache final font CSS:
    // the shared glyph set can change even when the article body stays the same.
    page(globalKey, post, older, newer, render) {
      const { related, links, backlinks, seriesPosts, ...own } = post;
      const title = p => p && [p.slug, p.title];
      const card = p => [...title(p), p.date, p.minutes, p.description, p.tags];
      if (seriesPosts && !seriesKeys.has(seriesPosts)) seriesKeys.set(seriesPosts, digest(seriesPosts.map(title)));
      const key = digest([globalKey, own, title(older), title(newer), related.map(card),
        [...links].map(card), backlinks.map(b => [title(b.post), b.post.date, b.context]),
        seriesKeys.get(seriesPosts)]);
      const entry = entries[post.file];
      const old = last[post.file]?.page;
      if (old?.key === key && typeof old.html === 'string') {
        pages++;
        return entry.page = old;
      }
      return entry.page = { key, ...render() };
    },
    reuse(file, bytes, includePage = false) {
      if (!previous) return false;
      const source = path.join(previous, path.relative(out, file));
      const created = [];
      try {
        if (!bytes.equals(readFileSync(source))) return false;
        // Link only into a new directory. Never write through a link on fallback.
        for (const suffix of includePage ? ['', '.gz', '.br'] : ['.gz', '.br']) {
          linkSync(source + suffix, file + suffix);
          created.push(file + suffix);
        }
        reused++;
        return true;
      } catch (e) {
        for (const name of created) unlinkSync(name);
        if (['ENOENT', 'EXDEV', 'EPERM', 'EMLINK', 'ENOTSUP'].includes(e.code)) return false;
        throw e;
      }
    },
    async save(reportCompression = true) {
      console.log(`复用 Markdown ${hits} 篇，复用文章页面 ${pages} 篇` + (reportCompression ? `，复用预压缩文件 ${reused} 组` : ''));
      const temp = cache + '.' + process.pid;
      await mkdir(path.dirname(cache), { recursive: true });
      await writeFile(temp, JSON.stringify({ version, entries }), { mode: 0o600 });
      await rename(temp, cache);
    },
  };
}
