use super::*;
#[allow(dead_code)]
#[path = "../../engine/src/content.rs"]
mod content;
mod gallery;
mod fonts;
mod highlight;
mod pictures;
mod prose;
pub use content::parse;
pub fn assets(cfg: &Props) -> PathBuf {
    PathBuf::from(cfg.get("native.assets", "/opt/site/frontend"))
}
use chrono::{Datelike, NaiveDate};
use pulldown_cmark::{html, Options, Parser};
use regex::Regex;
use std::{
    collections::{BTreeMap, HashSet},
    io::Write,
    sync::LazyLock,
};
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
fn field(v: &V, k: &str) -> String {
    esc(text(v, k))
}
fn items<'a>(v: &'a V, k: &str) -> impl Iterator<Item = &'a V> {
    v[k].as_array().into_iter().flatten()
}
fn fill(src: &str, data: V) -> String {
    static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new("@@([A-Z]+)@@").unwrap());
    RE.replace_all(src, |c: &regex::Captures| text(&data, &c[1]).to_string())
        .into()
}
fn rel(slug: &str) -> String {
    percent_encoding::utf8_percent_encode(slug, percent_encoding::CONTROLS).to_string()
}
fn link(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to.parent().context("output")?)?;
    if fs::hard_link(from, to).is_err() {
        fs::copy(from, to)?;
    }
    Ok(())
}
fn copy(from: &Path, to: &Path, origin: &str, cfg: &V, fonts: &mut fonts::Fonts, root: &Path) -> Result<()> {
    for ent in fs::read_dir(from)? {
        let e = ent?;
        let target = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy(&e.path(), &target, origin, cfg, fonts, root)?
        } else if e.file_type()?.is_file()
            && e.file_name() == "index.html"
            && (from.ends_with("_admin") || from.ends_with("_trap"))
        {
            let html = fs::read_to_string(e.path())?;
            let html = html
                .replace(
                    "<link rel=\"canonical\" href=\"/",
                    &format!("<link rel=\"canonical\" href=\"{origin}/"),
                )
                .replace(
                    "property=\"og:url\" content=\"/",
                    &format!("property=\"og:url\" content=\"{origin}/"),
                )
                .replace(
                    "property=\"og:image\" content=\"/",
                    &format!("property=\"og:image\" content=\"{origin}/"),
                )
                .replace(
                    "name=\"twitter:image\" content=\"/",
                    &format!("name=\"twitter:image\" content=\"{origin}/"),
                );
            let html = fill(
                &html,
                json!({
                    "NAME":field(cfg,"name"), "BRAND":field(cfg,"brand"),
                    "DESCRIPTION":field(cfg,"description"), "TITLE":field(cfg,"title")
                }),
            );
            // Admin CSP forbids inline styles.
            let css = fonts.css(root, &html, &mut Vec::new())?;
            let mut html = html;
            if !css.is_empty() {
                let file = format!("sc-{}.css", &hash(css.as_bytes())[..24]);
                let dest = root.join("assets").join(&file);
                if !dest.exists() { put(&dest, &css)?; }
                html = html.replacen("</head>", &format!(r#"<link rel="stylesheet" href="/assets/{file}"></head>"#), 1);
            }
            put(&target, &html)?;
        } else if e.file_type()?.is_file() && !matches!(e.file_name().to_str(),Some("frontend.json" | "sc-400.ttf" | "sc-600.ttf")) {
            link(&e.path(), &target)?
        }
    }
    Ok(())
}
fn put(p: &Path, src: &str) -> Result<()> {
    fs::create_dir_all(p.parent().context("output path")?)?;
    let write = |path: &Path, data: &[u8]| -> Result<()> {
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?
            .write_all(data)?;
        Ok(())
    };
    write(p, src.as_bytes())?;
    if src.len() > 1024 {
        let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gzip.write_all(src.as_bytes())?;
        write(
            &PathBuf::from(format!("{}.gz", p.display())),
            &gzip.finish()?,
        )?;
        let mut buf = Vec::new();
        {
            let mut br = brotli::CompressorWriter::new(&mut buf, 4096, 3, 18);
            br.write_all(src.as_bytes())?;
        }
        write(&PathBuf::from(format!("{}.br", p.display())), &buf)?;
    }
    Ok(())
}
fn weekly(src: &str) -> String {
    static W: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?is)^```(?:markdown|md)[ \t]*\n(.*)\n```$").unwrap());
    static C: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(?:<|&lt;)grok:render\b[^<>&]*\btype=["']render_inline_citation["'][^<>&]*(?:>|&gt;)\s*(?:<|&lt;)argument\b[^<>&]*(?:>|&gt;)\s*(\d{1,6})\s*(?:<|&lt;)/argument(?:>|&gt;)\s*(?:<|&lt;)/grok:render(?:>|&gt;)"#).unwrap()
    });
    let norm = src.replace("\r\n", "\n");
    let mut s = norm.trim();
    if let Some(c) = W.captures(s) {
        let inner = c.get(1).unwrap().as_str();
        if !inner.lines().any(|x| x.starts_with("```")) {
            s = inner
        }
    }
    let mut fence = None;
    s.lines()
        .map(|line| {
            let t = line.trim_start();
            if t.starts_with("```") || t.starts_with("~~~") {
                let m = &t[..3];
                if fence == Some(m) {
                    fence = None
                } else if fence.is_none() {
                    fence = Some(m)
                }
                return line.to_string();
            }
            if fence.is_some()
                || line.starts_with("    ")
                || line.starts_with('\t')
                || line.contains('`')
            {
                return line.to_string();
            }
            C.replace_all(&line.replacen("&gt; ", "> ", 1), "〔$1〕")
                .into_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
}
fn modified(p: &V) -> Option<String> {
    let raw = p["updated"].as_str().or_else(|| {
        items(p, "extra")
            .filter_map(V::as_str)
            .find_map(|line| line.strip_prefix("updated:"))
    })?;
    let date = NaiveDate::parse_from_str(raw.trim().trim_matches(['\'', '"']), "%Y-%m-%d").ok()?;
    (date > NaiveDate::parse_from_str(text(p, "date"), "%Y-%m-%d").ok()?).then(|| date.to_string())
}
fn series(v: &V) -> &str {
    if !text(v, "series").is_empty() {
        return text(v, "series");
    }
    items(v, "extra")
        .filter_map(V::as_str)
        .find_map(|l| l.strip_prefix("series:"))
        .unwrap_or("")
        .trim()
        .trim_matches('"')
}
fn issue(v: &V) -> bool {
    series(v) == "AI 周报"
}
// Use the same Chinese/Latin reading rates as the hybrid engine. Keep
// code and image descriptions out of the automatic summary and word count.
fn reading_info(body: &str) -> ((usize, usize), String) {
    use pulldown_cmark::{Event, Tag, TagEnd};
    let mut plain = String::new();
    let mut skip = false;
    for event in Parser::new(body) {
        match event {
            Event::Start(Tag::CodeBlock(_) | Tag::Image { .. }) => skip = true,
            Event::End(TagEnd::CodeBlock | TagEnd::Image) => skip = false,
            Event::Text(t) if !skip => plain.push_str(&t),
            Event::SoftBreak | Event::HardBreak | Event::Code(_) => plain.push(' '),
            Event::End(TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item) => plain.push('\n'),
            _ => {}
        }
    }
    let summary = plain.lines().map(str::trim).find(|s| !s.is_empty()).unwrap_or("");
    let mut summary = summary.split_whitespace().collect::<Vec<_>>().join(" ");
    if summary.chars().count() > 120 {
        summary = summary.chars().take(118).collect();
        summary.push('…');
    }
    (content::stats(&plain), summary)
}

fn reading_minutes(p: &V) -> u64 {
    p["stats"][0].as_u64().unwrap_or(1)
}

fn markdown(v: &V, parts: &V) -> (String, String) {
    let src = text(v, "body");
    let norm = if issue(v) {
        weekly(src)
    } else {
        src.to_string()
    };
    let opts = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_MATH;
    let clean = prose::render(&norm, opts);
    static H: LazyLock<Regex> = LazyLock::new(|| Regex::new("(?s)<h([23])>(.*?)</h[23]>").unwrap());
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new("<[^>]+>").unwrap());
    let mut links = vec![];
    let mut ids = HashSet::new();
    static VIDEO: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"<img src="(/videos/[a-zA-Z0-9_./-]+\.(?:mp4|webm))"[^>]*>"#).unwrap()
    });
    let clean = VIDEO.replace_all(
        &clean,
        r#"<video controls playsinline preload="metadata" src="$1"></video>"#,
    );
    let html = H
        .replace_all(&clean, |c: &regex::Captures| {
            let level = &c[1];
            let name = TAG.replace_all(&c[2], "");
            let base = heading_id(&name);
            let mut id = base.clone();
            let mut n = 1;
            while id.is_empty() || !ids.insert(id.clone()) {
                n += 1;
                id = format!("{base}-{n}")
            }
            links.push(format!(
                r##"<li><a data-level="{level}" href="#{id}" data-outline="{}">{name}</a></li>"##,
                links.len() + 1
            ));
            format!(r#"<h{level} id="{id}">{}</h{level}>"#, &c[2])
        })
        .into_owned();
    let count = links.len();
    let orbit = if count >= 2 {
        fill(
            text(parts, "orbit"),
            json!({"ITEMS":links.join(""),"MINUTES":reading_minutes(v).to_string(),"COUNT":count.to_string(),"PADDED":format!("{count:02}")}),
        )
    } else {
        String::new()
    };
    (prose::static_html(html), orbit)
}
struct Site<'a> {
    site: &'a V,
    parts: V,
    origin: &'a str,
    root: &'a Path,
    urls: Vec<String>,
    gallery: bool,
    pictures: pictures::Pictures,
    fonts: fonts::Fonts,
}
impl Site<'_> {
    fn asset(&self, k: &str) -> String {
        format!("/assets/{}", field(&self.parts["files"], k))
    }
    fn page(
        &mut self,
        path: &str,
        title: &str,
        class: &str,
        mut body: String,
        js: &str,
        post: Option<&V>,
    ) -> Result<()> {
        let name = field(self.site, "name");
        let brand = if text(self.site, "brand").is_empty() {
            name.clone()
        } else {
            field(self.site, "brand")
        };
        let mut head = String::new();
        let summary = match path {
            "/work/" => text(&self.site["work"], "lead").to_string(),
            "/about/" => text(&self.site["about"], "statement").to_string(),
            "/blog/" => text(&self.site["blog"], "lead").to_string(),
            "/gallery/" => format!("{} 的图集", text(self.site, "name")),
            p if p.starts_with("/blog/series/ai-weekly/") => {
                "每周整理 AI 领域的新工具、研究与实践。".into()
            }
            p if p.starts_with("/blog/archive/") => {
                format!("{} 的全部文章", text(self.site, "name"))
            }
            _ => String::new(),
        };
        let mut desc = if summary.is_empty() {
            field(self.site, "description")
        } else {
            esc(&summary)
        };
        let url = format!("{}{path}", self.origin);
        let mut img = "/og.jpg".to_owned();
        if let Some(p) = post {
            let cover = text(p, "cover");
            if cover.starts_with("/images/") || cover.starts_with("/media/") {
                // Use only normalized 1200×630 cards, including in JSON-LD.
                if let Some(share) = self.pictures.share(self.root, cover)? {
                    img = share;
                }
            }
        }
        let mut kind = "website";
        let script = |file: &str| format!(r#"<script src="{}" defer></script>"#, self.asset(file));
        if class == "album" {
            head += &script("site-album.js")
        }
        if !js.is_empty() {
            head += &script(js)
        }
        if matches!(path, "/" | "/blog/") {
            let mut data = json!({"@context":"https://schema.org","@type":"WebSite","name":title,"url":url,"inLanguage":"zh-CN","author":{"@type":"Person","name":self.site["name"],"url":format!("{}/",self.origin)}});
            if path == "/" {
                data["author"]["sameAs"] = json!(items(self.site, "links")
                    .map(|l| text(l, "href"))
                    .filter(|s| s.starts_with("https://"))
                    .collect::<Vec<_>>());
            } else {
                data["@type"] = json!("Blog");
                data["name"] = json!(format!("{} 的博客", text(self.site, "name")));
                data["description"] = json!(summary);
            }
            head += &format!(
                r#"<script type="application/ld+json">{}</script>"#,
                data.to_string().replace('<', "\\u003c")
            );
        }
        if let Some(p) = post {
            kind = "article";
            if !text(p, "description").is_empty() {
                desc = field(p, "description")
            }
            let mut data = json!({"@type":"BlogPosting","headline":title,"description":p["description"],"author":{"@type":"Person","name":self.site["name"],"url":format!("{}/",self.origin)},"mainEntityOfPage":url,"url":url,"image":format!("{}{img}",self.origin),"datePublished":p["date"],"keywords":p["tags"],"inLanguage":"zh-CN"});
            let (section, base) = if issue(p) {
                ("AI 周报", "/blog/series/ai-weekly/")
            } else {
                ("博客", "/blog/")
            };
            let canonical = format!("{}{}", self.origin, rel(path));
            data["url"] = json!(canonical);
            data["mainEntityOfPage"] = json!(canonical);
            let breadcrumb_id = format!("{canonical}#breadcrumb");
            data["isPartOf"] =
                json!({"@type":"WebPage","url":canonical,"breadcrumb":{"@id":breadcrumb_id}});
            let breadcrumb = json!({"@id":breadcrumb_id,"@type":"BreadcrumbList","itemListElement":[
                {"@type":"ListItem","position":1,"name":"首页","item":format!("{}/",self.origin)},
                {"@type":"ListItem","position":2,"name":section,"item":format!("{}{base}",self.origin)},
                {"@type":"ListItem","position":3,"name":title,"item":canonical}
            ]});
            let tags = items(p, "tags").filter_map(V::as_str).collect::<Vec<_>>();
            data["keywords"] = json!(tags.join(", "));
            for tag in tags {
                head += &format!(r#"<meta property="article:tag" content="{}">"#, esc(tag))
            }
            if p["updated"].is_string() {
                data["dateModified"] = p["updated"].clone();
                head += &format!(
                    r#"<meta property="article:modified_time" content="{}">"#,
                    field(p, "updated")
                );
            }
            head += &format!(
                r#"<meta property="article:published_time" content="{}"><script type="application/ld+json">{}</script>"#,
                field(p, "date"),
                json!({"@context":"https://schema.org","@graph":[data,breadcrumb]})
                    .to_string()
                    .replace('<', "\\u003c")
            );
            if body.contains("<pre><code>") || body.contains("<pre><code class=\"language-") {
                head += &script("admin-highlight.js")
            }
            if body.contains("class=\"math ") {
                head += &format!(
                    r#"<link rel="stylesheet" href="{}">"#,
                    self.asset("katex.css")
                );
                head += &script("admin-katex.js")
            }
            head += &script("native-enhance.js");
            head += &script("site-blog.js");
        }
        if path != "/" {
            let nav = match path {
                "/work/" => "work",
                "/about/" => "about",
                "/404.html" => "missing",
                p if p.starts_with("/gallery/") => "gallery",
                _ => "blog",
            };
            body = fill(text(&self.parts["nav"], nav), json!({"BRAND":brand})) + &body;
        }
        if !self.gallery {
            body = body.replacen(r#"<a href="/gallery/">图集</a>"#, "", 1)
        }
        if path == "/404.html" {
            head += "<meta name=\"robots\" content=\"noindex\">"
        } else {
            self.urls.push(path.into())
        }
        let body = self.pictures.enhance(self.root, body)?;
        let css = self.fonts.css(self.root, &body, &mut self.pictures.files)?;
        if !css.is_empty() { head += &format!("<style>{css}</style>"); }
        let html = fill(
            text(&self.parts, "shell"),
            json!({"NAME":name,"TITLE":if path=="/"{esc(title)}else{format!("{} · {name}",esc(title))},"DESCRIPTION":desc,"URL":esc(&url),"IMAGE":esc(&format!("{}{img}",self.origin)),"CLASS":class,"BODY":body,"HEAD":head,"TYPE":kind}),
        );
        let file = if path == "/404.html" {
            "404.html".into()
        } else {
            format!("{}index.html", &path[1..])
        };
        put(&self.root.join(file), &html)
    }
    fn article(&mut self, p: &V, near: &str, html: &str, toc: &str, extra: &str) -> Result<()> {
        let title = field(p, "title");
        let date = field(p, "date");
        let desc = field(p, "description");
        let modified = p["updated"]
            .as_str()
            .map(|day| format!(r#"<span>更新于 <time datetime="{day}">{day}</time></span>"#))
            .unwrap_or_default();
        let slug = text(p, "slug");
        let media = if html.contains("class=\"media ") {
            format!(r#" data-media-src="{}""#, self.asset("site-media.js"))
        } else {
            String::new()
        };
        let footer = format!(
            r##"<div class="article-foot"><footer class="site-foot"><span>© <span data-current-year>{}</span> {}</span><nav aria-label="页脚"><a href="/blog/">博客</a><a href="/rss.xml">RSS</a><a href="#top">回到顶部 ↑</a></nav></footer></div>"##,
            Utc::now().year(),
            field(self.site, "name")
        );
        let comments = if p["comments"] != false {
            text(&self.parts, "comments").replace("NATIVESLUG", slug)
        } else {
            String::new()
        };
        let tags = items(p, "tags")
            .filter_map(V::as_str)
            .map(|t| {
                format!(
                    r#"<a href="/blog/archive/?tag={}">{}</a>"#,
                    percent_encoding::utf8_percent_encode(t, percent_encoding::NON_ALPHANUMERIC),
                    esc(t)
                )
            })
            .collect::<String>();
        let words = &p["stats"][1];
        let back = if issue(p) {
            "/blog/series/ai-weekly/"
        } else {
            "/blog/"
        };
        let body = format!(
            r#"<main id="main" class="page-main"><article class="article"{media} data-share-src="{}" data-comments-src="{}" data-share-title="{title}" data-share-desc="{desc}" data-share-date="{date}" data-share-site="{}"><a class="back" href="{back}">← 返回列表</a>
 <div class="article-bar"><p class="article-meta"><time datetime="{date}">{date}</time>{modified}<span>约 {words} 字</span><span>阅读约 {} 分钟</span></p>{}</div>
 <h1 class="article-title" id="article-title">{title}</h1><p class="article-lead">{desc}</p><div class="article-tags">{tags}</div><p class="age-note" data-age="{date}" hidden></p>
 <div class="prose">{html}</div>{extra}<nav class="post-nav">{near}</nav>{comments}{footer}</article></main>{toc}"#,
            self.asset("site-share.js"),
            self.asset("site-comments.js"),
            field(self.site, "name"),
            reading_minutes(p),
            text(&self.parts, "share")
        );
        self.page(
            &format!("/blog/{slug}/"),
            text(p, "title"),
            "post",
            body,
            "",
            Some(p),
        )
    }
}

fn list(posts: &[&V]) -> String {
    let mut out = String::new();
    let mut year = "";
    for p in posts {
        let date = text(p, "date");
        let y = date.get(..4).unwrap_or("—");
        if year != y {
            if !year.is_empty() {
                out += "</ol></section>"
            }
            year = y;
            out += &format!(
                r#"<section class="year" data-year><div class="year-head"><h2 class="num">{}</h2><span data-year-count></span></div><ol>"#,
                esc(y)
            )
        }
        let name = field(p, "title");
        let tags = items(p, "tags")
            .filter_map(V::as_str)
            .map(esc)
            .collect::<Vec<_>>();
        out += &format!(
            r#"<li class="post-row" data-post data-tags="{}" data-date="{}" data-search="{}"><a href="/blog/{}/"><span class="date">{}</span><span class="title">{name}</span><span class="tags">{}</span></a></li>"#,
            tags.join("|"),
            esc(date),
            format!("{name} {} {}", field(p, "description"), tags.join(" ")).to_lowercase(),
            field(p, "slug"),
            esc(date.get(5..).unwrap_or(date)),
            tags.join("、")
        )
    }
    if !year.is_empty() {
        out += "</ol></section>"
    }
    out
}
fn url(base: &str, n: usize) -> String {
    if n == 1 {
        base.into()
    } else {
        format!("{base}page/{n}/")
    }
}
fn pager(base: &str, n: usize, total: usize) -> String {
    if total < 2 {
        return String::new();
    }
    let link = |page, label| {
        if (1..=total).contains(&page) {
            format!(r#"<a href="{}">{label}</a>"#, url(base, page))
        } else {
            "<span></span>".to_string()
        }
    };
    format!(
        r#"<nav class="blog-pager" aria-label="分页">{}<span>第 {n} / {total} 页</span>{}</nav>"#,
        link(n - 1, "上一页"),
        link(n + 1, "下一页")
    )
}
fn local(s: &str) -> bool {
    s.starts_with('/')
        && !s.starts_with("//")
        && !s.contains(['\\', '\n', '\r'])
        && !s.contains("..")
}
fn pages(site: &mut Site, all: &[V], albums: &[V]) -> Result<()> {
    let cfg = site.site;
    let name = field(cfg, "name");
    let rows = all.iter().take(3).map(|p| format!(
        r#"<li><a class="row" href="/blog/{}/"><time datetime="{date}">{date}</time><h3 class="row-title">{}</h3>{}</a></li>"#,
        field(p, "slug"), field(p, "title"), text(&site.parts, "external"), date = field(p, "date")
    )).collect::<String>();
    let latest = if rows.is_empty() { String::new() } else {
        fill(text(&site.parts, "latest"), json!({"ROWS":rows}))
    };
    let footer = fill(text(&site.parts, "footer"), json!({"NAME":name}));
    let home = fill(
        text(&site.parts, "home"),
        json!({"LATEST":if latest.is_empty() { String::new() } else {
            format!(r##"<a class="down-link" href="#latest" aria-label="下滑查看最新文章">↓</a>{latest}"##)
        },"BRAND":field(cfg,"brand"),"NAME":name,"INTRO":field(&cfg["hero"],"intro"),"ROLE":field(cfg,"role")}),
    );
    site.page("/", text(cfg, "title"), "home", home, "site-home.js", None)?;
    let mut work = format!(
        r#"<main id="main" class="container subpage"><header class="section-intro"><h1>作品</h1><p>{}</p></header><div class="work-grid">"#,
        field(&cfg["work"], "lead")
    );
    for p in items(&cfg["work"], "projects") {
        work += "<article class=\"tile\">";
        if p["live"] == "planet" {
            work += r#"<div class="tile-media"><canvas class="live-canvas" data-live="planet"></canvas></div>"#
        } else if local(text(p, "image")) {
            work += &format!(
                r#"<div class="tile-media"><img loading="lazy" src="{}" alt="{1}"><button class="tile-zoom" type="button" aria-label="放大查看{1}截图" hidden>＋</button></div>"#,
                field(p, "image"),
                field(p, "name")
            )
        } else {
            work += &format!(r#"<div class="tile-media"><span class="tile-placeholder" aria-hidden="true">{}</span></div>"#, field(p, "name"));
        }
        let mut desc = field(p, "desc");
        if p["live"] == "planet" {
            if let Some((copy, hint)) = desc.trim_end_matches('。').rsplit_once('。').filter(|(_, hint)| hint.contains("鼠标")) {
                desc = format!(r#"{copy}。<span class="pointer-hint">{hint}。</span>"#);
            }
        }
        work += &format!(
            r#"<div class="tile-body"><h2 class="project-name">{}</h2><p class="project-desc">{desc}</p><p class="project-stack">{}</p><div class="project-links">"#,
            field(p, "name"),
            field(p, "stack")
        );
        for (k, label) in [("source", "源码"), ("demo", "演示")] {
            let href = text(p, k);
            if href.starts_with("https://") || local(href) {
                work += &format!(r#"<a href="{}">{label}</a> "#, esc(href))
            }
        }
        if !text(p, "post").is_empty() {
            let (slug, frag) = text(p, "post")
                .split_once('#')
                .unwrap_or((text(p, "post"), ""));
            if safe(slug) {
                work += &format!(
                    r#"<a href="/blog/{slug}/#{}">相关文章</a>"#,
                    if frag.is_empty() {
                        String::new()
                    } else {
                        heading_id(frag)
                    }
                )
            }
        }
        work += "</div></div></article>";
    }
    site.page(
        "/work/",
        "作品",
        "portfolio",
        work + r#"</div><dialog class="project-preview" aria-label="作品截图"><button type="button" autofocus aria-label="关闭截图">×</button><img alt=""></dialog>"# + &footer + "</main>",
        "site-work.js",
        None,
    )?;
    let mut about = format!(
        r#"<main id="main" class="container subpage"><header class="profile-head"><canvas data-live="planet"></canvas><h1>{name}</h1><p>{}</p></header><div class="about-grid"><section><h2 class="sec-title">关于我</h2><p class="statement">{}</p>"#,
        field(cfg, "role"),
        field(&cfg["about"], "statement")
    );
    for l in items(cfg, "links") {
        if text(l, "href").starts_with("https://") {
            about += &format!(
                r#"<a class="text-link" href="{}">{}</a>"#,
                field(l, "href"),
                field(l, "label")
            )
        }
    }
    about += "</section><dl>";
    for fact in items(&cfg["about"], "facts") {
        if let Some(f) = fact.as_array().filter(|f| f.len() == 2) {
            about += &format!(
                "<dt>{}</dt><dd>{}</dd>",
                esc(f[0].as_str().unwrap_or("")),
                esc(f[1].as_str().unwrap_or(""))
            )
        }
    }
    site.page(
        "/about/",
        "关于",
        "profile",
        about + "</dl></div>" + &footer + "</main>",
        "site-work.js",
        None,
    )?;
    site.page(
        "/404.html",
        "页面不存在",
        "notfound-page",
        fill(text(&site.parts, "missing"), json!({"NAME":name,"LATEST":latest})),
        "",
        None,
    )?;
    gallery::pages(site, albums)?;
    let mut weeks: BTreeMap<NaiveDate, Vec<&V>> = BTreeMap::new();
    let mut tags: BTreeMap<&str, usize> = BTreeMap::new();
    let mut index = vec![];
    for p in all {
        if issue(p) {
            let date = NaiveDate::parse_from_str(text(p, "date"), "%Y-%m-%d")?;
            let monday =
                date - chrono::Duration::days(date.weekday().num_days_from_monday() as i64);
            weeks.entry(monday).or_default().push(p)
        }
        for tag in items(p, "tags").filter_map(V::as_str) {
            *tags.entry(tag).or_default() += 1
        }
        index.push(json!([
            p["slug"],
            p["title"],
            p["date"],
            p["tags"],
            p["description"]
        ]));
    }
    let index = serde_json::to_string(&index)?;
    let key = if all.len() > 50 {
        let key = format!("assets/search.{}.json", &hash(index.as_bytes())[..10]);
        put(&site.root.join(&key), &index)?;
        format!("/{key}")
    } else {
        String::new()
    };
    let tags=tags.into_iter().map(|(tag,n)|format!(r#"<button class="chip" type="button" data-tag="{}" aria-pressed="false">{} <span class="count">{n}</span></button>"#,esc(tag),esc(tag))).collect::<String>();
    let archive = "/blog/archive/";
    let count = all.len().div_ceil(50).max(1);
    for i in 0..count {
        let rows = list(&all.iter().skip(i * 50).take(50).collect::<Vec<_>>())
            + &pager(archive, i + 1, count);
        let body = fill(
            text(&site.parts, "archive"),
            json!({"NAME":name,"INDEX":key,"COUNT":all.len().to_string(),"TAGS":tags,"LIST":rows}),
        );
        site.page(
            &url(archive, i + 1),
            if i == 0 {
                "全部文章".into()
            } else {
                format!("全部文章 · 第 {} 页", i + 1)
            }
            .as_str(),
            "blog",
            body,
            "site-archive.js",
            None,
        )?;
    }
    let weekly = "/blog/series/ai-weekly/";
    let search = if key.is_empty() {
        format!(r#"data-search-entries="{}""#, esc(&index))
    } else {
        format!(r#"data-search-url="{key}""#)
    };
    let header = String::from(r#"<main id="main" class="page-main"><div class="container">"#)
        + &fill(text(&site.parts, "weeklyHeader"), json!({"SEARCH":search}));
    let notes = all.iter().filter(|v| !issue(v)).collect::<Vec<_>>();
    site.page(
        "/blog/",
        "博客",
        "blog blog-home",
        blog_index(site, &notes, !weeks.is_empty(), &search),
        "site-blog-home.js",
        None,
    )?;
    let weeks = weeks.into_iter().rev().collect::<Vec<_>>();
    for (i, chunk) in weeks.chunks(12).enumerate() {
        let mut body = header.clone();
        for (date, entries) in chunk {
            body += &format!(
                "<section class=\"weekly-past\"><h2>{date} 至 {}</h2>{}</section>",
                *date + chrono::Duration::days(6),
                list(entries)
            )
        }
        body += &pager(weekly, i + 1, weeks.len().div_ceil(12));
        let title = if i == 0 {
            "AI 周报".to_string()
        } else {
            format!("AI 周报 · 第 {} 页", i + 1)
        };
        site.page(
            &url(weekly, i + 1),
            &title,
            "blog blog-home",
            body + r#"<div class="archive-foot">"# + &footer + "</div></div></main>",
            "site-blog-search.js",
            None,
        )?
    }
    Ok(())
}

fn manifest(dir: &Path) -> PathBuf {
    dir.with_extension("native.json")
}
fn media(root: &Path, src: &Path, data: &V, seen: &mut HashSet<String>) -> Result<()> {
    static MEDIA: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"/media/[0-9]{4}/[a-f0-9]{16}\.(?:jpg|png|webp|gif|svg)").unwrap()
    });
    for m in MEDIA.find_iter(&data.to_string()) {
        let name = &m.as_str()[7..];
        if !seen.insert(name.into()) {
            continue;
        }
        let p = src.join(name);
        if !p.is_file() || p.is_symlink() || !p.canonicalize()?.starts_with(src.canonicalize()?) {
            return Err(anyhow::anyhow!("missing upload {name}").context(Problem(
                422,
                "missing_media".into(),
                "请检查文章和图集引用的媒体文件是否存在".into(),
            )));
        }
        link(&p, &root.join("media").join(name))?
    }
    Ok(())
}
pub fn build(
    front: &Path,
    root: &Path,
    origin: &str,
    cfg: &V,
    all: &mut [V],
    albums: &[V],
    prev: Option<&Path>,
) -> Result<()> {
    let meta = fs::read(front.join("frontend.json")).context("missing packaged frontend")?;
    let parts: V = serde_json::from_slice(&meta)?;
    let domain = url::Url::parse(origin)?;
    ensure!(
        matches!(domain.scheme(), "http" | "https")
            && domain.origin().ascii_serialization() == origin,
        "expected site origin only"
    );
    let mut site = Site {
        site: cfg,
        fonts: fonts::Fonts::new(front, text(&parts,"fontDigest"), all, prev),
        parts,
        origin,
        root,
        urls: vec![],
        gallery: !albums.is_empty(),
        pictures: Default::default(),
    };
    ensure!(
        front.join("_admin/index.html").is_file() && front.join("_trap/index.html").is_file(),
        "missing backend UI"
    );
    site.pictures.old = prev.and_then(|p| p.canonicalize().ok());
    copy(front, root, origin, cfg, &mut site.fonts, root)?;
    let media_dir = match prev {
        Some(l) => l.with_file_name("media"),
        None => std::env::var_os("MEDIA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("media")),
    };
    let mut seen = HashSet::new();
    media(root, &media_dir, cfg, &mut seen)?;
    for a in albums.iter().filter(|a| a["draft"] != true) {
        let paths = items(a, "photos")
            .filter(|p| p["hidden"] != true)
            .map(|p| &p["path"])
            .collect::<Vec<_>>();
        media(root, &media_dir, &json!(paths), &mut seen)?;
    }
    let albums = gallery::prepare(root, albums)?;
    let albums = albums.as_slice();
    site.gallery = !albums.is_empty();
    let album_key = hash(&serde_json::to_vec(albums)?);
    let mut slugs = HashSet::new();
    for p in all.iter_mut() {
        let slug = text(p, "slug");
        ensure!(
            safe(slug) && slug != "archive" && slugs.insert(slug.to_owned()),
            "invalid or duplicate address {slug}"
        );
        NaiveDate::parse_from_str(text(p, "date"), "%Y-%m-%d")?;
        if !p["tags"].is_array() {
            let tag = text(p, "tags");
            p["tags"] = if tag.is_empty() { json!([]) } else { json!([tag]) };
        }
        p["tags"].as_array_mut().unwrap().retain(V::is_string);
        p["series"] = json!(series(p));
        p["updated"] = json!(modified(p));
        let (stats, summary) = reading_info(text(p, "body"));
        p["stats"] = json!(stats);
        if text(p, "description").is_empty() {
            p["description"] = json!(summary);
        }
        media(root, &media_dir, p, &mut seen)?;
    }
    all.sort_by(|a, b| {
        text(b, "date")
            .cmp(text(a, "date"))
            .then(number(b, "published").cmp(&number(a, "published")))
            .then(text(a, "slug").cmp(text(b, "slug")))
    });
    pages(&mut site, all, albums)?;
    let (info, groups) = content::relationships(all);
    let mut lookup = HashMap::new();
    for (i, p) in all.iter().enumerate() {
        lookup.insert(text(p, "title"), i);
        for a in items(p, "aliases").filter_map(V::as_str) {
            lookup.insert(a, i);
        }
    }
    for (i, p) in all.iter().enumerate() {
        lookup.insert(text(p, "slug"), i);
    }
    let mut backlinks = vec![vec![]; all.len()];
    let bodies = all
        .iter()
        .enumerate()
        .map(|(i, p)| wiki(text(p, "body"), i, all, &lookup, &mut backlinks))
        .collect::<Vec<_>>();
    // Record only outgoing dependencies so that an unrelated edit can reuse the file.
    let mut outgoing = vec![Vec::new(); all.len()];
    for (target, sources) in backlinks.iter().enumerate() {
        for &source in sources {
            outgoing[source].push(target)
        }
    }
    let old = prev.and_then(|p| p.canonicalize().ok());
    let cache: V = old
        .as_ref()
        .and_then(|p| fs::read(manifest(p)).ok())
        .and_then(|v| serde_json::from_slice(&v).ok())
        .unwrap_or_default();
    let mut keys = json!({});
    let prefix = hash(
        format!(
            "{}|{}|{origin}|{cfg}|{}",
            hash(&meta),
            format!(
                "{}{}{}{}{}{}",
                hash(include_bytes!("render/highlight.rs")),
                hash(include_bytes!("render/fonts.rs")),
                hash(include_bytes!("render/pictures.rs")),
                hash(include_bytes!("render.rs")),
                hash(include_bytes!("render/prose.rs")),
                hash(include_bytes!("render/gallery.rs"))
            ),
            site.gallery
        )
        .as_bytes(),
    );
    let mut feed = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom" xmlns:content="http://purl.org/rss/1.0/modules/content/"><channel><title>{}</title><link>{origin}/</link><description>{}</description>"#,
        field(cfg, "name"),
        field(cfg, "description")
    );
    let built = std::env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|s| s.parse().ok())
        .and_then(|sec| chrono::DateTime::from_timestamp(sec, 0))
        .unwrap_or_else(chrono::Utc::now);
    feed += &format!(
        r#"<language>zh-CN</language><atom:link href="{origin}/rss.xml" rel="self" type="application/rss+xml"/><lastBuildDate>{}</lastBuildDate>"#,
        built.to_rfc2822()
    );
    let mut reused = 0;
    for (i, p) in all.iter().enumerate() {
        let slug = text(p, "slug");
        let path = format!("blog/{slug}/index.html");
        let mut near = String::new();
        for (n, class, label) in [
            (i + 1, "prev", "上一篇"),
            (i.wrapping_sub(1), "next", "下一篇"),
        ] {
            if let Some(other) = all.get(n) {
                near += &format!(
                    r#"<a class="{class}" href="/blog/{}/"><span class="label">{label}</span><span class="t">{}</span></a>"#,
                    field(other, "slug"),
                    field(other, "title")
                )
            }
        }
        let mut extra = related(all, &info[i], &groups, i);
        if !backlinks[i].is_empty() {
            extra += &format!(
                r#"<section class="backlinks" aria-labelledby="backlinks-title"><h2 class="bl-title" id="backlinks-title">提到这篇的文章<span class="bl-count num">{}</span></h2><ul class="bl-list">"#,
                backlinks[i].len()
            );
            for &k in &backlinks[i] {
                let date = field(&all[k], "date");
                extra += &format!(
                    r#"<li><a class="bl-item" href="/blog/{}/"><span class="bl-head"><span class="bl-t">{}</span><time class="num" datetime="{date}">{date}</time></span></a></li>"#,
                    field(&all[k], "slug"),
                    field(&all[k], "title")
                )
            }
            extra += "</ul></section>";
        }
        let mut refs = json!({});
        for &target in &outgoing[i] {
            let dest = &all[target];
            refs[text(dest, "slug")] = json!({"t":dest["title"],"s":dest["description"],"g":dest["tags"],"d":dest["date"],"m":reading_minutes(dest)});
        }
        if !outgoing[i].is_empty() {
            extra += &format!(
                r#"<script type="application/json" id="ref-data">{}</script>"#,
                refs.to_string().replace('<', "\\u003c")
            );
        }
        let mut stable = p.clone();
        stable["body"] = json!(bodies[i]);
        for k in [
            "updated",
            "version",
            "liveSlug",
            "deleted",
            "firstPublished",
            "publishAt",
            "state",
            "published",
            "id",
        ] {
            if k != "updated" || !stable[k].is_string() {
                stable.as_object_mut().context("post")?.remove(k);
            }
        }
        let embedded = if bodies[i].contains("::gallery[") {
            album_key.as_str()
        } else {
            ""
        };
        let key = hash(format!("{prefix}{stable}{near}{extra}{embedded}").as_bytes());
        site.pictures.files.clear();
        let assets = items(&cache[slug], "files")
            .filter_map(V::as_str)
            .collect::<Vec<_>>();
        let reuse = cache[slug]["key"] == key
            && old.as_ref().is_some_and(|d| {
                d.join(&path).is_file()
                    && assets
                        .iter()
                        .all(|name| safe(name) && d.join("assets").join(name).is_file())
            });
        let (html, toc) = if !reuse || i < 30 {
            let (html, toc) = markdown(&stable, &site.parts);
            static LINK: LazyLock<Regex> =
                LazyLock::new(|| Regex::new(r#"<a href="/blog/([^/"]+)/"#).unwrap());
            let html = if outgoing[i].is_empty() {
                html
            } else {
                LINK.replace_all(&html, |c: &regex::Captures| {
                    let slug = percent_encoding::percent_decode_str(&c[1]).decode_utf8_lossy();
                    if let Some(&target) = lookup.get(slug.as_ref()) {
                        let key = text(&all[target], "slug");
                        if refs.get(key).is_some() {
                            return format!(r#"<a data-ref="{}" href="/blog/{}/"#, esc(key), &c[1]);
                        }
                    }
                    c[0].to_string()
                })
                .into_owned()
            };
            (gallery::embed(html, albums), toc)
        } else {
            Default::default()
        };
        if let Some(dir) = old.as_ref().filter(|_| reuse) {
            for name in assets {
                let target = root.join("assets").join(name);
                if !target.is_file() {
                    link(&dir.join("assets").join(name), &target)?
                }
                site.pictures.files.push(name.into());
            }
            for ext in ["", ".br", ".gz"] {
                let rel = format!("{path}{ext}");
                if dir.join(&rel).is_file() {
                    link(&dir.join(&rel), &root.join(rel))?
                }
            }
            site.urls.push(format!("/blog/{slug}/"));
            reused += 1;
        } else {
            site.article(p, &near, &html, &toc, &extra)?
        }
        keys[slug] = json!({"key":key,"files":site.pictures.files});
        let href = format!("{origin}/blog/{}/", rel(slug));
        if i < 30 {
            let date = NaiveDate::parse_from_str(text(p, "date"), "%Y-%m-%d")?
                .and_hms_opt(0, 0, 0)
                .unwrap()
                .and_utc()
                .to_rfc2822();
            let categories = items(p, "tags")
                .filter_map(V::as_str)
                .map(|tag| format!("<category>{}</category>", esc(tag)))
                .collect::<String>();
            feed+=&format!("<item><title>{}</title><link>{href}</link><guid isPermaLink=\"true\">{href}</guid><pubDate>{date}</pubDate><description>{}</description><content:encoded>{}</content:encoded>{categories}</item>",field(p,"title"),field(p,"description"),esc(&html.replace("src=\"/",&format!("src=\"{origin}/")).replace("href=\"/",&format!("href=\"{origin}/"))))
        }
        for alias in items(p, "aliases").filter_map(V::as_str) {
            if alias == slug {
                continue;
            }
            ensure!(
                safe(alias) && alias != "archive" && slugs.insert(alias.into()),
                "conflicting alias {alias}"
            );
            let dir = root.join("blog").join(alias);
            put(&dir.join("redirect.txt"), slug)?;
            put(
                &dir.join("index.html"),
                &format!(
                    r#"<!doctype html><meta charset="utf-8"><meta name="robots" content="noindex"><link rel="canonical" href="{href}"><meta http-equiv="refresh" content="0;url={href}"><a href="{href}">文章已迁移</a>"#
                ),
            )?;
        }
    }
    put(&root.join("rss.xml"), &(feed + "</channel></rss>"))?;
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">"#,
    );
    let dates: HashMap<_, _> = all
        .iter()
        .map(|p| {
            (
                format!("/blog/{}/", text(p, "slug")),
                p["updated"].as_str().unwrap_or(text(p, "date")),
            )
        })
        .collect();
    let latest = dates.values().copied().max();
    for path in site.urls {
        let date = match path.as_str() {
            "/" | "/blog/" | "/blog/archive/" | "/blog/series/ai-weekly/" => latest,
            _ => dates.get(&path).copied(),
        };
        let lastmod = date
            .map(|d| format!("<lastmod>{d}</lastmod>"))
            .unwrap_or_default();
        xml += &format!("<url><loc>{origin}{}</loc>{lastmod}</url>", rel(&path))
    }
    put(&root.join("sitemap.xml"), &(xml + "</urlset>"))?;
    put(&root.join("robots.txt"),&format!("User-agent: *\nAllow: /\nDisallow: /admin/\nDisallow: /_admin/\nDisallow: /_trap/\nSitemap: {origin}/sitemap.xml\n"))?;
    if prev.is_some() {
        fs::write(manifest(root), keys.to_string())?;
    }
    println!("Rust built {} posts, reused {reused}", all.len());
    Ok(())
}
pub fn cli() -> Result<()> {
    let origin = std::env::var("BLOG_ORIGIN").context("生产构建需要设置 BLOG_ORIGIN")?;
    let origin = origin.trim_end_matches('/');
    ensure!(!origin.is_empty(), "生产构建需要设置 BLOG_ORIGIN");
    let var = |k: &str, d: &str| PathBuf::from(std::env::var(k).unwrap_or_else(|_| d.into()));
    let input = var("CONTENT_DIR", "content");
    let out = var("OUT_DIR", "dist-native");
    let front = var("NATIVE_ASSETS", "/opt/site/frontend");
    let site = serde_json::from_slice(&fs::read(input.join("site.json"))?)?;
    let mut all = vec![];
    for file in fs::read_dir(input.join("blog"))? {
        let path = file?.path();
        if path.extension().is_none_or(|s| s != "md") {
            continue;
        }
        let src = fs::read_to_string(&path)?;
        let (mut p, body) = parse(&src);
        if p["draft"] == true {
            continue;
        }
        p["slug"] = json!(path
            .file_stem()
            .and_then(|s| s.to_str())
            .context("article name")?);
        p["body"] = json!(body);
        all.push(p);
    }
    let mut albums: Vec<V> = if input.join("albums.json").exists() {
        serde_json::from_slice(&fs::read(input.join("albums.json"))?)?
    } else {
        vec![]
    };

    fs::create_dir(&out).context("output must be new")?;
    let dir = std::env::var_os("GALLERY_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| input.join("gallery"));
    gallery::folders(&dir, &out, &mut albums)?;
    build(
        &front,
        &out,
        origin,
        &site,
        &mut all,
        &albums,
        None,
    )
}

fn blog_index(site: &Site, notes: &[&V], issues: bool, search: &str) -> String {
    let first = notes
        .iter()
        .find(|p| p["pinned"] == true || items(p, "extra").any(|s| s == "pinned: true"))
        .or(notes.first());
    let mut feature = String::from(r#"<p class="empty">还没有发布技术笔记。</p>"#);
    let mut rows = String::new();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut filters = String::new();
    if let Some(p) = first {
        let image = if local(text(p, "cover")) {
            format!(r#"<img src="{}" alt="">"#, field(p, "cover"))
        } else {
            r#"<canvas data-live="night" aria-hidden="true"></canvas>"#.into()
        };
        feature = format!(
            r#"<a class="feature" href="/blog/{}/"><div class="feature-media">{image}</div><p class="feature-meta">推荐阅读 · {minutes} 分钟<time datetime="{date}">{date}</time></p><h2 class="feature-title">{}</h2><p class="feature-desc">{}</p><p class="feature-foot">阅读全文 →</p></a>"#,
            field(p, "slug"),
            field(p, "title"),
            field(p, "description"),
            date = field(p, "date"),
            minutes = reading_minutes(p),
        );
        let year = format!("{}-", Utc::now().year());
        for row in notes {
            let mut labels = vec![];
            for t in std::iter::once("").chain(items(row, "tags").filter_map(V::as_str)) {
                if t.is_empty() && row["slug"] == p["slug"] {
                    continue;
                }
                if !t.is_empty() && !counts.contains_key(t) && counts.len() > 10 {
                    continue;
                }
                let n = counts.entry(t).or_default();
                if *n == 0 && !t.is_empty() {
                    filters += &format!(
                        r#"<a href="/blog/archive/?tag={}" data-topic="{}">{}</a>"#,
                        percent_encoding::utf8_percent_encode(
                            t,
                            percent_encoding::NON_ALPHANUMERIC
                        ),
                        esc(t),
                        esc(t)
                    )
                }
                if *n < 5 {
                    labels.push(t);
                    *n += 1;
                }
            }
            if labels.is_empty() {
                continue;
            }
            let date = field(row, "date");
            rows += &format!(
                r#"<li data-topics="{}"{}><a class="row" href="/blog/{}/"><h3 class="row-title">{}</h3><span class="row-meta">{}<span>{} 分钟</span><time datetime="{date}">{}</time></span>{}</a></li>"#,
                esc(&json!(labels).to_string()),
                if labels.contains(&"") { "" } else { " hidden" },
                field(row, "slug"),
                field(row, "title"),
                row["tags"][0]
                    .as_str()
                    .filter(|t| !t.is_empty())
                    .map(|tag| format!(r#"<span class="row-tag">{}</span>"#, esc(tag)))
                    .unwrap_or_default(),
                reading_minutes(row),
                date.strip_prefix(&year).unwrap_or(&date),
                text(&site.parts, "external"),
            )
        }
    }
    if notes.len() > 1 {
        rows = format!(
            r#"<section class="bh-recent" aria-labelledby="bh-recent"><header class="bh-sec-head"><h2 id="bh-recent">最近更新</h2><a class="text-link" href="/blog/archive/" data-all-posts>全部文章 →</a></header><nav class="topics"><a href="/blog/archive/" data-topic="" aria-current="true">全部</a>{filters}</nav><ol class="post-list">{rows}</ol><span class="sr-only" role="status" data-filter-status></span></section>"#
        )
    } else {
        rows = "<a href=\"/blog/archive/\">全部文章 →</a>".into()
    }
    fill(
        text(&site.parts, if issues { "withWeekly" } else { "blog" }),
        json!({"SEARCH":search,"LEAD":field(&site.site["blog"],"lead"),"NOW":field(&site.site["hero"],"now"),"NAME":field(site.site,"name"),"FEATURE":feature,"ROWS":rows}),
    )
}
fn related(all: &[V], info: &V, groups: &[Vec<usize>], i: usize) -> String {
    let item = |id: usize| {
        format!(
            r#"<li><a href="/blog/{}/">{}</a></li>"#,
            field(&all[id], "slug"),
            field(&all[id], "title")
        )
    };
    let mut out = String::new();
    if let Some(group) = info[3].as_u64() {
        let ids = &groups[group as usize];
        let pos = ids.partition_point(|&v| v > i);
        let links = ids
            .iter()
            .skip(pos.saturating_sub(3))
            .take(7)
            .copied()
            .map(item)
            .collect::<String>();
        out += &format!(
            r#"<section class="series"><h2>{} · 第 {} 篇</h2><ol>{links}</ol></section>"#,
            esc(series(&all[i])),
            pos + 1
        )
    }
    if let Some(v) = info[2].as_array().filter(|v| !v.is_empty()) {
        out += &format!(
            r#"<section class="related" aria-labelledby="related-title"><h2 class="bl-title" id="related-title">相关文章</h2><ul class="rel-list">{}</ul></section>"#,
            v.iter()
                .filter_map(V::as_u64)
                .map(|id| {
                    let p=&all[id as usize];
                    let date=field(p,"date");
                    let tags=items(p,"tags").filter_map(V::as_str).map(esc).collect::<Vec<_>>().join(" · ");
                    format!(r#"<li><a class="rel-item" href="/blog/{}/"><span class="rel-t">{}</span><span class="rel-d">{}</span><span class="rel-m"><time class="num" datetime="{date}">{date}</time><span>{tags}</span></span></a></li>"#,field(p,"slug"),field(p,"title"),field(p,"description"))
                })
                .collect::<String>()
        )
    }
    out
}

fn wiki(
    src: &str,
    from: usize,
    all: &[V],
    lookup: &HashMap<&str, usize>,
    backlinks: &mut [Vec<usize>],
) -> String {
    static WIKI: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\[\[([^\[\]\n]{1,500})\]\]").unwrap());
    static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\]\(/blog/([^/)\s]+)/").unwrap());
    if !src.contains("[[") && !src.contains("](/blog/") {
        return src.to_string();
    }
    let mut record = |id: usize| {
        if from != id && backlinks[id].last() != Some(&from) {
            backlinks[id].push(from)
        }
    };
    let mut out = String::new();
    let mut fence = false;
    for line in src.split_inclusive('\n') {
        if line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~") {
            fence = !fence;
        }
        if fence || line.starts_with("    ") {
            out += line;
            continue;
        }
        for (i, part) in line.split('`').enumerate() {
            if i > 0 {
                out.push('`')
            }
            if i % 2 == 1 {
                out += part;
                continue;
            }
            for c in LINK.captures_iter(part) {
                if let Some(&id) = lookup.get(&c[1]) {
                    record(id)
                }
            }
            out += &WIKI.replace_all(part, |c: &regex::Captures| {
                let raw = c[1].trim();
                let (key, label) = raw.split_once('|').unwrap_or((raw, ""));
                let (name, anchor) = key.split_once('#').unwrap_or((key, ""));
                let id = if name.is_empty() {
                    from
                } else if let Some(&id) = lookup.get(name) {
                    id
                } else {
                    return c[0].to_string();
                };
                record(id);
                let href = if name.is_empty() {
                    String::new()
                } else {
                    format!("/blog/{}/", text(&all[id], "slug"))
                };
                let fragment = if anchor.is_empty() {
                    String::new()
                } else {
                    format!(
                        "#{}",
                        percent_encoding::utf8_percent_encode(
                            &heading_id(anchor),
                            percent_encoding::NON_ALPHANUMERIC
                        )
                    )
                };
                let label = if !label.is_empty() {
                    label
                } else if name.is_empty() {
                    anchor
                } else {
                    text(&all[id], "title")
                };
                format!(
                    "[{}]({href}{fragment})",
                    esc(label).replace('[', "\\[").replace(']', "\\]")
                )
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn summary_and_minutes_use_visible_prose() {
        let body = format!("![图](img.jpg)\n\n{}\n\n```\n{}\n```", "文".repeat(600), "code ".repeat(400));
        let (stats, summary) = reading_info(&body);
        assert_eq!(stats, (2, 600));
        assert_eq!(summary, format!("{}…", "文".repeat(118)));
        assert_eq!(reading_info(&"word ".repeat(440)).0, (2, 440));
    }

    #[test]
    fn trusted_placeholders_are_only_substituted_once() {
        let out = fill(
            "@@TITLE@@ @@BODY@@",
            json!({"TITLE":"@@BODY@@","BODY":"<article>text</article>"}),
        );
        assert_eq!(out, "@@BODY@@ <article>text</article>");
    }

    #[test]
    fn weekly_citations_do_not_change_fenced_code() {
        let tag = r#"<grok:render type="render_inline_citation"><argument name="citation_id">12</argument></grok:render>"#;
        let code = format!("~~~\n{tag}\n~~~");
        assert_eq!(weekly(&format!("{tag}\n{code}")), format!("〔12〕\n{code}"));
        assert_eq!(
            weekly("&gt; 摘要\n\n&lt;script&gt;"),
            "> 摘要\n\n&lt;script&gt;"
        );
    }

    #[test]
    fn markdown_sanitizes_and_disambiguates_headings() {
        let (html, toc) = markdown(
            &json!({"body":"## 标题\n## 标题\n\n<script>alert(1)</script>\n\n[x](javascript:alert%281%29)"}),
            &json!({"orbit":"@@ITEMS@@"}),
        );
        assert!(html.contains("id=\"标题-2\""));
        assert!(toc.contains("#标题-2"));
        assert!(!html.contains("<script") && !html.contains("javascript:"));
    }

    #[test]
    fn alias_backlinks_exclude_code() {
        let posts = [
            json!({"slug":"new","title":"Article"}),
            json!({"slug":"other"}),
        ];
        let mut refs = vec![vec![], vec![]];
        let s = wiki(
            "[[old]] [[old|second]]",
            1,
            &posts,
            &HashMap::from([("old", 0)]),
            &mut refs,
        );
        assert_eq!(&s, "[Article](/blog/new/) [second](/blog/new/)");
        assert_eq!(refs[0], vec![1]);
        refs[0].clear();
        wiki(
            "~~~\n[[old]]\n~~~",
            1,
            &posts,
            &HashMap::from([("old", 0)]),
            &mut refs,
        );
        assert!(refs[0].is_empty());
    }
}

// Preserve fragment identifiers emitted by the original Markdown renderer.
fn heading_id(title: &str) -> String {
    static ENTITIES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"&[a-z#0-9]+;").unwrap());
    static BREAK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\p{L}\p{N}]+").unwrap());
    let lower = title.trim().to_lowercase();
    let plain = ENTITIES.replace_all(&lower, "");
    let slug = BREAK.replace_all(&plain, "-");
    let id = slug.trim_matches('-');
    if id.is_empty() {
        "section".into()
    } else {
        id.into()
    }
}
#[test]
fn old_heading_links_survive() {
    assert_eq!(
        heading_id("构建：从 Markdown 到静态页面"),
        "构建-从-markdown-到静态页面"
    );
    assert_eq!(heading_id("?!"), "section");
}
