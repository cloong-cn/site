---
title: 这个博客是怎么做的：技术栈与实现细节
date: 2026-11-08
updated: 2026-12-20
tags: [架构, 前端, Java]
description: 从思源里的一条双链，到读者手里的一页 HTML。改一个错字要重建多少页面？用 5000 篇文章测一测，再看看 Rust、Node.js、Java 和 Docker 各自做了什么。
---

[上一篇](/blog/building-this-site/)讲了为什么要自己做这个网站。这篇我想从一件小事说起。

假设我在思源里改了一段话，顺手加了一个指向另一篇笔记的链接。几天前，我又在博客后台单独改过一个例子。
现在把笔记重新导进来，那个例子还在吗？读者点开链接，会去我的笔记，还是会去博客里的另一篇文章？

这两个问题都得在发布前解决。等你打开这篇文章，服务器只需要把已经生成好的 HTML 发给你。
下面从构建讲起。想先看写作流程，可以直接跳到 [[#从思源到博客草稿|从思源到博客草稿]]。
电脑上点右侧的「全部章节」可以展开大纲，手机上轻点「目录」展开，上下滑动按钮就能换章。

> [!NOTE]
> 文中的代码摘自网站源码，省略了部分上下文。示例里的思源文档 ID 是虚构的。

## 技术栈一览

如果习惯在本地写 Markdown，把文件放进 `content/blog/`，运行 `npm run build:static`，把 `dist/` 交给静态文件服务器就能读。
我还想在浏览器里改稿、查看历史版本和审核评论，所以又给网站配了两个可选的 Java 服务。

| 部分 | 用了什么 | 什么时候运行 |
| --- | --- | --- |
| 构建引擎 | Rust、Node.js 备用引擎 | 组织文章、路由和分页，写文件并压缩 |
| 渲染页面 | Node.js 20.9+、marked、highlight.js、KaTeX | 构建时解析 Markdown、代码和公式 |
| 图片与字体 | sharp（可选）、subset-font | 构建时生成不同尺寸的图片和字体子集 |
| 阅读页面 | HTML、CSS、原生 JavaScript、WebGL | 浏览器显示正文，加载当前页面需要的交互 |
| 即时编辑 | CodeMirror 6、Lezer、esbuild | 构建时独立打包，进入后台即时渲染模式才加载 |
| 后台与评论 | Java 21、JDK 自带的 `HttpServer` | 按需部署两个独立进程 |
| 数据库 | PostgreSQL 14+ 或 SQLite | 保存草稿、历史版本、站点设置和评论 |
| 文章上线 | Bash、Nginx 或 Caddy | 切换静态目录，向读者提供页面 |
| 程序更新 | Git 钩子或 GitHub Actions + Docker Compose | 在服务器从源码部署，或拉取预编译镜像 |

有个选择对性能影响很大。读者看到的代码高亮和公式已经写在 HTML 里，编辑器要用的解析器也单独打包。
所以哪怕后台正在编辑一篇几万字的文章，读者打开已发布的版本，既不用加载编辑器，也不用等数据库查出正文。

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
engine/                Rust 构建引擎和增量更新
scripts/               build-site.mjs 选择引擎，build.mjs 负责渲染和备用构建
.github/workflows/     生成并发布双架构镜像
compose.yaml           新站的容器、网络和数据卷
server/                Java 服务、两套数据库建表脚本和 systemd 配置
deploy/                Nginx / Caddy 配置、部署钩子、备份脚本
```

## 构建：从 Markdown 到静态页面

最早我把所有步骤都写在 `scripts/build.mjs` 里。现在先运行 `scripts/build-site.mjs`，由它选择构建引擎。把两个进程的工作合起来看，一次完整构建主要做七件事。

1. 读取内容目录里的 Markdown 文件，解析文件头，正式构建时跳过草稿。
2. 用 marked 把正文转成 HTML，给标题加锚点，等所有文章读完再解析双链。
3. 处理文章里引用的图片和视频。
4. 打包 CSS 和 JavaScript，文件名里带上内容哈希。
5. 用模板生成每一个页面，统计用到的汉字，切出共用的和每页自己的中文字体。
6. 生成 RSS、sitemap、robots.txt。
7. 正式构建时把所有文本文件预先压缩成 `.br` 和 `.gz`。

### 改一个错字，要重做多少页

假设我把「登山仗」改成「登山杖」。这两个字都在正文中间，摘要没动，标题、网址和阅读时间也没变。文章页当然要改。还有一个容易漏掉的地方，订阅源 `rss.xml` 里也有正文。再看字体，如果这一页头一次用到「杖」，还得给读者准备这个字。

以前即使 Markdown 命中缓存，也要把大量文章交给渲染器再检查一次。现在 Rust 读取文章和上次构建留下的记录，检查源文件、站点资源和上一版输出。符合单篇更新条件时，Node.js 渲染器只需重做这篇文章、相关字体和订阅源。其余文件经过校验，用硬链接放进新目录。两个目录可以各自上线，相同文件只占一份数据空间。

要是顺手把开头那条思源双链也加进去，另一篇文章的反向链接就可能跟着变。这时走常规构建，重新计算文章之间的关系。改标题、日期、共享字体，或者跨文件系统无法建立硬链接，也可能让这次发布多花些时间。

我拿 5000 篇每篇约千字、不带图片的文章做过一次[对照测试](https://github.com/cloong-cn/site/blob/main/docs/engines.md)。在相当于 4 核的容器里，先建立缓存，再给同一篇文章连续追加三次文字。

| 构建内容 | Rust 调用 JS 渲染器 | 仅用 Node.js |
| --- | ---: | ---: |
| 第一次生成全站 | 71.94 秒 | 60.70 秒 |
| 修改一篇正文，三次取中位数 | 3.14 秒 | 36.13 秒 |

第一次全量构建，Node.js 快了 11 秒多。平时我更常做的是改完一段话再点发布，所以把 Rust 设成了默认引擎。三次单篇构建分别用了 5.07、2.41 和 3.14 秒。这个计时从构建命令开始，排队、数据库导出和最后切换目录另算。

### 两个引擎怎样配合

Rust 负责统计字数、排系列和相关文章、生成路由、写文件和并行压缩。Markdown 扩展、公式、高亮、模板和图片处理仍然用原来的 JavaScript。这样，思源双链和数学公式在两种构建方式下共用一套渲染规则。

Rust 程序缺失且无法编译、执行失败或缺少关键输出时，入口会另建一个空目录，用 Node.js 独立重试一次。两次都失败就保留上一版。两条路径共用渲染器，如果问题出在模板本身，换引擎也可能失败。下次发布仍会先试 Rust。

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

## 代码高亮：仿 Xcode 的配色

代码高亮在构建时完成，访客不用下载高亮库。highlight.js 负责识别关键字、字符串、注释，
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

文章里引用的每张图片，构建时都会经过 sharp 处理：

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
做法是在构建时统计每一页用到的汉字，只从字体里切出这些字，并且分成两份：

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

实测下来，第一次打开主页要下载约 75 KB，之后再打开别的页面，多数只要再下载几 KB 到 30 KB，特别长的文章会多一些。
连续看 6 个页面一共约 200 KB；原来每页各裁一份时约 340 KB。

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

这篇文章有二十多个代码块。一屏之外的代码块和图片用 `content-visibility: auto` 跳过排版和绘制，滚到附近才处理。

跳过的前提是知道它有多高，否则滚动条会乱跳，目录也会跳错位置。代码块的行数在构建时就知道，高度可以直接算出来；
图片的高度同样由比例算出：

```css title="src/styles/blog.css"
.prose .codeblock {
  content-visibility: auto;
  contain-intrinsic-size: auto calc(80px + var(--rows, 8) * 22.4px);
}
```

把页面里的代码块复制到 312 个（约 1.9 万个节点）测了一下，排版和绘制从 150 ms 左右降到 5 ms 左右。

图片加载时先显示一张 16 像素宽的小图，模糊后铺满整个框，每张只占一百多字节，直接写在页面里；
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

## 后端的两个 Java 服务

后台负责改稿和发布，评论服务负责收取和展示评论。它们是同一个 Java 程序的两种运行方式，
都用 JDK 自带的 `com.sun.net.httpserver.HttpServer`。

两个进程只监听本机地址，外面的请求由 Nginx 或 Caddy 转发。

```java title="server/src/blog/server/Main.java"
if (!InetAddress.getByName(host).isLoopbackAddress()) {
  System.err.println("listen.host 是 " + host + "：服务只能监听本机地址（127.0.0.1），由 Nginx / Caddy 转发。");
  System.exit(1);
}
return HttpServer.create(new InetSocketAddress(host, port), 128);
```

### 为什么留两种数据库

如果只是为了让这篇长文打开得更快，换数据库帮不上什么忙。读者点开文章，Web 服务器就把静态文件发出去。
真正需要数据库的时刻，是我按下保存、定时发布任务取出稿件，或者有人在文章下面留了言。

只用一台机器时，SQLite 很方便。装好 Xerial SQLite JDBC 驱动，两个服务指向同一份本地文件。
启动时程序会检查数据库标识和版本，在空库里建表，开启 WAL。读写可以同时进行，写入仍然要排队。
如果希望把访客能访问的评论接口和私人草稿严格隔开，我会选 PostgreSQL，给两个进程分别开账号。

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

## 代码和文章怎么分别发布

### 连发三篇，能不能只构建一次

我把三篇游记分开写完，接连点了三次发布。后台会给每次操作一个任务号，页面可以看到排队顺序和执行进度。第一条发布请求到达后，工作线程会等到它满 300 毫秒再开始处理。如果前面还有任务，等候期间也能继续收集请求。

相邻、尚未开始的不同文章最多可以合成一批 64 篇。遇到另一种操作，或者同一篇文章再次提交，就另起一批。开工前 Java 会逐篇检查版本。如果第二篇刚在另一个窗口改过，后台会提醒我重新确认，第一篇和第三篇仍能一起导出、构建并上线。

合并任务省掉了重复启动构建的时间。前面讲的单篇更新则减少一次构建里要重做的页面。三篇一起发布时，走的是一次常规构建。

### 三种更新方式

纯静态部署时，仓库里的 Markdown 就是文章源文件，改完重新构建即可。用了编辑后台以后，代码和正文可以分开发布。

1. **改文章**。在后台点「发布」，Java 把要公开的内容导出到新目录，交给服务器上的构建脚本。保存草稿不会改变读者看到的版本。整个过程不需要访问 GitHub。
2. **改程序，服务器从源码部署**。把代码推到自己服务器的 Git 裸仓库，部署钩子在服务器上安装依赖，用新代码和上次发布的内容构建。
3. **改程序，服务器用 Docker 部署**。把代码推到 GitHub 的 `main`。GitHub Actions 分别在 AMD64 和 ARM64 上编译 Rust、打包 Java，再把它们和 Node.js 放进镜像。两边都要实际生成一次页面，再临时隐藏 Rust 程序，检查 Node.js 接手后首页、文章、站点地图和 RSS 是否一致。

测试通过后，GitHub Container Registry 用 `java` 和 `sha-<提交号>` 标记这套 Java 镜像。全 Rust 镜像使用 `main` 和 `native-<提交号>`，切换前的 Java 版本保留在 `java-rollback`。服务器上的站长决定何时运行 `bash deploy/compose.sh`。这一步拉取程序，启动后台，再用站点自己的内容生成页面。服务器省下了 Rust 工具链和编译缓存，仍需给图片、构建版本和旧镜像留空间。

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

真正上线的那一步在 `build-site.sh` 里：每次构建到一个带时间戳的新目录，成功了才用 `rename` 把 `live`
这个链接一步指过去。`rename` 是原子操作，访客不会碰到“换到一半”的网站；构建失败则什么都不变。

```bash title="deploy/build-site.sh"
if ! SITE_PREVIOUS="$BASE/live" SITE_PUBLISH=1 CONTENT_DIR="$content" MEDIA_DIR="$BASE/media" OUT_DIR="$BUILDS/$stamp" node scripts/build-site.mjs; then
  rm -rf "${BUILDS:?}/$stamp"
  echo "构建失败，网站还是之前的样子。" >&2
  exit 1
fi
ln -sfn "$BUILDS/$stamp" "$BASE/.live.new"
mv -T "$BASE/.live.new" "$BASE/live"
```

最近 5 个版本都留在服务器上，后台的「发布」页里点一下就能切回去。

比如文章改了网址，旧网址要能把人带到新地址。构建时会生成跳转标记，配套的 Nginx 或 Caddy 规则把这个请求交给后台返回 301。新页面的 `canonical` 和站点地图也要指向新地址。切换完整目录可以让这些文件一起生效。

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

我想知道写作功能越来越多，会不会拖慢读者打开首页。最直接的办法，是把首页引用的文件和后台引用的文件分开看。
这份示例站点的一次正式构建里，首页几个主要文件的 Brotli 压缩大小如下。这里只算文件本身，没把字体、图片、天气请求和 HTTP 头算进去。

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

## 现在更简单了吗

如果只看写作，改一段话，点一次发布，剩下的可以看进度。读者打开文章时跟以前一样，Nginx 直接送出 HTML。就算我换了构建引擎，读者的浏览器也不用跟着装什么。

维护代码确实更复杂了。过去我只要查一个 Node.js 脚本，现在还要确认缓存能不能复用、两个引擎的输出是否一致、镜像能不能在两种处理器上运行。换来的好处是，给新服务器装站的时候，这些检查已经在 GitHub 上跑过一遍了。

我原来的服务器用 Nginx 和 PostgreSQL。项目给新站准备的 Compose 配置会另外启动 Caddy 和 PostgreSQL。直接运行它，既可能抢占 80 和 443 端口，也看不到旧库里的文章。对这样一台已经在运行的服务器，继续沿用现有部署最省事。真要迁移，先验证数据库、原图、后台密钥和直推配置能恢复，再安排切换。

## 写在最后

这篇文章从写到读，有两次机会让我反悔。导入前看一眼差异，可以留下那句关于登山杖的提醒。发布后万一发现页面有问题，还能先切回上一个构建版本，再慢慢修。前者保护草稿，后者保护读者正在看的页面。

这篇本身也是一次测试：长文章的目录、代码块的折叠和高亮、表格、提示框、图片，都在上面用到了。
如果哪里显示得不对，欢迎在下面留言告诉我。
