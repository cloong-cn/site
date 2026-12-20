# Rust 服务与发布引擎试运行

新程序 `site-native` 有三个入口。`comments` 处理评论，`admin` 负责编辑和发布，`build` 可以单独构建本地文章目录。镜像运行时只需要 Rust 编译出的可执行文件和已打包的浏览器资源。制作前端包时仍用 Node.js 和 esbuild。浏览器继续运行现有的 JavaScript 和 CSS。

默认镜像、发行标签、线上数据库、旧的部署脚本和回退机制保持原样。新镜像采用独立的 `native-<完整提交号>` 标签。原来的 `deploy/host.py` 仍按旧镜像的命令、目录和检查逻辑工作，不能把新镜像直接填到它的配置里。

## 四阶段验收

| 阶段 | 核对内容 | 回退方式 |
| --- | --- | --- |
| 1. 评论 | 继续使用 blog_web。验证访客留言、楼中楼回复、审核、反垃圾和假后台记录。 | 停 Rust 评论服务，启用原评论服务。 |
| 2. 后台 | 继续使用 blog_admin。验证原密码和动态验证码、草稿、版本冲突、历史、定时发布、直推、图集与导入导出。 | 停 Rust 后台，恢复原后台并重新登录。 |
| 3. 静态发布 | 对照旧站的页面、资源、旧链接、搜索、订阅和 SEO。相邻不同文章最多 64 篇一起构建，未发布修改留在数据库里。 | 后台可切回保留的静态版本，后续发布仍以数据库为准。 |
| 4. 镜像 | 在隔离的数据库副本上检查权限、备份、Nginx 和内存上限，再决定是否切生产。 | 停试运行容器，保留原来的 Nginx、服务、镜像与定时备份。 |

同一个数据库和发布目录同时只运行一套写入服务。测试要使用独立副本。即使没有点发布，后台也会处理到期任务。还要关掉测试配置中的外发通知，并给测试用的直推接口换独立令牌。

## 构建与回归

从项目根目录运行。需要 Linux、Rust 1.85 或更新版本、Node.js 24、Python 3 和 Docker。小硬盘服务器可直接拉取通过 CI 的镜像。

```sh
npm install --omit=dev --no-audit --no-fund
bash native/native-bundle.sh
```

工作流 `.github/workflows/native.yml` 为 amd64 与 arm64 分别构建，在隔离的 SQLite 和 PostgreSQL 15 上用真实 HTTP 请求进行测试。分支和 PR 只检查，进入 main 后才发布独立标签。测试脚本会创建、更新和撤下文章，请勿给它传线上数据库。GitHub 上私有包需要有读取权限的账号登录 ghcr.io。

仅构建示例静态站、执行 SQLite 集成测试及性能测试可以运行以下命令。输出目录必须是新路径，前端打包会重建自己的输出目录。

```sh
cargo build --release --locked --manifest-path native/Cargo.toml
work=$(mktemp -d)
export SITE_NATIVE="$PWD/native/target/release/site-native"
export NATIVE_ASSETS="$work/frontend"
OUT_DIR="$NATIVE_ASSETS" node scripts/build.mjs --frontend-only
BLOG_ORIGIN=https://example.org OUT_DIR="$work/site" "$SITE_NATIVE" build
python3 test/native.py
for n in 500 1000 5000; do NATIVE_BENCH="$n" python3 test/native.py; done
```

性能用例复用 `test/publish-bench.py` 的文章生成器，初始化临时 SQLite 后从 HTTP 后台提交任务，计时覆盖排队、查询、导出内容、渲染、预压缩和切换。每 100 毫秒查询一次任务状态，每 20 毫秒采样后台进程的 RSS。内存数据不含 PostgreSQL、Nginx、评论进程或操作系统文件缓存。

## 在隔离的 Linux 主机演练

1. 保留完整的数据库快照、媒体目录、配置、直推来源文件、原 live 目标和原服务版本。先在另一台主机做恢复演练，核实文章、历史、评论、图集与媒体数量。不要在原库重新执行 schema.sql。
2. 使用现有 Nginx 和 PostgreSQL 的配置副本。保留两个不同的服务用户，用对应的 UID、GID 读取各自的配置。配置文件使用 UTF-8、每行一个 key=value。容器使用宿主机网络，只监听 127.0.0.1。PostgreSQL 在演练机本地运行，可继续使用原来的 SCRAM 和本机访问限制。
3. 设置 `NATIVE_SITE` 为演练站目录的绝对路径，`NATIVE_SETTINGS` 为演练机配置目录，`NATIVE_IMAGE` 为已验证的新镜像。还需设置 ADMIN_UID、ADMIN_GID、COMMENTS_UID、COMMENTS_GID。站点挂载到 /srv/blog，后台配置 blog.base=/srv/blog，评论配置 site.root=/srv/blog/live。使用相对链接 live 指向 builds 下的演练版本，或确保它指向容器内同一目录。不要让测试链接指回生产。首次构建前将真实的 site.json 放在 content 下。
4. 在 admin.properties 设置 listen.port=18788，在 comments.properties 设置 listen.port=18787。测试域名写进两份 site.origin，Nginx 的评论和假后台代理改到 18787，编辑接口和文章重定向改到 18788。保留原后台路径、请求来源检查、真实 IP 和协议头。仅演练站使用这些端口。隔离主机的 Git 钩子和定时任务不能重启原服务或重建演练目录。

```sh
docker compose -p blog-native -f compose.native.yaml config --quiet
docker compose -p blog-native -f compose.native.yaml run --rm comments comments check --config /settings/service.properties
docker compose -p blog-native -f compose.native.yaml run --rm admin admin check --config /settings/service.properties
docker compose -p blog-native -f compose.native.yaml up -d --wait
curl -fsS http://127.0.0.1:18787/api/comments/health
```

演练结束后运行 `docker compose -p blog-native -f compose.native.yaml down`。数据库和站点目录在宿主机上。回退时保留新增数据，不要用旧快照覆盖新文章和评论。恢复旧服务前核实端口已释放、原钩子行为和 live 目标。

## 发布与边界

- Rust 进程共用原来的 .deploy.lock。构建先写新目录，最后核对版本并切换 live。普通错误会撤销数据库事务并恢复旧指针。进程被强杀、断电和数据库提交结果不确定时，必须人工核对 live、content 和已发布版本。队列在内存里，重启后待执行的手动任务需要重新提交。
- 默认保留 5 个带原生清单的构建，可在后台配置中设置 native.keepBuilds，最少为 2。旧系统的构建目录会保留，首次切换前的 content 目录会保存在 .previous-版本号 下。站点目录与构建目录应在同一文件系统上，便于复用未变的页面和压缩文件。
- Rust 版不在失败时调用 Node.js，失败会保留旧站。旧镜像的 Node.js 自动回退继续有效。新引擎会读取已发布内容、更新全站索引，仍有随文章数量增长的开销。
- 已有媒体按原地址提供。新上传的照片支持 JPEG、PNG、WebP，处理旋转、缩放、缩略图和元数据。暂不接收新的 SVG、GIF 和 AVIF。相册时间轴、响应式图组、复杂 Markdown 扩展、思源附件和中文字体逐页裁剪仍需逐项对照。代码高亮与数学公式由浏览器增强。生成页面与旧版有差异。
- 管理台导入请求同步完成后返回任务记录，单个 ZIP 上传上限 32 MiB，展开上限 64 MiB。导出和备份下载按未压缩文件合计限制为 128 MiB。保留原主机的数据库备份、媒体备份和异机恢复流程。后台下载包含所选数据库快照和当前媒体，二者时间点可能不同。

## 本地性能记录

云开发环境使用 release 二进制、SQLite 和合成文章。通过 HTTP 提交任务，计时到后台报告完成。内存为单个后台进程的峰值 RSS，不含数据库、评论服务和 Nginx。

| 篇数 | 第一轮全量 / 改一篇 | 单独复测全量 / 改一篇 | 复测峰值 | 复用文章页 |
| ---: | ---: | ---: | ---: | ---: |
| 500 | 29.35 / 7.58 秒 | 5.08 / 0.63 秒 | 19.3 MiB | 499 |
| 1000 | 6.89 / 1.86 秒 | 11.65 / 5.60 秒 | 25.0 MiB | 999 |
| 5000 | 30.81 / 8.10 秒 | 29.64 / 3.65 秒 | 67.2 MiB | 4999 |

第一轮部分测试与镜像构建并行。两轮波动较大，尚未证明 5000 篇下增量发布稳定低于 5 秒。上线前应在服务器副本上使用实际图片和文章重复测量，包含变更标题、标签、链接等影响关联页面的场景。
