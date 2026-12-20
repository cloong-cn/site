# 服务器部署与运维

如果希望用一条命令启动博客、Java 后台、评论和 PostgreSQL，请使用 [Docker Compose 部署](docker.md)。下文适用于直接在宿主机安装服务。

[返回首页](../README.md) · [SQLite](#sqlite) · [PostgreSQL](#postgresql) · [服务配置](#4-配置两个服务) · [备份](#备份) · [恢复](#恢复) · [日常运维](#日常运维)

本指南适用于在一台 Linux 服务器上运行编辑后台和评论服务。只需要静态文件时，按[纯静态部署](../README.md#纯静态部署)操作即可。

## 工作方式

- **发布文章**　后台将已发布的内容导出到临时目录，由 [build-site.sh](../deploy/build-site.sh) 优先调用 Rust 生成静态页面，失败时自动改用 Node.js 重试一次。构建成功后切换 `/srv/blog/live`，失败时保留线上页面。
- **部署代码**　向服务器的 Git 仓库推送 `main`，钩子用 `/srv/blog/content` 中的已发布内容重新构建。GitHub 上的仓库和服务器仓库相互独立。
- **访问网站**　Nginx 或 Caddy 从 `/srv/blog/live` 提供静态页面，把评论和后台接口转发到本机的两个 Java 服务。后台或数据库停机时，已发布页面仍可访问。

## 发布性能和搜索引擎

- 相邻的手动和定时文章发布可共用一次构建。空闲时首个任务最多等 300 毫秒，每批最多 64 篇。再次发布同一篇文章、撤下、删除或回滚会分隔批次。每篇保留自己的任务编号和文章链接。已改动的旧版本会跳过并单独报错。整批构建失败时，有效文章仍保留原来的线上版本。
- 每次都生成独立的版本目录。后台仍需导出已发布内容并计算链接、归档和字体，未变的文章可以复用 Markdown、页面和字形信息。最终内容一致时从上一版硬链接页面和预压缩文件。请勿直接编辑版本目录，包括旧版本，修改会影响共享同一文件的版本。单次设置 `SITE_FULL_BUILD=1` 可跳过文章和页面缓存及硬链接复用。字体和图片仍使用已有缓存。
- 文章缓存和发布快照位于源码目录的 `.cache/`，只保留最近一次构建的内容。不要把它放进公开站点目录或加入版本控制。清除缓存后可重新生成。
- Docker 通过站点设置传入 `BLOG_ORIGIN`。直接安装时，后台发布默认使用 `site.origin`，代码部署钩子需设置 `BLOG_ORIGIN` 或在 `site.config.mjs` 中设置相同的正式域名。部署后运行 `deploy/check.sh` 检查 canonical、robots.txt 和 sitemap.xml。文章包含 BlogPosting 和面包屑结构化数据。
- 更新已有部署时，需同时更新后台服务、构建脚本和 [Caddy](../deploy/Caddyfile) 或 [Nginx](../deploy/nginx.conf) 中的 `article_alias` 规则。只把带有构建生成的 `redirect.txt` 的旧文章地址转给后台，保留查询参数，返回 301。未启用这条规则的静态托管仍使用 HTML 跳转页。
- 归档每页 50 篇，搜索或按标签筛选时加载全站标题、摘要和标签索引。周报每页最多 12 周。每个分页有独立地址，进入站点地图。相对路径的离线预览将归档放在同一页，无需联网读取索引。

### 复测发布性能

在安装依赖的仓库根目录执行 `python3 test/publish-bench.py`。脚本用临时目录分别生成 500 和 1000 篇中文文章。每组先构建一次，再进行三轮单篇正文修改、增量构建和完整构建。固定 RSS 构建时间以逐文件比对内容，并检查旧版本、分页、索引和结构化数据。耗时来自构建脚本，未计入数据库导出、排队和上线切换。执行 `python3 test/publish-changes.py` 另测改名、删除、交叉链接和周报分页。

## 部署前准备

以下示例在一台全新的 Ubuntu 24.04 服务器上使用 systemd 和 sudo。准备好域名和 SSH 登录密钥，把根域名和 `www` 解析到服务器。命令里的 `服务器IP`、`你的用户名`、`yourname.dev` 和公钥文件名按实际情况替换。

- 推荐安装 Rust 1.85+ 和 Cargo，或提前编译 Rust 引擎。参阅[引擎切换与自动回退](engines.md)。
- 系统安装 Node.js 20.9+ 和 npm。Git 钩子与 systemd 都要能在系统路径中找到它们。可按 [Node.js 安装指南](https://nodejs.org/en/download)安装。
- 安装 Git、JDK 21 和命令行工具。Web 服务器选择 [Caddy 2.11+](https://caddyserver.com/docs/install) 或 Nginx。选择 PostgreSQL 时还需安装 PostgreSQL 14+。
- 在项目的 `site.config.mjs` 中设置正式 `url`，保留 `admin.enabled` 和 `comments.enabled` 为 `true`，把站点配置提交到要部署的 `main` 分支。
- 只对外开放 SSH、HTTP 和 HTTPS。端口 4321、5432、8787、8788 仅在本机使用。启用 HTTPS 后再登录后台。

```bash
sudo apt update
sudo apt install git curl openssl openjdk-21-jdk-headless
node -v
npm -v
javac -version
```

## 1. 创建服务账号和目录

在服务器执行。`blog` 运行构建和后台，`blog-comments` 单独运行评论服务。

```bash
sudo useradd --system --user-group --home-dir /srv/blog --shell /usr/bin/git-shell blog
sudo useradd --system --user-group --no-create-home --shell /usr/sbin/nologin blog-comments
sudo install -d -o blog -g blog -m 755 /srv/blog /srv/blog/acme /opt/blog
sudo install -d -o root -g root -m 755 /etc/blog /srv/blog/.ssh
sudo -u blog git init --bare /srv/blog/repo.git
```

## 2. 安装部署钩子并推送代码

在本地仓库根目录，把[部署钩子](../deploy/post-receive)和允许部署的 SSH **公钥**复制到服务器。持有对应私钥的人可以推送代码并以 `blog` 身份运行构建。

```bash
scp deploy/post-receive 你的用户名@服务器IP:post-receive
scp ~/.ssh/id_ed25519.pub 你的用户名@服务器IP:blog-deploy.pub
```

在服务器安装这两个文件。以下命令适用于首次安装。

```bash
sudo install -o root -g root -m 644 ~/blog-deploy.pub /srv/blog/.ssh/authorized_keys
sudo install -o blog -g blog -m 755 ~/post-receive /srv/blog/repo.git/hooks/post-receive
```

回到本地，添加名为 `server` 的远端并推送。

```bash
git remote add server blog@服务器IP:/srv/blog/repo.git
git push server main
```

钩子把代码检出到 `/srv/blog/src`，安装依赖，生成页面，编译服务。首次推送时 systemd 服务还未安装，提示需要重启属于正常情况。在服务器确认以下两个文件存在后继续。

```bash
ls -l /srv/blog/live/index.html /opt/blog/blog-server.jar
```

## 3. 选择数据库

只执行以下一个分支，再继续第 4 步。后台和评论服务要指向同一个库。更改 `db.engine` 不会搬迁数据。跨库转移文章可用[文章 ZIP](editor.md#导入和导出)，评论、历史版本及其他数据需要单独迁移。

### SQLite

适用于同一台机器、同一块本地磁盘上的两个 Java 服务。SQLite 使用 WAL，写入会串行执行。
**权限差异**很重要。两个服务必须都能读写同一份文件，评论服务进程也就能访问文章草稿、作者数据和历史记录。
如果需要让公网评论服务只能操作特定的表和列，建议保留 PostgreSQL。数据库目录应放在网站公开目录之外，避免放到网盘或网络文件系统。

```bash
cd /srv/blog/src/server
sudo apt install curl acl python3
sudo -u blog sh sqlite-driver.sh
sudo install -m 644 build/sqlite-jdbc.jar /opt/blog/sqlite-jdbc.jar

sudo groupadd --system blog-db
sudo usermod -aG blog-db blog
sudo usermod -aG blog-db blog-comments
sudo install -d -o root -g blog-db -m 2770 /var/lib/blog-db
sudo setfacl -d -m u::rwx,g::rwx,o::--- /var/lib/blog-db
# 首次部署时用后台账号创建空文件，已有文件不会被覆盖
sudo -u blog sh -C -c 'umask 007 && : > /var/lib/blog-db/blog.sqlite'
for service in blog-admin blog-comments; do
  sudo install -D -m 644 sqlite.conf "/etc/systemd/system/$service.service.d/sqlite.conf"
done
sudo systemctl daemon-reload
```

`sqlite-driver.sh` 下载指定版本的 Xerial SQLite JDBC 并校验 SHA-256。驱动和 `blog-server.jar` 放在同一目录，启动命令保持不变。
在第 4 步将 `admin.properties` 和 `comments.properties` 中的数据库配置都换成下面两行，其他登录、站点地址、限流等配置照常填写。

```properties
db.engine=sqlite
db.file=/var/lib/blog-db/blog.sqlite
```

先运行第 4 步的两条 `check` 命令。连接空文件时会初始化表结构，已有其他应用数据的文件会被拒绝。

跳到[第 4 步](#4-配置两个服务)。两个服务都不需要数据库密码。

### PostgreSQL

在服务器安装 PostgreSQL。以下命令使用 Ubuntu 的默认版本，在新实例中创建 `blog` 库和角色。已有同名数据库时，请先核对用途并备份。

```bash
sudo apt install postgresql
sudo systemctl enable --now postgresql
cd /srv/blog/src/server
sudo -u postgres psql -f schema.sql
sudo -u postgres psql -c '\password blog_web'
sudo -u postgres psql -c '\password blog_admin'
```

为两个角色分别设置不同的强密码。`blog_web` 只能读取评论所需的公开字段、添加评论和记录假登录页访问。`blog_admin` 可编辑文章、管理站点和审核评论。详见[建库脚本](../server/schema.sql)。

用 `sudo -u postgres psql -Atc 'SHOW hba_file'` 找到 `pg_hba.conf`。在第一条 `host` 规则之前添加以下内容，保存后执行 `sudo systemctl reload postgresql`。

```
host    blog    blog_web                127.0.0.1/32    scram-sha-256
host    blog    blog_admin              127.0.0.1/32    scram-sha-256
host    all     blog_web,blog_admin     all             reject
```

## 4. 配置两个服务

从[评论模板](../server/comments.example.properties)和[后台模板](../server/admin.example.properties)创建配置。真实配置只放在服务器上。

```bash
cd /srv/blog/src/server
sudo install -m 640 -o root -g blog-comments comments.example.properties /etc/blog/comments.properties
sudo install -m 640 -o root -g blog admin.example.properties /etc/blog/admin.properties
```

用 `sudoedit` 编辑这两个文件。两边的 `site.origin` 都填正式地址，例如 `https://example.com`，不带路径。保留回环监听地址，线上保持 `admin.cookieSecure=true`。

| 配置 | SQLite | PostgreSQL |
| --- | --- | --- |
| 两个文件中的 `db.*` | 替换为 [SQLite](#sqlite) 的两行配置 | 保留 `db.engine=postgres`，按实际填写主机、端口和库名 |
| `comments.properties` | 无需密码 | `db.user=blog_web` 和对应的 `db.password` |
| `admin.properties` | 无需密码 | `db.user=blog_admin` 和对应的 `db.password` |

在服务器终端逐条执行下面的命令。将第一条的输出填入评论配置的 `security.ipSalt`。其余三条分别生成后台的密码摘要、验证器密钥和随机登录路径，将输出的对应配置行填入后台配置，并设置 `owner.name`。妥善保管验证器密钥和登录地址。

```bash
java -jar /opt/blog/blog-server.jar random-salt
java -jar /opt/blog/blog-server.jar hash-password
java -jar /opt/blog/blog-server.jar totp-setup
java -jar /opt/blog/blog-server.jar random-path
```

用两个服务的实际运行账号检查配置和数据库连接。

```bash
sudo -u blog-comments env LANG=C.UTF-8 java -jar /opt/blog/blog-server.jar comments check --config /etc/blog/comments.properties
sudo -u blog env LANG=C.UTF-8 java -jar /opt/blog/blog-server.jar admin check --config /etc/blog/admin.properties
```

可选的 [AI 周报自动收稿](weekly.md)默认关闭。直推草稿无需迁移。已有 PostgreSQL 库启用 Gmail 导入前需要执行 [周报迁移脚本](../server/upgrade-weekly.sql)。

## 5. 启动服务

```bash
sudo cp /srv/blog/src/server/blog-comments.service /srv/blog/src/server/blog-admin.service /etc/systemd/system/
sudo systemctl daemon-reload && sudo systemctl enable --now blog-comments blog-admin
systemctl status blog-comments blog-admin       # 都应该是 active (running)
```

服务启动后应显示 `active (running)`。更新 Java 代码后，若钩子提示需要手动重启，执行 `sudo systemctl restart blog-comments blog-admin`。

## 6. 配置 HTTPS 和反向代理

在服务器上选择一个模板。将其中的 `yourname.dev` 全部替换为正式域名，将 `ADMIN_PATH` 全部替换为 `admin.path` **去掉开头斜杠**后的值。请勿将替换后的配置提交到仓库。

- **Caddy**　将 [Caddyfile](../deploy/Caddyfile) 的内容配置到 `/etc/caddy/Caddyfile`。运行 `sudo caddy validate --config /etc/caddy/Caddyfile`，通过后执行 `sudo systemctl reload caddy`。Caddy 自动申请和续期证书。
- **Nginx**　使用 [nginx.conf](../deploy/nginx.conf)。按文件开头说明，先启用 80 端口的验证配置，用 Certbot 申请证书，再安装完整配置到 `/etc/nginx/conf.d/site.conf`，执行 `sudo nginx -t && sudo systemctl reload nginx`。

模板将 `/api/comments` 转发到 `127.0.0.1:8787`，后台接口转发到 `127.0.0.1:8788`。`/_admin/` 和 `/_trap/` 应返回 404。`/admin/` 是[假登录页](editor.md#假后台)，真正的登录入口是 `https://你的域名/随机路径/`。

## 7. 上线检查

先按[备份](#备份)启用定时任务并生成首份备份。然后在服务器运行自检。

```bash
sudo bash /srv/blog/src/deploy/check.sh
```

检查失败项和提醒，确认首页、博客和评论服务可访问。用管理密码和验证器登录，创建或导入文章，发布后在未登录的浏览器中打开文章链接。首次部署的文章列表为空，需要示例时可从 [content/blog/](../content/blog/) 选择 Markdown 导入。

## 备份

每天凌晨备份数据库和上传的图片，默认存放在 `/srv/blog/backups`。数据库保留最近 14 份，并保留最近 12 个月中每月的第一份。另行安全保存 `/etc/blog/` 和 Web 服务器配置。

**SQLite** 用户先用 `sudoedit /etc/blog/backup.conf` 加入以下一行，路径与 `db.file` 一致。脚本通过 Python 的在线备份接口读取已提交的数据，包括仍在 WAL 中的写入。**PostgreSQL** 用户无需设置 `BACKUP_SQLITE`，默认由 `postgres` 用户执行 `pg_dump`。

```sh
BACKUP_SQLITE=/var/lib/blog-db/blog.sqlite
```

备份服务以 root 运行，`backup.conf` 只允许 root 修改。两种数据库都执行以下命令。

```bash
sudo install -m 755 /srv/blog/src/deploy/backup.sh /usr/local/sbin/blog-backup
sudo cp /srv/blog/src/deploy/blog-backup.service /srv/blog/src/deploy/blog-backup.timer /etc/systemd/system/
sudo systemctl daemon-reload && sudo systemctl enable --now blog-backup.timer
sudo systemctl start blog-backup && journalctl -u blog-backup -n 20     # 现在就备份一次，看看结果
```

检查 `/srv/blog/backups/db/` 下的 `.dump` 或 `.sqlite` 文件和 `/srv/blog/backups/media/` 图片目录。可从后台「发布」下载备份 ZIP，保留一份异地副本。使用 rclone 时，先为 root 配置加密远程，再在 `backup.conf` 中设置 `RCLONE_REMOTE=远程名:blog`。服务启用了 `ProtectHome=yes`，请将 rclone 配置放在服务可读的目录，并在 `backup.conf` 中用 `export RCLONE_CONFIG=/etc/blog/rclone.conf` 指定实际文件。

## 恢复

请先在隔离环境验证备份。恢复生产库会覆盖当前内容。先保存现有数据库和图片，停止后台、评论服务及备份计时器，确认没有写入后再操作。

- **SQLite**　将数据库文件及同名 `-wal`、`-shm` 文件一起移到安全位置。将快照复制到 `db.file`，设置属主和组为 `blog:blog-db`，权限为 `660`。
- **PostgreSQL**　准备好第 3 步中的角色和数据库。在解压目录将下面命令中的文件名换成实际备份名，确认目标库后执行。重定向由当前用户读取备份文件。

```bash
sudo -u postgres pg_restore --exit-on-error --clean --if-exists -d blog < blog-YYYYMMDD-HHMMSS.dump
```

还原图片目录，启动服务和备份计时器，然后在后台「发布」点击「重新发布全部」。检查文章、图集和评论。

```bash
sudo cp -a media/. /srv/blog/media/
sudo chown -R blog:blog /srv/blog/media
sudo systemctl start blog-comments blog-admin blog-backup.timer
```

## 日常运维

- 执行 `git push server main` 部署已提交的代码。推送到 GitHub 的 `origin` 不会直接更新这台服务器。部署钩子和备份脚本使用安装后的副本，修改后需分别重新安装。
- 在后台「发布」可切换最近 5 个构建版本。单篇文章可从「更多 → 历史版本」恢复。切换构建只影响公开页面。
- 用 `journalctl -u blog-admin -f` 或 `journalctl -u blog-comments -f` 查看日志。修改配置后重启相应服务并运行自检。
- 更换验证器或重设管理密码时，重新运行第 4 步的相应命令，更新 `admin.properties` 并重启后台。更改登录路径时还要同步修改并重载反向代理。
- 维护已有 PostgreSQL 实例时，先核对表结构。缺少图集表或定时发布字段时，对照 [图集脚本](../server/upgrade-albums.sql) 和 [定时发布脚本](../server/upgrade-schedule.sql) 处理。新建库已包含这些结构。

## 回归测试

在仓库根目录运行以下命令。存储测试使用临时 SQLite 文件，覆盖草稿、定时发布、版本冲突、事务回滚、图集和回收站。

```bash
node --test test/*.mjs
sh server/build.sh
sh server/sqlite-driver.sh
javac -encoding UTF-8 -cp server/build/blog-server.jar -d server/build/test server/test/*.java
java -ea -cp server/build/blog-server.jar:server/build/test blog.server.WeeklyTest
java -ea -cp server/build/blog-server.jar:server/build/test blog.server.IngestTest
java -ea -cp server/build/blog-server.jar:server/build/test blog.server.ImportTest
java -ea -cp server/build/blog-server.jar:server/build/test blog.server.StorageTest
```

要用相同测试检查 PostgreSQL，可在 `IngestTest` 或 `StorageTest` 命令末尾加上**专用空测试库**的配置文件路径。两项测试各自使用独立空库，须已用 `server/schema.sql` 建表，测试会写入数据。
