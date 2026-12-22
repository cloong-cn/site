---
title: 这个博客是怎么做的：技术栈与实现细节
date: 2026-11-08
updated: 2026-12-22
tags: [架构, 前端, Java, Rust, SQLite]
description: 从思源双链和 Grok 周报，到 Nginx 发出一页 HTML。用 500、1000、5000 篇文章实测构建速度、发布耗时、内存和磁盘占用，再聊聊全 Rust 版本怎样迁移、备份和回滚。
---

[上一篇](/blog/building-this-site/)讲了为什么要自己做这个网站。这篇我想从一件小事说起。

假设我在思源里改了一段话，顺手加了一个指向另一篇笔记的链接。几天前，我又在博客后台单独改过一个例子。
现在把笔记重新导进来，那个例子还在吗？读者点开链接，会去我的笔记，还是会去博客里的另一篇文章？

这两个问题都得在发布前解决。等你打开这篇文章，服务器只需要把已经生成好的 HTML 发给你。
想看 5000 篇文章里改一篇要等多久，可以跳到 [[#性能|性能测试]]。想先看写作流程，可以直接跳到 [[#从思源到博客草稿|从思源到博客草稿]]。
电脑上点右侧的「全部章节」可以展开大纲，手机上轻点「目录」展开，上下滑动按钮就能换章。

> [!NOTE]
> 文中的代码摘自网站源码，省略了部分上下文。示例里的思源文档 ID 是虚构的。

## 技术栈一览

我给这个博客留了两条路。只想写 Markdown，把文件放进 `content/blog/`，构建一次，拿走生成的目录就可以了。想在手机上改稿、找回历史版本、审核评论，再把后台和评论服务开起来。

| 一次操作 | 谁来做 | 结果放在哪儿 |
| --- | --- | --- |
| 在浏览器里编辑 | CodeMirror 6、Lezer、原生 JavaScript | 保存后进入数据库，草稿不会跟着别的文章上线 |
| 保存、导入、排队发布 | Rust 的 `site-native admin` | 单机用 SQLite，也能接 PostgreSQL |
| 生成页面 | 后台里的 Rust 构建器，也可以单独执行 `site-native build` | 新版本目录里的 HTML、图片、搜索索引和订阅源 |
| 读文章 | Nginx 直接发文件，浏览器运行 CSS、JavaScript 和 WebGL | 可缓存的静态资源 |
| 留言和查看回复 | Nginx 转发给 `site-native comments` | 数据库里的评论和审核状态 |
| 更新程序 | GitHub Actions 编译，GHCR 分发，Docker Compose 启动 | 镜像装程序，持久化目录放自己的数据 |

这里的「全 Rust」说的是仓库默认镜像里的后台、评论和静态构建。打包前端时仍用 Node.js 和 esbuild，镜像里也带了 AVIF 编解码工具。用这套镜像配 SQLite，服务器上就省下了 JDK、Node.js、Cargo 和单独的数据库服务。

这中间有过一个很有意思的过渡版本。后台用 Java，Rust 管构建流程，JavaScript 负责渲染。在一轮 5000 篇文章的测试里，全量构建用时少了将近一半，改一个错字反倒更慢了。下面保留了一些旧版源码，方便看清当时的问题和后来的取舍。仓库换了默认镜像，已经搭好的站点还要单独迁移。

### 目录结构

```text
site.config.mjs        域名、语言、评论和后台开关
content/
  site.json            主页上的文字
  blog/*.md            本地写作与纯静态部署的文章
src/
  templates/           页面模板：home.mjs、blog.mjs、layout.mjs
  styles/              base.css 全站 · home.css 主页 · blog.css 博客
  scripts/             浏览器里跑的脚本：明暗切换、着色器、刻度导航……
  fonts/               Inter 子集 + 思源黑体（只在构建时用）
  public/              原样复制到网站根目录的文件
native/                site-native 的后台、评论、数据库和静态构建
engine/                过渡版 Rust 构建引擎和增量更新
scripts/               build-site.mjs 选择引擎，build.mjs 负责渲染和备用构建
.github/workflows/     生成并发布双架构镜像
compose.native*.yaml   Rust 服务、SQLite 与生产环境配置
compose.yaml           原 Java 部署的容器、网络和数据卷
server/                Java 服务、两套数据库建表脚本和 systemd 配置
deploy/                Nginx / Caddy 配置、部署钩子、备份脚本
```

## 构建：从 Markdown 到静态页面

最早我把所有步骤都写在 `scripts/build.mjs` 里。后来我把「程序升级才会变的东西」和「每次写文章都会变的东西」分开了。

程序打包时先把模板需要的样式、脚本和字体准备好，生成一份 `frontend.json` 清单。写文章时就不用再启动前端打包工具。接下来，Rust 读入这次要公开的 Markdown 和文件头，收集网址、系列、日期和链接关系。只有看过其他文章，才知道一条双链该落到哪一页、谁又引用了我。

正文用 pulldown-cmark 解析，ammonia 过滤不安全的 HTML，syntect 处理代码，能转换的 LaTeX 公式用 latex2mathml 写成 MathML。标题锚点、脚注回跳、提示框、图片和表格也在这里处理。读者拿到的 HTML 里已经有正文，关掉 JavaScript 也能读。

最后生成文章、归档、列表和订阅源等文件，把适合压缩的内容提前做成 gzip 和 Brotli 两份。这样一篇文章即使被打开一万次，Markdown 也只需要在发布时解析。

### 改一个错字，要重做多少页

假设我把「登山仗」改成「登山杖」。这两个字都在正文中间，摘要没动，标题、网址和阅读时间也没变。文章页当然要改。还有一个容易漏掉的地方，订阅源 `rss.xml` 里也有正文。再看字体，如果这一页头一次用到「杖」，还得给读者准备这个字。

我希望构建器能回答一个更具体的问题。**要把上一版的某个文件原样拿过来，得先证明哪些东西没变？**

比如这篇文章的正文没动，上一篇文章却改了标题，页尾的上一篇链接就得更新。如果我加了一条指向游记的双链，游记下面的「哪些文章提到了我」也会变。只拿 Markdown 的修改时间当依据，会漏掉这两处。

所以原生构建器还会把页面用到的站点配置、资源、相邻文章和反向链接等算进指纹。命中时，上一版的 HTML 连同对应的压缩文件可以用硬链接放进新目录。两个文件名指向同一份数据，删掉旧目录也不影响新目录。前提是版本目录里的文件写好就不再原地修改。换了文件系统、上次的输出不全，复用就会受限。

这也解释了后面测试里那句 `reused 4999`。它说的是复用了 4999 个文章页。后台还得挑出已发布版本、导出内容、核对依赖，更新列表和订阅源，最后切换目录。文章多了，这部分时间就能看出来。

### 两个引擎怎样配合

过渡版的入口 `scripts/build-site.mjs` 先找 Rust 程序。Rust 负责规划页面、写文件和并行压缩，原来的 JS 渲染器接着处理正文、模板、字体和图片。这样迁移第一步时，思源双链、代码高亮和公式的显示可以保持一致。

在这条旧路径上，Rust 缺失又编译不了、执行失败或缺少关键输出，就换空目录用 Node.js 独立重试一次。两边都失败，读者继续看旧站。试运行时还得检查日志中有没有发生回退，光找到一句 `Rust built` 并不能证明最后用的是哪个引擎。

现在的 `site-native` 把构建放进了同一个 Rust 程序。失败就报告任务错误，保留原来的页面。这条路径里没有 Node.js 兜底。下面几个 JavaScript 例子来自仍然保留的旧构建器。

### 文章信息

文件开头两条 `---` 之间是文章信息。完整的 YAML 解析器太重了，这里只需要“键: 值”和简单的列表，
十几行就能写完：

```js title="scripts/build.mjs"
function frontmatter(src) {
  const m = /^---\r?\n([\s\S]*?)\r?\n---\r?\n?/.exec(src);
  if (!m) return { data: {}, body: src };
  const unq = (v) => v.replace(/^(['"])(.*)\1$/, '$2');
  const data = {};
  let key = null;
  for (const line of m[1].split(/\r?\n/)) {
    if (!line.trim() || line.trim().startsWith('#')) continue;
    const item = /^\s*-\s+(.*)$/.exec(line);
    if (item && key) { if (!Array.isArray(data[key])) data[key] = []; data[key].push(unq(item[1].trim())); continue; }
    const kv = /^([A-Za-z_][\w-]*)\s*:\s*(.*)$/.exec(line);
    if (!kv) continue;
    key = kv[1];
    const v = kv[2].trim();
    if (v === '') data[key] = [];
    else if (/^\[.*\]$/.test(v)) data[key] = v.slice(1, -1).split(',').map((s) => unq(s.trim())).filter(Boolean);
    else if (v === 'true' || v === 'false') data[key] = v === 'true';
    else data[key] = unq(v);
  }
  return { data, body: src.slice(m[0].length) };
}
```

阅读时间也是在这里算的：中文按每分钟 400 字，英文按每分钟 220 个词，两者相加。

### 加工 HTML

同一篇文章里有两个「配置」小节，目录点第二个却跳回第一个，这种问题很容易漏掉。
构建时我给每篇文章单独建一个集合。第一个标题拿到 `配置`，第二个就拿到 `配置-2`。
生成目录和解析章节链接时都用这批锚点。

```js title="scripts/build.mjs"
function enhance(html) {
  const used = new Set();
  return callouts(html)
    .replace(/<(p|li|td|th)>([\s\S]*?)<\/\1>/g, (m, tag, inner) => /<pre[\s>]/.test(inner) ? m : `<${tag}>${inner.replace(CJK_BREAK, '$1')}</${tag}>`)
    .replace(/<h([234])>([\s\S]*?)<\/h\1>/g, (m, level, inner) => {
      let id = slugify(inner), n = 2;
      while (used.has(id)) id = `${slugify(inner)}-${n++}`;
      used.add(id);
      return `<h${level} id="${id}">${inner}</h${level}>`;
    })
    .replace(/<a href="(https?:\/\/[^"]+)"/g, '<a href="$1" target="_blank" rel="noopener"')
    // …
}
```

`callouts` 把以 `[!TIP]` 等标记开头的引用块转成提示框。后面的替换还处理中文换行和外部链接。

> [!TIP]
> 中文写作时习惯在一句话中间换行，Markdown 会把这个换行当成空格，
> 于是页面上莫名其妙多出一个空隙。英文需要这个空格，中文不需要，所以只在两个汉字之间去掉。

### 去掉文章里能运行的代码

文章只有我自己写，但后台支持导入别人的 Markdown 文件，里面可能夹带 `<script>` 或者 `onerror=`。
构建时会把这些去掉，并在构建日志里提醒：

```js title="scripts/build.mjs"
function scrub(html) {
  let out = html, before;
  do {
    before = out;
    out = out
      .replace(/<(script|style|template|object|applet|frameset|noscript)\b[^>]*>[\s\S]*?<\/\1\s*>/gi, '')
      .replace(/<\/?(script|style|template|object|applet|frameset|frame|embed|base|meta|link|form|noscript)\b[^>]*>/gi, '');
  } while (out !== before); // 反复做到没有变化为止，防止 <scr<script>ipt> 这种拼接
  return out.replace(/<[a-z][^>]*>/gi, scrubTag); // 再逐个标签去掉 on* 属性和 javascript: 链接
}
```

这只是第二道防线。第一道是每个页面都带的内容安全策略（CSP）：只允许网站自己的脚本运行，
就算有漏网的 `<script>`，浏览器也不会执行。

## 更新镜像后，为什么页面还是旧的

镜像带着程序和模板，Nginx 还在读上一次生成的文件。我通常在后台点「重新发布全部」。这时后台页和假登录页也会填入站点自己的名字、品牌和简介。仓库里改过的示例文章不会自动写进已有数据库，得先核对正文再更新。

已有线上版本、队列清空且后台服务已停时，也可以在相同的挂载和权限下运行 `site-native admin publish-all --config /path/to/admin.properties`。它只取已发布内容，沿用发布锁。草稿不会跟着上线。

还有个容易忽略的版本差异。Debian 12 自带的 SQLite 3.40 不支持 `unixepoch('subsec')`。新建库改用兼容的毫秒时间默认值，已有库保留原表结构。我仍通过后台改稿，让程序写入时间戳和历史版本。

## 代码高亮：仿 Xcode 的配色

我希望代码从编辑器搬到网页后，文件名、重点行和多行注释都还在。现在 Rust 先从围栏里读出 `title`、`{2-3}`、`nolines` 和 `nofold`，再用 syntect 等规则识别语法。分行时保留上一行的解析状态，所以长注释换行后还是注释。颜色交给 CSS，切换明暗主题时不用重新解析代码。

Nginx、INI 和 GLSL 也能在发布时上色。遇到暂不支持的语法，页面才可能加载 `admin-highlight.js`。不同语法库对方法名和属性的判断偶尔有差别。下面这两段是我在 Node.js 版里解决这些问题的办法。

highlight.js 负责识别关键字、字符串、注释，
但它分不出“类型名”“方法调用”“属性”，而 Xcode 会把这些分别上色。所以在它的结果上再走一遍：

```js title="scripts/highlight.mjs" {9-12}
/* identifiers in plain code text: Type, CONSTANT, call(, .property */
function semantic(text) {
  let out = '';
  const re = /(&[a-z#0-9]+;)|([A-Za-z_$][\w$]*)|([\s\S])/g;
  let m;
  while ((m = re.exec(text))) {
    if (!m[2]) { out += m[0]; continue; }
    const id = m[2];
    const before = text.slice(0, m.index).replace(/\s+$/, '');
    const after = text.slice(re.lastIndex).replace(/^\s+/, '');
    let cls = '';
    if (after.startsWith('(') || before.endsWith('::')) cls = 'x-f'; // 调用，或者方法引用 User::getName
    else if (/^[A-Z][A-Z0-9_]+$/.test(id)) cls = 'x-c';             // 常量
    else if (/^[A-Z]/.test(id)) cls = 'x-t';                          // 类型
    else if (before.endsWith('.') && !before.endsWith('..')) cls = 'x-p'; // 属性
    out += cls ? `<span class="${cls}">${id}</span>` : id;
  }
  return out;
}
```

规则很朴素：后面跟着括号的是调用，全大写的是常量，大写开头的是类型，前面有个点的是属性。
这个判断只在字符串和注释**之外**的文本上做，靠的是一个记录当前处在哪种 `<span>` 里的小栈。

另一个细节是行号。highlight.js 输出的 HTML 里，一个多行注释的 `<span>` 会跨越好几行；
想给每行单独包一层，就得在换行处把还没闭合的标签先关上、下一行再重新打开：

```js title="scripts/highlight.mjs"
function lines(html) {
  const out = [];
  const stack = [];
  let cur = '';
  for (const tok of html.match(/<span class="[^"]*">|<\/span>|\n|[^<\n]+/g) || []) {
    if (tok === '\n') {
      out.push(cur + '</span>'.repeat(stack.length)); // 这一行结束：关上所有还开着的标签
      cur = stack.join('');                           // 下一行开头：原样再打开
    } else {
      if (tok.startsWith('<span')) stack.push(tok);
      else if (tok === '</span>') stack.pop();
      cur += tok;
    }
  }
  out.push(cur);
  return out;
}
```

颜色本身写在 CSS 变量里，亮色和暗色各一套，跟着网站的主题切换：

```css title="src/styles/base.css"
html[data-theme="light"] {
  --x-kw: #9b2393;    /* 关键字 */
  --x-str: #c41a16;   /* 字符串 */
  --x-type: #3900a0;  /* 类型 */
  --x-fn: #6c36a9;    /* 方法调用 */
  --x-com: #5d6c79;   /* 注释 */
}
```

## 图片：每位访客只下载合适的那一张

今天上传一张手机照片，先要考虑方向和隐私。原生后台对单张上传设了 25 MiB 上限，处理照片时按 EXIF 方向转正、去掉元数据。生成文章时，对宽度达到 320 像素的 JPEG、PNG 和 WebP，按原图尺寸准备 480、960、1600 像素的候选图，配上 AVIF、WebP 和回退地址。动画 GIF 不能随便压成一张静止的首帧。分享卡片还有单独的 1200 × 630 封面。

旧版用 sharp，尺寸分档稍有不同。下面是当时的做法。

- 缩成 480、800、1200、1600 四种宽度（比原图宽的跳过）；
- 每种宽度各出一份 AVIF 和 WebP；
- 截图（PNG）压得轻一些保住文字清晰，照片压得狠一些；
- `.rotate()` 按 EXIF 把手机竖拍的照片转正，同时去掉拍摄地点等信息。

```js title="scripts/media.mjs"
const shot = /\.png$/i.test(src);
const q = { avif: shot ? 62 : 50, webp: shot ? 88 : 78 };
for (const w of widths) {
  for (const fmt of ['avif', 'webp']) {
    const cached = path.join(cacheDir, `${id}-${w}-${fmt}${q[fmt]}.${fmt}`);
    let data;
    if (existsSync(cached)) data = await readFile(cached);  // 处理过的直接用缓存
    else {
      const pipe = sharp(buf).rotate().resize({ width: w, withoutEnlargement: true });
      data = await (fmt === 'avif' ? pipe.avif({ quality: q.avif, effort: 4 }) : pipe.webp({ quality: q.webp, effort: 5 })).toBuffer();
      await writeFile(cached, data);
    }
    // …
  }
}
```

输出的是一个 `<picture>`：浏览器先看自己支不支持 AVIF，再按屏幕宽度和像素密度从 `srcset` 里挑一张。
图片写好了宽高，加载过程中页面不会跳动；离屏幕还远的图片不加载。比如下面这张分享卡片的原图是 JPG，
你现在看到的多半是 AVIF：

![分享到微信或 X 时显示的预览图](/og.jpg "这张图也是脚本画的：npm run og 按名字和职位生成")

## 中文字体：共用一份，每页再补一点

Windows 上的中文默认会落到微软雅黑，小字号时笔画发虚。想换成思源黑体，难处在于一套中文字体好几 MB。
旧版的做法是在构建时统计每一页用到的汉字，只从字体里切出这些字，并且分成两份：

- **共用文件**：出现在 30% 以上页面的字。下载一次之后就在缓存里，换页几乎不用再下；
- **每页自己的文件**：只有这一页（或很少几页）才用到的字。

```js title="scripts/fonts.mjs"
async plan(pages) {
  const count = { all: new Map(), heavy: new Map() };
  for (const p of pages) {
    const c = charsOf(p.html, p.extra);
    for (const kind of ['all', 'heavy']) for (const ch of c[kind]) count[kind].set(ch, (count[kind].get(ch) || 0) + 1);
  }
  const least = Math.max(2, Math.ceil(pages.length * SHARE));
  const pick = (m) => new Set([...m].filter(([, n]) => n >= least).map(([ch]) => ch));
  shared = { all: pick(count.all), heavy: pick(count.heavy) };
}
```

几个要点：

- 源字体是思源黑体的**可变字重**版本，裁剪时用 `variationAxes: { wght: 400 }` 把字重固定下来，
  得到的静态字体比保留可变轴的小将近一半；
- 同一个字被两个 `@font-face` 覆盖时，浏览器用后声明的那个。所以共用文件声明整个汉字范围，
  每页自己的文件放在后面，只列出自己的字；
- 半粗字重只包含标题和加粗文字里的字，它的 `unicode-range` 精确列出每一个字。
  别的字如果被要求加粗，浏览器会回落到常规字重再自己加粗，不会退回微软雅黑；
- 苹果设备上 `html.apple` 会把这个字体从字体栈里拿掉，继续用苹方，一个字节都不下载。

旧版实测下来，第一次打开主页要下载约 75 KB，之后再打开别的页面，多数只要再下载几 KB 到 30 KB，特别长的文章会多一些。
连续看 6 个页面一共约 200 KB；原来每页各裁一份时约 340 KB。

后来我换了个思路。假如每加一个「杖」字，都要重新统计全站哪些字达到了 30%，就算页面能复用，字体这一步也会随着文章数变慢。

第一版 Rust 构建器在打包时按每组约 512 个字把可变字体切成 WOFF2，优先把 GB 2312 中的常用字排在前面。CSS 的 `unicode-range` 告诉浏览器去哪个文件找「杖」。换一篇文章，已经下过的那组字还能接着用。代价是只为一个生僻字，也可能要多下一整组。上面那组流量数字只适用于旧切法。

后来我在浏览器里数了一遍请求。读完这一篇，固定分组竟要下载将近 1.4 MiB 的中文字体。现在打包镜像时只预先生成 400 和 600 两份静态字重的 TTF，留给构建器使用。发布时 Rust 分开统计两种字重，至少两篇文章用到、同时覆盖至少 30% 文章的字进入共用文件。每页再补自己缺的字。

实际裁剪用 `fontcull-klippa`，再用 `woofwoof` 压成 WOFF2。相同的字体和字集可以复用已有文件，条件允许时直接建硬链接。这样改一个标点，也不必把没变化的字重新压缩一遍。

## 首屏：一个着色器画出整个场景

首页那颗星球、地平线的光、日月和星星，没有一张图片，全部是一个 WebGL 片元着色器逐像素算出来的。
好处是任何屏幕上都清晰，而且页面不需要下载图片。

核心思路是**有向距离**：算出每个像素到星球边缘（一个巨大的圆）的距离 `d`，在星球里面是负数，外面是正数。
地平线那条极细的亮边，就是 `d` 接近 0 的地方：

```glsl nolines
vec2 rel = p - uPlanet.xy;
float dist = length(rel);
float d = dist - uPlanet.z;                 // 到地平线的有向距离，星球内部 < 0
float body = 1. - smoothstep(-aa, aa, d);   // 星球本身，边缘抗锯齿
float line = exp(-d*d / (.36 + aa*aa*.3));  // 那条极细的亮边
float near = exp(-along / (uPlanet.z*.16)); // 离日月正下方越近越亮
```

星星是“格子 + 哈希”：把画面切成小格，每格用哈希值决定有没有星星、亮度多少、偏暖还是偏冷。
三种格子大小叠在一起，就有了大小不一、疏密自然的星空：

```glsl
float hash(vec2 p){p=fract(p*vec2(443.897,441.423));p+=dot(p,p.yx+19.19);return fract((p.x+p.y)*p.x);}
vec3 stars(vec2 p,float cs,float prob,float seed,float r,float b0,float b1,float halo){
  vec2 cell=floor(p/cs);
  if(hash(cell+seed)>prob)return vec3(0.);
  vec2 sp=(cell+.15+.7*vec2(hash(cell+seed+1.7),hash(cell+seed+5.3)))*cs;
  vec2 v=p-sp;float d2=dot(v,v);
  float b=mix(b0,b1,pow(hash(cell+seed+9.1),3.));
  float t=hash(cell+seed+13.7);
  vec3 tint=t<.22?vec3(1.,.86,.74):(t>.8?vec3(.78,.86,1.):vec3(.94,.96,1.));
  return tint*b*(exp(-d2/(r*r))+halo*exp(-d2/(r*r*14.)));
}
```

最后一行是个小技巧：在颜色上加一点点随机噪声（抖动），大面积的渐变就不会出现一圈圈的色带。

```glsl nolines
col += (hash(gl_FragCoord.xy) - .5) / 255.;
```

日月的高度由访客当地的时间决定：白天是太阳，晚上是月亮。每隔一阵还会有一颗流星划过，
只在夜里、只在首屏停留时出现。不支持 WebGL 的浏览器，会用普通的 2D 画布画一个简化版。

## 明暗切换：像素波纹

右上角的按钮切换明暗时，新主题从按钮的位置像素块一样扩散开。实现用的是浏览器的 View Transitions：
浏览器先给旧画面拍一张快照，换成新主题后再拍一张，然后由我决定新画面怎么“露出来”。

露出的形状是一个 `clip-path`：屏幕切成 20 像素的方块，每个方块有一个固定的随机阈值，
波纹的半径超过“距离 + 阈值”时它就翻过来。因为阈值固定，每个方块只会翻一次，不会闪烁：

```js title="src/scripts/theme.js"
function clipPath(g, o, R, W, H, full) {
  if (full) return 'path("M0 0H' + Math.ceil(W) + 'V' + Math.ceil(H) + 'H0Z")';
  var out = '';
  for (var j = 0; j < g.rows; j++) {
    var cy = j * CS + CS / 2, run = -1;
    for (var i = 0; i <= g.cols; i++) {
      var on = false;
      if (i < g.cols) {
        var cx = i * CS + CS / 2, dx = cx - o.x, dy = cy - o.y;
        on = Math.sqrt(dx * dx + dy * dy) < R - BAND + g.noise[j * g.cols + i] * BAND;
      }
      // 同一行里连着翻过来的方块合并成一个长方形，路径短很多
      if (on && run < 0) run = i;
      else if (!on && run >= 0) {
        out += 'M' + run * CS + ' ' + j * CS + 'h' + (i - run) * CS + 'v' + CS + 'h' + (run - i) * CS + 'z';
        run = -1;
      }
    }
  }
  return 'path("' + (out || 'M0 0z') + '")';
}
```

> [!WARNING]
> 这里踩过一个坑：两帧之间如果让浏览器自动插值，两个恰好都有 N 个长方形的路径会被“变形”过去，
> 屏幕上出现奇怪的长条。解决办法是每一帧都用 `easing: 'step-end'`，不插值，一帧一帧地换。

主题默认跟着访客当地的时间走：白天浅色，晚上深色。手动切换后记住 6 小时，之后恢复自动。
为了不在加载时闪一下错误的颜色，判断主题的那几行脚本直接写在 `<head>` 里，在页面画出来之前执行。

## 液态玻璃：边缘的折射

顶部的胶囊、视频控制条都是一层“液态玻璃”：背景模糊、提亮，再盖一层半透明的色调，
左上和右下各一道边缘光。真正让它像玻璃的，是边缘那一圈的折射：靠近边缘的地方，背后的内容会被弯过来。

做法是按元素自己的尺寸和圆角画一张**位移贴图**，红色通道控制左右偏移，绿色通道控制上下偏移，128 表示不动。
每个像素先算出到圆角矩形边缘的距离，只有边缘一圈才偏移，越靠边越多，中间保持平整，文字不受影响：

```js title="src/scripts/glass.js"
var qx = Math.abs(px) - (hw - r), qy = Math.abs(py) - (hh - r);
var ox = Math.max(qx, 0), oy = Math.max(qy, 0);
var dist = Math.min(Math.max(qx, qy), 0) + Math.sqrt(ox * ox + oy * oy) - r; // 到边缘的距离，内部为负
var depth = -dist, m = depth >= 0 && depth < band ? Math.pow(1 - depth / band, 2) : 0;
// … 算出最近那条边的法线 nx、ny
d[i] = Math.round(128 - nx * m * 127);     // 红：左右
d[i + 1] = Math.round(128 - ny * m * 127); // 绿：上下
```

这张图交给 SVG 的 `feDisplacementMap`，再用 `backdrop-filter: url(#…)` 作用到元素背后的内容上。

> [!NOTE]
> 目前只有 Chrome、Edge 这类 Chromium 浏览器支持把 SVG 滤镜用在元素背后。Safari 和 Firefox 保持普通的磨砂玻璃，
> 系统开了“减少透明度”时，玻璃直接变成实色。

玻璃只在有颜色的背景上才好看，放在白纸上几乎看不出来。所以网站有两种材质：浮在画面上的用玻璃，
放在页面底色上的内容卡片用另一套：顶部一道内发光、1 像素描边、由近到远的多重投影。

## 很长的文章：看不见的部分先不排版

这篇文章有三十多个代码块。一屏之外的代码块和图片用 `content-visibility: auto` 跳过排版和绘制，滚到附近才处理。

跳过的前提是知道它有多高，否则滚动条会乱跳，目录也会跳错位置。代码块的行数在构建时就知道，高度可以直接算出来；
图片的高度同样由比例算出：

```css title="src/styles/blog.css"
.prose .codeblock {
  content-visibility: auto;
  contain-intrinsic-size: auto calc(80px + var(--rows, 8) * 22.4px);
}
```

早期做浏览器测试时，我把页面里的代码块复制到 312 个（约 1.9 万个节点）测了一下，排版和绘制从 150 ms 左右降到 5 ms 左右。

旧版图片加载时先显示一张 16 像素宽的小图，模糊后铺满整个框，每张只占一百多字节，直接写在页面里；
原图下载好后再淡入。文章开头的第一张图不等滚动，优先下载。

代码块的标题栏在滚动时固定在顶部。遇到特别长的行，标题栏上会多一个“换行”按钮，选择会被记住；
这个按钮只在最长的一行放不下时才出现，判断用的是构建时记下的列数，不需要先把代码块排版一遍。

## 弧形目录和正文怎么一起滚

可以在这一节中间试一下。把右边的目录往下拖一点，还没换章就松手。正文会回到你刚才读的这一行。
如果每次都回到本节标题，长章节里一次误触就会丢掉好几屏的阅读进度。

刚开始试轮盘的时候，右边转得很顺，左边却一跳一跳的。原因是目录知道自己转了多少，正文只知道当前选中了第几章。
从第 3 节转到第 4 节，目录经过了 3.1、3.2、3.3，正文却一直停在原地，直到选中下一节才突然跳过去。

现在轮盘把带小数的位置传给正文。假设相邻两站分别在 1,000 和 2,600 像素处，转到 3.25 时，页面就该停在 1,400 像素处。

```js title="src/scripts/toc.js"
var lo = Math.floor(index), hi = Math.ceil(index);
var start = stopY(lo, y, limit);
var next = lo === hi ? start : start + (stopY(hi, y, limit) - start) * (index - lo);
```

这里的 `stopY` 有个例外。拖动开始的那一站用当时的阅读位置，其他站才用标题的位置。
每帧只量相邻两站，图片加载或者代码块换行改变了高度，正文也能跟上。

轮盘本身用临界阻尼来追赶手指。快速连滚几下，`orbit-wheel.js` 只更新目标位置，下一帧就朝新目标走。
点标题时则用另一条规则，距离越远，动画时间越长，最多 620 毫秒。系统开启「减少动态效果」后会直接定位。

手机上还有个小问题。读到第一节以后，按钮上有了章节序号，原先的「目录」两个字却不见了。知道这是个轮盘的人还能接着用，第一次从搜索结果跳到文章中间的人，看到的就只是一串数字。现在把入口文字和进度分开，滚动时更新当前序号，屏幕阅读器也能读到当前第几节、总共几节。

## 从思源到博客草稿

### 一条双链要经过两次转换

比如我在一篇游记里写「路线见徒步计划」。先把《周末徒步计划》导入博客，给它取一个短网址 `weekend-hike`。
保存时，后台会在文章的附加信息里记下思源文档 ID，字段名叫 `siyuanId`。下次再读游记时，就有了这条对应关系。

```text
思源导出的引用    ((20260101120000-abcdef1 "徒步计划"))
博客里的 Markdown  [[weekend-hike|徒步计划]]
读者点开后的地址   /blog/weekend-hike/
```

第一次转换在编辑器里完成。点「更多 → 从思源读取」，贴入文档链接和 API 令牌。
浏览器向这台电脑上的思源 `127.0.0.1:6806` 读取文档，再用博客的文章列表查 ID。令牌只发给本机思源。
「徒步计划」只是我想让读者看到的几个字，跟文章标题并不完全一样。即便改了标题，只要文档关联还在，链接就能认出来。
如果目标文章已经发布，后台刚改了网址还没发布，转换时优先用读者能打开的旧网址。

第二次转换在构建时完成。脚本读完所有文章，才知道 `weekend-hike` 指向谁。
这时它既能生成游记里的链接，也能把游记记到《周末徒步计划》文末的「提到这篇的文章」里。
目标还是草稿时，导入窗口会提醒我。等两篇都发布了，读者就能来回走。

> [!IMPORTANT]
> 引用有时指向笔记里的某个段落。只有段落 ID，或者同一个文档 ID 关联了两篇文章时，后台不会靠显示文字猜目标。
> 可以在「站内链接」里查看原因。没有标题的块引用会保留原标记，需要我主动选择，浏览器才会去读取引用文字。

### 再次导入会覆盖哪几行

回到开头那个例子。博客里单独改过的段落，如果思源里没有，直接替换就会丢掉。
所以「从思源读取」会拿**博客当前保存的草稿**和**转换后的新正文**做对比。哪怕思源里一个字都没动，博客这边的修改也能看见。

```diff
- 全程约 6 公里，用时两小时。雨后石阶很滑，记得带登山杖。
+ 全程约 8 公里，用时三小时。
```

距离和用时改对了，但带登山杖的提醒也跟着没了。这时我会先返回，把提醒补回思源，再读一次。
点「替换正文并保存」会整篇替换草稿，保留博客标题、网址和标签。读者要等我手动发布才会看到新版本。

长文里大多数行往往都没动。`siyuan-diff.js` 先从两头跳过相同的行。中间剩得多，就找出两边各出现一次、顺序也一致的行，
拿它们把长文分段，再在段内用最长公共子序列对齐重复的行。整个比较过程给动态规划表留了一百万个单元格的预算。
预算不够时，那一段会整块显示为替换，仍然能看到新旧两份文字。窗口首批只画 120 行，往后可以点「继续查看」。

图片还得多走一步。思源里写的是 `assets/山路.jpg`，博客里存的是上传后的 `/media/…`。
如果看见地址变了就算正文改动，每次导入都会有一堆图片需要核对。
所以重新导入带本地图片的文章时，先点「上传图片并重新对比」，用最终地址再算一遍差异。此时即便关掉窗口，旧正文也还在。

### 边写边看，长文按需开启

后台有即时渲染、源码、分栏和预览几种视图。它们共用同一份 Markdown。
在即时渲染里勾选任务，CodeMirror 实际改动的只有方括号里的一个字符，切回源码就能看见。

```js title="src/scripts/live-editor.mjs"
const from = view.posAtDOM(box) + 1;
view.dispatch({ changes: { from, to: from + 1, insert: box.checked ? 'x' : ' ' } });
```

编辑器只给可见范围添加样式。打开的草稿达到 20,000 个字符、800 行或 40 处图片标记，满足任一条件就先用源码模式。
想边写边看时再手动切换，这时浏览器才需要加载即时编辑模块。

### 搬一批文章和图片

笔记里写着 `![山顶](assets/summit.jpg)`，单独把 Markdown 复制到后台，读者当然看不到我电脑里的照片。思源导出时把附件一起打成 ZIP，后台就能按压缩包内的相对位置找到图，放进媒体目录，再改写正文里的地址。

导入也要排队。一个 ZIP 请求最多 300 MiB、5000 个条目，解开后合计不超过 1 GiB。小硬盘上尤其要看最后这个数，导入时原压缩包、临时文件和处理完的图片可能同时存在。

### Grok 发来的 AI 周报为什么露出了源码

有一次收到一整篇带着 Markdown 代码围栏的周报。解析器很听话，把标题、粗体和链接全都当成了代码。把所有反引号删掉也不行，周报里可能真的引用了一段程序。

现在预览和构建只剥掉包住整篇的 `markdown` 或 `md` 围栏，处理邮件转义的引用行和能识别的 Grok 数字引用标签，草稿保留原文。只有一个编号时，程序没法猜出来源网址，发布前还得自己核对。

稿件可以从 Gmail 导入，也可以让机器人用独立的 Bearer 令牌直推，两条通道默认关闭。给不同来源分配单独的凭据，方便撤销。重复送达的稿件可以识别，收稿只进草稿箱，后台的管理密码不用交给机器人。

同一期里有几篇文章怎么办？在文件头写上 `series: AI 周报`，栏目先按发布日期倒序，再从周一到周日分组，一页最多 12 周。只想看技术笔记的人可以跳过它们，在归档、搜索和 RSS 里仍然找得到。

## 后端的两个 Java 服务

最早，后台负责改稿和发布，评论服务负责收取和展示评论。它们是同一个 Java 程序的两种运行方式，
都用 JDK 自带的 `com.sun.net.httpserver.HttpServer`。

两个进程只监听本机地址，外面的请求由 Nginx 或 Caddy 转发。

```java title="server/src/blog/server/Main.java"
if (!InetAddress.getByName(host).isLoopbackAddress()) {
  System.err.println("listen.host 是 " + host + "：服务只能监听本机地址（127.0.0.1），由 Nginx / Caddy 转发。");
  System.exit(1);
}
return HttpServer.create(new InetSocketAddress(host, port), 128);
```

### 怎样分四步换成 Rust

我先让 Rust 读写原来的 PostgreSQL。第一步换评论，拿同一组留言检查审核、回复和反垃圾。第二步换后台，拿原来的密码和动态验证码登录，再试两个窗口同时改稿、恢复旧稿、定时发布和收周报。第三步才换构建器，逐页核对链接、标题锚点和搜索结果。最后把三种入口打进同一套镜像，演练重启、切换和恢复。

现在两个 HTTP 进程都用 tiny_http，分别读各自的配置。分开跑的好处很实际。访客提交一条留言，评论进程不需要碰部署脚本，也不需要知道管理密码。编辑器仍然调用原来的接口。连续保存按 10 分钟的窗口合并历史，导入和发布另存版本，恢复回收站里的文章还要先看旧网址有没有被占用。

### 为什么留两种数据库

如果只是为了让这篇长文打开得更快，换数据库帮不上什么忙。读者点开文章，Web 服务器就把静态文件发出去。
真正需要数据库的时刻，是我按下保存、定时发布任务取出稿件，或者有人在文章下面留了言。

我的机器只有 22 GB 硬盘，平时主要是一个人写稿。Rust 通过 rusqlite 打开本地 SQLite 文件，启用外键和 WAL。读者查评论时我可以同时保存草稿，两次写入碰到一起仍然得排队。写锁等待设为 5 秒，长事务仍可能让请求失败。生产配置用 `db.requireExisting` 配合库标识和版本检查，防止挂载路径写错了，启动后才发现面前是个空博客。

SQLite 还有个常被忽略的细节。后台和评论进程都得能在同一个目录里创建、读写 `-wal` 和 `-shm` 文件。两个用户可以保留各自的身份，用共享组访问私有数据库目录。只给主文件写权限不够，把整个目录放进 Nginx 的公开路径就更危险了。

代价是能写这个文件的进程也能接触库里其他表。需要让数据库本身限制评论账号的权限、让多台机器同时写，或经常有并发写入，我就会保留 PostgreSQL。它也能继续用原来的本机 SCRAM 认证和分角色授权。

下面保留的是 Java 时代的实现。SQLite 用 Xerial JDBC 驱动，PostgreSQL 用自己写的客户端。现在的 Rust 版直接用对应的数据库驱动来做这些事。

后台保存文章的代码只调用 `Db.Conn.query`。比如一条语句里好几处都用到同一篇文章的 ID，PostgreSQL 可以重复写 `$1`。
SQLite 也有带编号的占位符，写作 `?1`。保留编号，就能复用参数，哪怕语句里先出现 `$2`，后出现 `$1`。

```java title="server/src/blog/server/Sqlite.java"
try (PreparedStatement stmt = conn.prepareStatement(sql.replaceAll("\\$(\\d+)", "?$1"))) {
  for (int i = 0; i < params.length; i++) stmt.setObject(i + 1, params[i]);
  // …
}
```

两套实现共用存储测试，覆盖保存草稿、版本冲突、事务回滚和回收站。切换配置只会让程序连接另一个库，已有数据需要单独迁移。

### 自己实现的 PostgreSQL 客户端

不用 JDBC 驱动，意味着要自己和数据库“说话”。PostgreSQL 的通信协议其实很规整：每条消息是一个字节的类型、
四个字节的长度，然后是内容。一次带参数的查询，就是连着发出 Parse、Bind、Describe、Execute、Sync 五条消息：

```java title="server/src/blog/server/Pg.java"
Rows query(String sql, Object... params) {
  ByteArrayOutputStream all = new ByteArrayOutputStream();
  /* Parse：SQL 文本，参数用 $1、$2 占位，类型交给服务器推断 */
  ByteArrayOutputStream p = new ByteArrayOutputStream();
  DataOutputStream pd = new DataOutputStream(p);
  cstr(pd, "");
  cstr(pd, sql);
  pd.writeShort(0);
  frame(all, 'P', p.toByteArray());
  /* Bind：参数的值单独发送，和 SQL 文本完全分开 */
  ByteArrayOutputStream bnd = new ByteArrayOutputStream();
  DataOutputStream bd = new DataOutputStream(bnd);
  cstr(bd, "");
  cstr(bd, "");
  bd.writeShort(0);
  bd.writeShort(params.length);
  for (Object v : params) {
    if (v == null) {
      bd.writeInt(-1); // SQL NULL
    } else {
      byte[] bytes = (v instanceof Boolean bo ? (bo ? "t" : "f") : v.toString()).getBytes(StandardCharsets.UTF_8);
      bd.writeInt(bytes.length);
      bd.write(bytes);
    }
  }
  bd.writeShort(0);
  frame(all, 'B', bnd.toByteArray());
  frame(all, 'D', new byte[] {'P', 0});
  frame(all, 'E', new byte[] {0, 0, 0, 0, 0});
  frame(all, 'S', new byte[0]);
  out.write(all.toByteArray()); // 五条消息一次发出去，只有一个来回
  out.flush();
  // … 读回 RowDescription、DataRow、CommandComplete，直到 ReadyForQuery
}
```

这里把参数值和 SQL 文本分开发送。评论里即使有引号，也只会作为参数的内容交给数据库。
连接 PostgreSQL 时用 SCRAM-SHA-256 认证，客户端会校验服务器签名。连接池和事务管理放在 `Db.java` 里，由两种数据库共用。

### 评论：先审核再显示

评论接口只做两件事：读已经通过的评论、提交一条新评论。提交时有几道关卡：

```java title="server/src/blog/server/Comments.java"
/* 机器人：填了隐藏的诱饵输入框，或者页面打开不到三秒就提交。照常回答“已提交”，但什么都不存 */
if (!text(in, "website2").isEmpty() || number(in, "t") < 3000) {
  Log.info("dropped a bot submission");
  Http.send(x, 202, Map.of("status", "pending"), "no-store");
  return;
}
if (!limiter.allow("post10:" + ipHash, cfg.perIp10Min, 10 * MINUTE) || !limiter.allow("postday:" + ipHash, cfg.perIpDay, 24 * 60 * MINUTE)) {
  throw new Http.Fail(429, "rate", "评论太频繁了，请稍后再试");
}
// … 昵称、邮箱、网址、内容逐项检查；链接超过 3 个的不收；同样的内容一天内不能重复提交
```

给机器人“假装成功”是故意的：如果直接报错，它就知道换个方式再试。

评论表里存的是 IP 的带密钥摘要，用来限流和识别刷屏。后面提到的假后台访问日志单独记录来源地址。

```java title="server/src/blog/server/Guard.java"
static String ipHash(String salt, String ip) {
  byte[] d = hmac(salt.getBytes(StandardCharsets.UTF_8), String.valueOf(ip).getBytes(StandardCharsets.UTF_8));
  return HexFormat.of().formatHex(d, 0, 12);
}
```

### 数据库权限：按角色拆开

使用 PostgreSQL 时，两个服务用不同的数据库账号，各自只拿到需要的那几列权限。评论服务是所有访客都能访问的那个，
所以它的权限最小：

```sql title="server/schema.sql"
-- 评论服务：读评论（不含邮箱和浏览器信息）、加新评论、记假后台的访问。别的都不行
GRANT SELECT (id, post, parent_id, author_name, website, content, status, is_owner, ip_hash, created_at) ON blog.comment TO blog_web;
GRANT INSERT (post, parent_id, author_name, email, website, content, ip_hash, user_agent) ON blog.comment TO blog_web;
GRANT INSERT (ip, kind, method, path, user_agent, username) ON blog.trap_hit TO blog_web;

-- 每条语句最多 5 秒，事务不许挂着不提交：服务出了问题也拖不垮数据库
ALTER ROLE blog_web SET statement_timeout = '5s';
ALTER ROLE blog_web SET idle_in_transaction_session_timeout = '10s';
```

按这套授权，评论服务的数据库账号读不到草稿和访客邮箱，也没有修改或删除评论的权限。用 SQLite 时，两个服务都有整个文件的读写权限，做不到这样的列级隔离。

## 后台的登录与安全

后台在一串随机生成的秘密地址下面，登录要两样东西：管理密码，和手机验证器上的 6 位数。

密码在配置文件里只存摘要，用 PBKDF2-HMAC-SHA256 迭代 31 万次。比较的时候用常量时间，
不会因为“前几位对了所以慢一点”泄露信息：

```java title="server/src/blog/server/Guard.java"
static boolean verifyPassword(String stored, String password) {
  String[] p = stored.split("\\$");                 // pbkdf2-sha256$轮数$盐$摘要
  if (p.length != 4 || !p[0].equals("pbkdf2-sha256")) return false;
  int rounds = Integer.parseInt(p[1]);
  byte[] salt = Base64.getDecoder().decode(p[2]);
  byte[] want = Base64.getDecoder().decode(p[3]);
  byte[] got = pbkdf2(password.getBytes(StandardCharsets.UTF_8), salt, rounds);
  return MessageDigest.isEqual(want, got);          // 常量时间比较
}
```

手机验证码是标准的 TOTP（RFC 6238），算法短得出乎意料：用共享密钥对“当前是第几个 30 秒”做 HMAC，
再从结果里截出 6 位数字：

```java title="server/src/blog/server/Totp.java"
static String code(byte[] key, long step) {
  Mac mac = Mac.getInstance("HmacSHA1");
  mac.init(new SecretKeySpec(key, "HmacSHA1"));
  byte[] h = mac.doFinal(ByteBuffer.allocate(8).putLong(step).array());
  int o = h[h.length - 1] & 0xf;   // 最后一个字节的低 4 位决定从哪里截
  int n = ((h[o] & 0x7f) << 24) | ((h[o + 1] & 0xff) << 16) | ((h[o + 2] & 0xff) << 8) | (h[o + 3] & 0xff);
  return String.format("%06d", n % 1_000_000);
}
```

校验时前后各放宽一个周期，容忍手机时间差 30 秒；每个验证码只能用一次。

### 假后台

`/admin/`、`/wp-login.php` 这类地址每天都有扫描器来试。它们会看到一个和网站风格一致的登录页，
填什么都会在一两秒后提示“系统错误，请稍后再试”，谁也进不去。来访会被记下来（时间、地址、填的用户名），
**密码从来不读**。停顿的那一两秒是故意的，看起来像真的系统在处理：

```java title="server/src/blog/server/Trap.java"
/* the password field is never read */
record(ip, "login", method, path, agent, user);
Log.warn("trap login from %s path=%s", ip, path.replaceAll("\\s", "_"));
if (waiting.tryAcquire()) {   // 同时最多让 8 个请求等待，多了直接回答，拖不垮自己
  try {
    Thread.sleep(1200 + ThreadLocalRandom.current().nextInt(1600));
  } catch (InterruptedException e) {
    Thread.currentThread().interrupt();
  } finally {
    waiting.release();
  }
}
```

### systemd 沙箱

两个服务都以专用的系统账号运行，再套一层 systemd 的沙箱。评论服务的配置是这样的：

```ini title="server/blog-comments.service"
User=blog-comments
MemoryMax=300M
NoNewPrivileges=yes
CapabilityBoundingSet=
# 整个文件系统只读；看不到 /home，也就看不到 SSH 密钥
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
PrivateDevices=yes
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX
SystemCallFilter=@system-service
```

### 装进容器以后

沿用宿主机 Nginx 时，Linux 上用宿主机网络，服务只听回环地址。这样原来的 PostgreSQL 也可以继续只接受来自本机的连接。两个容器按各自的 UID 和 GID 运行，根文件系统只读，去掉 Linux capabilities，配置只读挂载，只有各自需要的数据目录和临时目录可写。

后台连构建一起限到 1 GiB，评论服务限到 300 MiB。这是两道上限，平时实际用了多少还要测。演练环境退出后保持停止，生产环境用 `unless-stopped`，Docker 随系统启动时可以把服务带起来。

## 代码和文章怎么分别发布

### 连发三篇，能不能只构建一次

我把三篇游记分开写完，接连点了三次发布。以前只能看见「正在排队」，不知道前面还有多少事。现在每次操作都有任务号，底部提示带进度条，队列按执行顺序显示，任务多了可以滚动看。进度条告诉我走到了哪个步骤，图片转码要花多久还得看原图。

旧 Java 后台给相邻请求留了 300 毫秒。Rust 工作线程会等 250 毫秒收集任务，连续发布不同文章最多 64 篇合成一批。碰到另一种操作，或第二次发布同一篇，就停在这里。比如按顺序点了甲、乙、甲，头两次可以共用一次构建，第三次必须留到下一批。合并减少构建次数，增量复用减少每次要做的工作。

任务队列通过临时文件和重命名写入 `.native-queue.json`。重启后还在排队的可以接着跑，执行到一半的标成中断。万一刚好在切换成功后断电，盲目重试可能重复发布，先对照线上页面和数据库里的发布版本更稳妥。

### 三种更新方式

1. **改文章**。保存进数据库，点发布才导出要公开的版本。另一篇文章刚写了一半，就沿用它上次发布的内容。全程不用访问 GitHub。
2. **改程序**。GitHub Actions 在 AMD64 和 ARM64 上分别编译和测试，拿隔离的 SQLite 和 PostgreSQL 15 实际请求接口。分支和 PR 跑检查，进入主分支并通过后才向 GitHub Container Registry 发布镜像。服务器只拉适合自己架构的那份。
3. **只用静态文件**。仓库里的 Markdown 就是原稿，本地或 CI 构建完上传生成目录即可。旧的源码部署还可以走下面的 Git 钩子。

`main` 跟随全 Rust 镜像，`native-<提交号>` 对应具体版本，正式切换我会记下镜像摘要。旧 Java 版另有 `java` 和 `sha-<提交号>`，切换前还留了 `java-rollback`。小硬盘省掉了编译工具链和编译缓存，仍要给新旧镜像同时存在留出空间。

这也解释了为什么改了 GitHub 里的这篇示例文章，线上同名文章却没有变化。使用后台管理的站点从数据库导出正文，想更新它，得在后台打开原文，核对修改，再发布一次。

### 从源码部署时的 Git 钩子

部署钩子只在依赖清单变化或缺少依赖时重新安装。下面摘出其中的主要步骤。

```bash title="deploy/post-receive"
say "检出 ${new:0:7}"
git --work-tree="$SRC" read-tree --reset -u "$new"
git --work-tree="$SRC" clean -fdq -e node_modules -e .cache -e .deploy-commit

# package.json 变了才重新装依赖
deps_hash="$({ cat package.json; cat package-lock.json 2>/dev/null || true; } | sha256sum | cut -c1-16)"
if [ ! -d node_modules ] || [ "$(cat node_modules/.deploy-hash 2>/dev/null)" != "$deps_hash" ]; then
  say "安装依赖"
  if [ -f package-lock.json ]; then npm ci --no-audit --no-fund; else npm install --no-audit --no-fund; fi
  echo "$deps_hash" > node_modules/.deploy-hash
fi

say "构建"
if ! bash "$SRC/deploy/build-site.sh" "代码 ${new:0:7}：$(git log -1 --format=%s "$new")"; then
  echo "修好后再推送一次就行。" >&2
  exit 1
fi

# … 检查 server/ 是否变化、部署目录权限和编译环境，再更新服务
```

### 页面什么时候切换

每次构建到一个新目录，成功了才用 `rename` 一步换掉 `live` 这个符号链接。切换前 Nginx 找到旧目录，切换后新请求找到新目录。下面是旧脚本里的做法，原生后台也沿用了这个思路。

```bash title="deploy/build-site.sh"
if ! SITE_PREVIOUS="$BASE/live" SITE_PUBLISH=1 CONTENT_DIR="$content" MEDIA_DIR="$BASE/media" OUT_DIR="$BUILDS/$stamp" node scripts/build-site.mjs; then
  rm -rf "${BUILDS:?}/$stamp"
  echo "构建失败，网站还是之前的样子。" >&2
  exit 1
fi
ln -sfn "$BUILDS/$stamp" "$BASE/.live.new"
mv -T "$BASE/.live.new" "$BASE/live"
```

Rust 默认保留最近 5 个原生构建版本，后台的「发布」页里点一下就能切回去。

比如文章改了网址，旧网址要能把人带到新地址。构建时会生成跳转标记，配套的 Nginx 或 Caddy 规则把这个请求交给后台返回 301。新页面的 `canonical` 和站点地图也要指向新地址。切换完整目录可以让这些文件一起生效。

### 搜索引擎看到的是什么

假如有人从两年前的收藏夹点进来，先收到 301，再打开新文章。页面标题、摘要、规范地址、分享卡片和 `BlogPosting` 结构化数据都写进了 HTML。站点地图的 `lastmod` 用文章日期信息，重新部署程序不该让整站几千篇旧文看起来都在今天改过。

分页也要有自己的规范地址。把第二页的 canonical 全指回第一页，搜索引擎可能把后面的列表当成重复内容。站内还有归档、标签、系列和双链供人往下读。站外则有 `robots.txt`、`sitemap.xml` 和 RSS，订阅器还要靠稳定的 GUID 识别同一篇文章。

换引擎时我会用相同域名和相同稿件构建两次，比较 HTML 路径、标题、摘要、规范地址、结构化数据类型、旧章节锚点、站点地图日期和 RSS 条目。即使这些都对得上，正文里的表格、公式、代码和手机排版也要另外看。搜索引擎最终收不收录、排第几，光看生成文件没法下结论。

### Nginx

Nginx 负责 HTTPS、压缩和限流。构建时已经生成了压缩好的 `.gz`，Nginx 直接发送，不用每次请求都现压：

```nginx title="deploy/nginx.conf"
limit_req_zone  $binary_remote_addr zone=comments:10m    rate=60r/m;
limit_req_zone  $binary_remote_addr zone=admin_login:10m rate=6r/m;

gzip_static on;
add_header Strict-Transport-Security "max-age=31536000; includeSubDomains" always;
add_header X-Frame-Options DENY always;
```

## 性能

我最关心三个时间。点开文章要等多久，改完文章要等多久，换一台空机器把所有文章生出来又要等多久。它们走的路不同，得分开看。

### 读者打开一篇文章

我想知道写作功能越来越多，会不会拖慢读者打开首页。最直接的办法，是把首页引用的文件和后台引用的文件分开看。
早期示例站点的一次正式构建里，首页几个主要文件的 Brotli 压缩大小如下。这里只算文件本身，没把字体、图片、天气请求和 HTTP 头算进去。

| 文件 | 压缩后大小 |
| --- | --- |
| 首页 HTML | 约 4.5 KiB |
| 全站 CSS | 约 21 KiB |
| 共用脚本和首页脚本，含着色器 | 约 19 KiB |
| 城市与时区表 | 约 5 KiB |

换到文章页，浏览器会加载目录和代码块交互。图片查看器和视频控件单独放在 `site-media.js`。
`IntersectionObserver` 把观察范围向上下各扩了 900 像素，图片快要滚进屏幕时才开始加载这份脚本。
如果从目录直接跳到图片，第一次点击比脚本还快，页面会等查看器准备好再把这次点击交给它，读者不用再点一次。

评论脚本也等到接近文末才加载。分享菜单在鼠标移入、键盘聚焦或选中文字时提前准备。
至于 CodeMirror 和思源正文对比，打开一篇文章从头读到尾也用不到，浏览器自然不必为它们发请求。

### 读这篇长文，浏览器要下载多少字体

我用补入这组结果之前的同一份稿件生成三套页面，在 Linux 上用 Chromium 156 模拟 10 Mbps、40 毫秒延迟，轮流各跑三次。下表取中位数，下载量只算中文 WOFF2 响应体。

| 构建方式 | 冷缓存请求数 | 下载量 | 首个字体请求到最后一个结束 | 冷缓存字体就绪 | 热缓存字体就绪 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Node.js 按页裁剪 | 4 | 174.8 KiB | 2.609 秒 | 9.295 秒 | 4.887 秒 |
| Rust 固定分组 | 18 | 1420.8 KiB | 7.666 秒 | 13.052 秒 | 3.596 秒 |
| Rust 按页补字 | 4 | 179.2 KiB | 2.540 秒 | 5.765 秒 | 3.805 秒 |

改回按页补字，冷缓存的中文字体下载量少了 **87.4%**。再次打开，三版都没有重复传输字体，新版热缓存就绪时间还略长了一点。

这里的「就绪」从导航开始算到 `document.fonts.ready`，也受页面解析、布局和机器负载影响。新版冷缓存三次分别用了 12.547、5.636、5.765 秒。只看中位数容易漏掉第一次的波动。复测脚本放在 `test/font-bench.py`，下面的发布耗时另算。

同一份稿件里还有 33 个代码块。新版全部在构建时完成高亮，保留了 26 个文件名、4 行重点和 1 个折叠块，浏览器没有再请求高亮脚本。两版 Rust 输出的整页 HTML 从 328121 字节缩到 158335 字节，Brotli 压缩后从 56028 字节降到 49323 字节。

500 篇变成 5000 篇，Nginx 找到这篇文章后，发出去的仍然只是一页 HTML。最容易跟着全站变大的地方是搜索索引、归档和列表，所以要单独看分页和搜索。对读者来说，网速、离服务器多远、首张大图有多大、字体有没有缓存，都可能比换后台语言更明显。这几轮没有测公网首屏时间或并发吞吐量。

### 第一轮，为什么换了 Rust 改一个字反而更慢

我用固定随机种子生成了三组文章，每篇约一千个汉字、五个小标题，不带图片。Linux 容器的 CPU 配额相当于 4 核，Node.js 24.22.3，Rust 1.85.1，开 release 优化。每组先从空的文章缓存开始，再给同一篇文章末尾追加一段话。字体和资源可以用共享磁盘缓存。

先看[构建引擎测试记录](https://github.com/cloong-cn/site/blob/main/docs/engines.md)中开始复用页面后的这一轮。下面两张表里，**前面是秒，括号里是峰值常驻内存，单位 MiB**。每隔约 50 毫秒采样一次，把构建进程和子进程的 RSS 相加，共享内存可能重复计算。计时只覆盖构建命令。

| 篇数 | Node 全量 | Rust + JS 全量 | Node 改一篇 | Rust + JS 改一篇 |
| ---: | ---: | ---: | ---: | ---: |
| 500 | 14.35 (304.1) | 9.23 (248.4) | 8.80 (278.5) | 5.87 (295.6) |
| 1000 | 18.01 (440.5) | 17.40 (380.4) | 7.75 (410.0) | 5.10 (416.1) |
| 5000 | 54.13 (888.1) | 28.68 (882.3) | 23.06 (828.0) | 33.70 (888.8) |

最后一行让我回头看了一遍日志。明明两边都命中了 4999 篇缓存，为什么还要等半分钟？因为省下的是解析 Markdown 和重写页面的时间。剩下的全文遍历、链接分析、字形统计和缓存更新还在，Rust 和 JS 之间又多了一趟数据传输。

第二轮只在进程间传那一篇变动的 Markdown，复用 4999 篇正文和页面、5131 组预压缩文件。三次单篇构建的中位数，Rust 加 JS 是 **12.28 秒、471.7 MiB**，同轮 Node 是 **26.53 秒、831.4 MiB**。再往下省，就得想办法跳过全站分析了。

### 第三轮，能不能把单篇构建压到 5 秒

我让过渡版额外记下文章卡片、订阅内容、字形计数和文件摘要。只改了一篇正文，摘要、阅读时间、共享字体和链接关系都允许局部更新时，就单独生成这一页、它的字体和 RSS。改了日期、系列关系或涉及互链的内容，检查条件不满足，还是走常规流程。

这次固定 5000 篇，先全量建缓存，再轮换两边的先后顺序。每轮停表后对比 15,473 个文件，连 gzip 和 Brotli 也解压对照原文。

| 构建内容 | Node.js | Rust + JS |
| --- | ---: | ---: |
| 全量 | 60.70 (885.4) | 71.94 (611.9) |
| 第一次改正文 | 36.91 (853.8) | 5.07 (120.7) |
| 第二次 | 32.90 (833.2) | 2.41 (115.5) |
| 第三次 | 36.13 (844.3) | 3.14 (119.0) |
| 增量中位数 | 36.13 (844.3) | 3.14 (119.0) |

这一轮 Rust 加 JS 第一次全量慢了 11 秒多，单篇耗时中位数却少了约 91%，峰值 RSS 中位数少了约 86%。不算共享字体和图片，私有构建缓存从 109.3 MiB 降到 30.1 MiB。三次有两次进了 5 秒。几轮之间机器负载有波动，所以我只拿同一轮的两列算比例。

### 全 Rust，从点发布到页面切换

换完后台以后，我把秒表往前挪了一步。先把草稿保存好，从 HTTP 提交发布请求开始，等后台任务显示成功才停。排队、查库、导出、渲染、预压缩、切换目录都在里面。每 100 毫秒查一次任务状态，每 20 毫秒采样一次**后台进程**的 RSS。构建就在这个进程里，评论服务、Nginx、独立的 PostgreSQL 服务和系统文件缓存另算。

每行独立建库，全量一次，再改同一篇三次。时间单位是秒，最后一列是全量峰值和三次增量峰值的中位数，单位 MiB。耗时和内存分别取中位数。

| 数据库 | 篇数 | 全量 | 三次单篇发布 | 单篇中位数 | 内存全量 / 单篇 |
| --- | ---: | ---: | --- | ---: | ---: |
| SQLite | 500 | 10.03 | 1.57、0.69、0.65 | 0.69 | 93.8 / 56.0 |
| PostgreSQL 15 | 500 | 8.37 | 0.65、1.46、0.87 | 0.87 | 91.8 / 53.5 |
| SQLite | 1000 | 21.78 | 1.49、0.72、1.12 | 1.12 | 97.0 / 59.0 |
| PostgreSQL 15 | 1000 | 16.92 | 1.89、1.66、1.49 | 1.66 | 94.7 / 56.6 |
| SQLite | 5000 | 32.16 | 4.80、6.16、4.66 | 4.80 | 134.2 / 100.6 |
| PostgreSQL 15 | 5000 | 43.39 | 10.20、13.06、37.18 | 13.06 | 136.9 / 98.9 |

看到 4.80 秒，我又用新目录跑了一轮 5000 篇。

| 数据库 | 全量 | 三次单篇发布 | 单篇中位数 | 内存全量 / 单篇 |
| --- | ---: | --- | ---: | ---: |
| SQLite | 45.10 | 4.70、5.57、10.08 | 5.57 | 134.3 / 100.5 |
| PostgreSQL 15 | 48.88 | 17.17、22.86、11.77 | 17.17 | 134.4 / 97.4 |

每次都复用了 4999 页，SQLite 六次里有三次在 5 秒内完成，最慢一次用了 10.08 秒。要回答「能不能稳定在 5 秒内」，现在还做不到。测试机上还有其他任务，PostgreSQL 那次 37.18 秒尤其值得单独排查。这里测的是整条发布流程，没单独计时每条 SQL，也不能把差距全算到数据库头上。

同样，前面的 3.14 秒和这里的 4.80 秒不能直接相减。真想知道哪一步最值得优化，下一轮我会把导出、依赖检查、写盘和切换各自计时，再加上带照片的游记、改标题和多篇互链的情况。

### 小服务器该留多少内存和硬盘

旧的 Java 21 服务我也单独量过。用临时 SQLite，分别给后台的未登录接口和评论健康检查发 30 次请求，等两秒再读常驻内存。把初始堆调到 8 MiB、最大堆设为 192 MiB，选用 Serial GC，限制分层编译级别后，结果如下。

| Java 进程 | 调整前 | 调整后 |
| --- | ---: | ---: |
| 编辑后台 | 82.9 MiB | 56.2 MiB |
| 评论服务 | 64.0 MiB | 48.0 MiB |
| 两次测量相加 | 146.9 MiB | 104.2 MiB |

这是轻负载下的读数。JVM 堆以外还有线程栈、编译代码等开销。发布时旧后台还会启动构建子进程。上面 Rust 表里的 100.6 MiB 则是单个后台发布时的峰值中位数。要算整台机器省了多少内存，还得让两套服务在相同负载下同时统计后台、评论、构建和数据库。

再看磁盘。下面是装入测试文章后 SQLite 做完 checkpoint 的主文件大小，以及 PostgreSQL 用 `pg_database_size` 读到的库大小，后者包含库内系统表。都没算额外的 WAL、备份、媒体和软件安装包。

| 篇数 | SQLite | PostgreSQL 15 |
| ---: | ---: | ---: |
| 500 | 4.0 MiB | 10.3 MiB |
| 1000 | 7.9 MiB | 12.7 MiB |
| 5000 | 39.4 MiB | 32.0 MiB |

5000 篇时 SQLite 的文件还大了些。我喜欢它，主要因为单机少维护一个常驻服务。对一块 22 GB 的硬盘来说，几张原图就能抵掉这点差距。我更关心旧镜像攒了几份、媒体有没有重复存、备份和临时导出还有没有空间。硬链接共享的页面按目录分别统计再相加，也会把用量算大。

想自己复测，可以按[原生版测试说明](https://github.com/cloong-cn/site/blob/main/docs/native.md)准备 release 程序和前端资源，在隔离环境执行下面的 SQLite 用例。脚本会创建和修改测试文章，不要接到生产库。

```bash
for n in 500 1000 5000; do
  NATIVE_BENCH="$n" python3 test/native.py
done
```

## 搬家时，怎么知道文章真的都在

我原来的服务器已经有 Nginx 和 PostgreSQL。直接启动另一套带反向代理和空数据库的 Compose，既可能撞上 80、443 端口，又可能看到一个空站。我的做法是留着 Nginx，先用数据库和媒体的独立副本演练。

最容易漏掉的，恰好是开头说的那篇游记。假设第七版已经公开，第八版加了一句提醒，还没发。搬完家只数文章条数，哪怕把第八版误发出去了，数字也完全正确。

1. **留好原件**。`deploy/to_sqlite.py prepare` 从同一个 PostgreSQL 快照做备份和转换，另存配置、投稿来源、原始媒体和内容。还要记住旧镜像、Nginx 配置和 `live` 指向哪里。
2. **检查关系**。保留文章和历史版本的 ID、已发布版本、评论回复关系、回收站、定时任务、主页历史、图集和周报收据。时间统一到毫秒，逐表核对有序数据摘要，再做 SQLite 完整性和外键检查。
3. **试着读一遍**。断网构建已发布版本，核对文章和媒体。演练机上再登录后台，确认读者看到第七版、编辑器打开第八版，旧链接能跳转，原图能打开，评论还挂在原来的文章下。
4. **最后再搬一次**。试运行的后台也会处理到期任务。正式切换前要等队列清空，暂停后台、评论、机器人和定时写入，停用可能重启旧服务的 Git 钩子。用全新目录重新转换，把演练期间新增的内容带上，再启动生产容器、核对 Nginx 转发。旧库和原图先留着。

### 凌晨四点，备份能不能真的恢复

SQLite 开着 WAL，刚提交的那句提醒可能还在日志里。趁网站运行时只复制主文件，恢复出来就可能少了它。每天当地时间凌晨四点，systemd 定时器在 20 分钟内错开启动，错过了开机补跑。脚本通过 SQLite 在线备份接口取快照，随即还原到临时库，核对库标识、记录数、外键、发布版本和媒体摘要。

本机留最近 14 份数据库快照，再留最近 12 个月每月第一份。图片和配置按内容去重，恢复某一天要连清单和对应对象一起拿走。媒体和数据库的取样时间可能略有不同，后台临时下载的 ZIP 又用的是当前媒体。所以我还得定期在空目录里试着把整个站还原出来。

### 把另一份放到 Cloudflare R2

硬盘坏了，同一台机器上的两份文件会一起消失。我给备份脚本又加了一条可选路径。宿主机用 rclone 的 crypt 在上传前把内容和文件名加密，写进私有 R2 桶。访问凭据只给这个桶的权限，通过 systemd 交给备份任务。解密密码、盐和恢复配置要另找安全的地方保存。

每次先传数据库和需要的对象，读回来核对，再把快照清单放上去。清单也读回来验证成功，才更新最近成功标记。网络中断时保留本地快照，暂停这一轮清理。不要把本地删除同步到远端，一张两年前上传的照片，今天的文章可能还在引用。

这条路径用本地加密存储做过上传和恢复演练。真正接通自己的 R2，还要从另一台机器下载、解密并恢复一次，才能确认桶权限和手里留的密钥都管用。

### 更新失败，到底退回哪一层

下面这套更新和 R2 备份脚本还在本地验证阶段。已经完成 SQLite 迁移的站点，更新前先确认队列空闲、暂停编辑和机器人投稿，给新旧镜像和试构建各留出空间。

日常更新 Rust 镜像时，`deploy/to_sqlite.py update` 先记下正在运行的镜像，做备份，用新镜像隔离试构建。启用了异机备份，上传或回读失败也会挡住这次更新。准备好才重建两个服务，核对镜像、容器状态、后台鉴权、评论查库和首页文件。检查失败就用原镜像重建，再检查一次。即使自动退回成功，更新命令仍会报失败，方便发现问题。

| 出了什么事 | 我会怎么做 | 特别要保留的东西 |
| --- | --- | --- |
| 文章排版错了 | 后台切回上一个静态版本 | 数据库里刚写的草稿 |
| Rust 服务升级后才发现问题 | 用 `revert` 回到上一版镜像 | 更新后收到的新留言和图片 |
| 更新中断电了 | 排查后用 `recover` 读取切换记录 | 本地旧镜像和恢复记录 |
| 要退回原 PostgreSQL 站点 | 先停写、核对新增数据，再走迁移 `rollback` | 切换后写进 SQLite 的内容 |
| 库或硬盘损坏 | 在隔离目录恢复快照，核对后切换 | 清单、对象、密钥和剩余原件 |

换服务时，登录可能失效，后台和评论会短暂中断，Nginx 继续发原来的页面。如果这次改了前端或渲染规则，等服务稳定后还得重新发布全站。镜像回滚不会逆转数据库结构变化，也不会拿昨晚的备份盖掉今天的留言。

还有一个边界。换 `live` 链接是原子操作，数据库提交和文件系统切换却做不到一起原子完成。普通错误可以撤销事务、恢复旧指针，突然断电就得把 `live`、导出的正文和库里的已发布版本放到一起核对。

## 现在更简单了吗

对写文章的人，少了等构建、反复确认有没有点上发布的时间。对一台小服务器，最有用的是把编译搬到 GitHub，把读文章这件事留给 Nginx。真要维护这套程序，我多了一份工作。每次改缓存、改渲染或改备份，都得拿旧文章试一遍，尤其要试出错以后能不能回来。

## 写在最后

这篇文章从写到读，有两次机会让我反悔。导入前看一眼差异，可以留下那句关于登山杖的提醒。发布后万一发现页面有问题，还能先切回上一个构建版本，再慢慢修。前者保护草稿，后者保护读者正在看的页面。

这篇本身也是一次测试。长文章的目录、代码块的折叠和高亮、表格、提示框、图片，都在上面用到了。
如果哪里显示得不对，欢迎在下面留言告诉我。
