# 全 Rust 生产站的 R2 备份与镜像更新

适用于 [to_sqlite.py production](native.md#生产启动与每日备份) 已验收的目录。继续使用原来的 Nginx、SQLite、端口和宿主机媒体。旧 Java 或 systemd 站点请先按迁移文档演练，不能直接运行更新命令。

## 接入 Cloudflare R2

1. 在 R2 创建私有存储桶，关闭公开访问。创建仅允许访问这个桶的 S3 对象读写凭据。使用 R2 的 Access Key ID、Secret Access Key 和桶对应的 S3 Endpoint。不要用 Cloudflare 全局 API Key。不同博客使用不同目录。
2. 在主机安装 rclone。用下列命令在服务器本机交互配置，不把密钥写入命令、仓库、聊天或容器环境。第一份远端命名为 r2，选择 s3、Cloudflare、region auto 和实际 Endpoint，设置 no_check_bucket=true。第二份命名为 blog-crypt，选择 crypt，路径用 r2:你的桶/site-v1，开启 standard 文件名加密和目录名加密，生成独立强密码与盐。配置结构参考 [r2.conf.example](../deploy/r2.conf.example)。示例占位值不能直接使用。

```bash
sudo install -d -m 0700 /etc/blog-r2
sudo rclone config --config /etc/blog-r2/rclone.conf
sudo chmod 0600 /etc/blog-r2/rclone.conf
sudo rclone --config /etc/blog-r2/rclone.conf lsd r2:你的桶
```

**先在异机密码库保存 crypt 密码、盐及配置副本。** rclone 配置里的密码是可还原的，丢失密钥将无法解密备份。另存两份服务 properties、Nginx 配置、镜像摘要和运维脚本。自动上传范围包括 SQLite 快照、媒体、站点 JSON、存在时的投稿来源和恢复清单，不上传宿主机登录配置、私钥或整个服务器。

### 启用并验证每日任务

在已审核的仓库根目录执行，替换 release 为当前生产目录。使用与该目录对应的 systemd 实例，避免演练数据进入生产桶。主机需支持 LoadCredential 和 %d。备份服务以 blog 用户运行，systemd 将凭据临时交给本次任务。

```bash
set -eu
release=/var/lib/blog-sqlite-production
service=$(systemd-escape --path --template=blog-sqlite-backup@.service "$release")
timer="${service%.service}.timer"
sudo install -D -m 0755 deploy/sqlite_backup.py /usr/local/lib/blog/sqlite_backup.py
sudo install -m 0644 deploy/blog-sqlite-backup@.service deploy/blog-sqlite-backup@.timer /etc/systemd/system/
sudo install -D -m 0644 deploy/blog-r2.conf "/etc/systemd/system/$service.d/r2.conf"
sudo systemctl daemon-reload
sudo systemctl start "$service"
sudo journalctl -u "$service" -n 20 --no-pager
sudo cat "$release/backups/offsite.ok"
sudo systemctl enable --now "$timer"
sudo systemctl list-timers --all "$timer"
```

确认日志中显示“异机备份已回读校验”，且 offsite.ok 为本次 UTC 快照名。没有安装 R2 配置时继续使用本机备份。每日当地时间 04:00 起随机延迟最多 20 分钟。文件先在本机验证，然后经 crypt 加密上传并回读比对，最后写入清单并读回核对。传输失败时任务报错，保留本次本机快照，成功标记维持上次时间，暂停本轮旧快照清理。修复配置后重新启动该 service 生成新一份备份。监控磁盘和失败任务，特别留意长期网络故障。

R2 上传不执行 sync、delete 或远程清理。本机保留策略不影响 R2。相同媒体和配置按已有对象复用，快照按次保存。每次校验会读取本次快照关联的所有对象，注意请求数和流量。可在 R2 配置对象锁保护历史版本。不要按整个前缀的文件年龄自动删除，旧图片仍可能被新快照引用。

### 从 R2 独立恢复

在隔离目录或另一台机器上准备同一份 crypt 配置、rclone 和脚本。下例先列出已提交的快照，再手动选一份。保留足够空间用于临时下载和恢复副本。目标目录必须不存在。

```bash
sudo env BLOG_R2_CONFIG=/etc/blog-r2/rclone.conf python3 -I /usr/local/lib/blog/sqlite_backup.py r2-list
snapshot=blog-20260101-040000.sqlite
sudo env BLOG_R2_CONFIG=/etc/blog-r2/rclone.conf python3 -I /usr/local/lib/blog/sqlite_backup.py r2-restore "$snapshot" /var/lib/blog-restored-trial
```

验证数据库完整性、外键、表计数、发布版本和文件摘要后才生成恢复目录。配齐服务配置及共享组权限，在隔离环境重新试构建和验收。此命令不会覆盖生产。R2 配置不传给 Docker。若桶访问凭据泄露，请轮换访问密钥，保留原 crypt 密码与盐供恢复。

## 一键更新

先确认已安装最新的备份脚本和定时器，并且首次备份已通过。只在可信的管理目录运行已审核的脚本，保持仓库内的生产 Compose 和部署脚本相互匹配。执行以下一条命令即可拉取当前 GHCR main、备份、隔离试构建并替换后台和评论容器。

```bash
sudo python3 deploy/to_sqlite.py update "$release"
```

指定版本可追加 `--image ghcr.io/cloong-cn/site:native-完整提交号` 或 `--image ghcr.io/cloong-cn/site@sha256:完整摘要`。不接受 Java 镜像或其他仓库。无需在服务器安装 Rust、Node.js 或 Java。

- 维护前确认两个服务健康、发布队列空闲，暂停编辑和机器人投稿。给新旧镜像、数据库副本及一次全量构建留出空间。同一镜像会跳过更新。
- 拉取成功后锁定摘要，给实际运行的旧镜像保留本地标签。自动调用已安装的备份服务，启用了 R2 时异机备份也必须成功。新镜像在断网环境用快照副本和只读媒体试构建。此前任一步失败都不替换在线容器。
- 切换时后台及评论会短暂中断，登录会话可能失效。切换后检查容器状态、镜像 ID、评论数据库接口、后台鉴权和首页文件。检查失败会用保留的旧镜像重建两个服务并重新验证。自动回滚后命令仍返回失败，便于告警。此保护限于本次更新窗口，日常进程退出由 Docker 重启策略处理。
- 更新只切换服务镜像，不切换 Nginx、不拿历史快照覆盖当前库或媒体，也不发布草稿。现有静态页面继续服务。若涉及前端资源或渲染规则，确认服务稳定后从后台执行“重新发布全部”。需要破坏性数据库变更的版本应另行演练，镜像回滚无法逆转数据库结构修改。
- images.json 保存当前和上一版镜像。不要清理正在使用及回退需要的本地镜像标签。脚本不会清理其他应用。定期检查 docker system df，22 GB 磁盘尤其需要关注旧镜像和备份占用。

### 离线重建已发布页面

只换服务镜像不会刷新静态文件。通常在后台点击“重新发布全部”即可。如果没有登录会话，可以在维护窗口用新版镜像的本地命令。仅用于已有 live 的站点。用当前发布目录对应的 Compose 项目、配置文件和固定镜像，在队列空闲、备份完成且暂停投稿后操作。保留 Nginx 和评论服务。

Docker 模式下，先确认部署的镜像支持该子命令。按原生产项目的 Compose 参数、镜像摘要和环境变量停止 admin，再用同一项目的 `run --rm --no-deps admin admin publish-all --config /settings/service.properties` 启动一次性容器。无论成功或失败都要重新启动原 admin 并核对健康状态。不要在仓库目录直接运行默认 Compose，它指向另一套部署。

直接运行二进制的等效命令为 `site-native admin publish-all --config /path/to/admin.properties`。以原后台用户执行。命令独占后台队列锁和发布锁，遇到运行中或未结束的队列任务会退出。不会启动定时任务，也不改写队列文件。导出只取数据库的已发布版本，包含当前站点名称、品牌和描述，后台与假后台的静态页面会一起刷新。切换后检查登录页、文章、首页链接和评论。更新脚本不会自动执行这一步。

仓库示例文章与数据库稿件独立。不要依据相同 slug 自动覆盖。同步前应显式列出允许更新的文章，核对旧稿摘要、草稿状态、旧链接和新标题锚点，保留原版本后再从后台发布。修改程序不会自动更新这些文章。

### 回退与中断恢复

```bash
# 已更新成功，后来需要返回上一版 Rust
sudo python3 deploy/to_sqlite.py revert "$release"

# 仅在更新中断或自动回滚本身失败后，排除故障再恢复
sudo python3 deploy/to_sqlite.py recover "$release"
```

更新过程用目录锁串行化，切换前持久化恢复记录。进程被强杀或服务器断电后，用 recover 恢复中断前的镜像。不要手动删除记录。原来的 rollback 命令用于 PostgreSQL 迁移回退，涉及旧系统和数据对账，与日常 Rust 镜像回退分开。
