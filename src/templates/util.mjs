// Small helpers shared by the page templates.

export function esc(s) {
  return String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
}

export function ymd(d) {
  const p = (n) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}

export function md(d) {
  const p = (n) => String(n).padStart(2, '0');
  return `${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}

export function longDate(d) {
  return `${d.getFullYear()} 年 ${d.getMonth() + 1} 月 ${d.getDate()} 日`;
}

/* 26000 → "2.6 万字", 6061 → "6061 字" */
export const wan = (n) => (n >= 10000 ? `${(n / 10000).toFixed(1).replace(/\.0$/, '')} 万字` : `${n} 字`);

export const icon = {
  /* Apple's "›" after a text link */
  chevron: '<svg class="chev" width="7" height="12" viewBox="0 0 7 12" fill="none" aria-hidden="true"><path d="M1.2 1.2 5.8 6l-4.6 4.8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>',
  arrow: '<svg class="arrow" width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true"><path d="M3 8h10M9 4l4 4-4 4" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>',
  back: '<svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true"><path d="M13 8H3M7 4L3 8l4 4" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>',
  external: '<svg width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true"><path d="M4 2h6v6M10 2 2.5 9.5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg>',
  search: '<svg width="18" height="18" viewBox="0 0 18 18" fill="none" aria-hidden="true"><circle cx="8" cy="8" r="5.5" stroke="currentColor" stroke-width="1.5"/><path d="m12.5 12.5 3.5 3.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>',
};

/* its icon is drawn by theme-icon.js */
export function themeToggle() {
  return '<button class="icon-btn theme-toggle" type="button" data-theme-toggle aria-label="切换主题"></button>';
}

/* Keep the same destinations across articles, albums and standalone pages. */
export function topNav(cfg, ctx, { home = false, current = '' } = {}) {
  const pages = [['blog', '博客']];
  if (cfg.hasGallery) pages.push(['gallery', '图集']);
  if (cfg.work?.projects?.length) pages.push(['work', '作品']);
  pages.push(['about', '关于']);
  const link = ([id, label]) => `<a href="${ctx.href(`/${id}/`)}"${id === current ? ' aria-current="page"' : ''}>${label}</a>`;
  return `<header class="topbar"><nav class="nav-pill glass" aria-label="站点导航" data-nav-pill data-refract>
<a class="nav-brand" href="${ctx.href('/')}"${home ? ' aria-current="page"' : ''}>${esc(cfg.brand)}</a>
<span class="nav-links"><span class="nav-thumb" aria-hidden="true"></span>${pages.map(link).join('')}</span>
${themeToggle()}
</nav></header>`;
}

export function latestPosts(posts, ctx) {
  if (!posts.length) return '';
  return `<section class="latest" id="latest" aria-labelledby="latest-heading">
<header><h2 id="latest-heading">最新文章</h2><a class="text-link" href="${ctx.href('/blog/archive/')}">全部文章${icon.arrow}</a></header>
<ol>${posts.slice(0, 3).map(p => `<li><a class="row" href="${ctx.href('/blog/' + p.slug + '/')}">
<time datetime="${ymd(p.date)}">${ymd(p.date)}</time><h3 class="row-title">${p.draft ? '<span class="row-draft">草稿</span>' : ''}${esc(p.title)}</h3>${icon.arrow}</a></li>`).join('')}</ol>
</section>`;
}

export function footer(cfg, ctx, extra = '') {
  const year = new Date().getFullYear();
  return `<footer class="site-foot"><span>© <span data-current-year>${year}</span> ${esc(cfg.name)}</span><nav aria-label="页脚"><a href="${ctx.href('/blog/')}">博客</a><a href="${ctx.href('/rss.xml')}">RSS</a>${cfg.links
    .map((l) => `<a href="${esc(l.href)}" target="_blank" rel="noopener">${esc(l.label)}</a>`)
    .join('')}${extra}<a href="#top">回到顶部 ↑</a></nav></footer>`;
}

/* Album timeline: a scale of ticks while collapsed, a glass index when open. */
export function rulerNav(side, items) {
  const ticks = items.map((_, i) => `<span class="tick${i === 0 ? ' lv1 is-active' : ''}" style="--k:${i}"></span>`).join('');
  const list = items.map((it, i) => `<li><a class="dial-item${i === 0 ? ' lv1' : ''}" href="${esc(it.href)}" aria-current="${i === 0}"><span class="dial-zh">${esc(it.title)}</span></a></li>`).join('');
  return `<nav class="sidenav" data-kind="toc" data-side="${side}" data-open="false" aria-label="时间轴" style="--n:${items.length};--index:0">
<button class="ruler" type="button" aria-expanded="false" aria-controls="nav-panel" aria-label="打开时间轴"><span class="ruler-scale"></span>${ticks}<span class="ruler-pointer"></span></button>
<div class="panel" id="nav-panel">
<div class="panel-head"><p class="eyebrow">时间轴</p></div>
<div class="dial-window"><ol class="dial">${list}</ol></div>
<div class="panel-foot"><span>位置</span><div class="seg" role="group" aria-label="导航显示在哪一侧"><button type="button" data-side-btn="left" aria-pressed="${side === 'left'}">左</button><button type="button" data-side-btn="right" aria-pressed="${side === 'right'}">右</button></div></div>
</div>
</nav>`;
}

/* <picture> for a processed image; base is what the asset paths are relative to.
   eager: a picture near the top of the page, fetched first rather than when it scrolls near */
export function picture(img, base, { alt = '', sizes = '100vw', eager = false } = {}) {
  const set = (list) => list.map(([u, w]) => `${base}${u} ${w}w`).join(', ');
  const fallback = img.webp.find(([, w]) => w >= 1200) || img.webp[img.webp.length - 1];
  return `<picture><source type="image/avif" srcset="${set(img.avif)}" sizes="${sizes}"><img src="${base}${fallback[0]}" srcset="${set(img.webp)}" sizes="${sizes}" width="${img.w}" height="${img.h}" alt="${esc(alt)}"${eager ? ' fetchpriority="high"' : ' loading="lazy"'} decoding="async"></picture>`;
}

/* the blurred stand-in for a picture while it loads: a few hundred bytes, written into the page (base.css / blog.css) */
export function placeholder(img) {
  return img.lqip ? `<span class="media-ph" aria-hidden="true" style="background-image:url(${img.lqip})"></span>` : '';
}
