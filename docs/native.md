# Rust 服务与发布引擎试运行

新程序 `site-native` 有三个入口。`comments` 处理评论，`admin` 负责编辑和发布，`build` 可以单独构建本地文章目录。镜像包含 Rust 可执行文件、浏览器资源和 AVIF 编解码工具。制作前端包时仍用 Node.js 和 esbuild。浏览器继续运行现有的 JavaScript 和 CSS。

GHCR 的 `ghcr.io/cloong-cn/site:main` 跟随通过双架构测试的全 Rust 版本。每次发布同时保留 `native-<完整提交号>`。正式迁移时建议使用 Actions 摘要中的 NATIVE_IMAGE 固定镜像摘要。

旧 Java 部署继续使用 `java` 或 `sha-<完整提交号>`。切换前的双架构 Java 镜像固定在 `ghcr.io/cloong-cn/site:java-rollback`，对应提交 `9cf5b00`，摘要 `sha256:483eda574658d76f97c844a76a57c21d66564ebc9314bcc10703860026a24eec`。回退时恢复原 Java 部署配置并核对迁移后新增写入。更换标签不会反向迁移数据库。原来的 `deploy/host.py` 仍按旧镜像的命令、目录和检查逻辑工作，不能把新镜像直接填到它的配置里。

## 现有原生站点更新

1. 确认最近一次备份可用，记下当前镜像摘要和正在使用的 Compose 文件、项目名与挂载目录。等后台发布队列清空后再更新，尤其是首次从不支持优雅停机的版本升级时。
2. 在原部署配置中更新 `NATIVE_IMAGE`，使用目标版本 Actions 摘要中的摘要或 `ghcr.io/cloong-cn/site:native-<完整提交号>`。沿用原部署方式拉取镜像、重建后台与评论容器并检查健康状态。保留原数据库、媒体目录和密钥。
3. 若使用仓库的反代模板，将 [Nginx](../deploy/nginx.conf) 中的标记文件规则或 [Caddy](../deploy/Caddyfile) 中的 `@alias_marker` 与对应的 `handle` 合入已有配置。保留域名、证书、后台路径和上游端口。检查配置后再重载。镜像更新不会自动替换宿主机反代配置。
4. 在后台「发布」中点击「重新发布全部」。确认构建成功，再检查公开文章列表、归档和旧链接。旧链接应返回 301，直接请求其 `redirect.txt` 应返回 404。可在开发机运行 `bash test/alias-proxy.sh` 验证两个模板，需要 Docker。

收到 SIGTERM 或 SIGINT 后，服务停止处理新请求，等待在途请求和当前发布批次结束。已入队的任务留到下次启动。原生 Compose 的停止宽限期为 45 秒，长任务可能被强制中断。若看到 `interrupted`，先核对线上内容与数据库再决定是否重新提交。

共享状态中毒或发布线程意外退出时，服务会以非零状态退出。生产覆盖配置使用 `unless-stopped` 自动重启，单独的 `compose.native.yaml` 默认不重启。若反复退出，请检查服务日志和队列文件，保留原始队列以供核对。

新建 SQLite 库的时间默认值兼容 SQLite 3.40。已有库的建表语句保持原样。若在 Debian 12 上用旧客户端向原库插入记录，须显式填写所需的毫秒时间戳，推荐通过后台写入并保留历史。不要在旧库重跑建表脚本。

## 四阶段验收

| 阶段 | 核对内容 | 回退方式 |
| --- | --- | --- |
| 1. 评论 | 继续使用 blog_web。验证访客留言、楼中楼回复、审核、反垃圾和假后台记录。 | 停 Rust 评论服务，启用原评论服务。 |
| 2. 后台 | 继续使用 blog_admin。验证原密码和动态验证码、草稿、版本冲突、历史、定时发布、直推、图集与导入导出。 | 停 Rust 后台，恢复原后台并重新登录。 |
| 3. 静态发布 | 对照旧站的页面、资源、旧链接、搜索、订阅和 SEO。相邻不同文章最多 64 篇一起构建，未发布修改留在数据库里。 | 后台可切回保留的静态版本，后续发布仍以数据库为准。 |
| 4. 镜像 | 在隔离的数据库副本上检查权限、备份、Nginx 和内存上限，再决定是否切生产。 | 停试运行容器，保留原来的 Nginx、服务、镜像与定时备份。 |

同一个数据库和发布目录同时只运行一套写入服务。测试要使用独立副本。即使没有点发布，后台也会处理到期任务。还要关掉测试配置中的外发通知，并给测试用的直推接口换独立令牌。

## 构建与回归

从项目根目录运行。需要 Linux、Rust 1.85 或更新版本、Node.js 24、Python 3、libavif-bin 和 Docker。小硬盘服务器可直接拉取通过 CI 的镜像。

```sh
npm install --omit=dev --no-audit --no-fund
bash native/native-bundle.sh
```

工作流 `.github/workflows/native.yml` 为 amd64 与 arm64 分别构建，在隔离的 SQLite 和 PostgreSQL 15 上用真实 HTTP 请求进行测试。分支和 PR 只检查，进入 main 后才发布版本标签并更新 main 镜像。测试脚本会创建、更新和撤下文章，请勿给它传线上数据库。GitHub 上私有包需要有读取权限的账号登录 ghcr.io。

仅构建示例静态站、执行 SQLite 集成测试及性能测试可以运行以下命令。原生 `build` 命令必须设置 `BLOG_ORIGIN`，后台发布从 `site.origin` 读取域名。输出目录必须是新路径，前端打包会重建自己的输出目录。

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

## 单机 SQLite 演练

对新建的单机博客，SQLite 省去独立数据库服务。静态文章由 Nginx 直接提供。SQLite 使用 WAL，两个服务可以并发读取，同时只有一个写入者，等待锁的超时为 5 秒。两个服务都能修改整个数据库。需要评论账号最小权限、频繁并发写入或多机部署时建议继续用 PostgreSQL。

仅在独立演练机上使用上节的站点、配置和用户，跳过上节的 Compose 启动命令。两份 properties 都去掉原 db.* 配置，保留其他设置，加入以下两行。

```properties
db.engine=sqlite
db.file=/database/blog.sqlite
```

选一个专用的共享组，将其数字 GID 导出为 NATIVE_DB_GID。NATIVE_DB_DIR 指向站点以外、支持文件锁的本机磁盘目录。不要使用网络共享盘。以下初始化命令只用于新建空库，目录已存在时会停止。

```sh
(
  set -eu
  export NATIVE_DB_DIR=/var/lib/blog-native-trial
  : "${ADMIN_UID:?}" "${NATIVE_DB_GID:?}"
  sudo mkdir -m 0700 "$NATIVE_DB_DIR"
  sudo chown "$ADMIN_UID:$NATIVE_DB_GID" "$NATIVE_DB_DIR"
  sudo chmod 2770 "$NATIVE_DB_DIR"
  sudo install -o "$ADMIN_UID" -g "$NATIVE_DB_GID" -m 0660 /dev/null "$NATIVE_DB_DIR/blog.sqlite"
  docker compose -p blog-native -f compose.native.yaml -f compose.native-sqlite.yaml config --quiet
  docker compose -p blog-native -f compose.native.yaml -f compose.native-sqlite.yaml up -d --wait
)
```

后续管理沿用相同的环境变量和两个 -f 参数，停止时用 down。将备份配置 BACKUP_SQLITE 指向宿主机上的绝对文件路径，使用 deploy/backup.sh 做在线备份，另存媒体与配置。对备份运行 PRAGMA integrity_check 并在隔离目录恢复验证。运行中只复制主文件可能漏掉 WAL 中的写入。

## 从 PostgreSQL 迁移到 SQLite

Rust 服务在没有 PostgreSQL 连接参数时默认使用 SQLite，必须指定绝对路径 db.file。旧配置若含 db.user 等 PostgreSQL 参数，仍按原库连接。不要只删除旧库配置或指向空文件。迁移工具会生成两份独立配置，明确指定相同的 SQLite 文件并设置 db.requireExisting=true，缺库或空库会拒绝启动。

### 准备副本

先在隔离主机上执行。需要 Python 3.10+、SQLite 3.37+（含 JSON 函数）、与服务器兼容的 PostgreSQL 客户端、Docker Compose 和包含 trial-build 命令的本次 Rust 镜像。镜像应使用已核验的摘要。主机应有 blog、blog-comments 用户及一个独立共享组 blog-db。若组不存在，先用 sudo groupadd --system blog-db 创建。准备磁盘空间存放数据库备份、两份媒体、站点配置、SQLite 库及构建产物。保留异机备份和上一个版本的 Nginx 配置。

脚本默认读取 /srv/blog、/etc/blog 和本机 PostgreSQL 套接字。要求两份 properties 指向同一库，content/site.json 和 media 为真实路径。请检查旧库已具备项目所需的七张表。脚本使用 postgres 系统用户导出数据，遇到未知表或列会停止。不会替换线上文件、启动定时发布或对外发通知。

```sh
release=/var/lib/blog-sqlite-trial-01
sudo python3 deploy/to_sqlite.py prepare "$release" \
  --image "$NATIVE_IMAGE" --db-gid "$(getent group blog-db | cut -d: -f3)"
sudo python3 deploy/to_sqlite.py rollback-check "$release"
```

每次必须指定全新目录。backup 存放原配置、内容、媒体和同一事务快照的 blog.dump，包含敏感数据，不能公开。database/blog.sqlite 保留文章和版本 ID、发布关系、草稿、回收站、定时任务、评论回复、图集、主页历史、周报去重收据和访问记录。时间统一到毫秒。投稿来源文件单独复制。转换后逐表比较有序数据摘要，检查外键和数据库完整性，再断网构建发布版本并核对文章页和媒体。通过后生成 verified.json。失败时保留目录供排查，不能把半成品上线。

### 切换和回退

1. 先在隔离主机确认图集、评论、真实登录、定时任务和 Nginx。执行 up 会启动后台并处理到期任务，正式站演练只运行 prepare。演练机启动前关闭通知并隔离外部投稿。
2. 正式切换时暂停后台、评论、机器人和定时任务写入，停用能拉起旧服务的 Git 钩子，确认发布队列清空。保留 PostgreSQL 服务和原始数据。用全新目录重新执行 prepare，避免漏掉演练期间的修改。
3. 演练时使用下列命令启动新服务，生产切换请按下节启用自动重启和每日备份。先保留维护窗口，在 Nginx 将静态根目录指向新目录的 site/live，后台代理改到 127.0.0.1:18788，评论和假后台代理改到 127.0.0.1:18787。保留原域名、请求头、后台路径、重定向和 TLS，执行 nginx -t 后再重载。检查 Nginx 用户能读取发布文件。不要将整个迁移目录设为站点根目录。
4. 按下节核实每日备份和恢复能力，再开放写入。

```sh
sudo python3 deploy/to_sqlite.py up "$release"
curl -fsS http://127.0.0.1:18787/api/comments/health
```

回退前冻结写入。执行以下命令会在停止该目录的容器前后核对数据、备份、媒体、投稿来源和队列。通过后，手动恢复旧 Nginx、systemd、备份任务和钩子。若有新增写入，必须先保存 SQLite 在线备份和媒体并对账，不要直接切回旧库。工具不自动反向转换新增数据，也不自动修改 Nginx、systemd 或 PostgreSQL。单纯停止容器可用 down，所有宿主机数据保留。

```sh
sudo python3 deploy/to_sqlite.py rollback "$release"
```

### 生产启动与每日备份

仅用于已通过 prepare 的镜像目录。上面的 up 用于演练，默认不会自动重启。正式切换时先按上面的流程冻结旧站写入，重新 prepare 到全新目录，并把 release 变量指向这次的目录。下面的 production 代替首次 up。要求 Docker 已设为开机启动，宿主机有 blog 用户和 blog 组。不要在生产服务器运行测试脚本。

```sh
sudo install -D -m 0755 deploy/sqlite_backup.py /usr/local/lib/blog/sqlite_backup.py
sudo install -m 0644 deploy/blog-sqlite-backup@.service deploy/blog-sqlite-backup@.timer /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl is-enabled docker
sudo python3 deploy/to_sqlite.py production "$release"
timer=$(systemd-escape --path --template=blog-sqlite-backup@.timer "$release")
sudo systemctl list-timers --all "$timer"
sudo journalctl -u "${timer%.timer}.service" -n 30 --no-pager
curl -fsS http://127.0.0.1:18787/api/comments/health
```

production 先运行一次备份和恢复验证。失败时停止启动流程，请检查日志。成功后启用每日定时器，两个服务使用 unless-stopped。Docker 随系统启动后会恢复容器，手动停止的容器保持停止。此策略不处理进程仍存活的健康检查失败。该目录后续 up 沿用生产配置，down 只停容器，成功 rollback 还会停用此目录的定时器。旧 PostgreSQL 的备份任务独立保留，待回退窗口结束后再决定是否停用。不要同时让旧脚本写新目录。

定时器按服务器本地时间每天 04:00 起随机延迟最多 20 分钟，关机错过会补跑。快照文件名按 UTC 时间生成。数据库通过 SQLite 在线备份 API 读取已提交的 WAL 内容。每次把快照还原到临时数据库，检查数据库标识、外键、发布版本、表记录数及媒体摘要。保留最近 14 份数据库和最近 12 个月每月首份，图片和配置对象去重保存，不自动清理。监控磁盘容量和定时器失败记录。媒体和数据库取样时刻可能不同。

后台只读挂载本机 backups 目录。后台下载的 ZIP 使用当前媒体。需要按历史时间点恢复时，请保留整个 backups 目录，包含 db、manifests、media 和 objects。定期加密复制到异机，另外妥善保存 settings 下的密码哈希、双重验证配置、Nginx 配置和镜像摘要。默认仅在本机保存。可按 [R2 加密备份、一键更新和失败回滚](native-operations.md) 启用异机备份。数据库、图片和投稿来源含隐私数据，禁止将备份或恢复目录提供给 Nginx。

下面的命令用最近一份快照做独立恢复。恢复目录必须不存在。恢复前后都不替换当前数据库。

```sh
snapshot=$(sudo -u blog find "$release/backups/db" -name 'blog-*.sqlite' -type f | sort | tail -1)
sudo -u blog python3 -I /usr/local/lib/blog/sqlite_backup.py verify "$snapshot"
trial=$(sudo -u blog mktemp -d)
sudo -u blog python3 -I /usr/local/lib/blog/sqlite_backup.py restore "$snapshot" "$trial/restored"
```

恢复产物包括 database/blog.sqlite、site/media、site/content/site.json 和存在时的 site/.push-sources.json。请在隔离目录配齐原设置，按共享组要求设置数据库目录 2770、文件 0660 及属主，再用 trial-build 核对已发布文章和图片。恢复生产前停写、备份当前库、关闭两个容器，并用新的数据库目录，避免残留 WAL 与新库混用。不要将试恢复目录直接当作已验收的生产目录。

## 发布与边界

- Rust 进程共用原来的 .deploy.lock。构建先写新目录，最后核对版本并切换 live。普通错误会撤销数据库事务并恢复旧指针。进程被强杀、断电和数据库提交结果不确定时，必须人工核对 live、content 和已发布版本。后台将队列原子写入站点目录下的 `.native-queue.json`。重启会恢复排队任务，执行中的任务标记为 interrupted，核对实际结果后再决定是否重试。导入明细仅在进程内保留。
- 默认保留 5 个带原生清单的构建，可在后台配置中设置 native.keepBuilds，最少为 2。旧系统的构建目录会保留，首次切换前的 content 目录会保存在 .previous-版本号 下。站点目录与构建目录应在同一文件系统上，便于复用未变的页面和压缩文件。
- Rust 版不在失败时调用 Node.js，失败会保留旧站。旧镜像的 Node.js 自动回退继续有效。新引擎会读取已发布内容、更新全站索引，仍有随文章数量增长的开销。
- 上传支持 JPEG、PNG、WebP、GIF、AVIF 和受限 SVG。普通照片会处理方向和尺寸，AVIF 上传解码后存为 JPEG 或 PNG。大图按需生成 WebP、AVIF 和分享封面，缺少 avifenc 时跳过 AVIF。图集只接收位图。
- Markdown 或 ZIP 导入进入任务队列，可重写压缩包内的相对图片地址，包括思源导出的 assets。ZIP 请求上限 300 MiB，最多 5000 个条目，展开合计不超过 1 GiB。导出和备份使用临时文件，预留足够空间，未压缩文件合计上限 1 GiB。数据库快照和媒体可能来自不同时间点，继续保留异机备份和恢复演练。

## SQLite 和 PostgreSQL 发布对照

同一套 Rust release 发布流程，两种数据库分别写入相同的合成正文和初始发布版本。每个规模做一次全量，然后连续三次修改同一篇的正文。下表时间单位为秒，增量列取中位数，括号内为最短和最长值。测试运行期间有编译、容器和浏览器任务争用资源，不宜据此推算数据库吞吐量或线上延迟。

| 篇数 | SQLite 全量 | SQLite 增量 | PostgreSQL 15.20 全量 | PostgreSQL 增量 | 复用文章页 |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 500 | 10.03 | 0.69（0.65–1.57） | 8.37 | 0.87（0.65–1.46） | 499 |
| 1000 | 21.78 | 1.12（0.72–1.49） | 16.92 | 1.66（1.49–1.89） | 999 |
| 5000 | 32.16 | 4.80（4.66–6.16） | 43.39 | 13.06（10.20–37.18） | 4999 |

5000 篇换新库复测，SQLite 全量 45.10 秒，增量中位数 5.57 秒（4.70–10.08）。PostgreSQL 全量 48.88 秒，增量中位数 17.17 秒（11.77–22.86）。两轮均复用 4999 个文章页，尚未稳定达到 5 秒目标。

5000 篇初始导入后，SQLite 主文件约 39.4 MiB，PostgreSQL 的 pg_database_size 约 32.0 MiB。前者已执行 WAL 检查点，后者包含库内系统表。这些数字不含独立服务安装、集群其他库、数据库外的日志、备份、媒体和静态构建目录。

要复测，在上面的临时环境中设置 NATIVE_REPEATS=3 和 NATIVE_BENCH=5000 运行 test/native.py。默认使用临时 SQLite。测 PostgreSQL 还要安装 Python psycopg，设置 NATIVE_FIXTURE_PG_PORT 和 NATIVE_FIXTURE_PASSWORD。每次使用全新、已初始化 schema 且无文章的本地测试库，确保下一篇文章的 ID 为 1。不要在真实站点上运行。

## 早期版本性能记录

云开发环境使用 release 二进制、SQLite 和合成文章。通过 HTTP 提交任务，计时到后台报告完成。内存为单个后台进程的峰值 RSS，不含数据库、评论服务和 Nginx。

| 篇数 | 第一轮全量 / 改一篇 | 单独复测全量 / 改一篇 | 复测峰值 | 复用文章页 |
| ---: | ---: | ---: | ---: | ---: |
| 500 | 29.35 / 7.58 秒 | 5.08 / 0.63 秒 | 19.3 MiB | 499 |
| 1000 | 6.89 / 1.86 秒 | 11.65 / 5.60 秒 | 25.0 MiB | 999 |
| 5000 | 30.81 / 8.10 秒 | 29.64 / 3.65 秒 | 67.2 MiB | 4999 |

第一轮部分测试与镜像构建并行。两轮波动较大，尚未证明 5000 篇下增量发布稳定低于 5 秒。上线前应在服务器副本上使用实际图片和文章重复测量，包含变更标题、标签、链接等影响关联页面的场景。

## 和原版对照

使用同一个正式域名和同一份内容分别构建。以下命令接续上面的本地测试，使用新的临时目录。对照脚本检查最近文章的日期、阅读时长标记和箭头、robots.txt 规则、分享卡片字段、HTML 文件集合、标题、描述、canonical、结构化数据类型、旧二三级标题锚点、站点地图日期和 RSS 链接、GUID、分类。它不会比较所有正文、像素布局或真实搜索引擎收录情况。

```sh
SITE_BUILD_ENGINE=node BLOG_ORIGIN=https://example.org OUT_DIR="$work/legacy" node scripts/build.mjs
python3 test/native-compare.py "$work/legacy" "$work/site"
python3 test/native-pages.py "$work/site"
```

浏览器测试需要 Playwright 和 Chromium。它使用仓库里的 Markdown 示例文章，在移动窗口中检查折叠提示框、脚注跳转和返回、单图放大、堆叠图片切换及滚动到文末后请求评论。浏览器测试拦截评论请求，真实读写由 test/native.py 另测。超过 50 篇时可额外运行 `python3 test/archive.py "$work/site"` 复核翻页和跨页搜索。

### 已知差异和迁移前检查

- 后台沿用每 10 分钟内连续保存合并历史的规则，发布和导入会另存版本。恢复回收站文章会确认地址空闲并增加版本号。旧版浏览器登录会话不会迁移。
- 文件夹图集仅用于命令行构建，默认读取 CONTENT_DIR 下的 gallery，也可指定 GALLERY_DIR。支持 JPEG、PNG、WebP 和 AVIF，转为 JPEG 后透明度可能变化。缺少拍摄日期时尝试读取 EXIF 和文件名。后台从数据库读取图集，原先仅在 Git 里的照片要单独核对。
- 已接入图集刻度、堆叠图片、链接预览、静态代码高亮和 MathML。复杂 Markdown 嵌套、思源非图片附件、深色 SVG、分享裁剪和 RSS 阅读器显示仍需逐篇核对。中文字体按站点共用字和单页用字裁剪，详见[字体与代码块](site.md#字体)。
- 真实迁移时应使用 PostgreSQL 副本和独立媒体目录，复核文章地址、历史版本、定时任务、图片和评论，再检查真实 Nginx 下的登录、旧地址跳转和回退。试运行容器不能与原后台同时写入同一套数据。
