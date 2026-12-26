import { weekDialog } from './weather.mjs';
import { esc, md, ymd, longDate, icon, topNav, footer, latestPosts, picture, wan } from './util.mjs';

/* the same floating capsule as the home page (util.mjs) */
const pageTop = (cfg, ctx, current) => topNav(cfg, ctx, { current });

/* the blog's own addresses, kept in one place so the blog can later move to a domain of its own */
const BLOG = '/blog/';
const ARCHIVE = '/blog/archive/';
const tagHref = (ctx, t) => ctx.href(`${ARCHIVE}?tag=${encodeURIComponent(t)}`);

function byYear(posts) {
  const years = [];
  for (const p of posts) {
    const y = String(p.date.getFullYear());
    let g = years.find((x) => x.year === y);
    if (!g) years.push((g = { year: y, posts: [] }));
    g.posts.push(p);
  }
  return years;
}

/* ------------------------------------------------------------------ the blog's front page */

/* Compact featured/pinned card at the top of the left feed column. */
function feature(p, ctx) {
  const badge = p.draft ? '草稿' : p.pinned ? '置顶文章' : '最新文章';
  const tags = (p.tags || []).slice(0, 3).map((t) => `<span class="feed-tag">${esc(t)}</span>`).join('');
  return `<a class="feature${p.pinned ? ' is-pinned' : ''}" href="${ctx.href(`${BLOG}${p.slug}/`)}">
<div class="feature-top"><span class="feature-badge">${badge}</span><span class="feature-read num">${p.minutes} 分钟阅读</span></div>
<h2 class="feature-title">${esc(p.title)}</h2>
${p.description ? `<p class="feature-desc">${esc(p.description)}</p>` : ''}
<div class="feature-foot"><time class="num" datetime="${ymd(p.date)}">${longDate(p.date)}</time>${tags ? `<span class="feed-tags">${tags}</span>` : ''}<span class="feature-go">阅读全文${icon.arrow}</span></div>
</a>`;
}

/* Main article stream with summaries; up to 12 posts per view, sortable newest/oldest. */
function recentPosts(posts, first, ctx) {
  const counts = new Map();
  const rows = [];
  const year = new Date().getFullYear();
  const LIMIT = 12;
  for (let i = 0; i < posts.length; i++) {
    const p = posts[i];
    const filters = [];
    for (const t of [p !== first ? '' : null, ...p.tags]) {
      if (t == null) continue;
      const count = counts.get(t) || 0;
      if (count < LIMIT) {
        filters.push(t);
        counts.set(t, count + 1);
      }
    }
    if (!filters.length) continue;
    const date = p.date.getFullYear() === year ? md(p.date) : ymd(p.date);
    const primaryTags = p.tags.slice(0, 3);
    const extraTags = p.tags.length > 3 ? `<span class="feed-tag-more">+${p.tags.length - 3}</span>` : '';
    rows.push(`<li data-topics="${esc(JSON.stringify(filters))}" data-order="${i}"${filters.includes('') ? '' : ' hidden'}>
<a class="feed-row" href="${ctx.href(`/blog/${p.slug}/`)}">
<h3 class="feed-title">${p.draft ? '<span class="row-draft">草稿</span>' : ''}${esc(p.title)}</h3>
${p.description ? `<p class="feed-desc">${esc(p.description)}</p>` : ''}
<div class="feed-meta"><time class="num" datetime="${ymd(p.date)}">${date}</time>${primaryTags.length ? `<span class="feed-tags">${primaryTags.map((t, k) => `<span class="feed-tag${k === 0 ? ' row-tag' : ''}">${esc(t)}</span>`).join('')}${extraTags}</span>` : ''}<span class="feed-right"><span class="num">${p.minutes} 分钟</span>${icon.arrow}</span></div>
</a></li>`);
  }
  const archive = ctx.href(ARCHIVE);
  return `<section class="bh-recent" aria-label="文章列表">
<div class="bh-bar">
<span class="bh-count" data-post-count>共 ${posts.length} 篇</span>
<div class="bh-bar-right">
<div class="bh-sort" role="group" aria-label="排序方式">
<button type="button" data-sort="newest" aria-pressed="true">最新</button>
<button type="button" data-sort="oldest" aria-pressed="false">最早</button>
</div>
<a class="bh-bar-all" href="${archive}" data-all-posts>全部文章${icon.arrow}</a>
</div>
</div>
<ol class="post-list bh-feed">${rows.join('\n')}</ol>
<span class="sr-only" role="status" data-filter-status></span>
</section>`;
}

/* Slim sidebar "Now" card: compact city/clock, sun arc, and clickable weather strip for 7-day forecast. */
function now(cfg, ctx) {
  const zone = cfg.here?.timeZone;

  return `<section class="bh-now" id="now" aria-labelledby="bh-now">
<button class="now-toggle" type="button" aria-expanded="false" aria-controls="now-details">
<span class="now-label">此刻</span>
${zone ? `<span class="now-mini-clock" hidden><span data-mini-city></span> <b class="num" data-mini-time></b></span>` : ''}
<span class="now-mini-weather"></span>${icon.chevron}
</button>
<div id="now-details" class="now-details"><div class="now-clip">
<div class="now-card">
<div class="now-head">
<h2 id="bh-now" class="now-label">此刻</h2>
</div>
${zone ? `<div class="w-time" data-w-time data-tz-src="${ctx.asset(ctx.files['tz.json'])}" hidden>
<div class="now-time-row">
<span class="now-location"><span></span></span>
<span class="now-clock num" data-w-clock></span>
</div>
<span class="now-date num" data-w-date hidden></span>
<div class="now-sun" hidden>
<svg class="w-arc" viewBox="0 0 300 64" aria-hidden="true"><line class="w-arc-ground" x1="0" y1="32" x2="300" y2="32"/><path class="w-arc-track"/><path class="w-arc-done"/><circle class="w-arc-sun" r="5"/></svg>
<p class="now-light num"><span data-w-rise></span><span data-w-set></span></p>
</div>
</div>` : ''}
<div class="now-weather w-weather" data-w-weather data-tz-src="${ctx.asset(ctx.files['tz.json'])}" data-sky="none">
<div class="w-sky" aria-hidden="true"><canvas class="w-sky-fx"></canvas></div>
<div class="now-forecast" hidden>
<p><span data-w-label></span><span class="week-hint">7 天预报 ${icon.chevron}</span></p>
<p><b class="num" data-w-temp></b><span data-w-sky></span><span class="num" data-w-range></span></p>
</div>
<div class="weather-status"><span role="status" data-w-status>正在获取天气…</span><button type="button" data-w-retry hidden>重试</button></div>
<button class="w-hit" type="button" data-w-week-open aria-haspopup="dialog" aria-label="查看 7 天天气预报" hidden></button>
</div>
</div>
</div></div>
</section>`;
}

function sidebarTools(ctx, tags, totalCount, allPosts) {
  const archive = ctx.href(ARCHIVE);
  const searchData = typeof allPosts === 'string'
    ? `data-search-url="${esc(ctx.asset(allPosts))}"`
    : `data-search-entries="${esc(JSON.stringify(allPosts.map(p => [p.slug, p.title, ymd(p.date), p.tags || [], p.description, ctx.preview ? ctx.href(BLOG + p.slug + '/') : null])))}"`;
  return `<section class="bh-tool-card" aria-label="搜索与标签">
<form class="bh-search" id="bh-search" data-search-wrap ${searchData} action="${archive}" method="get" role="search">
${icon.search}<label class="sr-only" for="bh-q">搜索文章</label>
<input id="bh-q" name="q" type="search" placeholder="搜索文章…" autocomplete="off" enterkeyhint="search" role="combobox" aria-expanded="false" aria-autocomplete="list" aria-controls="search-pop">
<button type="button" class="search-clear" hidden aria-label="清除搜索">×</button>
<div class="search-pop" id="search-pop" role="listbox" aria-label="搜索结果" data-search-pop hidden></div>
<span class="sr-only" role="status" data-result-count></span>
</form>
${tags.length ? `<nav class="bh-tags" aria-label="按标签筛选">
<a class="tag-pill" href="${archive}" data-topic="" aria-current="true">全部 <span class="num">(${totalCount})</span></a>
${tags.map(({ name, count }) => `<a class="tag-pill" href="${tagHref(ctx, name)}" data-topic="${esc(name)}">${esc(name)} <span class="num">(${count})</span></a>`).join('\n')}
</nav>` : ''}
<div class="bh-tool-foot">
<a href="${archive}">全部归档${icon.arrow}</a>
<a href="${ctx.href('/rss.xml')}" aria-label="RSS 订阅">RSS</a>
</div>
</section>`;
}

export const WEEKLY = '/blog/series/ai-weekly/';
export const DEFAULT_SECTIONS = [
  { id: 'notes', label: '技术笔记', path: '/blog/', layout: 'feed', default: true },
  { id: 'weekly', label: 'AI 周报', path: WEEKLY, layout: 'weekly', matchSeries: 'AI 周报', description: '每周整理 AI 领域的新工具、研究与实践。' },
  { id: 'moments', label: '随手发', path: '/blog/moments/', layout: 'stream', description: '零碎的想法、灵感与日常随记。' },
];
export function getSections(cfg) {
  const list = Array.isArray(cfg?.blogSections) && cfg.blogSections.length ? cfg.blogSections : DEFAULT_SECTIONS;
  return list;
}
export function defaultSection(cfg) {
  const list = getSections(cfg);
  return list.find((s) => s.default) || list[0];
}
export function sectionOf(post, cfg) {
  const list = getSections(cfg);
  const explicit = String(post?.section || '').trim();
  if (explicit) {
    const hit = list.find((s) => s.id === explicit);
    if (hit) return hit;
  }
  if (post?.series) {
    const bySeries = list.find((s) => s.matchSeries && s.matchSeries === post.series);
    if (bySeries) return bySeries;
  }
  return defaultSection(cfg);
}
export const isWeekly = (post) => post?.section === 'weekly' || post?.series === 'AI 周报';

function issueName(post) {
  return esc(post.title.replace(/^AI 周报 · \d+ 第 \d+ 周｜/, ''));
}

function sectionNav(ctx, current, activeSections) {
  if (!activeSections || activeSections.length < 2) {
    const cur = activeSections?.[0];
    return `<h1 class="bh-title">${esc(cur?.label || '技术笔记')}</h1>`;
  }
  return `<nav class="blog-sections" aria-label="博客栏目">
${activeSections.map((s) => current === s.path
    ? `<h1><a href="${ctx.href(s.path)}" aria-current="page">${esc(s.label)}</a></h1>`
    : `<a href="${ctx.href(s.path)}">${esc(s.label)}</a>`).join('')}
</nav>`;
}

export function blogHeader(ctx, current, lead, count, posts, activeSections = null) {
  const searchData = typeof posts === 'string'
    ? `data-search-url="${esc(ctx.asset(posts))}"`
    : `data-search-entries="${esc(JSON.stringify(posts.map(p => [p.slug, p.title, ymd(p.date), p.tags || [], p.description, ctx.preview ? ctx.href(BLOG + p.slug + '/') : null])))}"`;
  const navList = activeSections || (count ? [{ path: BLOG, label: '技术笔记' }, { path: WEEKLY, label: 'AI 周报' }] : [{ path: BLOG, label: '技术笔记' }]);
  const title = sectionNav(ctx, current, navList);
  return `<header class="bh-head">
${title}
${lead ? `<p class="bh-lead">${esc(lead)}</p>` : ''}
<button type="button" class="bh-search-toggle" aria-controls="bh-search" aria-expanded="false" aria-label="搜索文章">${icon.search}</button>
<form class="bh-search" id="bh-search" data-search-wrap ${searchData} action="${ctx.href(ARCHIVE)}" method="get" role="search">
${icon.search}<label class="sr-only" for="bh-q">搜索文章</label>
<input id="bh-q" name="q" type="search" placeholder="搜索文章" autocomplete="off" enterkeyhint="search" role="combobox" aria-expanded="false" aria-autocomplete="list" aria-controls="search-pop">
<button type="button" class="search-clear" hidden aria-label="清除搜索">×</button>
<div class="search-pop" id="search-pop" role="listbox" aria-label="搜索结果" data-search-pop hidden></div>
<span class="sr-only" role="status" data-result-count></span>
</form>
<a class="text-link bh-rss" href="${ctx.href('/rss.xml')}" aria-label="RSS 订阅">
<svg width="16" height="16" viewBox="0 0 20 20" fill="none" aria-hidden="true"><circle cx="4" cy="16" r="1.7" fill="currentColor"/><path d="M3 9a8 8 0 0 1 8 8M3 3a14 14 0 0 1 14 14" stroke="currentColor" stroke-width="2" stroke-linecap="round"/></svg>RSS</a>
</header>`;
}

export function groupWeeks(issues) {
  const weeks = new Map();
  for (const issue of [...issues].sort((a, b) => b.date - a.date)) {
    const monday = new Date(issue.date);
    monday.setDate(monday.getDate() - (monday.getDay() + 6) % 7);
    const sunday = new Date(monday);
    sunday.setDate(monday.getDate() + 6);
    const range = ymd(monday) + ' 至 ' + ymd(sunday);
    if (!weeks.has(range)) weeks.set(range, []);
    weeks.get(range).push(issue);
  }
  return [...weeks];
}

export function pageUrl(base, number) {
  return number === 1 ? base : base + 'page/' + number + '/';
}

function pager(ctx, base, number, total) {
  if (total < 2) return '';
  const link = (n, text) => `<a href="${ctx.href(pageUrl(base, n))}">${text}</a>`;
  return `<nav class="blog-pager" aria-label="分页">
${number > 1 ? link(number - 1, '上一页') : '<span></span>'}
<span>第 ${number} / ${total} 页</span>
${number < total ? link(number + 1, '下一页') : '<span></span>'}</nav>`;
}

export function weeklyPage(cfg, ctx, issues, weeks = groupWeeks(issues), number = 1, total = 1, allPosts = issues, activeSections = null) {
  const sec = getSections(cfg).find((s) => s.path === WEEKLY) || { label: 'AI 周报', path: WEEKLY, description: '每周整理 AI 领域的新工具、研究与实践。' };
  const description = sec.description || '每周整理 AI 领域的新工具、研究与实践。';
  return {
    path: pageUrl(sec.path, number), title: number === 1 ? sec.label : `${sec.label} · 第 ${number} 页`, description, bodyClass: 'blog blog-home',
    body: `${pageTop(cfg, ctx, 'blog')}
<main id="main" class="page-main"><div class="container">
${blogHeader(ctx, sec.path, `共 ${issues.length} 期 · ${description}`, issues.length, allPosts, activeSections)}
${weeks.map(([range, entries]) => `<section class="weekly-past"><h2>${range}</h2>
<ol>${entries.map(p => `<li><a href="${ctx.href(`${BLOG}${p.slug}/`)}">
<time class="num" datetime="${ymd(p.date)}">${ymd(p.date)}</time><h3>${issueName(p)}</h3>${icon.arrow}</a></li>`).join('')}</ol></section>`).join('')}
${pager(ctx, sec.path, number, total)}
<div class="archive-foot">${footer(cfg, ctx)}</div>
</div></main>`,
    scripts: ['site-core.js', 'site-blog-search.js'],
  };
}

/* Short-form full-content stream (e.g. 随手发 / 想法): posts expand inline in reverse chronological order */
export function streamPage(cfg, ctx, section, items, pageItems = items, number = 1, total = 1, allPosts = items, activeSections = null) {
  const description = section.description || `${cfg.name} 的${section.label}`;
  const hasMath = pageItems.some((p) => p.math);
  const cards = pageItems.map((p) => {
    const tags = (p.tags || []).map((t) => `<a class="moment-tag" href="${tagHref(ctx, t)}">#${esc(t)}</a>`).join('');
    const showTitle = p.title && !/^随手记\s*[·・]/.test(p.title);
    return `<li class="moment-item"><article class="moment-card">
<header class="moment-head">
<time class="moment-date num" datetime="${ymd(p.date)}">${longDate(p.date)}</time>
${p.draft ? '<span class="row-draft">草稿</span>' : ''}
${tags ? `<span class="moment-tags">${tags}</span>` : ''}
<a class="moment-open" href="${ctx.href(`${BLOG}${p.slug}/`)}">详情${icon.arrow}</a>
</header>
${showTitle ? `<h2 class="moment-title"><a href="${ctx.href(`${BLOG}${p.slug}/`)}">${esc(p.title)}</a></h2>` : ''}
<div class="prose moment-prose">
${p.html}
</div>
</article></li>`;
  }).join('\n');
  return {
    path: pageUrl(section.path, number),
    title: number === 1 ? section.label : `${section.label} · 第 ${number} 页`,
    description,
    bodyClass: 'blog blog-home',
    styles: hasMath ? ['katex.css'] : [],
    body: `${pageTop(cfg, ctx, 'blog')}
<main id="main" class="page-main"><div class="container">
${blogHeader(ctx, section.path, `共 ${items.length} 条 · ${description}`, items.length, allPosts, activeSections)}
${pageItems.length ? `<ol class="moment-stream">${cards}</ol>` : `<p class="empty">还没有发布${esc(section.label)}。</p>`}
${pager(ctx, section.path, number, total)}
<div class="archive-foot">${footer(cfg, ctx)}</div>
</div></main>`,
    scripts: ['site-core.js', 'site-blog-search.js'],
  };
}

/* Additional long-form feed section (for custom future feed sections beyond /blog/) */
export function sectionFeedPage(cfg, ctx, section, items, pageItems = items, number = 1, total = 1, allPosts = items, activeSections = null) {
  const description = section.description || `${cfg.name} 的${section.label}`;
  const year = new Date().getFullYear();
  const rows = pageItems.map((p) => {
    const date = p.date.getFullYear() === year ? md(p.date) : ymd(p.date);
    const primaryTags = (p.tags || []).slice(0, 3);
    return `<li><a class="feed-row" href="${ctx.href(`${BLOG}${p.slug}/`)}">
<h3 class="feed-title">${p.draft ? '<span class="row-draft">草稿</span>' : ''}${esc(p.title)}</h3>
${p.description ? `<p class="feed-desc">${esc(p.description)}</p>` : ''}
<div class="feed-meta"><time class="num" datetime="${ymd(p.date)}">${date}</time>${primaryTags.length ? `<span class="feed-tags">${primaryTags.map((t) => `<span class="feed-tag">${esc(t)}</span>`).join('')}</span>` : ''}<span class="feed-right"><span class="num">${p.minutes} 分钟</span>${icon.arrow}</span></div>
</a></li>`;
  }).join('\n');
  return {
    path: pageUrl(section.path, number),
    title: number === 1 ? section.label : `${section.label} · 第 ${number} 页`,
    description,
    bodyClass: 'blog blog-home',
    body: `${pageTop(cfg, ctx, 'blog')}
<main id="main" class="page-main"><div class="container">
${blogHeader(ctx, section.path, `共 ${items.length} 篇 · ${description}`, items.length, allPosts, activeSections)}
${pageItems.length ? `<ol class="post-list bh-feed">${rows}</ol>` : `<p class="empty">还没有发布${esc(section.label)}。</p>`}
${pager(ctx, section.path, number, total)}
<div class="archive-foot">${footer(cfg, ctx)}</div>
</div></main>`,
    scripts: ['site-core.js', 'site-blog-search.js'],
  };
}

export function blogHomePage(cfg, ctx, posts, tags, issues = [], allPosts = posts, activeSections = null) {
  const lead = cfg.blog?.lead || '';
  const first = posts.find((p) => p.pinned) || posts[0];
  const archiveHref = ctx.href(ARCHIVE);
  const navList = activeSections || (issues.length ? [{ path: BLOG, label: '技术笔记' }, { path: WEEKLY, label: 'AI 周报' }] : [{ path: BLOG, label: '技术笔记' }]);
  const heading = sectionNav(ctx, BLOG, navList);
  return {
    path: BLOG,
    title: '博客',
    description: lead || `${cfg.name} 的博客`,
    bodyClass: 'blog blog-home',
    data: {
      '@context': 'https://schema.org',
      '@type': 'Blog',
      name: `${cfg.name} 的博客`,
      description: lead || undefined,
      url: `${cfg.url}${BLOG}`,
      inLanguage: cfg.lang,
      author: { '@type': 'Person', name: cfg.name, url: `${cfg.url}/` },
    },
    body: `${pageTop(cfg, ctx, 'blog')}
<main id="main" class="page-main" data-blog-home data-archive-href="${esc(archiveHref)}" data-total-posts="${posts.length}">
<div class="container">
<header class="bh-head bh-head-compact">
${heading}
${lead ? `<p class="bh-lead">${esc(lead)}</p>` : ''}
</header>
<div class="bh-layout">
<div class="bh-main">
${first ? feature(first, ctx) : '<p class="empty">还没有发布技术笔记。</p>'}
${posts.length > 1 ? recentPosts(posts, first, ctx) : ''}
</div>
<aside class="bh-side" aria-label="筛选与此刻">
${sidebarTools(ctx, tags, posts.length, allPosts)}
${now(cfg, ctx)}
<button class="bh-backtop" type="button" data-backtop hidden>回到顶部 ↑</button>
</aside>
</div>
<div class="archive-foot">${footer(cfg, ctx, '<a href="https://open-meteo.com/" target="_blank" rel="noopener">天气数据 Open-Meteo</a>')}</div>
</div>
</main>
${weekDialog()}`,
    scripts: ['site-core.js', 'site-blog-home.js'],
  };
}

/* ------------------------------------------------------------------ the archive: every article, searchable */

export const archiveSize = 50;
export function archivePage(cfg, ctx, posts, tags, number = 1, total = 1, index = '') {
  const years = byYear(total > 1 ? posts.slice((number - 1) * archiveSize, number * archiveSize) : posts);
  const groups = years.map((g) => `<section class="year" id="y${g.year}" data-year>
<div class="year-head"><h2 class="num">${g.year}</h2><span data-year-count>${g.posts.length} 篇</span></div>
<ol>${g.posts.map((p) => {
    const search = [p.title, p.description, p.tags.join(' ')].join(' ').toLowerCase();
    return `<li class="post-row" data-post data-tags="${esc(p.tags.join('|'))}" data-search="${esc(search)}" data-date="${ymd(p.date)}"><a href="${ctx.href(`${BLOG}${p.slug}/`)}"><span class="date">${md(p.date)}</span><span class="title">${esc(p.title)}</span><span class="tags">${esc(p.tags.join('、'))}</span></a></li>`;
  }).join('')}</ol>
</section>`).join('\n');

  return {
    path: pageUrl(ARCHIVE, number),
    title: number === 1 ? '全部文章' : '全部文章 · 第 ' + number + ' 页',
    description: `${cfg.name} 的全部文章`,
    bodyClass: 'blog',
    body: `${pageTop(cfg, ctx, 'blog')}
<main id="main" class="page-main" data-archive${index ? ` data-index="${ctx.asset(index)}" data-size="${archiveSize}"` : ''}>
<div class="container"><header class="archive-head">
<a class="back" href="${ctx.href(BLOG)}">${icon.back} 博客</a>
<h1 class="archive-title">全部文章</h1>
<p class="archive-sub"><span data-filtering hidden>筛选中 · </span>共 <span class="num" data-count>${posts.length}</span> 篇，按时间倒序</p>
</header></div>
<div class="filters"><div class="container filters-row">
<div class="search-wrap" data-search-wrap>
<label class="search glass" data-refract>${icon.search}<span class="sr-only">搜索文章</span><input type="search" placeholder="搜索标题、摘要或标签" autocomplete="off" enterkeyhint="search" role="combobox" aria-expanded="false" aria-controls="search-pop" aria-autocomplete="list"></label>
<button type="button" class="search-clear" hidden aria-label="清除搜索">×</button>
<div class="search-pop glass" id="search-pop" role="listbox" aria-label="搜索结果" data-search-pop hidden></div>
</div>
<div class="seg glass" role="group" aria-label="按标签筛选" data-seg><span class="seg-thumb" aria-hidden="true"></span>
<button class="chip" type="button" data-tag="" aria-pressed="true">全部 <span class="count">${posts.length}</span></button>
${tags.map((t) => `<button class="chip" type="button" data-tag="${esc(t.name)}" aria-pressed="false">${esc(t.name)} <span class="count">${t.count}</span></button>`).join('\n')}
</div>
</div></div>
<div class="container">
<div data-list>${groups}
${pager(ctx, ARCHIVE, number, total)}</div>
<div data-matches hidden></div>
<p data-search-status role="status" hidden></p>
<p class="empty" data-empty hidden>没有找到相关文章。<button type="button" class="btn" data-reset>查看全部</button></p>
<div class="archive-foot">${footer(cfg, ctx)}</div>
</div>
</main>`,
    scripts: ['site-core.js', 'site-archive.js'],
  };
}

/* One outline for the desktop sidebar and the mobile dialog. */
function outline(post) {
  const text = (s) => s.replace(/<[^>]+>/g, '').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, '&').trim();
  const heads = [...post.html.matchAll(/<h([23]) id="([^"]+)">([\s\S]*?)<\/h\1>/g)].map((m) => {
    const level = Number(m[1]);
    return { href: `#${m[2]}`, title: text(m[3]), level };
  });
  return heads.length >= 2 ? heads : [];
}

export function orbitNav(items, minutes) {
  return `<button type="button" class="orbit-toggle" aria-haspopup="dialog" aria-controls="orbit-panel" aria-label="打开文章目录" title="点按打开目录，上下滑动换章">
<svg class="orbit-grip" width="34" height="150" viewBox="0 0 34 150" fill="none" stroke="currentColor" aria-hidden="true">
<path d="M35 0 Q21 16 17 48 M17 102 Q21 134 35 150" opacity=".64"/>
<path d="M28 0 Q15 21 12 46 M12 104 Q15 129 28 150" opacity=".24"/>
<path d="M19 20h6 M14 36h7 M14 114h7 M19 130h6" stroke-linecap="round"/>
</svg>
<span class="orbit-handle" aria-hidden="true">
<svg width="18" height="16" viewBox="0 0 18 16" fill="none" stroke="currentColor" stroke-linecap="round">
<path d="M6 3h10M6 8h8M6 13h10" stroke-width="1.5"/><path d="M2 3h.1M2 8h.1M2 13h.1" stroke-width="2.5"/>
</svg>
<span class="orbit-caption">目录</span>
<span class="orbit-index num"><b></b><span>${String(items.length).padStart(2, '0')}</span></span>
</span></button>
<dialog id="orbit-panel" class="orbit-panel" aria-label="文章目录">
<button type="button" aria-label="关闭目录" class="orbit-close" autofocus>×</button>
<nav class="orbit-toc" aria-label="文章目录" data-minutes="${minutes}">
<header class="orbit-meta"><span class="orbit-title">目录</span><b class="num" data-orbit-pct>0%</b><span data-orbit-left></span>
<button class="orbit-mode" type="button" aria-expanded="false" aria-controls="orbit-chapters">
<svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-linecap="round" aria-hidden="true">
<path d="M2 2v12 M6 3h8 M6 8h8 M6 13h8"/><path d="M6 1 Q-1 8 6 15 M8 3h6 M6 8h6 M8 13h6"/>
</svg><span>全部章节</span></button></header>
<div class="orbit-window" id="orbit-chapters">
<div class="orbit-track">
<svg class="orbit-line" viewBox="0 0 86 640" preserveAspectRatio="none" aria-hidden="true">
<path class="orbit-echo" d="M57 0 Q-53 320 57 640 M64 0 Q-46 320 64 640"/>
<path class="orbit-ahead" d="M71 0 Q-39 320 71 640"/>
<path class="orbit-done" d="M71 0 Q-39 320 71 640"/>
</svg>
<span class="orbit-dot" aria-hidden="true"></span>
<ol>${items.map((it, k) => `<li><a data-level="${it.level}" href="${esc(it.href)}" data-outline="${k + 1}" title="${esc(it.title)}">${esc(it.title)}</a></li>`).join('')}</ol>
</div>
</div>
<a class="orbit-top" data-outline="0" href="#article-title">↑　回到顶部</a>
<span class="orbit-hint">上下拖动换章</span>
<span class="orbit-count">共 ${items.length} 节</span>
</nav>
</dialog>`;
}

export function postPage(cfg, ctx, post, older, newer) {
  const canonical = `${cfg.url}/blog/${encodeURI(post.slug)}/`;
  const breadcrumb = canonical + '#breadcrumb';
  const sec = sectionOf(post, cfg);
  const backLabel = sec.default ? '博客' : sec.label;
  const backPath = sec.path || BLOG;
  const toc = outline(post);
  const discussion = comments(cfg, ctx, post);
  const extras = { share: 'site-share.js' };
  if (post.html.includes('class="media ')) extras.media = 'site-media.js';
  if (discussion) extras.comments = 'site-comments.js';
  const resources = Object.entries(extras).map(([key, name]) => `data-${key}-src="${esc(ctx.asset(ctx.files[name]))}"`).join(' ');
  return {
    path: `/blog/${post.slug}/`,
    title: post.title,
    description: post.description,
    ogType: 'article',
    image: post.share ? `${cfg.url}/assets/${post.share}` : undefined,
    head: `<meta property="article:published_time" content="${ymd(post.date)}">\n${post.updated ? `<meta property="article:modified_time" content="${ymd(post.updated)}">\n` : ''}${post.tags.map((t) => `<meta property="article:tag" content="${esc(t)}">`).join('\n')}`,
    /* structured data: search engines show the date and author with the result */
    data: {
      '@context': 'https://schema.org',
      '@graph': [{
        '@type': 'BlogPosting',
        isPartOf: { '@type': 'WebPage', url: canonical, breadcrumb: { '@id': breadcrumb } },
        headline: post.title,
        description: post.description,
        datePublished: ymd(post.date),
        ...(post.updated ? { dateModified: ymd(post.updated) } : {}),
        inLanguage: cfg.lang,
        url: canonical,
        mainEntityOfPage: canonical,
        image: post.share ? `${cfg.url}/assets/${post.share}` : `${cfg.url}/og.jpg`,
        author: { '@type': 'Person', name: cfg.name, url: `${cfg.url}/` },
        keywords: post.tags.join(', '),
      }, {
        '@type': 'BreadcrumbList',
        '@id': breadcrumb,
        itemListElement: [
          { '@type': 'ListItem', position: 1, name: '首页', item: cfg.url + '/' },
          { '@type': 'ListItem', position: 2, name: backLabel, item: cfg.url + backPath },
          { '@type': 'ListItem', position: 3, name: post.title, item: canonical },
        ],
      }],
    },
    bodyClass: 'post',
    styles: post.math ? ['katex.css'] : [], /* only a page with a formula loads KaTeX's stylesheet and fonts */
    body: `${pageTop(cfg, ctx, 'blog')}
<main id="main" class="page-main">
<article class="article" ${resources} data-share-title="${esc(post.title)}" data-share-desc="${esc(post.description)}" data-share-date="${esc(longDate(post.date))}" data-share-site="${esc(`${cfg.brand || cfg.name} 的博客`)}">
${toc.length ? '<span class="orbit-tip" aria-hidden="true">右侧轻点目录 · 上下滑动换章</span>' : ''}
<a class="back" href="${ctx.href(backPath)}">${icon.back} ${esc(backLabel)}</a>
<div class="article-bar"><p class="article-meta"><time datetime="${ymd(post.date)}">${longDate(post.date)}</time>${post.updated ? `<span>更新于 <time datetime="${ymd(post.updated)}">${longDate(post.updated)}</time></span>` : ''}<span>约 ${wan(post.words || 0)}</span><span>阅读约 ${post.minutes} 分钟</span></p>${shareButton()}</div>
<h1 class="article-title" id="article-title">${esc(post.title)}</h1>
${post.description ? `<p class="article-lead">${esc(post.description)}</p>` : ''}
${post.tags.length ? `<div class="article-tags">${post.tags.map((t) => `<a href="${tagHref(ctx, t)}">${esc(t)}</a>`).join('')}</div>` : ''}
<p class="age-note" data-age="${ymd(post.updated || post.date)}"${post.updated ? ' data-updated' : ''} hidden></p>
${series(ctx, post)}
<div class="prose">
${post.html}
</div>
${seriesNext(ctx, post)}
${backlinks(ctx, post)}
${related(ctx, post)}
${refData(post)}
${older || newer ? `<nav class="post-nav" aria-label="其他文章">
${older ? `<a class="prev" href="${ctx.href(`/blog/${older.slug}/`)}"><span class="label">上一篇</span><span class="t">${esc(older.title)}</span></a>` : ''}
${newer ? `<a class="next" href="${ctx.href(`/blog/${newer.slug}/`)}"><span class="label">下一篇</span><span class="t">${esc(newer.title)}</span></a>` : ''}
</nav>` : ''}
${discussion}
<div class="article-foot">${footer(cfg, ctx)}</div>
</article>
</main>
${toc.length ? orbitNav(toc, post.minutes) : ''}`,
    scripts: ['site-core.js', 'site-blog.js'], lazy: Object.values(extras),
  };
}

/* the article's share button: its menu (copy the link, a picture to share, X, Weibo) is built by share.js */
export function shareButton() {
  return `<button class="share-btn" type="button" data-share aria-haspopup="menu" aria-expanded="false"><svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true"><path d="M8 10V2.2M5 4.8 8 1.8l3 3" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/><path d="M5.2 7H4a1.5 1.5 0 0 0-1.5 1.5v4.8A1.5 1.5 0 0 0 4 14.8h8a1.5 1.5 0 0 0 1.5-1.5V8.5A1.5 1.5 0 0 0 12 7h-1.2" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>分享</button>`;
}

/* `series: 名称` in several articles: every part, oldest first, this one marked; folded to the nearest few when long */
function series(ctx, post) {
  const list = post.seriesPosts;
  if (!list) return '';
  const at = list.indexOf(post);
  const compact = isWeekly(post) && list.length > 12;
  const near = (i) => list.length <= 6 || Math.abs(i - at) <= 2 || i === 0 || i === list.length - 1;
  return `<nav class="series" aria-label="系列：${esc(post.series)}">
<p class="series-head"><span class="series-label">系列</span><span class="series-name">${esc(post.series)}</span><span class="series-pos num">第 ${at + 1} 篇，共 ${list.length} 篇</span></p>
<ol class="series-list">${list.map((p, i) => compact && !near(i) ? '' : `<li${near(i) ? '' : ' class="is-far"'}>${p === post ? `<span class="series-item is-current" aria-current="page"><span class="series-n num">${i + 1}</span>${esc(p.title)}</span>` : `<a class="series-item" href="${ctx.href(`${BLOG}${p.slug}/`)}"><span class="series-n num">${i + 1}</span>${esc(p.title)}</a>`}</li>`).join('')}</ol>
${compact ? `<a class="series-more" href="${ctx.href(WEEKLY)}">全部周报</a>` : list.some((p, i) => !near(i)) ? `<button class="series-more" type="button" data-series-more>显示全部 ${list.length} 篇</button>` : ''}
</nav>`;
}

/* at the end of a part, the way on to the next one */
function seriesNext(ctx, post) {
  const list = post.seriesPosts;
  const next = list && list[list.indexOf(post) + 1];
  if (!next) return '';
  return `<a class="series-next" href="${ctx.href(`${BLOG}${next.slug}/`)}"><span class="series-next-label">「${esc(post.series)}」下一篇</span><span class="series-next-t">${esc(next.title)}</span>${icon.arrow}</a>`;
}

/* articles on the same subjects (build.mjs, relate) */
function related(ctx, post) {
  const list = post.related || [];
  if (!list.length) return '';
  return `<section class="related" aria-labelledby="related-title">
<h2 class="bl-title" id="related-title">相关文章</h2>
<ul class="rel-list">${list.map((p) => `<li><a class="rel-item" href="${ctx.href(`${BLOG}${p.slug}/`)}">
<span class="rel-t">${esc(p.title)}</span>
${p.description ? `<span class="rel-d">${esc(p.description)}</span>` : ''}
<span class="rel-m"><time class="num" datetime="${ymd(p.date)}">${ymd(p.date)}</time>${p.tags.length ? `<span>${esc(p.tags.join(' · '))}</span>` : ''}</span>
</a></li>`).join('')}</ul>
</section>`;
}

/* the other articles that link to this one (build.mjs, linkPosts), each with the words around its link */
function backlinks(ctx, post) {
  const list = post.backlinks || [];
  if (!list.length) return '';
  return `<section class="backlinks" aria-labelledby="backlinks-title">
<h2 class="bl-title" id="backlinks-title">提到这篇的文章<span class="bl-count num">${list.length}</span></h2>
<ul class="bl-list">${list.map(({ post: p, context }) => `<li><a class="bl-item" href="${ctx.href(`${BLOG}${p.slug}/`)}">
<span class="bl-head"><span class="bl-t">${esc(p.title)}</span><time class="num" datetime="${ymd(p.date)}">${ymd(p.date)}</time></span>
${context ? `<span class="bl-ctx">${context}</span>` : ''}
</a></li>`).join('')}</ul>
</section>`;
}

/* what the card shown over a link to another article says (linkcard.js): only the articles this page links to */
function refData(post) {
  const refs = new Map();
  for (const p of post.links || []) {
    refs.set(p.slug, { t: p.title, d: ymd(p.date), m: p.minutes, s: p.description, g: p.tags });
  }
  if (!refs.size) return '';
  return `<script type="application/json" id="ref-data">${JSON.stringify(Object.fromEntries(refs)).replace(/</g, '\\u003c')}</script>`;
}

/* the slugs the comment service accepts (Comments.SLUG on the Java side) */
export const COMMENT_SLUG = /^[\p{L}\p{N}][\p{L}\p{N}_.-]{0,119}$/u;
export const commentsOn = (cfg, post) => Boolean(cfg.comments?.enabled) && post.comments !== false && COMMENT_SLUG.test(post.slug) && !post.slug.includes('..');

/* sample comments, shown instead of the real ones when building with COMMENTS_DEMO=1 (a preview with no comment service) */
const DEMO = [
  { id: 1, parent: null, name: '林间', url: 'https://example.com', content: '写得很清楚，正好在找 Java 21 虚拟线程的实际用法。\n想问一下：数据库连接池满的时候，有什么好的排查办法吗？', owner: false, ago: 3 * 86400e3 },
  { id: 2, parent: 1, name: '', url: null, content: '谢谢！先看 pg_stat_activity 里每个连接在跑什么，再看有没有忘了归还连接的地方，后面我单独写一篇。', owner: true, ago: 2 * 86400e3 },
  { id: 3, parent: null, name: 'Mia', url: null, content: '代码块的配色好舒服 👍', owner: false, ago: 5 * 3600e3 },
];

/* the comment section: an empty frame; comments.js fills it from the comment service once the reader gets near it,
   and leaves it hidden when the service cannot be reached */
export function comments(cfg, ctx, post) {
  if (!commentsOn(cfg, post) || (ctx.preview && !ctx.demo)) return '';
  const demo = ctx.demo ? `<script type="application/json" id="cm-demo">${JSON.stringify(DEMO.map((c) => ({ ...c, name: c.owner ? cfg.name : c.name, at: Date.now() - c.ago }))).replace(/</g, '\\u003c')}</script>` : '';
  return `<section class="comments" id="comments" data-comments data-post="${esc(post.slug)}" data-api="${esc(cfg.comments.api || '/api/comments')}"${ctx.dev ? ' data-dev' : ''}${demo ? ' data-demo' : ''} aria-labelledby="comments-title" hidden>
<header class="cm-head"><h2 class="cm-title" id="comments-title">评论<span class="cm-count num" data-count></span></h2></header>
<p class="cm-notice" data-notice hidden></p>
<ol class="cm-list" data-list></ol>
<p class="cm-empty" data-empty hidden>还没有评论，来写第一条吧。</p>
<form class="cm-form" data-form novalidate>
<div class="cm-replying" data-replying hidden><span>回复 <b data-replying-name></b></span><button type="button" class="cm-link" data-cancel>取消</button></div>
<div class="cm-more"><div class="cm-more-in">
<div class="cm-row">
<label class="cm-field"><input name="name" maxlength="40" autocomplete="nickname" placeholder=" " required><span class="cm-label">昵称</span></label>
<label class="cm-field"><input name="email" type="email" maxlength="120" autocomplete="email" inputmode="email" placeholder=" "><span class="cm-label">邮箱（选填，不会公开）</span></label>
<label class="cm-field"><input name="url" maxlength="200" autocomplete="url" inputmode="url" autocapitalize="off" spellcheck="false" placeholder=" "><span class="cm-label">网站（选填）</span></label>
</div>
<div class="cm-actions"><p class="cm-note">评论审核后显示。⌘ / Ctrl + Enter 发送</p><span class="cm-len num" data-len></span></div>
</div></div>
<div class="cm-compose glass" data-refract>
<label class="cm-box"><span class="sr-only">评论内容</span><textarea name="content" rows="1" maxlength="4000" placeholder="写下你的想法…" required></textarea></label>
<button class="cm-send" type="submit" aria-label="发表评论"><svg class="cm-i cm-i-send" width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true"><path d="M8 13V3M3.5 7.5 8 3l4.5 4.5" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg><svg class="cm-i cm-i-busy" width="18" height="18" viewBox="0 0 20 20" fill="none" aria-hidden="true"><circle cx="10" cy="10" r="7.5" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" pathLength="100" stroke-dasharray="68 100"/></svg><svg class="cm-i cm-i-done" width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true"><path d="m3.5 8.5 3 3 6-7" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" pathLength="1"/></svg></button>
</div>
<div class="cm-trap" aria-hidden="true"><label>留空<input name="website2" tabindex="-1" autocomplete="off"></label></div>
<p class="cm-status" data-status role="status" aria-live="polite"></p>
</form>
${demo}</section>`;
}

/* /admin/: the back office (writing, comments, home page, releases). An empty frame filled by site-admin.js; not linked
   anywhere, kept out of search engines, and only its own scripts may run on it (see layout.mjs, csp) */
export function adminPage(cfg, ctx) {
  const ico = (d) => `<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path d="${d}" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>`;
  const tool = (cmd, label, svg, key) => `<button type="button" class="ed-tool" data-cmd="${cmd}" title="${label}${key ? `（${key}）` : ''}" aria-label="${label}">${svg}</button>`;
  const field = (name, label, attrs = '') => `<label class="cm-field"><input name="${name}" placeholder=" " autocomplete="off" ${attrs}><span class="cm-label">${label}</span></label>`;
  const sections = getSections(cfg);
  const extraSections = sections.filter((s) => !s.default);
  return {
    path: '/_admin/',
    title: '后台',
    bodyClass: 'admin-page',
    head: '<meta name="robots" content="noindex, nofollow">\n<meta name="referrer" content="no-referrer">',
    csp: !ctx.dev,
    /* pictures copied in SiYuan point at its local server; the editor fetches them from there when SiYuan is running */
    connect: 'http://127.0.0.1:6806 http://localhost:6806',
    styles: ['admin.css'],
    body: `${pageTop(cfg, ctx, '')}
<main id="main" class="page-main admin" data-admin data-sections="${esc(JSON.stringify(sections))}" data-live-src="${ctx.asset(ctx.files['admin-live.js'])}" data-css="${ctx.asset(ctx.files['site.css'])}" data-katex-src="${ctx.asset(ctx.files['admin-katex.js'])}" data-hl-src="${ctx.asset(ctx.files['admin-highlight.js'])}">

<section class="admin-login" data-view="login" hidden>
<p class="eyebrow">Admin</p>
<h1 class="admin-title">后台</h1>
<p class="admin-sub">登录后可以写文章、管理评论和修改主页。</p>
<form class="login-form" data-login novalidate>
<label class="cm-field"><input type="password" name="password" autocomplete="current-password" placeholder=" " required><span class="cm-label">管理密码</span></label>
<label class="cm-field"><input name="code" inputmode="numeric" autocomplete="one-time-code" maxlength="7" pattern="[0-9 ]*" placeholder=" " required><span class="cm-label">验证码（手机验证器上的 6 位数）</span></label>
<label class="login-remember"><input type="checkbox" name="remember" autocomplete="off">在此浏览器保持登录 30 天（仅限私人设备）</label>
<button class="btn btn-primary" type="submit">登录</button>
<p class="cm-status" data-login-status role="status" aria-live="polite"></p>
</form>
</section>

<section class="admin-app" data-view="app" hidden>
<div class="admin-bar">
<nav class="seg admin-tabs" aria-label="后台">
<a href="#/posts" data-tab="posts">文章</a>
<a href="#/sources" data-tab="sources">直推</a>
<a href="#/albums" data-tab="albums">图集</a>
<a href="#/media" data-tab="media">图片</a>
<a href="#/comments" data-tab="comments">评论 <span class="num tab-badge" data-pending></span></a>
<a href="#/site" data-tab="site">主页</a>
<a href="#/deploys" data-tab="deploys">发布 <span class="tab-dot" data-backup-dot hidden></span></a>
<a href="#/security" data-tab="security">安全</a>
</nav>
<button class="cm-link admin-logout" type="button" data-logout>退出登录</button>
</div>
<p class="admin-banner" data-banner hidden></p>

<div class="pane" data-pane="posts" hidden>
<div class="pane-head"><h1 class="pane-title">文章</h1>
<div class="pane-actions"><button class="btn btn-ghost pane-action" type="button" data-import-open>导入</button><a class="btn btn-ghost pane-action" data-export-all download>导出全部</a><a class="btn btn-primary pane-action" href="#/new">新文章</a></div></div>

<form class="import-box" data-import hidden novalidate>
<label class="drop" data-import-drop>
<input type="file" accept=".md,.markdown,.txt,.zip,text/markdown,application/zip" multiple data-import-file>
<span class="drop-title">把 .md 文件或 .zip 拖到这里，或者点这里选择</span>
<span class="drop-sub">支持这个后台导出的 zip、思源笔记「导出 → Markdown」的 zip，以及 Obsidian、Typora、Hexo、Hugo 的 Markdown 文件。图片放在 zip 里会一起导入。导入的文章都是草稿，检查后再发布。</span>
</label>
<div class="import-opts">
<label class="cm-field is-select"><select name="mode"><option value="overwrite">覆盖（原来的内容留在历史版本里）</option><option value="copy">另存一篇新的</option><option value="skip">跳过</option></select><span class="cm-label">已经有同样网址的文章时</span></label>
<label class="ed-check"><input type="checkbox" name="site"> 也导入主页内容（zip 里的 site.json）</label>
<button class="cm-link" type="button" data-import-close>收起</button>
</div>
<ol class="import-report" data-import-report></ol>
</form>

<div class="list-tools">
<div class="seg admin-filter" role="group" aria-label="筛选" data-post-filter>
<button type="button" data-filter="all" aria-pressed="true">全部</button>
<button type="button" data-filter="draft" aria-pressed="false">草稿</button>
<button type="button" data-filter="published" aria-pressed="false">已发布</button>
${extraSections.map((s) => `<button type="button" data-filter="${esc(s.id)}" aria-pressed="false">${esc(s.label)}</button>`).join('\n')}
<button type="button" data-filter="trash" aria-pressed="false">回收站</button>
</div>
<label class="search admin-search">${icon.search}<span class="sr-only">搜索文章</span><input type="search" placeholder="搜索标题、标签或网址" data-post-search autocomplete="off"></label>
</div>
<ol class="post-list" data-post-list></ol>
<p class="admin-empty" data-post-empty hidden>还没有文章。</p>
</div>

<div class="pane pane-wide" data-pane="editor" hidden>
<form class="editor" data-editor novalidate>
<div class="ed-top">
<a class="back" href="#/posts">${icon.back} 全部文章</a>
<span class="cm-badge" data-ed-state></span>
<a class="ed-live-link" data-ed-live-link target="_blank" rel="noopener" hidden>查看 ↗</a>
<span class="ed-saved" data-ed-saved role="status" aria-live="polite"></span>
<div class="ed-actions">
<button class="btn btn-ghost ed-btn" type="button" data-ed-save>保存</button>
<button class="btn btn-primary ed-btn" type="button" data-ed-publish>发布</button>
<details class="ed-more" data-ed-more>
<summary class="btn btn-ghost ed-btn" title="更多操作" aria-label="更多操作"><svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><circle cx="5" cy="12" r="1.6" fill="currentColor"/><circle cx="12" cy="12" r="1.6" fill="currentColor"/><circle cx="19" cy="12" r="1.6" fill="currentColor"/></svg></summary>
<div class="ed-menu" role="menu">
<button type="button" role="menuitem" data-sy-open>从思源读取…</button>
<button type="button" role="menuitem" data-ed-schedule>定时发布…</button>
<button type="button" role="menuitem" data-ed-history>历史版本</button>
<button type="button" role="menuitem" data-ed-export>导出这篇（Markdown）</button>
<hr class="ed-menu-sep" data-ed-menu-sep>
<button type="button" role="menuitem" data-ed-unpublish>从网站撤下（变回草稿）</button>
<button type="button" role="menuitem" class="is-danger" data-ed-trash>删除（移到回收站）</button>
</div>
</details>
</div>
</div>
<div class="ed-schedule" data-ed-schedule-box hidden>
<label class="cm-field ed-date ed-sched-at"><input type="datetime-local" data-sched-at placeholder=" "><span class="cm-label">到这个时间自动发布</span></label>
<button class="btn btn-primary ad-btn" type="button" data-sched-set>定时发布</button>
<button class="btn btn-ghost ad-btn" type="button" data-sched-cancel hidden>取消定时</button>
<button class="cm-link" type="button" data-sched-close>收起</button>
<p class="ed-sched-note" data-sched-note></p>
</div>
<textarea class="ed-title" name="title" rows="1" placeholder="标题" maxlength="120" autocomplete="off"></textarea>
<details class="ed-props" data-ed-props>
<summary class="ed-props-sum"><span class="ed-props-info" data-ed-props-summary></span><span class="ed-props-btn">文章属性</span></summary>
<div class="ed-meta">
<label class="cm-field is-select ed-section"><select name="section">${sections.map((s) => `<option value="${esc(s.id)}">${esc(s.label)}</option>`).join('')}</select><span class="cm-label">栏目</span></label>
<label class="cm-field ed-slug"><input name="slug" maxlength="120" placeholder=" " autocapitalize="off" spellcheck="false"><span class="cm-label">网址：/blog/<b data-slug-preview>…</b>/</span></label>
<label class="cm-field ed-date"><input name="date" type="date" placeholder=" "><span class="cm-label">日期</span></label>
${field('tags', '标签（用逗号隔开）').replace('cm-field', 'cm-field ed-tags')}
<label class="cm-field is-area ed-desc"><textarea name="description" rows="1" maxlength="300" placeholder=" "></textarea><span class="cm-label">摘要（不写就用正文第一段）</span></label>
<details class="ed-extra" data-ed-extra>
<summary class="ed-extra-sum"><span class="ed-extra-name">更多设置</span><span class="ed-extra-hint" data-ed-extra-hint></span></summary>
<div class="ed-extra-grid">
<div class="cm-field ed-cover ed-cover-field">
<label class="ed-cover-input"><input name="cover" placeholder=" " autocomplete="off" spellcheck="false"><span class="cm-label">分享图（不写就用文章第一张图）</span></label>
<div class="ed-cover-acts">
<button type="button" class="cm-link" data-cover-pick>图库</button>
<button type="button" class="cm-link" data-cover-upload>上传</button>
</div>
</div>
${field('series', '系列（同名的文章连成一组，可不写）', 'maxlength="60"').replace('cm-field', 'cm-field ed-series')}
<label class="cm-field ed-date ed-updated"><input name="updated" type="date" placeholder=" "><span class="cm-label">更新日期（大改过再填）</span></label>
<div class="ed-checks"><label class="ed-check"><input type="checkbox" name="comments"> 允许评论</label><label class="ed-check" title="放在博客首页最上面的大卡片里"><input type="checkbox" name="pinned"> 置顶</label></div>
</div>
</details>
</div>
</details>
<p class="ed-note" data-ed-slug-note hidden></p>
<p class="sy-help is-error" data-ed-references hidden></p>
<div class="ed-missing" data-ed-missing hidden>
<div class="ed-missing-text" data-ed-missing-text></div>
<div class="ed-missing-actions">
<button class="btn btn-ghost ad-btn" type="button" data-ed-siyuan hidden>从思源获取</button>
<label class="btn btn-ghost ad-btn">选择图片<input type="file" accept="image/*" multiple hidden data-ed-missing-file></label>
</div>
</div>
<div class="ed-split" data-ed-split data-mode="write">
<div class="ed-toolbar">
<div class="ed-tools" role="toolbar" aria-label="格式">
${tool('h2', '二级标题', ico('M5 6v12M13 6v12M5 12h8M17 11.5a2 2 0 1 1 3 1.7L16.5 18H21'))}
${tool('h3', '三级标题', ico('M5 6v12M13 6v12M5 12h8M17 10.5a2 2 0 1 1 2 2.5 2 2 0 1 1-2 2.5'))}
${tool('bold', '加粗', ico('M7 5h6a3.5 3.5 0 0 1 0 7H7zM7 12h7a3.5 3.5 0 0 1 0 7H7z'), 'Ctrl+B')}
${tool('italic', '斜体', ico('M14 5h-4M14 19h-4M14 5l-4 14'), 'Ctrl+I')}
${tool('mark', '高亮', ico('M5 19h14M8 15l7.5-7.5a2.1 2.1 0 0 0-3-3L5 12l-1 4z'))}
${tool('inline-code', '行内代码', ico('M9 8l-4 4 4 4M15 8l4 4-4 4'), 'Ctrl+E')}
${tool('link', '链接', ico('M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1'), 'Ctrl+K')}
<span class="ed-sep" aria-hidden="true"></span>
${tool('quote', '引用', ico('M6 7v10M10 9h8M10 13h8M10 17h5'))}
${tool('list', '列表', ico('M9 7h11M9 12h11M9 17h11M4.5 7h.01M4.5 12h.01M4.5 17h.01'))}
${tool('olist', '编号列表', ico('M10 7h10M10 12h10M10 17h10M4 6h1.5v4M4 10h3M4 14.5a1.5 1.5 0 1 1 2.6 1L4 18h3'))}
${tool('task', '待办清单', ico('M4 5h5v5H4zM5.5 7.5l1 1 2-2M12 7.5h8M4 14h5v5H4zM12 16.5h8'))}
<span class="ed-sep" aria-hidden="true"></span>
${tool('code', '代码块', ico('M8 8l-4 4 4 4M16 8l4 4-4 4M13.5 6l-3 12'))}
${tool('table', '表格', ico('M4 5h16v14H4zM4 10h16M4 15h16M10 5v14'))}
${tool('callout', '提示框', ico('M12 3a6 6 0 0 0-3.6 10.8c.6.5 1 1.2 1 2V16h5.2v-.2c0-.8.4-1.5 1-2A6 6 0 0 0 12 3zM9.5 19h5M10.5 21.5h3'))}
<span class="ed-sep" aria-hidden="true"></span>
${tool('library', '从图片库选', ico('M3 7.5A2.5 2.5 0 0 1 5.5 5H8l1.5-2h5L16 5h2.5A2.5 2.5 0 0 1 21 7.5v9a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 16.5zM12 9.5a3 3 0 1 1 0 6 3 3 0 0 1 0-6z'))}
${tool('image', '插入图片', ico('M4 6.5A2.5 2.5 0 0 1 6.5 4h11A2.5 2.5 0 0 1 20 6.5v11a2.5 2.5 0 0 1-2.5 2.5h-11A2.5 2.5 0 0 1 4 17.5zM4 16l4.5-4.5a2 2 0 0 1 2.8 0L17 17M14 14l1.5-1.5a2 2 0 0 1 2.8 0L20 14.3M15.5 8.5h.01'))}
</div>
<div class="seg ed-mode" role="group" aria-label="编辑模式">
<button type="button" data-mode="live" aria-pressed="false">即时渲染</button>
<button type="button" data-mode="write" aria-pressed="true">源码</button>
<button type="button" data-mode="split" aria-pressed="false">分栏</button>
<button type="button" data-mode="preview" aria-pressed="false">预览</button>
</div>
</div>
<div class="ed-source">
<div class="ed-live" data-ed-live hidden></div>
<textarea class="ed-body" name="body" spellcheck="false" placeholder="用 Markdown 写正文。图片可以直接粘贴或拖进来；从思源、网页、Word 复制过来的内容会自动转成 Markdown。"></textarea>
</div>
<div class="ed-preview">
<iframe class="ed-frame" title="预览" sandbox="allow-same-origin" data-ed-frame></iframe>
<div class="ed-history" data-ed-history-pane hidden>
<div class="eh-head"><h2 class="eh-title">历史版本</h2><button class="cm-link" type="button" data-eh-close>关闭</button></div>
<ol class="eh-list" data-eh-list></ol>
<div class="eh-view" data-eh-view hidden>
<div class="eh-bar"><span class="eh-which" data-eh-which></span><button class="btn btn-primary ad-btn" type="button" data-eh-restore>恢复这个版本</button></div>
<iframe class="ed-frame eh-frame" title="历史版本预览" sandbox="allow-same-origin" data-eh-frame></iframe>
</div>
</div>
</div>
</div>
<input type="file" accept="image/jpeg,image/png,image/webp,image/gif,image/avif" multiple hidden data-ed-file>
<div class="ed-foot">
<span class="ed-count" data-ed-count></span>
<details class="ed-keys"><summary class="cm-link">快捷键</summary>
<dl class="keys">
<dt>Ctrl/⌘ + S</dt><dd>保存（也会自动保存）</dd>
<dt>Ctrl/⌘ + B / I / K</dt><dd>加粗 / 斜体 / 链接</dd>
<dt>Ctrl/⌘ + E</dt><dd>行内代码</dd>
<dt>Tab / Shift + Tab</dt><dd>缩进 / 取消缩进（列表、代码）</dd>
<dt>回车</dt><dd>列表、引用自动接着写；空的一项再按回车结束</dd>
<dt>Ctrl/⌘ + Shift + V</dt><dd>粘贴纯文本（不转换格式）</dd>
<dt>选中文字后粘贴网址</dt><dd>变成链接</dd>
</dl></details>
<span class="ed-foot-note" data-mode-note role="status"></span>
</div>
</form>
</div>

<div class="pane" data-pane="comments" hidden>
<div class="pane-head"><h1 class="pane-title">评论</h1></div>
<div class="seg admin-filter" role="group" aria-label="按状态筛选" data-comment-filter>
<button type="button" data-filter="pending" aria-pressed="true">待审核</button>
<button type="button" data-filter="approved" aria-pressed="false">已通过</button>
<button type="button" data-filter="all" aria-pressed="false">全部</button>
</div>
<div class="ad-batch" data-batch hidden>
<label class="ed-check"><input type="checkbox" data-batch-all> 全选</label>
<span class="ad-batch-n" data-batch-n></span>
<button class="btn btn-primary ad-btn" type="button" data-batch-act="approve" disabled>通过所选</button>
<button class="btn btn-ghost ad-btn ad-del" type="button" data-batch-act="delete" disabled>删除所选</button>
</div>
<ol class="admin-list" data-comment-list></ol>
<p class="admin-empty" data-comment-empty hidden>这里没有评论。</p>
<div class="admin-more"><button class="btn btn-ghost" type="button" data-more hidden>加载更多</button></div>
</div>

<div class="pane" data-pane="albums" hidden>
<div class="pane-head"><h1 class="pane-title">图集</h1><a class="btn btn-primary pane-action" href="#/album/new">新图集</a></div>
<p class="pane-sub">整理照片用：按日期排成时间轴，每张可以写备注。文章里能引用一个图集，只显示其中几张。</p>
<div class="al-list" data-album-list></div>
<p class="admin-empty" data-album-empty hidden>还没有图集。</p>
</div>

<div class="pane" data-pane="album" hidden>
<div class="ed-top">
<a class="back" href="#/albums">${icon.back} 全部图集</a>
<span class="cm-badge" data-al-state></span>
<span class="ed-saved" data-al-status></span>
<div class="ed-actions">
<a class="cm-link" data-al-view target="_blank" rel="noopener" hidden>在网站上看</a>
<button class="btn btn-ghost ed-btn" type="button" data-al-delete hidden>删除</button>
<button class="btn btn-ghost ed-btn" type="button" data-al-toggle>发布</button>
<button class="btn btn-primary ed-btn" type="button" data-al-save>保存</button>
</div>
</div>
<form class="al-form" data-al-form novalidate>
${field('title', '图集名字', 'maxlength="80" required')}
${field('slug', '网址（/gallery/ 后面那段）', 'maxlength="80" spellcheck="false" required')}
<label class="cm-field is-area al-wide"><textarea name="description" rows="2" maxlength="600" placeholder=" "></textarea><span class="cm-label">写在图集开头的一段话（可以空着）</span></label>
<label class="cm-field is-select"><select name="timeline"><option value="day">显示到哪一天</option><option value="month">只显示到月份（不透露哪天在哪里）</option></select><span class="cm-label">时间轴</span></label>
<p class="al-ref" data-al-ref hidden><span>文章里引用：</span><code data-al-code></code><button class="cm-link" type="button" data-al-copy>复制</button></p>
</form>
<label class="drop al-drop" data-al-drop>
<input type="file" accept="image/*" multiple data-al-file>
<span class="drop-title">把照片拖到这里，或者点这里选择（可以一次选很多张）</span>
<span class="drop-sub">上传时会去掉定位、相机型号等信息，只把拍摄日期（到天）记下来排时间轴。iPhone 的 HEIC 照片请先导出成 JPG。发布前看一眼画面：门牌、车牌、屏幕内容程序去不掉。</span>
</label>
<div class="al-photos" data-al-photos></div>
<p class="admin-empty" data-al-empty hidden>还没有照片。</p>
</div>

<div class="pane pane-wide" data-pane="media" hidden>
<div class="pane-head"><h1 class="pane-title">图片</h1><label class="btn btn-primary pane-action">上传图片<input type="file" accept="image/jpeg,image/png,image/webp,image/gif,image/avif,image/svg+xml" multiple hidden data-media-file></label></div>
<p class="pane-sub">在后台上传过的所有图片，标着用在哪里。点「复制写法」贴进文章就能用；写文章时也可以点工具栏上的「从图片库选」。哪里都没用到的图片，上传一周后会自动清理，也可以在这里手动删掉。</p>
<div class="list-tools">
<div class="seg admin-filter" role="group" aria-label="筛选" data-media-filter>
<button type="button" data-filter="all" aria-pressed="true">全部</button>
<button type="button" data-filter="unused" aria-pressed="false">没用到的</button>
</div>
<span class="media-sum" data-media-sum></span>
</div>
<div class="media-grid" data-media-grid></div>
<p class="admin-empty" data-media-empty hidden>还没有上传过图片。</p>
</div>

<div class="pane" data-pane="site" hidden>
<div class="pane-head"><h1 class="pane-title">主页</h1><button class="btn btn-primary pane-action" type="button" data-site-save>保存并发布</button></div>
<p class="pane-sub">首页介绍、博客近况、个人链接、作品和关于页面。保存后自动重新发布。</p>
<form class="site-form" data-site-form novalidate></form>
</div>

<div class="pane" data-pane="deploys" hidden>
<div class="pane-head"><h1 class="pane-title">发布</h1><button class="btn btn-ghost pane-action" type="button" data-publish-all>重新发布全部</button></div>
<p class="pane-sub" data-live></p>
<h2 class="pane-h2">备份</h2>
<div class="backup-box" data-backup></div>
<h2 class="pane-h2">最近的版本</h2>
<p class="pane-sub">服务器上保留最近 5 次构建。切换只是临时回到旧版本，下次发布又会是最新内容。</p>
<ol class="deploy-list" data-builds></ol>
</div>

<div class="pane" data-pane="sources" hidden></div>

<div class="pane" data-pane="security" hidden>
<div class="pane-head"><h1 class="pane-title">安全</h1><button class="btn btn-ghost pane-action" type="button" data-sec-clear>清空记录</button></div>
<p class="pane-sub">/admin/、/wp-login.php 这类地址是假的登录页：谁也登录不进去，来过的都记在这里（不记密码）。这些大多是自动扫描器，只是记录，不用处理；真正的后台靠秘密地址、密码和手机验证码。</p>
<div class="sec-stats" data-sec-stats></div>
<h2 class="pane-h2">最近的访问</h2>
<ol class="sec-list" data-sec-hits></ol>
</div>
</section>

<p class="admin-offline" data-view="offline" hidden></p>
<dialog class="media-picker sy-dialog" data-sy-dialog aria-labelledby="sy-heading">
<div class="mp-head"><h2 class="mp-title" id="sy-heading">从思源读取</h2><button type="button" class="cm-link" data-sy-close>关闭</button></div>
<div class="sy-fields">
<div class="sy-inputs" data-sy-inputs>
<p class="sy-help">请在这台电脑上打开思源。浏览器直连本机 6806 端口，API 令牌仅用于本次读取。</p>
<label class="cm-field"><input data-sy-id autocomplete="off" spellcheck="false" placeholder=" " autofocus><span class="cm-label">文档 ID 或思源文档链接</span></label>
<label class="cm-field"><input type="password" data-sy-token autocomplete="off" placeholder=" "><span class="cm-label">API 令牌（思源设置 → 关于）</span></label>
<button class="cm-link" type="button" data-sy-example>查看双链和正文对比示例</button>
</div>
<div data-sy-preview hidden>
<h3></h3>
<p class="sy-summary" data-sy-summary></p>
<ul class="sy-checks" data-sy-checks></ul>
<button class="cm-link" type="button" data-sy-resolve hidden>从本机读取引用文字</button>
<div class="sy-views" role="group" aria-label="导入预览">
<button type="button" data-sy-view="diff">正文对比</button>
<button type="button" data-sy-view="text">导入全文</button>
<button type="button" data-sy-view="links">站内链接</button>
</div>
<div class="sy-pane" data-sy-pane="diff" hidden>
<div class="sy-legend"><span data-sy-old></span><span data-sy-new></span></div>
<div class="sy-lines" data-sy-lines tabindex="0" aria-label="正文差异"></div>
</div>
<pre class="sy-pane" data-sy-pane="text" tabindex="0" aria-label="将要导入的 Markdown"></pre>
<div class="sy-pane sy-targets" data-sy-pane="links" hidden tabindex="0" aria-label="双链匹配结果"></div>
</div>
<p class="sy-help" role="status" data-sy-status></p>
<button class="btn btn-primary" type="button" data-sy-read>读取并预览</button>
<div class="sy-actions" data-sy-actions hidden>
<button class="btn btn-ghost" type="button" data-sy-back>返回填写</button>
<button class="btn btn-primary" type="button" data-sy-apply hidden>写入草稿</button>
</div>
</div>
</dialog>
<dialog class="media-picker" data-media-picker aria-label="从图片库选择">
<div class="mp-head"><h2 class="mp-title">从图片库选择</h2><span class="mp-hint">点一张插入到光标处</span><button class="cm-link" type="button" data-mp-close>关闭</button></div>
<div class="media-grid is-picker" data-mp-grid></div>
<p class="admin-empty" data-mp-empty hidden>还没有上传过图片。</p>
</dialog>
</main>
<div class="job-toast" data-toast hidden role="status" aria-live="polite"><div class="job-row"><span class="job-dot" data-toast-dot></span><span class="job-text" data-toast-text></span><button class="cm-link" type="button" data-toast-log>记录</button><button class="cm-link" type="button" data-toast-close aria-label="关闭">✕</button></div><pre class="job-log" data-toast-pre hidden></pre></div>`,
    /* KaTeX and the code colours come later, when the preview first needs them (admin.js, need) */
    scripts: ['admin-marked.js', 'site-admin.js'],
  };
}

/* the decoy admin page: shown at /admin/, /wp-login.php and the like (the comment service fills in the error) */
export function trapPage(cfg, ctx) {
  return {
    path: '/_trap/',
    canonical: '/',
    title: '管理后台',
    bodyClass: 'admin-page trap-page',
    head: '<meta name="robots" content="noindex, nofollow">',
    csp: true,
    styles: ['admin.css'],
    body: `${pageTop(cfg, ctx, '')}
<main id="main" class="page-main admin">
<section class="admin-login">
<p class="eyebrow">Admin</p>
<h1 class="admin-title">管理后台</h1>
<p class="admin-sub">请使用管理员账号登录。</p>
<form class="login-form" method="post" autocomplete="on">
<!--trap-status-->
<label class="cm-field"><input name="username" autocomplete="username" placeholder=" " required maxlength="80"><span class="cm-label">用户名</span></label>
<label class="cm-field"><input type="password" name="password" autocomplete="current-password" placeholder=" " required maxlength="200"><span class="cm-label">密码</span></label>
<button class="btn btn-primary" type="submit">登录</button>
<p class="admin-sub trap-help">忘记密码请联系系统管理员。</p>
</form>
</section>
</main>`,
    scripts: [],
  };
}

/* an article's earlier address: forwards to where it is now */
export function redirectPage(cfg, ctx, to, title) {
  return {
    path: '',
    canonical: to,
    title,
    bodyClass: 'notfound-page',
    head: `<meta http-equiv="refresh" content="0; url=${esc(ctx.href(to))}">\n<meta name="robots" content="noindex">`,
    body: `${pageTop(cfg, ctx, 'blog')}
<main id="main" class="container notfound">
<p>这篇文章换了地址：</p>
<a class="btn btn-primary" href="${ctx.href(to)}">${esc(title)} ${icon.arrow}</a>
</main>`,
    scripts: ['site-core.js'],
  };
}

export function notFoundPage(cfg, ctx, posts = []) {
  return {
    path: '/404.html',
    title: '页面不存在',
    bodyClass: 'notfound-page',
    body: `${pageTop(cfg, ctx, '')}
<main id="main" class="container notfound">
<h1 class="code num">404</h1>
<p>这个页面不存在，可能已经被移走了。</p>
<a class="btn btn-primary" href="${ctx.href('/')}">回到首页 ${icon.arrow}</a>
<form class="search" role="search" action="${ctx.href(ARCHIVE)}">
<input type="search" name="q" aria-label="搜索文章" placeholder="搜索标题、摘要或标签">
<button type="submit" aria-label="搜索">${icon.search}</button>
</form>
${latestPosts(posts, ctx)}
${footer(cfg, ctx)}
</main>`,
    scripts: ['site-core.js'],
  };
}
