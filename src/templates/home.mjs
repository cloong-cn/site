import { weekDialog } from './weather.mjs';
import { esc, icon, topNav, footer, latestPosts, picture, placeholder } from './util.mjs';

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
${cfg.work?.projects?.length ? `<a class="btn btn-primary" href="${ctx.href('/work/')}">查看作品</a>` : ''}
<a class="text-link" href="${ctx.href('/blog/')}">阅读博客${icon.arrow}</a>
</div>
</div>
${hud()}
</section>`;
}

function project(p, ctx) {
  const description = p.live === 'planet'
    ? esc(p.desc).replace(/[^。！？]*鼠标[^。！？]*[。！？]?$/, '<span class="pointer-hint">$&</span>')
    : esc(p.desc);
  const links = [
    p.source && `<a href="${esc(p.source)}" target="_blank" rel="noopener">源码 ${icon.external}</a>`,
    p.demo && `<a href="${esc(p.demo)}" target="_blank" rel="noopener">演示 ${icon.external}</a>`,
  ].filter(Boolean);
  if (p.postHref) links.push(`<a href="${esc(ctx.href(p.postHref))}">相关文章 ${icon.arrow}</a>`);
  const src = p.image?.startsWith('/') ? ctx.href(p.image) : p.image;
  let media = '';
  if (p.live === 'planet') {
    media = '<canvas class="live-canvas" data-live="planet" aria-hidden="true"></canvas>';
  } else if (p.media) {
    media = placeholder(p.media) + picture(p.media, ctx.asset(''), {
      alt: `${p.name}的截图`, sizes: '(max-width: 720px) calc(100vw - 48px), 500px',
    });
  } else if (src) {
    media = `<img src="${esc(src)}" alt="${esc(p.name)}的截图" loading="lazy" decoding="async">`;
  }

  return `<article class="tile">
<div class="tile-media">${media || `<span class="tile-placeholder" aria-hidden="true">${esc(p.name)}</span>`}
${p.live !== 'planet' && media ? `<button class="tile-zoom" type="button" aria-label="放大查看${esc(p.name)}截图" hidden>＋</button>` : ''}</div>
<h2 class="project-name">${esc(p.name)}</h2>
${p.desc ? `<p class="project-desc">${description}</p>` : ''}
${p.stack ? `<p class="project-stack">${esc(p.stack)}</p>` : ''}
${links.length ? `<div class="project-links">${links.join('')}</div>` : ''}
</article>`;
}

export function workPage(cfg, ctx) {
  const { projects, lead } = cfg.work;
  return {
    path: '/work/', title: '作品', description: lead, bodyClass: 'portfolio',
    body: `${topNav(cfg, ctx, { current: 'work' })}
<main id="main" class="container subpage">
<header class="section-intro">
<h1>作品</h1>
${lead ? `<p>${esc(lead)}</p>` : ''}
</header>
<div class="work-grid">
${projects.map((p) => project(p, ctx)).join('\n')}
</div>
<dialog class="project-preview" aria-label="作品截图"><button type="button" autofocus aria-label="关闭截图">×</button><img alt=""></dialog>
${footer(cfg, ctx)}
</main>`,
    scripts: ['site-core.js', 'site-work.js'],
  };
}

export function aboutPage(cfg, ctx) {
  const { statement, facts = [] } = cfg.about;
  return {
    path: '/about/', title: '关于', description: statement, bodyClass: 'profile',
    body: `${topNav(cfg, ctx, { current: 'about' })}
<main id="main" class="container subpage">
<header class="profile-head">
<canvas data-live="planet" aria-hidden="true"></canvas>
<h1>${esc(cfg.name)}</h1>
<p>${esc(cfg.role)}</p>
</header>
<div class="about-grid">
<section><h2 class="sec-title">关于我</h2>
<p class="statement">${esc(statement)}</p>
<div class="social">
<a class="text-link" href="${ctx.href('/blog/')}">阅读博客${icon.arrow}</a>
${cfg.work?.projects?.length ? `<a class="text-link" href="${ctx.href('/work/')}">查看作品${icon.arrow}</a>` : ''}
</div></section>
${facts.length ? `<dl class="facts">${facts.map(([k, v]) => `<div><dt>${esc(k)}</dt><dd>${esc(v)}</dd></div>`).join('')}</dl>` : ''}
</div>
${footer(cfg, ctx)}
</main>`,
    scripts: ['site-core.js', 'site-work.js'],
  };
}

export function homePage(cfg, ctx, posts = []) {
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
<div class="container home-latest">
${posts.length ? '<a class="down-link" href="#latest" aria-label="下滑查看最新文章">↓</a>' : ''}
${latestPosts(posts, ctx)}
${footer(cfg, ctx)}
</div>
</main>
${weekDialog()}`,
    scripts: ['site-core.js', 'site-home.js'],
  };
}
