// 站点的技术设置。主页上的文字（名字、简介、链接、作品、服务、关于）在 content/site.json 里，
// 上线前把方括号里的占位内容都换成你自己的。部署到服务器以后，这些文字在后台的「主页」里改（存在数据库里），
// 构建时由后台写进 CONTENT_DIR/site.json；这里的 content/site.json 只是第一次的起点和本地预览用的。
import { readFileSync, existsSync } from 'node:fs';
import path from 'node:path';

const local = new URL('./content/site.json', import.meta.url);
const fromServer = process.env.CONTENT_DIR ? path.resolve(process.env.CONTENT_DIR, 'site.json') : null;
const content = JSON.parse(readFileSync(fromServer && existsSync(fromServer) ? fromServer : local, 'utf8'));

export default {
  // 正式域名（RSS、sitemap、分享卡片会用到），不要以 / 结尾，比如 'https://example.com'。
  // 生产构建必须设置。开发模式和 --preview 可以留空。
  url: process.env.BLOG_ORIGIN || '',

  // 显示访客时钟，保留旧配置中留空隐藏的行为。
  // 如果博客直连自己服务器、单独用 Cloudflare Worker 自定义域做 IP 定位，
  // 把 locationUrl 设为完整地址（或设置环境变量 VISITOR_LOCATION_URL），例如：
  // 'https://location.blog.example.com/visitor-location.json'
  here: { timeZone: 'visitor', locationUrl: process.env.VISITOR_LOCATION_URL || '' },
  lang: 'zh-CN',

  // 图集时间轴默认在屏幕哪一侧：'left' | 'right'。访客也可以在导航面板底部自己切换，会记在他的浏览器里
  navSide: 'left',

  // 文章下面的评论区，评论存在你自己服务器的 PostgreSQL 或 SQLite 里（服务在 server/，部署方法见 README「评论和后台」）。
  // 评论服务没运行时评论区自动隐藏，不会显示成坏掉的样子。不想要评论就把 enabled 改成 false；
  // 单篇文章不要评论，在它开头的 --- 里写 comments: false
  comments: {
    enabled: true,
    api: '/api/comments', // 一般不用改：Nginx / Caddy 把这个路径转给评论服务
  },

  // 后台（写文章、管评论、改主页、备份）。它的地址是只写在服务器上的一串秘密路径（admin.properties 的 admin.path），
  // 不在这里，也不进 Git 仓库；/admin/ 这类常见地址会显示一个永远登录不了的假登录页（见 README「评论和后台」）。
  // 改成 false：不生成后台页面和假登录页
  admin: {
    enabled: true,
  },

  // 博客栏目配置：后期要加新栏目（如「读书笔记」「项目日志」）直接在这里加一项即可。
  // layout 可选：
  // - 'feed'   : 标准长文流（置顶卡片 + 摘要列表 + 标签筛选，默认主栏目）
  // - 'weekly' : 按自然周分组的周报列表
  // - 'stream' : 短内容流（列表里直接全文展开，适合「随手发 / 碎碎念」）
  blogSections: [
    { id: 'notes', label: '技术笔记', path: '/blog/', layout: 'feed', default: true },
    { id: 'weekly', label: 'AI 周报', path: '/blog/series/ai-weekly/', layout: 'weekly', matchSeries: 'AI 周报', description: '每周整理 AI 领域的新工具、研究与实践。' },
    { id: 'moments', label: '随手发', path: '/blog/moments/', layout: 'stream', description: '零碎的想法、灵感与日常随记。' },
  ],

  ...content,
};
