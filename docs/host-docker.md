# 保留 Nginx 和 PostgreSQL，迁移 Java 服务

本方案用于按[源码部署指南](deploy.md)安装的 Linux 旧站。用独立的 [Compose 文件](../compose.nginx.yaml)运行后台和评论，仍由宿主机 Nginx 提供 HTTPS 和静态文件。容器使用宿主机网络，后台和评论只监听 `127.0.0.1:8788` 和 `127.0.0.1:8787`，继续通过回环地址连接原 PostgreSQL。无需开放数据库端口。

**不要运行新站的 `deploy/compose.sh`**。后续操作都用 `deploy/host.py`。它只管理 `blog-host` 项目和旧站的两个 systemd 服务。切换不会初始化、复制或覆盖生产数据库，也不会重置登录、评论盐值和直推令牌。

## 迁移前核对

- 适用于 Ubuntu 24.04 等使用 systemd 的 Linux，Python 3.9+、GNU tar、PostgreSQL 客户端、Docker Engine 和 Compose v2.24+。使用本机默认 Docker 上下文，禁用用户命名空间重映射。确认当前登录账号可使用 sudo。可先匿名读取公开镜像。若拉取提示需要认证，使用有包读取权限的账号执行 `sudo docker login ghcr.io`，在密码提示处输入带 `read:packages` 的 classic PAT。不要将令牌写进命令、脚本或日志。
- 原来的 `blog-admin` 和 `blog-comments` 正在运行，用户分别是 `blog`、`blog-comments`。配置为 `/etc/blog/admin.properties` 和 `comments.properties`，使用模板的单行写法，数据库密码保存在各自的配置文件里。仅使用环境变量提供密码的站点需先安全地配置凭据。
- 两个服务均连接同一台本机 PostgreSQL，`db.host=127.0.0.1`。系统用户 postgres 能通过 `/var/run/postgresql` 的同端口套接字访问同一实例。确认库名、表结构与当前版本兼容，尤其是历史版本、相册和周报表。此脚本不升级表结构。
- Nginx 继续使用原证书、后台秘密路径、反向代理和 `/srv/blog/live`。确认首页、旧文、评论和后台原本可用。要求已有 `builds/`、`content/`、`media/`、`src/`、`.ssh/`、`repo.git/`、`.deploy.lock`，且 `live` 指向 `builds/` 中的一个版本。使用外部媒体目录、符号链接、其他端口或定制 systemd 单元时，先适配并在副本上验证。
- 单独保存原部署的源码、JAR、服务文件、证书及外部资源。不要卸载原 Java、Node.js 或 PostgreSQL。先做[异机备份和恢复演练](deploy.md#备份)，确认能恢复，再安排切换。Docker 镜像只应来自可信仓库，后台容器对原站数据有写权限。
- 用 `df -h / /srv/blog /var/backups` 和 `docker system df` 检查空间。每次迁移或手动备份都写一份完整快照，脚本不会自动删除。小盘服务器优先把快照写入已挂载的外置存储。先用 `findmnt` 确认挂载有效，使用仅 root 可读的目录。

## 资源和权限

预检要求 Docker 支持内存、交换空间和进程数限制。容器沿用服务账号各自的 UID 和主组 GID，脚本不假设它们相等。配置文件由 root 持有，权限为 0640，所属组分别对应 blog 和 blog-comments。预检不修改这些文件的权限。

| 服务 | JVM 最大堆 | 容器内存上限 | 任务数上限 | 文件描述符上限 |
| --- | ---: | ---: | ---: | ---: |
| 后台 | 128 MiB | 1 GiB | 512 | 4096 |
| 评论 | 128 MiB | 300 MiB | 256 | 4096 |

后台上限覆盖 Java、Rust、Node.js 和图片处理子进程。两个容器的 `memswap_limit` 分别等于自己的 `mem_limit`，Docker 不会再分配额外的交换额度。上限不代表预留内存。先用 `free -h`、`docker stats --no-stream` 核对其他应用和交换区的占用，选低峰期试发布。切换后检查实际限制和 OOM 记录。保留原有 `blog-backup.timer`，无需修改 PostgreSQL 的监听地址或 pg_hba.conf。

## 检查与切换

在独立、可信、仅管理员可修改的项目副本里运行，避免从旧站可写的 `/srv/blog/src` 执行 root 脚本。只需保留 `compose.nginx.yaml` 和 `deploy/host.py` 的相对路径。默认固定到 [ca88b74 的双架构镜像](https://github.com/cloong-cn/site/actions/runs/50610047206)，本机缺少时才拉取。需要其他版本时，给 check 和 migrate 传入相同的 `--image ghcr.io/cloong-cn/site@sha256:完整摘要`。功能分支只运行迁移检查，不会上传镜像。

迁移脚本只切换旧钩子的执行权限，不会升级其内容。迁移前从同一份可信的分支副本取出 [post-receive](../deploy/post-receive)，对比已安装版本。

```bash
hook=/srv/blog/repo.git/hooks/post-receive
bash -n deploy/post-receive
sudo diff -u "$hook" deploy/post-receive
```

`diff` 返回 1 表示存在差异。如果有本机定制，先合并并检查差异。只在确认可以替换、尚未迁移且没有 Git 推送时，备份旧钩子并安装新版。

```bash
sudo test ! -e /var/lib/blog-host/systemd.json &&
  sudo install -m 600 "$hook" "/root/post-receive.$(date +%Y%m%d-%H%M%S).bak" &&
  sudo install -o blog -g blog -m 755 deploy/post-receive "$hook" &&
  sudo cmp "$hook" deploy/post-receive
```

新版在拿到发布锁后检查 `/var/lib/blog-host/systemd.json`，只要记录存在就跳过检出、构建和 systemd 重启。状态目录允许穿过，记录只供 root 读取。脚本仍会停用已安装的旧钩子，回滚时恢复其权限。

```bash
sudo python3 deploy/host.py check
```

检查会按需拉取镜像、准备缓存及只读链接，运行 `nginx -t` 和两个容器的 Java 数据库自检，检查账号、发布锁、权限、备份空间并列出各表行数。自检保留数据库错误原因，过滤后台地址。随后在 `/app/.cache` 的临时目录里对已导出的内容分别执行 Rust 和 Node.js 试构建，Rust 自动回退也视为试构建失败。临时输出用完清理，不切换 live。检查会占用 CPU、内存、缓存和临时磁盘空间，建议在低峰期运行。它不会停掉现有服务。核对行数与预期相符，遇到意外的空库务必先查清原因。

**在维护窗口执行迁移。** 等后台队列完成，暂停外部推送、定时发布和旧仓库推送，提醒编辑保存草稿，临时限制后台与评论写入。脚本不会替你改 Nginx 规则。切换期间动态接口短暂不可用，原静态页面继续由 Nginx 提供。

```bash
sudo python3 deploy/host.py migrate
sudo python3 deploy/host.py status
```

使用外置备份盘时，为 check、migrate、backup 各自追加 `--backup-dir /mnt/backup/blog`。自定义目录需预先创建。

1. 重做检查。迁移、单独备份和手动回滚都会在停止服务前独占发布锁，锁忙就退出，拿到后一直持有到操作或失败回切完成。迁移时记录原服务自启状态和 Git 部署钩子权限。暂停旧站部署钩子，禁止原服务开机时抢占端口，停止两个 Java 进程。
2. 持有发布锁，备份并校验数据库、内容、图片和配置。备份失败时尝试重启原服务。
3. 按原账号的 UID 和 GID 启动两个容器，等待健康检查，再在两个运行中的容器里分别执行一次数据库自检，核对数据库行数。端口健康检查本身不代表数据库可用。启动或连接失败、发现行数减少时，尝试自动切回 systemd。
4. 保留原 `live` 及历史版本。试构建不会替换现有网页。容器内用只读挂载指向镜像的代码，宿主机原有源码不变。后续发布使用预编译 Rust，失败自动回退 Node.js。

确认两个服务均为 healthy。逐项核对旧文和图片、草稿和历史、相册、评论和回复、登录与验证器、直推记录。用一篇测试文章验证上传、发布、原域名访问和评论审核，再恢复写入。数据库行数和健康检查不能代替这一步。旧站原本的备份定时器仍可沿用，确认它继续备份正确的数据库和媒体目录。

## 单独备份

```bash
sudo python3 deploy/host.py backup
```

在原 systemd 模式和迁移后的 Docker 模式下都可运行。与迁移一样，先排空任务并暂停写入。脚本会短暂停止两个应用服务，备份结束或出现异常时尝试启动原服务。日常不停机备份仍可使用原 [backup.sh](../deploy/backup.sh)。

默认快照位于 `/var/backups/blog-host/时间戳-随机后缀/`。仅使用成功输出且有 `SHA256SUMS` 的快照。备份含密钥、私人草稿和数据库信息，需加密异地保存。

| 文件 | 内容和验证方法 |
| --- | --- |
| `blog.dump` | 整库 pg_dump 自定义格式。脚本用 pg_restore 读完整个归档，不向生产库执行 SQL |
| `files.tar` | 上传原图、已导出的内容、可选的 .push-sources.json、/etc/blog 和 /etc/nginx。打包后与原文件比较 |
| `counts.json` | 文章、文章版本、主页版本、相册、评论、周报及假登录访问记录（trap_hit）行数 |
| `SHA256SUMS` | 在快照目录运行 `sha256sum -c SHA256SUMS` |

恢复演练要在隔离环境进行。用相同的大版本、角色和独立的空数据库执行 `pg_restore --exit-on-error -d blog_test blog.dump`，将 `files.tar` 解压到空目录。按记录比对表行数、抽查正文、评论和原图。整库转储不含集群级登录角色，tar 不跟随外部链接，不含站点构建历史、程序、systemd 单元或独立的证书目录。

## 回滚到原服务

等发布结束、暂停写入。执行以下命令，无需访问镜像仓库。

```bash
sudo python3 deploy/host.py rollback
sudo systemctl status blog-admin blog-comments
```

脚本停止并移除本方案的两个容器，按原记录恢复 systemd 自启设置、服务和 Git 钩子权限。两个版本用的是同一个数据库和文件目录，因此回滚保留切换后新写的记录、图片和当前静态版本。它不会撤销误删、修复损坏数据或降级数据库结构。若需要恢复历史数据，先另存现状并在隔离库比对，再决定怎样合并。

意外断电或自动回切失败时，保留 `/var/lib/blog-host/systemd.json` 和所有快照。先检查 `status`、`systemctl status blog-admin blog-comments` 和端口占用，排除故障后重试 rollback。不要让两套后台同时处理定时发布。不要执行 `docker compose down -v` 或直接把旧快照灌回原库。
