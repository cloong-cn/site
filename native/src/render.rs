use super::*;
#[allow(dead_code)]
#[path = "../../engine/src/content.rs"]
mod content;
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
fn copy(from: &Path, to: &Path) -> Result<()> {
    for ent in fs::read_dir(from)? {
        let e = ent?;
        let target = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy(&e.path(), &target)?
        } else if e.file_type()?.is_file() && e.file_name() != "frontend.json" {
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
fn markdown(v: &V, parts: &V) -> (String, String) {
    let src = text(v, "body");
    let norm = if issue(v) {
        weekly(src)
    } else {
        src.to_string()
    };
    let mut html = String::new();
    let opts = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_MATH;
    html::push_html(&mut html, Parser::new_ext(&norm, opts));
    let clean = ammonia::Builder::default()
        .add_tags(["details", "summary", "sup", "section", "input"])
        .add_tag_attributes("code", ["class"])
        .add_tag_attributes("span", ["class"])
        .add_tag_attributes("input", ["type", "checked", "disabled"])
        .add_tag_attributes("img", ["loading"])
        .clean(&html)
        .to_string();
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
            json!({"ITEMS":links.join(""),"MINUTES":(norm.chars().count()/400+1).to_string(),"COUNT":count.to_string(),"PADDED":format!("{count:02}")}),
        )
    } else {
        String::new()
    };
    (html, orbit)
}
struct Site<'a> {
    site: &'a V,
    parts: V,
    origin: &'a str,
    root: &'a Path,
    urls: Vec<String>,
    gallery: bool,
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
        let mut desc = field(self.site, "description");
        let url = format!("{}{path}", self.origin);
        let mut img = "/og.jpg".to_owned();
        let mut kind = "website";
        let script = |file: &str| format!(r#"<script src="{}" defer></script>"#, self.asset(file));
        if !js.is_empty() {
            head += &script(js)
        }
        if let Some(p) = post {
            kind = "article";
            let cover = text(p, "cover");
            if cover.starts_with("/images/") || cover.starts_with("/media/") {
                img = cover.into()
            }
            if !text(p, "description").is_empty() {
                desc = field(p, "description")
            }
            let mut data = json!({"@context":"https://schema.org","@type":"BlogPosting","headline":title,"description":p["description"],"author":{"@type":"Person","name":self.site["name"],"url":format!("{}/",self.origin)},"mainEntityOfPage":url,"url":url,"image":format!("{}{img}",self.origin),"datePublished":p["date"],"keywords":p["tags"],"inLanguage":"zh-CN"});
            if p["updated"].is_string() {
                data["dateModified"] = p["updated"].clone()
            }
            head += &format!(
                r#"<meta property="article:published_time" content="{}"><script type="application/ld+json">{}</script>"#,
                field(p, "date"),
                data.to_string().replace('<', "\\u003c")
            );
            if body.contains("<pre><code") {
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
        let slug = text(p, "slug");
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
        let words = p["words"]
            .as_u64()
            .unwrap_or_else(|| text(p, "body").chars().count() as u64);
        let back = if issue(p) {
            "/blog/series/ai-weekly/"
        } else {
            "/blog/"
        };
        let body = format!(
            r#"<main id="main" class="page-main"><article class="article" data-share-src="{}" data-comments-src="{}" data-share-title="{title}" data-share-desc="{desc}" data-share-date="{date}" data-share-site="{}"><a class="back" href="{back}">← 返回列表</a>
 <div class="article-bar"><p class="article-meta"><time datetime="{date}">{date}</time><span>约 {words} 字</span><span>阅读约 {} 分钟</span></p>{}</div>
 <h1 class="article-title" id="article-title">{title}</h1><p class="article-lead">{desc}</p><div class="article-tags">{tags}</div><p class="age-note" data-age="{date}" hidden></p>
 <div class="prose">{html}</div>{extra}<nav class="post-nav">{near}</nav>{comments}</article></main>{toc}"#,
            self.asset("site-share.js"),
            self.asset("site-comments.js"),
            field(self.site, "name"),
            (words / 400).max(1),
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
    let mut out = String::from("<nav class=\"pager\">");
    if n > 1 {
        out += &format!(r#"<a href="{}">上一页</a>"#, url(base, n - 1))
    }
    if n < total {
        out += &format!(r#"<a href="{}">下一页</a>"#, url(base, n + 1))
    }
    out + "</nav>"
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
    let home = fill(
        text(&site.parts, "home"),
        json!({"BRAND":field(cfg,"brand"),"NAME":name,"INTRO":field(&cfg["hero"],"intro"),"ROLE":field(cfg,"role")}),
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
                r#"<div class="tile-media"><img loading="lazy" src="{}" alt="{}"></div>"#,
                field(p, "image"),
                field(p, "name")
            )
        }
        work += &format!(
            r#"<div class="tile-body"><h2>{}</h2><p>{}</p><p>{}</p>"#,
            field(p, "name"),
            field(p, "desc"),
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
        work += "</div></article>";
    }
    site.page(
        "/work/",
        "作品",
        "portfolio",
        work + "</div></main>",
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
        about + "</dl></div></main>",
        "site-work.js",
        None,
    )?;
    site.page(
        "/404.html",
        "页面不存在",
        "blog",
        r#"<main class="container subpage"><h1>页面不存在</h1><a href="/">回到首页</a></main>"#
            .into(),
        "",
        None,
    )?;
    let mut gallery = String::from("<main class=\"container subpage\"><h1>图集</h1>");
    for album in albums {
        let slug = text(album, "slug");
        ensure!(safe(slug), "album slug");
        let title = field(album, "title");
        let path = format!("/gallery/{slug}/");
        let mut body = format!(
            r#"<main class="container subpage"><h1>{title}</h1><p>{}</p>"#,
            field(album, "description")
        );
        let mut cover = String::new();
        for photo in items(album, "photos").filter(|v| v["hidden"] != true) {
            let src = text(photo, "path");
            if !local(src) {
                continue;
            }
            let picture = format!(
                r#"<img loading="lazy" src="{}" alt="{}" style="max-width:100%">"#,
                esc(src),
                field(photo, "alt")
            );
            if cover.is_empty() || album["cover"] == src {
                cover = picture.clone()
            }
            body += &format!(
                "<figure>{picture}<figcaption>{} {}</figcaption></figure>",
                field(photo, "date"),
                field(photo, "note")
            )
        }
        gallery += &format!(r#"<a class="album-card" href="{path}">{cover}{title}</a>"#);
        site.page(
            &path,
            text(album, "title"),
            "blog",
            body + "</main>",
            "",
            None,
        )?;
    }
    if !albums.is_empty() {
        site.page("/gallery/", "图集", "blog", gallery + "</main>", "", None)?
    }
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
    let key = format!("assets/posts.{}.json", &hash(index.as_bytes())[..10]);
    put(&site.root.join(&key), &index)?;
    let tags=tags.into_iter().map(|(tag,n)|format!(r#"<button class="chip" type="button" data-tag="{}" aria-pressed="false">{} <span class="count">{n}</span></button>"#,esc(tag),esc(tag))).collect::<String>();
    let archive = "/blog/archive/";
    let count = all.len().div_ceil(50).max(1);
    for i in 0..count {
        let rows = list(&all.iter().skip(i * 50).take(50).collect::<Vec<_>>())
            + &pager(archive, i + 1, count);
        let body = fill(
            text(&site.parts, "archive"),
            json!({"NAME":name,"INDEX":format!("/{key}"),"COUNT":all.len().to_string(),"TAGS":tags,"LIST":rows}),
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
    let header = format!(
        r#"<main id="main" class="page-main"><div class="container"><header class="archive-head"><nav class="blog-sections"><a href="/blog/">技术笔记</a> {} <a href="/blog/archive/">全部文章</a></nav><form class="search glass" action="/blog/archive/"><input type="search" name="q" placeholder="搜索文章"></form></header>"#,
        if weeks.is_empty() {
            ""
        } else {
            r#"<a href="/blog/series/ai-weekly/">AI 周报</a>"#
        }
    );
    let notes = all.iter().filter(|v| !issue(v)).collect::<Vec<_>>();
    site.page(
        "/blog/",
        "技术笔记",
        "blog blog-home",
        blog_index(site, &notes, !weeks.is_empty()),
        "site-blog-home.js",
        None,
    )?;
    let weeks = weeks.into_iter().rev().collect::<Vec<_>>();
    for (i, chunk) in weeks.chunks(12).enumerate() {
        let mut body = header.clone() + "<h1>AI 周报</h1>";
        for (date, entries) in chunk {
            body += &format!(
                "<section class=\"weekly-past\"><h2>{date} 至 {}</h2>{}</section>",
                *date + chrono::Duration::days(6),
                list(entries)
            )
        }
        body += &pager(weekly, i + 1, weeks.len().div_ceil(12));
        site.page(
            &url(weekly, i + 1),
            "AI 周报",
            "blog",
            body + "</div></main>",
            "",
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
        ensure!(
            p.is_file() && !p.is_symlink() && p.canonicalize()?.starts_with(src.canonicalize()?),
            "missing upload {name}"
        );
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
        parts,
        origin,
        root,
        urls: vec![],
        gallery: !albums.is_empty(),
    };
    ensure!(
        front.join("_admin/index.html").is_file() && front.join("_trap/index.html").is_file(),
        "missing backend UI"
    );
    copy(front, root)?;
    let media_dir = match prev {
        Some(l) => l.with_file_name("media"),
        None => std::env::var_os("MEDIA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("media")),
    };
    let mut seen = HashSet::new();
    media(root, &media_dir, cfg, &mut seen)?;
    for a in albums {
        let mut v = a.clone();
        if let Some(photos) = v["photos"].as_array_mut() {
            photos.retain(|p| p["hidden"] != true)
        }
        v["cover"] = V::Null;
        media(root, &media_dir, &v, &mut seen)?;
    }
    let mut slugs = HashSet::new();
    for p in all.iter_mut() {
        let slug = text(p, "slug");
        ensure!(
            safe(slug) && slug != "archive" && slugs.insert(slug.to_owned()),
            "invalid or duplicate address {slug}"
        );
        NaiveDate::parse_from_str(text(p, "date"), "%Y-%m-%d")?;
        if !p["tags"].is_array() {
            p["tags"] = json!([])
        }
        p["tags"].as_array_mut().unwrap().retain(V::is_string);
        p["series"] = json!(series(p));
        if p["description"].is_null() || text(p, "description").is_empty() {
            p["description"] = json!(text(p, "body")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(145)
                .collect::<String>())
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
            hash(include_bytes!("render.rs")),
            site.gallery
        )
        .as_bytes(),
    );
    let mut feed = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><rss version="2.0" xmlns:content="http://purl.org/rss/1.0/modules/content/"><channel><title>{}</title><link>{origin}/</link><description>{}</description>"#,
        field(cfg, "name"),
        field(cfg, "description")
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
            extra += "<section class=\"backlinks\"><h2>提到这篇的文章</h2><ul>";
            for &k in &backlinks[i] {
                extra += &format!(
                    r#"<li><a href="/blog/{}/">{}</a></li>"#,
                    field(&all[k], "slug"),
                    field(&all[k], "title")
                )
            }
            extra += "</ul></section>";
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
        let key = hash(format!("{prefix}{stable}{near}{extra}").as_bytes());
        let reuse = cache[slug] == key && old.as_ref().is_some_and(|d| d.join(&path).is_file());
        let (html, toc) = if !reuse || i < 30 {
            markdown(&stable, &site.parts)
        } else {
            Default::default()
        };
        if let Some(dir) = old.as_ref().filter(|_| reuse) {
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
        keys[slug] = json!(key);
        let href = format!("{origin}/blog/{}/", rel(slug));
        if i < 30 {
            let date = NaiveDate::parse_from_str(text(p, "date"), "%Y-%m-%d")?
                .and_hms_opt(0, 0, 0)
                .unwrap()
                .and_utc()
                .to_rfc2822();
            feed+=&format!("<item><title>{}</title><link>{href}</link><guid>{href}</guid><pubDate>{date}</pubDate><description>{}</description><content:encoded>{}</content:encoded></item>",field(p,"title"),field(p,"description"),esc(&html.replace("src=\"/",&format!("src=\"{origin}/")).replace("href=\"/",&format!("href=\"{origin}/"))))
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
    for path in site.urls {
        xml += &format!("<url><loc>{origin}{}</loc></url>", rel(&path))
    }
    put(&root.join("sitemap.xml"), &(xml + "</urlset>"))?;
    put(&root.join("robots.txt"),&format!("User-agent: *\nAllow: /\nDisallow: /_admin/\nDisallow: /_trap/\nSitemap: {origin}/sitemap.xml\n"))?;
    if prev.is_some() {
        fs::write(manifest(root), keys.to_string())?;
    }
    println!("Rust built {} posts, reused {reused}", all.len());
    Ok(())
}
pub fn cli() -> Result<()> {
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
    albums.retain(|v| v["draft"] != true);
    fs::create_dir(&out).context("output must be new")?;
    build(
        &front,
        &out,
        &std::env::var("BLOG_ORIGIN").unwrap_or_else(|_| "http://localhost".into()),
        &site,
        &mut all,
        &albums,
        None,
    )
}

fn blog_index(site: &Site, notes: &[&V], issues: bool) -> String {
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
            r#"<a class="feature" href="/blog/{}/"><div class="feature-media">{image}</div><p class="feature-meta">推荐阅读 · <time>{}</time></p><h2 class="feature-title">{}</h2><p class="feature-desc">{}</p><p class="feature-foot">阅读全文 →</p></a>"#,
            field(p, "slug"),
            field(p, "date"),
            field(p, "title"),
            field(p, "description")
        );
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
            rows += &format!(
                r#"<li data-topics="{}"{}><a class="row" href="/blog/{}/"><h3 class="row-title">{}</h3><span class="row-meta"><span class="row-tag">{}</span><time>{}</time></span></a></li>"#,
                esc(&json!(labels).to_string()),
                if labels.contains(&"") { "" } else { " hidden" },
                field(row, "slug"),
                field(row, "title"),
                esc(row["tags"][0].as_str().unwrap_or("")),
                field(row, "date")
            )
        }
    }
    if notes.len() > 1 {
        rows = format!(
            r#"<section class="bh-recent"><header class="bh-sec-head"><h2>最近更新</h2><a class="text-link" href="/blog/archive/" data-all-posts>全部文章 →</a></header><nav class="topics"><a href="/blog/archive/" data-topic="" aria-current="true">全部</a>{filters}</nav><ol class="post-list">{rows}</ol><span class="sr-only" role="status" data-filter-status></span></section>"#
        )
    } else {
        rows = "<a href=\"/blog/archive/\">全部文章 →</a>".into()
    }
    fill(
        text(&site.parts, if issues { "withWeekly" } else { "blog" }),
        json!({"LEAD":field(&site.site["blog"],"lead"),"NOW":field(&site.site["hero"],"now"),"NAME":field(site.site,"name"),"FEATURE":feature,"ROWS":rows}),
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
            r#"<section class="related"><h2>相关文章</h2><ul>{}</ul></section>"#,
            v.iter()
                .filter_map(V::as_u64)
                .map(|id| item(id as usize))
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
