# AI 周报

博客首页在第一期发布后显示周报入口。`/blog/series/ai-weekly/` 按日期展示最新一期和往期回顾。周报保留在归档、搜索和 RSS 中，技术笔记列表单独排序。

只想本地写作时，在文章的 Markdown 文件头添加 `series: AI 周报` 即可。也可以在后台编辑器的「系列」中填写「AI 周报」。纯静态部署支持这两种内容展示，自动收稿需要[部署 Java 后台](deploy.md)和长期可访问的 HTTPS 域名。

## 开启自动收稿

1. 更新站点与 Java 服务。SQLite 在启动时自动建表。新建 PostgreSQL 库使用当前的 `server/schema.sql`。已有 PostgreSQL 库请先备份，然后在仓库根目录执行 `sudo -u postgres psql -v ON_ERROR_STOP=1 -d blog < server/upgrade-weekly.sql`。
2. 用 `openssl rand -hex 32` 生成独立令牌，填到服务器 `/etc/blog/admin.properties` 的 `weekly.token=` 后面。执行 `sudo systemctl restart blog-admin`。清空该配置并重启即可关闭接口。
3. 选择下方一种发送方式。收稿地址为站点域名加 `admin.path` 再加 `/api/import/ai-weekly`。令牌只保存在受信任的服务端配置或脚本属性中。不要把令牌或后台路径放进 Git、网址查询参数、公开日志或聊天提示词。
4. 收稿后打开后台「文章 → AI 周报」，检查标题、摘要、引用来源、私有链接及事实准确性，确认后发布。自动收稿只能新建草稿，没有读取文章、修改旧稿或发布权限。

## 方式一 · 定时任务直推

先确认任务平台支持定时发出 HTTPS POST、自定义 JSON 正文、用密钥管理功能设置请求头，并能为每期保留固定 ID。由任务平台实际提供的功能决定能否直推。若只支持邮件通知，可使用下方的 Gmail 方案。

请求头使用 `Content-Type: application/json` 和 `Authorization: Bearer <独立令牌>`。请求体只接收以下四个字符串字段。

```json
{
  "id": "grok:2026-W51",
  "date": "2026-12-18",
  "subject": "AI 周报｜给 AI 助手一把合适的钥匙",
  "body": "这一期关注自动化工具的权限边界。\n\n## 本周观察\n\n正文与[来源](https://example.org/)"
}
```

- `id` 为 1 至 160 位英文字母、数字或 `._:@-`，同一期重试保持不变。数据库保存 ID 摘要，改稿或删除后重发相同 ID 也不会再建稿。
- `date` 使用当地日期，按 ISO 周确定文章地址。例如 `2026-12-18` 对应 `/blog/ai-weekly-2026-w51/`。`subject` 最多 250 字，文章标题自动加年份、周次。`body` 为 UTF-8 纯文本或 Markdown，最多 12 万字。整个请求上限 512 KiB。原始 HTML 会被转义，请将参考资料写成 Markdown 链接。
- HTTP 201 表示已新建草稿，200 表示该 ID 已收过。409 表示本周地址已被另一篇文章占用，需人工核对。401 请检查令牌，404 请核对路径和开关。遇到 429、5xx 或超时，用原 ID 延迟重试。

## 方式二 · Gmail 定时导入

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
CONTENT_DIR="$sample" OUT_DIR="$sample/dist" npm run build:static
python3 -m http.server 4321 --bind 127.0.0.1 --directory "$sample/dist"
```

打开 [AI 周报](http://127.0.0.1:4321/blog/series/ai-weekly/)。
