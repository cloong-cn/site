# 个人主页与博客

用 Markdown 写文章，在作品页展示项目，用图集记录生活。访客直接读取构建好的 HTML。你可以只托管静态文件，也可以在自己的服务器上运行编辑后台和评论服务。

[Docker 一键部署](#docker-一键部署) · [本地预览](#本地预览) · [纯静态部署](#纯静态部署) · [部署编辑后台](docs/deploy.md) · [思源笔记](#从思源笔记发布) · [AI 周报](docs/weekly.md) · [写作指南](docs/writing.md) · [Rust 构建与性能对比](docs/engines.md)

## 功能亮点

- **主页与博客**　主页展示星球和自我介绍，顶栏可直接进入作品、关于和博客。博客将推荐文章与「此刻」并排展示，支持主题筛选和归档搜索。「此刻」显示近况、当地时间、时差和天气预报。
- **长文阅读**　拖动右侧弧形目录或滚动滚轮，正文跟随切换章节。点「全部章节」可浏览完整大纲。手机上滑动右侧目录图标切换章节，轻点展开目录。
- **技术写作**　支持双向链接、系列文章、脚注、数学公式、可折叠提示框、代码高亮和行号。文章可通过全文 RSS 订阅，也能打印成 PDF。
- **照片与视频**　支持文内组图、全屏浏览、独立图集时间轴和视频封面。构建时可生成多种宽度的 AVIF 和 WebP 图片。
- **页面加载**　正文随 HTML 一起送达。中文字体按页面裁剪，图片查看器、视频控件和评论按需加载。页面支持明暗主题和系统的减少动态效果设置。
- **[AI 周报](docs/weekly.md)**　独立系列页按文章日期倒序展示，每周一组。可本地编写、由定时任务通过 HTTPS 创建和更新草稿，或从 Gmail 导入，审核后手动发布。后台「直推」可管理各来源的令牌和查看推送记录。
- **可选后台**　支持 Markdown 即时渲染、源码编辑、分栏预览、自动保存、定时发布、历史版本、回收站、图片库和评论审核。发布成功后才切换线上页面，可回退到最近的构建版本。

构建默认优先使用 Rust，失败时自动回退到 Node.js。可设置 `SITE_BUILD_ENGINE=node` 直接使用备用引擎。详见[构建与回退说明](docs/engines.md)。

## 选择部署方式

| 方式 | 文章存放位置 | 适合谁 |
| --- | --- | --- |
| [纯静态](#纯静态部署) | `content/blog/*.md` | 用本地编辑器写作，想把站点放在静态托管平台或 CDN 上 |
| [Java + SQLite](docs/deploy.md#sqlite) | 服务器本地文件 | 单机自托管，需要在线编辑和评论，希望少维护一个服务 |
| [Docker Compose](#docker-一键部署) | PostgreSQL 16 | 一台服务器同时运行博客、后台、评论和数据库 |
| [Java + PostgreSQL](docs/deploy.md#postgresql) | PostgreSQL 14+ | 需要独立管理后台和评论服务的数据库权限，或有较多并发写入 |

各后台部署方式提供相同的编辑功能，默认数据库为 PostgreSQL。SQLite 的写入会排队，两个服务都能读写整个数据库文件。所有模式下，阅读已发布文章都无需实时查询数据库。

## Docker 一键部署

推送到 `main` 后，GitHub Actions 自动编译 Rust 并发布双架构镜像。首次部署请等待工作流成功，私有镜像须先[登录 GHCR](docs/docker.md#镜像发布与访问)。服务器只拉取镜像，无需安装 Rust。

服务器安装 Docker Engine 和 Compose v2.24+，域名指向服务器，开放 TCP 80、443。在项目根目录执行，替换为你的域名。

```bash
bash deploy/compose.sh blog.example.com
```

脚本写入本机 `.env`，自动创建 PostgreSQL 库、生成凭据、构建博客并启动 Java 后台、评论和 Caddy。用下面的命令私下查看随机后台地址、密码和手机验证器密钥。

```bash
docker compose run --rm --no-deps init cat /keys/login
```

首次安装只想本机试用时，直接运行 `bash deploy/compose.sh`，打开 http://localhost:8080 。默认只绑定本机。首次后台文章列表为空，发布后才会出现在前台。详见 [Docker 部署、Grok 直推和备份](docs/docker.md)。

## 本地预览

安装 [Node.js](https://nodejs.org/) 20.9 或更高版本，推荐使用当前 LTS 版本。

```bash
git clone https://github.com/cloong-cn/site.git
cd site
npm install
npm run dev
```

打开 [主页](http://localhost:4321/) 或 [博客](http://localhost:4321/blog/)。开发模式会显示草稿，保存文件后自动刷新。

想先试用编辑器，可以停止开发服务器，运行 `npm run dev:admin`，打开 [本地演示后台](http://localhost:4321/_admin/)。演示使用内存数据，重启后恢复原样。请勿将演示服务暴露到公网。

## 纯静态部署

1. 在 [content/site.json](content/site.json) 填写名字、介绍、链接、作品和近况，在 [site.config.mjs](site.config.mjs) 设置 `url` 和 `here`。例如 `url: 'https://example.com'`，末尾不加斜杠。
2. 替换 [src/public/](src/public/) 下的站点图标、分享图和示例素材。将自己的文章放进 [content/blog/](content/blog/)，删除不需要的示例文章。
3. 在项目根目录运行以下命令，检查正式页面。

```bash
npm run build:static
npm run preview
```

将 **`dist/` 里的内容**部署到域名根目录。使用托管平台自动构建时，安装命令填 `npm install`，构建命令填 `npm run build:static`，发布目录填 `dist`。资源路径以 `/` 开头，默认需要根路径托管。

纯静态构建排除草稿、后台页面和评论功能。线上只需要静态文件服务。更新文章后重新构建并发布即可。

### 第一篇文章

新建 `content/blog/hello.md`，它的网址是 `/blog/hello/`。

```markdown
---
title: 我的第一篇文章
date: 2026-01-01
tags: [随笔, 阅读]
---

## 开始

在这里写正文。

## 下一步

写下接下来的计划。
```

在文件头加入 `draft: true` 可暂缓发布。公开仓库里的 Markdown 源文件仍然可见，请把私密草稿保存在仓库之外。更多示例见[写作与图集](docs/writing.md)。

## 部署编辑后台

准备一台 Linux 服务器、域名、Node.js、JDK 21，以及 Caddy 或 Nginx。按照[服务器部署指南](docs/deploy.md)依次配置以下几项。

1. 安装 Git 部署钩子，推送 `main` 到自己的服务器。钩子会构建站点并编译 Java 服务。
2. 选择 SQLite 或 PostgreSQL，在后台和评论服务的配置中填写同一个数据库。设置正式域名、管理密码、验证器和后台路径。
3. 启动两个服务，配置 HTTPS 和反向代理，启用[每日备份](docs/deploy.md#备份)，运行部署自检。
4. 用配置好的后台地址登录，新建文章或导入 Markdown、ZIP。保存后可预览，点击「发布」才会上线。

服务器部署使用数据库中已发布的内容，首次部署的文章列表为空。推送代码会沿用已发布的内容。切换数据库或改用纯静态构建前请先备份，切换配置不会迁移数据。

## 从思源笔记发布

在写作电脑上打开思源和博客后台。进入「文章 → 新文章」或打开一篇已保存的文章，选择「更多 → 从思源读取」。

1. 粘贴文档 ID 或 `siyuan://blocks/…` 链接，填写思源 API 令牌。
2. 点击「读取并预览」，在「站内链接」核对双链去向。思源引用如果能按文档 ID 唯一匹配到已有文章，会转为博客双链并保留显示文字。确认后写入草稿。
3. 检查图片与排版，手动发布。下次打开同一篇文章时，后台会填入关联的文档 ID。重新读取时，「正文对比」会标出增删的行和修改的文字。确认后才替换正文，保留博客标题、网址和标签。

浏览器直接访问本机思源 `127.0.0.1:6806`，令牌仅用于本次读取。内容单向导入，博客编辑不会写回笔记。如果浏览器限制本地网络访问，或需要批量导入，可使用[思源 Markdown 压缩包](docs/editor.md#导入和导出)。纯静态模式可直接使用导出的 Markdown，按[写作指南](docs/writing.md)整理文件头和图片路径。

## 使用文档

- [服务器部署与运维](docs/deploy.md) · 数据库、反向代理、发布回退、备份与恢复
- [后台与评论](docs/editor.md) · 思源、导入导出、定时发布、评论审核
- [写作与图集](docs/writing.md) · Markdown 语法、双链、公式、代码、图片和视频
- [站点定制](docs/site.md) · 主题、天气、字体、加载策略和项目结构

## 许可证

项目采用 [GNU GPL v2](LICENSE)。字体授权见[字体说明](docs/site.md#字体)。
