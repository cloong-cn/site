# 个人主页与博客

用 Markdown 写文章，在作品页展示项目，用图集记录生活。访客直接读取构建好的 HTML。你可以只托管静态文件，也可以在自己的服务器上运行编辑后台和评论服务。

[实现细节](content/blog/how-this-blog-works.md) · [Docker 一键部署](#docker-一键部署) · [已有 Nginx 和 PostgreSQL](#已有-nginx-和-postgresql) · [本地预览](#本地预览) · [纯静态部署](#纯静态部署) · [部署编辑后台](docs/deploy.md) · [思源笔记](#从思源笔记发布) · [AI 周报](docs/weekly.md) · [写作指南](docs/writing.md) · [Rust 构建与性能对比](docs/engines.md)

**全 Rust 镜像**　`ghcr.io/cloong-cn/site:main` 跟随全 Rust 版本。切换前的 Java 镜像固定保留在 `java-rollback`。　[四阶段迁移与验证](docs/native.md)介绍独立镜像、原数据库兼容测试和回退步骤。Rust 单机版默认选用 SQLite，已有 PostgreSQL 的站点请先做[备份和迁移演练](docs/native.md#从-postgresql-迁移到-sqlite)。新建单机站可参考 [Rust 双容器共享 SQLite](docs/native.md#单机-sqlite-演练)。正式切换请先核对[自动重启、每日备份和恢复验证](docs/native.md#生产启动与每日备份)。生产站可启用 [Cloudflare R2 加密备份、一键更新和失败回滚](docs/native-operations.md)。下文的默认部署仍使用 Java 服务和带 Node.js 回退的构建引擎。

## 功能亮点

- **主页与博客**　主页展示星球和自我介绍，顶栏可直接进入作品、关于和博客。博客将推荐文章与「此刻」并排展示，支持主题筛选和归档搜索。「此刻」显示近况、访客时钟和天气预报，支持[可选的 IP 城市估算](docs/site.md#天气和时区)。
- **长文阅读**　拖动右侧弧形目录或滚动滚轮，正文跟随切换章节。点「全部章节」可浏览完整大纲。手机上滑动右侧目录图标切换章节，轻点展开目录。
- **技术写作**　支持双向链接、系列文章、脚注、数学公式、可折叠提示框、代码高亮和行号。文章可通过全文 RSS 订阅，也能打印成 PDF。
- **照片与视频**　支持文内组图、全屏浏览、独立图集时间轴和视频封面。构建时可生成多种宽度的 AVIF 和 WebP 图片。
- **页面加载**　正文随 HTML 一起送达。中文字体按需加载，图片查看器、视频控件和评论按需加载。页面支持明暗主题和系统的减少动态效果设置。
- **[AI 周报](docs/weekly.md)**　独立系列页按文章日期倒序展示，每周一组。可本地编写、由定时任务通过 HTTPS 创建和更新草稿，或从 Gmail 导入，审核后手动发布。后台「直推」可管理各来源的令牌和查看推送记录。
- **可选后台**　支持 Markdown 即时渲染、源码编辑、分栏预览、自动保存、定时发布、历史版本、回收站、图片库和评论审核。可查看发布进度和排队顺序。相邻的文章发布任务可以合并构建，成功后才切换线上页面。

全 Rust 镜像使用原生渲染器。下文的 Java Compose 和 npm 源码构建默认使用 Rust 与 Node.js 混合引擎，失败时自动回退到 Node.js。可设置 `SITE_BUILD_ENGINE=node` 直接使用备用引擎。详见[构建与回退说明](docs/engines.md)。

## 选择部署方式

| 方式 | 文章存放位置 | 适合谁 |
| --- | --- | --- |
| [纯静态](#纯静态部署) | `content/blog/*.md` | 用本地编辑器写作，想把站点放在静态托管平台或 CDN 上 |
| [Rust + SQLite](docs/native.md#单机-sqlite-演练) | 共享本机 SQLite 文件 | 单机 Nginx，独立 Rust 镜像，仍在试运行 |
| [Java + SQLite](docs/deploy.md#sqlite) | 服务器本地文件 | 单机自托管，需要在线编辑和评论，希望少维护一个服务 |
| [Docker Compose](#docker-一键部署) | PostgreSQL 16 | 一台服务器同时运行博客、后台、评论和数据库 |
| [Java + PostgreSQL](docs/deploy.md#postgresql) | PostgreSQL 14+ | 需要独立管理后台和评论服务的数据库权限，或有较多并发写入 |

原 Java 部署默认使用 PostgreSQL，Rust 仍兼容原来的 PostgreSQL 配置。SQLite 的写入会排队，两个服务都能读写整个数据库文件。所有模式下，阅读已发布文章都无需实时查询数据库。

## Docker 一键部署

本节使用 Java 镜像（`site:java`）。全 Rust 部署请参阅[原生版部署指南](docs/native.md)。默认配置会启动 Caddy 和独立的 PostgreSQL 16。**已有 Nginx、文章或评论的服务器，请先看[旧站说明](#已有-nginx-和-postgresql)。**

### 首次安装

准备一台 Linux AMD64 或 ARM64 服务器，安装 Docker Engine 和 Compose v2.24+。将域名解析到这台服务器，确认 TCP 80、443 已放行且空闲。以下示例用 Git 获取部署文件，替换最后一行的域名。

```bash
git clone https://github.com/cloong-cn/site.git
cd site
bash deploy/compose.sh blog.example.com
```

也可以只下载 `compose.yaml` 和 `deploy/compose.sh`，保留目录结构。脚本首次写入 `.env`，拉取预编译镜像，初始化数据库和登录凭据，并等待服务就绪。Caddy 负责 HTTPS。只想在本机试用时，在独立目录里省略域名，运行 `bash deploy/compose.sh`，访问 http://localhost:8080 。

在自己的终端查看后台地址、密码和验证器密钥，避免分享输出。

```bash
docker compose run --rm --no-deps init cat /keys/login
```

新库的文章列表为空。登录后台后新建文章或导入 Markdown，检查预览再发布。仓库里的示例文章不会自动导入。

### 写文章和更新程序

| 操作 | 发生在哪里 | 何时生效 |
| --- | --- | --- |
| 保存草稿 | Java 后台写入数据库 | 编辑器可见，读者仍看到上次发布的版本 |
| 发布文章 | 服务器用 Rust 和 Node.js 生成静态文件 | 构建成功后切换目录，无需推送 Git 或拉镜像 |
| 推送代码到 GitHub 的 `main` | [GitHub Actions](.github/workflows/publish-image.yml) 编译 Rust 和 Java，测试两个架构及自动回退 | 测试通过后发布到 GHCR，服务器不会自动更新 |
| 更新 Compose 站点 | 服务器拉取镜像并启动服务 | 使用已有内容重新生成页面，沿用原数据卷 |

本节的 Java Compose 默认拉取 `ghcr.io/cloong-cn/site:java`。**旧站首次更新前必须同步新版 compose.yaml，或在 .env 显式设置 BLOG_IMAGE=ghcr.io/cloong-cn/site:java-rollback。** 旧版初始化命令与新的全 Rust `main` 不兼容。服务器无需安装 Cargo、JDK 或 Node.js。等工作流成功后，在原部署目录执行以下命令。如果部署文件有变化，先同步这两个文件，保留原 `.env` 和 Compose 项目名。

```bash
bash deploy/compose.sh
docker compose ps
```

应用镜像拉取失败时，脚本会在替换容器前退出。需要固定或回退程序版本时，在 `.env` 设置目标工作流摘要给出的 `BLOG_IMAGE`，再运行更新脚本。切换镜像不会还原数据库。小盘服务器可用 `docker system df` 检查旧镜像和缓存占用。详见[镜像访问、备份与恢复](docs/docker.md)。

## 已有 Nginx 和 PostgreSQL

已有的 [Nginx + systemd 部署](docs/deploy.md) 可以继续使用。默认 Compose 会占用 80、443，生成新凭据并使用自己的数据卷，**不会接管宿主机的数据库、图片和后台账号**。要保留现有 Nginx 和 PostgreSQL，只将后台与评论迁入 Docker，请按[旧站迁移、备份与回滚](docs/host-docker.md)操作。

准备迁移时，先按实际配置核对下表。路径为默认值。

| 要保留的内容 | 位置 |
| --- | --- |
| 文章、草稿、历史、评论、站点设置和相册记录 | PostgreSQL 的 `blog` 库 |
| 上传原图、已发布内容和直推配置 | `/srv/blog/media/`、`/srv/blog/content/`、`/srv/blog/.push-sources.json`（如有） |
| 后台路径、密码摘要、验证器和评论配置 | `/etc/blog/` |
| 当前站点、历史构建、HTTPS 和反向代理 | `/srv/blog/live` 及其指向的 `builds/`、Nginx 配置和证书 |

先做[异机备份和恢复演练](docs/deploy.md#备份)。在独立、可信的项目副本运行 `sudo python3 deploy/host.py check`。确认原库行数、磁盘空间和[迁移条件](docs/host-docker.md#迁移前核对)，排空任务并暂停写入后，按需选择以下命令。

| 操作 | 命令 |
| --- | --- |
| 备份并迁移到 Docker | `sudo python3 deploy/host.py migrate` |
| 查看容器状态和数据库计数 | `sudo python3 deploy/host.py status` |
| 单独做一次停写备份 | `sudo python3 deploy/host.py backup` |
| 恢复原 systemd 服务，保留当前数据 | `sudo python3 deploy/host.py rollback` |

迁移和备份期间动态接口会短暂中断，原静态页面继续由 Nginx 提供。默认快照写入 `/var/backups/blog-host`，可用 `--backup-dir` 指定外接盘。迁移后保留原服务程序，核对文章、评论、图片和登录后再开放写入。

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

1. 在 [content/site.json](content/site.json) 填写名字、介绍、链接、作品和近况，在 [site.config.mjs](site.config.mjs) 设置 `here`。生产构建必须设置 `BLOG_ORIGIN` 或在配置中填写 `url`。下方示例域名请替换为自己的站点根地址。
2. 替换 [src/public/](src/public/) 下的站点图标、分享图和示例素材。将自己的文章放进 [content/blog/](content/blog/)，删除不需要的示例文章。
3. 在项目根目录运行以下命令，检查正式页面。

```bash
BLOG_ORIGIN=https://example.com npm run build:static
npm run preview
```

将 **`dist/` 里的内容**部署到域名根目录。使用托管平台自动构建时，在平台的环境变量中设置 `BLOG_ORIGIN`。安装命令填 `npm install`，构建命令填 `npm run build:static`，发布目录填 `dist`。资源路径以 `/` 开头，默认需要根路径托管。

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
