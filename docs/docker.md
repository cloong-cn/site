# Docker Compose 部署

适用于一台 Linux 服务器上的新站点。安装 Docker Engine 和 Docker Compose v2.24+。运行 `docker compose version` 确认版本。服务器无需单独安装 Node.js、Java、PostgreSQL 或 Web 服务器。以下命令都在仓库根目录执行。

## 部署到自己的域名

将一个域名的 A 记录指向服务器。如果有 AAAA 记录，确认 IPv6 也能到达服务器。为 Caddy 留出 TCP 80、443 端口并在防火墙放行。已有 Nginx、1Panel 等占用这些端口时先规划入口，避免中断其他网站。

```bash
bash deploy/compose.sh blog.example.com
```

替换为自己的域名，不加协议、端口或路径。首次运行在当前目录生成 `.env`，以后不会覆盖已有文件。脚本会构建镜像、初始化数据库、启动服务并等待健康检查。证书签发还取决于 DNS 和公网连通性。打开 `https://你的域名/` 和 `https://你的域名/blog/` 确认访问正常。使用哪个域名就解析哪个，无需额外配置 www。

## 仅在本机试用

没有 `.env` 时运行以下命令，访问 http://localhost:8080/ 。使用 localhost，登录会校验来源。此模式绑定本机，不接收外部周报。

```bash
docker compose up -d --build --wait
```

本机试用与同一目录的正式部署共用数据卷。要保留独立测试环境，可在另一个目录中使用不同的 Compose 项目名。

## 首次登录

在自己的终端运行以下命令，避免录屏、共享日志或转发输出。

```bash
docker compose run --rm --no-deps init cat /keys/login
```

把验证器密钥作为基于时间的密钥添加到手机验证器，使用 6 位动态验证码和密码登录输出的随机地址。密码和验证器密钥保存在私有 `keys` 卷，限制 Docker 和服务器管理权限。`/admin/` 是假登录入口。

默认优先使用 Rust 构建站点，失败时自动用 Node.js 重试一次。需要跳过 Rust 时，在 `.env` 设置 `SITE_BUILD_ENGINE=node` 并执行 `docker compose up -d --build --wait`。详见[构建引擎说明](engines.md)。

首次数据库没有文章。可从后台导入 Markdown 或 ZIP，检查内容后手动发布。首页初始资料来自 `content/site.json`。上线前请替换示例资料、项目和图片。静态页面构建成功后才切换，文章和上传图片持久化在 Docker 数据卷中。

## Grok 周报直推

正式 HTTPS 部署后，登录后台，打开「直推」，输入「Grok 周报」并点击「创建接口」。复制地址和只显示一次的令牌，分别存入任务平台的私密配置。无需改 `.env` 或重启容器。本机 HTTP 试用无法签发令牌。

按[请求示例](weekly.md#请求示例)发送 JSON。每期使用唯一的 `ai-weekly-` 开头的地址。重复发送会覆盖同名未发布草稿并取消旧排期，已发布文章返回 409。后台手动发布第一期后才会显示系列入口。

已有的 `BLOG_INGEST=true` 会在页面中显示为「配置文件接口」。该开关仅控制原配置令牌。重置令牌后请使用页面给出的新值，`/keys/grok` 不会同步更新。删除或重置旧接口后，重新启动不会重新启用同一旧令牌。管理记录随 `site` 卷保存。详见[接口管理](weekly.md#接口管理)。

## 运维与备份

```bash
docker compose ps -a
docker compose logs --tail=60 admin comments db web
docker compose down
docker compose up -d --wait
```

`init` 正常完成后显示 `Exited (0)`。`web` 提供静态文件和 TLS，两个 Java 服务共享它的网络空间，只在回环地址监听。数据库端口没有映射到宿主机。更新代码后运行 `bash deploy/compose.sh` 重新构建。若只改了 Caddy 模板，还应执行 `docker compose restart web admin comments`。

**不要执行 `docker compose down -v`**，它会删除文章、密钥等持久化数据。保持项目目录名或 `COMPOSE_PROJECT_NAME` 一致，否则 Compose 会寻找另一组卷。现有宿主机数据库、systemd 备份任务和媒体目录不会自动迁入。

数据卷不能代替备份。建议每天做异地加密备份。以下命令在暂停编辑和发布时执行，备份数据库、媒体、静态构建和密钥。备份含敏感信息，妥善保管并定期验证恢复。

```bash
set -e
umask 077
out="backup-$(date +%Y%m%d-%H%M%S)"
mkdir "$out"
docker compose exec -T db pg_dump -U postgres -d blog -Fc > "$out/blog.dump"
docker compose run --rm --no-deps -T init tar -czf - -C / keys srv/blog > "$out/files.tar.gz"
if test -f .env; then cp .env "$out/"; fi
```
