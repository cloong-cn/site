# AI 周报

第一期周报发布后，博客顶部显示「技术笔记」和「AI 周报」两个栏目。`/blog/series/ai-weekly/` 按文章日期倒序展示，以周一至周日分组，每页最多 12 周。周报保留在归档、搜索和 RSS 中，技术笔记列表单独排序。

只想本地写作时，在文章的 Markdown 文件头添加 `series: AI 周报` 即可。也可以在后台编辑器的「系列」中填写「AI 周报」。纯静态部署支持这两种内容展示，自动收稿需要[部署 Java 后台](deploy.md)和长期可访问的 HTTPS 域名。

## 开启自动收稿

使用 Docker Compose 时，按 [容器版收稿说明](docker.md#grok-周报直推)启用直推、获取地址和令牌，再看本文的请求示例。无需修改宿主机 Java 配置。

直推与 Gmail 导入都默认关闭，各用独立令牌。为同一份周报选择一种方式即可。令牌只保存在受信任的服务端配置或任务平台的密钥管理中。不要把令牌或后台路径放进 Git、网址查询参数、公开日志或聊天提示词。

## 方式一 · Grok 或其他任务平台直接写入草稿

任务平台需要能定时发送 HTTPS POST、自定义 JSON 正文，并从密钥管理中设置请求头。每期固定一个 `slug`，例如 `ai-weekly-2026-w51`。同一期重试沿用原来的 `slug`。成功收稿后停止重试，避免覆盖人工修订。

### 建议的 Grok 输出格式

让任务直接输出标准 Markdown 正文，标题下空一行，引用来源用 `[来源名称](https://example.org/)`，不要用代码块包住整篇文章。JSON 由发送程序序列化一次，避免把换行显示成字面量 `\n`。

周报预览和构建会识别整篇外层的 markdown 或 md 代码围栏、邮件转义的引用行，以及单行 Grok 数字引用标签。数字引用仅展示编号，无法还原来源网址。原始草稿会保留，建议发布前检查链接。

### 服务端配置

1. 部署 Java 后台。直推使用现有文章表和历史版本表，SQLite 和 PostgreSQL 都无需为直推增加表。
2. 在 `/etc/blog/admin.properties` 中把 `site.origin` 第一项设为正式 HTTPS 域名，`listen.host` 保持 `127.0.0.1`。使用后台创建接口时可将 `ingest.token` 留空。
3. 使用当前 [Nginx](../deploy/nginx.conf) 或 [Caddy](../deploy/Caddyfile) 模板，按[部署说明](deploy.md#6-配置-https-和反向代理)检查并重载代理。已有配置请同步后台的 `X-Forwarded-Proto`、`X-Real-IP` 和请求体限制。Java 只信任本机代理重写的协议头。不要公开 8788 端口。

### 接口管理

登录后台，打开「直推」，为每个推送平台创建一个具名接口。复制收稿地址和令牌，在任务平台的密钥管理中保存。令牌由 32 个随机字节生成，只在创建或重置时显示一次。修改名称不会改变令牌。停用后可重新启用，重置会使原令牌失效，删除会移除该接口及其统计记录，保留所有文章。操作即时生效。

各接口共用一个 HTTPS 地址和草稿空间，请给不同来源分配不同的 `slug` 前缀，避免覆盖同名草稿。点击「刷新记录」查看累计成功和失败次数，展开单个接口可查看最近 20 次已鉴权请求。代理拦截、未通过鉴权以及鉴权前被限流的请求不会计入接口统计。

已有 `ingest.token` 显示为「配置文件接口」。清空该项只关闭配置文件令牌。重置后新令牌由后台管理。若要完全关闭直推，请停用所有接口。单个 Java 后台实例将令牌摘要、状态和记录保存在 `blog.base/.push-sources.json`，请单独备份此文件，勿放入公开目录。恢复较早备份可能恢复已撤销的权限，请核对令牌并按需重置。

### 请求示例

请求地址是 `https://你的域名/<后台路径>/api/ingest/draft`，其中 `/<后台路径>` 替换为 `admin.path` 的完整值。直接使用 HTTPS，不要通过 HTTP 重定向携带令牌。

```http
POST /<后台路径>/api/ingest/draft HTTP/1.1
Host: example.org
Authorization: Bearer <由密钥管理注入的令牌>
Content-Type: application/json

{
  "slug": "ai-weekly-2026-w51",
  "title": "AI 周报 · 2026 第 51 周｜给 AI 助手一把合适的钥匙",
  "date": "2026-12-18",
  "tags": ["AI", "每周速报"],
  "markdown": "这一期关注自动化工具的权限边界。\n\n## 本周观察\n\n正文与[来源](https://example.org/)"
}
```

- 仅接收上面五个字段。`slug` 以英文字母或数字开头，允许英文字母、数字和连字符，最多 120 个字符。`archive` 为归档保留地址。
- 标题最多 120 字，日期使用 `YYYY-MM-DD`。标签最多 10 个，每个最多 30 字。Markdown 正文不能为空，不要带文章文件头。整个 UTF-8 请求最多 512 KiB，正文还受编辑器 50 万字符限制。
- 以 `ai-weekly-` 开头的地址或带有 `AI 周报` 标签的稿件会自动归入「AI 周报」。覆盖已有草稿时保留原有系列、摘要、封面和评论设置。

新稿返回 HTTP 201，更新或重复投递返回 HTTP 200，成功响应只含以下字段。

```json
{
  "id": 42,
  "slug": "ai-weekly-2026-w51",
  "status": "draft",
  "editUrl": "https://example.org/<后台路径>/#/edit/42"
}
```

编辑链接包含后台路径，请勿公开。打开链接仍需后台登录。也可以在「文章 → AI 周报」找到草稿，核查来源、事实和排版后手动发布。

**同名草稿会被覆盖，包括你手动改过的内容。** 令牌持有者可以指定任意符合格式的草稿地址。实际修改会保留历史版本，完全相同的普通草稿重复投递不增加版本。写入时会取消该草稿原有的定时发布，避免新正文沿用旧排期上线。已有线上版本的文章即便正在编辑也会拒绝写入，包括其线上地址和跳转别名。

| HTTP 状态 | 处理方式 |
| --- | --- |
| 400 / 415 | 核对五个字段、类型、日期和 JSON 请求头 |
| 401 / 403 / 404 | 核对令牌、HTTPS 代理头、隐藏路径和配置开关 |
| 409 | 地址已上线或被占用。停止自动重试，人工确认 |
| 413 | 缩短正文，确保整个请求不超过 512 KiB |
| 429 | 单个 IP 每分钟最多 10 次提交，令牌在单个后台进程内每分钟合计最多 10 次。等待至少 60 秒 |
| 5xx 或超时 | 确认服务状态，使用原 `slug` 和原稿延迟重试 |

用 `sudo journalctl -u blog-admin -g 'ingest time='` 查看每次到达接口的请求时间、来源 IP、`slug` 和状态码。未通过鉴权或无法安全解析地址时，`slug` 记为 `-`。代理先行拒绝的请求请查代理日志。收稿日志不记录令牌、请求头或正文。

## 方式二 · Gmail 定时导入

Gmail 使用独立的 `/api/import/ai-weekly` 接口。它按邮件 ID 去重，同一封邮件重复发送也不会改写现有草稿。若使用已有 PostgreSQL 库，先备份，再从仓库根目录执行 `sudo -u postgres psql -v ON_ERROR_STOP=1 -d blog < server/upgrade-weekly.sql`。新 PostgreSQL 库和 SQLite 无需额外操作。

在服务器用 `openssl rand -hex 32` 生成另一个独立令牌，填入 `/etc/blog/admin.properties` 的 `weekly.token=` 后面，执行 `sudo systemctl restart blog-admin`。收稿地址为正式 HTTPS 域名加 `admin.path` 再加 `/api/import/ai-weekly`。

1. 在 Gmail 中确认周报真实发件地址和标题中固定出现的文字。按这两项建立过滤器，添加专用标签 `Grok-AI-Weekly`。第一次测试可以只给一封目标邮件手动打标签。
2. 用收件账号在 [Google Apps Script](https://script.google.com/) 建立私人项目，将 [Code.gs](../deploy/grok-weekly/Code.gs) 复制到代码文件。在「项目设置」勾选显示清单文件，使用 [appsscript.json](../deploy/grok-weekly/appsscript.json) 替换清单。默认时区为 `Asia/Shanghai`，请按收件地调整。若项目绑定自建 Google Cloud 项目，还需在那个项目启用 Gmail API。
3. 在「项目设置 → 脚本属性」中保存下列值。任何有权修改该脚本的人都可能读取这些值，请保持项目私有。

| 属性 | 填写内容 |
| --- | --- |
| `SENDER` | 完整的发件邮箱地址，去掉显示名和尖括号 |
| `SUBJECT_CONTAINS` | 每封周报主题中都有的文字 |
| `LABEL` | 可选，默认 `Grok-AI-Weekly` |
| `ENDPOINT` | 完整 HTTPS 收稿地址，末尾不加斜杠 |
| `TOKEN` | 与 `weekly.token` 相同的值，不加 `Bearer` |

4. 手动执行 `previewWeekly`，授权 Gmail 只读和外部请求。预检只在日志中显示匹配数和失败数，不会向博客发送邮件。Google 的只读权限覆盖整个邮箱，标签范围由脚本控制。
5. 确认匹配数量后，执行一次 `syncWeekly`，在后台查看草稿。检查无误后，在左侧「触发器」为 `syncWeekly` 添加时间驱动的每小时触发器。无需将脚本发布成 Web 应用。

脚本只处理最近 30 天带指定标签的邮件，逐封复核发件地址和标题。一个月候选超过 50 封时停止发送。优先读取 UTF-8 纯文本，只有 HTML 时尽量保留标题、列表和链接。不会下载附件、加载外部图片、修改邮件或转发收件人信息。复杂邮件模板可能需要手动修整，注意清除正文里的个性化链接。

脚本在收到成功回执后才记录邮件 ID。失败时检查「执行记录」里的 HTTP 状态。若同一周有两份不同邮件，核对稿件后移除多余邮件的周报标签，避免反复触发冲突。停用时删除触发器，并清空服务器端令牌后重启后台。

## 用示例预览

按[回归测试](deploy.md#回归测试)编译 Java 测试并准备 SQLite 驱动，在仓库根目录执行以下命令。四期[虚构样稿](../test/fixtures/weekly.json)通过本地 HTTP 接口进入临时数据库，再由测试程序导出到新目录。此过程不连接 Gmail，也不改动正式文章或数据库。

```bash
sample=$(mktemp -d)
java -ea -cp server/build/blog-server.jar:server/build/test blog.server.WeeklyTest "$sample/blog"
cp content/blog/*.md "$sample/blog/"
BLOG_ORIGIN=http://127.0.0.1:4321 CONTENT_DIR="$sample" OUT_DIR="$sample/dist" npm run build:static
python3 -m http.server 4321 --bind 127.0.0.1 --directory "$sample/dist"
```

打开 [AI 周报](http://127.0.0.1:4321/blog/series/ai-weekly/)。
