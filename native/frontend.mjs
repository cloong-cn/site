// Compile browser bundles and static UI fragments once, without loading posts or server data.
import { prepareFonts } from './fonts.mjs';
import { writeFile, mkdir, readFile, readdir } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { layout } from '../src/templates/layout.mjs';
import { adminPage, trapPage, shareButton, orbitNav, comments, archivePage, blogHomePage, blogHeader, notFoundPage, WEEKLY } from '../src/templates/blog.mjs';
import { homePage } from '../src/templates/home.mjs';
import { icon, topNav, rulerNav, footer, latestPosts } from '../src/templates/util.mjs';

export async function frontend(config, ctx, out) {
  const cfg = { ...config, url: '', name: '@@NAME@@', brand: '@@BRAND@@', title: '@@TITLE@@',
    role: '@@ROLE@@', hero: { intro: '@@INTRO@@', now: '@@NOW@@' }, blog: { lead: '@@LEAD@@' }, links: [], hasGallery: true, work: { projects: [{}] } };
  const backend = { ...cfg, description: '@@DESCRIPTION@@' };
  for (const [dir, page] of [['_admin', adminPage(backend, ctx)], ['_trap', trapPage(backend, ctx)]]) {
    await mkdir(out + '/' + dir, { recursive: true });
    await writeFile(out + '/' + dir + '/index.html', layout(backend, ctx, page));
  }
  const shell = layout(cfg, ctx, { path: '@@URL@@', image: '@@IMAGE@@', description: '@@DESCRIPTION@@',
    scripts: ['site-core.js'], bodyClass: '@@CLASS@@', body: '@@BODY@@', head: '@@HEAD@@', ogType: '@@TYPE@@' });
  const orbit = orbitNav([{ level: 2, href: '#x', title: 'x' }], '@@MINUTES@@')
    .replace(/<ol>.*?<\/ol>/, '<ol>@@ITEMS@@</ol>').replace('共 1 节', '共 @@COUNT@@ 节').replace('>01<', '>@@PADDED@@<');
  const archive = archivePage(cfg, ctx, [], []).body.split('<main')[1]
    .replace('data-archive>', 'data-archive data-index="@@INDEX@@" data-size="50">')
    .replace('data-count>0', 'data-count>@@COUNT@@').replace('class="count">0', 'class="count">@@COUNT@@')
    .replace('</button>\n\n</div>', '</button>@@TAGS@@\n</div>').replace('<div data-list>', '<div data-list>@@LIST@@');
  const blog = (issues) => '<main' + blogHomePage(cfg, ctx, [], [], issues).body.split('<main')[1]
    .replace('data-search-entries="[]"', '@@SEARCH@@')
    .replace('<p class="empty">还没有发布技术笔记。</p>', '@@FEATURE@@')
    .replace('<div class="archive-foot">', '@@ROWS@@<div class="archive-foot">');
  const ruler = rulerNav(cfg.navSide === 'right' ? 'right' : 'left', [{href:'#album-title',title:'@@TITLE@@'}])
    .replace('--n:1;', '--n:@@COUNT@@;').replace('<span class="ruler-pointer"', '@@TICKS@@<span class="ruler-pointer"').replace('</ol>', '@@LINKS@@</ol>');
  // A replaced public image can keep its URL but change article srcsets and share cards.
  const images = createHash('sha256');
  for (const file of (await readdir(out, { recursive: true })).sort()) {
    if (file.startsWith('images/') && /\.(jpe?g|png|webp)$/i.test(file)) {
      images.update(file).update(await readFile(out + '/' + file));
    }
  }
  const latest = latestPosts([{slug:'x',title:'x',date:new Date()}], ctx)
    .replace(/<ol>.*?<\/ol>/s, '<ol>@@ROWS@@</ol>');
  const missing = '<main' + notFoundPage(cfg, ctx).body.split('<main')[1]
    .replace('<footer', '@@LATEST@@<footer');
  const weeklyHeader = blogHeader(ctx, WEEKLY, '', true, []).replace('data-search-entries="[]"', '@@SEARCH@@');
  const parts = { fontDigest: await prepareFonts(out), latest, missing, weeklyHeader, footer: footer(cfg, ctx), external: icon.external, arrow: icon.arrow, imageDigest: images.digest('hex'), ruler, blog: blog([]), withWeekly: blog([{}]), files: ctx.files, shell, orbit, archive: '<main' + archive, home: homePage(cfg, ctx).body.replace('<footer', '@@LATEST@@<footer'),
    share: shareButton(), comments: comments(cfg, ctx, { slug: 'NATIVESLUG' }),
    nav: Object.fromEntries(['blog','work','about','gallery','missing'].map(current => [current, topNav(cfg,ctx,{ current })])) };
  await writeFile(out + '/frontend.json', JSON.stringify(parts));
}
