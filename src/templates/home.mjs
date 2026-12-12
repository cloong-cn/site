import { weekDialog } from './weather.mjs';
import { esc, icon, topNav, footer, picture, placeholder, postList } from './util.mjs';

function hud() {
  return `<div class="hud container">
<div class="hud-pill glass-clear" data-refract>
<span data-hud-city>当地</span><span class="num" data-hud-time></span><span class="num" data-hud-temp></span><span class="num" data-hud-sun></span>
<button class="w-hit" type="button" data-w-week-open aria-haspopup="dialog" aria-label="查看你那边近 7 天的天气" hidden></button>
</div>
</div>`;
}

function hero(cfg, ctx) {
  return `<section class="sec sec-hero" id="home" aria-labelledby="hero-title" data-tz-src="${ctx.asset(ctx.files['tz.json'])}">
<div class="hero-scene" aria-hidden="true"><canvas class="hero-canvas"></canvas></div>
<div class="container hero-body">
<p class="hero-role reveal" style="--i:0">${esc(cfg.role)}</p>
<h1 class="hero-name reveal" id="hero-title" style="--i:1">${esc(cfg.name)}</h1>
<p class="hero-intro reveal" style="--i:2">${esc(cfg.hero.intro)}</p>
<div class="hero-actions reveal" style="--i:3">
${cfg.work?.projects?.length ? '<a class="btn btn-primary" href="#work">查看作品</a>' : ''}
<a class="text-link" href="${ctx.href('/blog/')}">阅读博客${icon.arrow}</a>
</div>
</div>
${hud()}
</section>`;
}

function sectionHead(id, title, lead, action = '') {
  return `<header class="sec-head">
<h2 class="sec-title" id="${id}-title">${title}</h2>
${lead ? `<p class="sec-lead">${esc(lead)}</p>` : ''}
${action}
</header>`;
}

function blog(cfg, ctx, posts) {
  const link = `<a class="text-link" href="${ctx.href('/blog/')}">前往博客${icon.arrow}</a>`;
  return `<section class="sec sec-blog" id="blog" aria-labelledby="blog-title">
<div class="container sec-inner">
${sectionHead('blog', '最新文章', cfg.blog.lead, link)}
${posts.length ? postList(posts.slice(0, 3), ctx) : '<p class="post-empty">第一篇文章即将发布。</p>'}
</div>
</section>`;
}

function project(p, ctx) {
  const links = [
    p.source && `<a href="${esc(p.source)}" target="_blank" rel="noopener">源码 ${icon.external}</a>`,
    p.demo && `<a href="${esc(p.demo)}" target="_blank" rel="noopener">演示 ${icon.external}</a>`,
  ].filter(Boolean);
  const title = p.postHref
    ? `<a href="${esc(ctx.href(p.postHref))}">${esc(p.name)}${icon.external}</a>`
    : esc(p.name);
  const src = p.image?.startsWith('/') ? ctx.href(p.image) : p.image;
  let media = '';
  if (p.live === 'planet') {
    media = '<canvas class="live-canvas" data-live="planet" aria-hidden="true"></canvas>';
  } else if (p.media) {
    media = placeholder(p.media) + picture(p.media, ctx.asset(''), {
      alt: `${p.name}的截图`, sizes: '(max-width: 720px) calc(100vw - 48px), 430px',
    });
  } else if (src) {
    media = `<img src="${esc(src)}" alt="${esc(p.name)}的截图" loading="lazy" decoding="async">`;
  }

  return `<article class="tile">
${media ? `<div class="tile-media">${media}</div>` : ''}
<h3 class="project-name">${title}</h3>
${p.desc ? `<p class="project-desc">${esc(p.desc)}</p>` : ''}
${p.stack ? `<p class="project-stack">${esc(p.stack)}</p>` : ''}
${links.length ? `<div class="project-links">${links.join('')}</div>` : ''}
</article>`;
}

function work(cfg, ctx) {
  const projects = cfg.work?.projects;
  if (!projects?.length) return '';
  const toggle = projects.length > 2 ? `<button type="button" class="text-link work-toggle" aria-controls="projects" aria-expanded="false" hidden>
<span>全部作品</span>${icon.arrow}
</button>` : '';
  return `<section class="sec sec-work" id="work" aria-labelledby="work-title">
<div class="container sec-inner">
${sectionHead('work', '精选作品', cfg.work.lead, toggle)}
<div class="work-grid${toggle ? ' is-compact' : ''}" id="projects">
${projects.map((p) => project(p, ctx)).join('\n')}
</div>
</div>
</section>`;
}

/* ------------------------------------------------------------------ about */

const facts = (cfg) => cfg.about.facts || [];

function about(cfg, ctx) {
  return `<section class="sec sec-about" id="about" aria-labelledby="about-title">
<div class="container sec-inner">
${sectionHead('about', '关于', '')}
<div class="about-grid">
<p class="statement">${esc(cfg.about.statement)}</p>
<div>
<dl class="facts">${facts(cfg).map(([k, v]) => `<div><dt>${esc(k)}</dt><dd>${esc(v)}</dd></div>`).join('')}</dl>
<div class="social">${cfg.links.map((l) => `<a class="text-link" href="${esc(l.href)}" target="_blank" rel="noopener">${esc(l.label)} ${icon.external}</a>`).join('')}<a class="text-link" href="${ctx.href('/rss.xml')}">RSS 订阅</a></div>
</div>
</div>
${footer(cfg, ctx, '<a href="https://open-meteo.com/" target="_blank" rel="noopener">天气数据 Open-Meteo</a>')}
</div>
</section>`;
}

export function homePage(cfg, ctx, posts) {
  return {
    path: '/',
    data: {
      '@context': 'https://schema.org',
      '@type': 'WebSite',
      name: cfg.title || cfg.name,
      url: `${cfg.url}/`,
      inLanguage: cfg.lang,
      author: { '@type': 'Person', name: cfg.name, url: `${cfg.url}/`, sameAs: (cfg.links || []).map((l) => l.href).filter((h) => /^https?:/.test(h)) },
    },
    bodyClass: 'home',
    body: `${topNav(cfg, ctx, { home: true })}
<main id="main" class="home-main">
${hero(cfg, ctx)}
${work(cfg, ctx)}
${blog(cfg, ctx, posts)}
${about(cfg, ctx)}
</main>
${weekDialog()}`,
    scripts: ['site-core.js', 'site-home.js'],
  };
}
