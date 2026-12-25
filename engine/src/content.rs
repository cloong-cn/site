use serde_json::{json, Map, Value};
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
};

fn unquote(s: &str) -> &str {
    if s.len() >= 2
        && (s.starts_with('"') || s.starts_with('\''))
        && s.as_bytes().first() == s.as_bytes().last()
    {
        &s[1..s.len() - 1]
    } else {
        s
    }
}

// Same small front matter language as Posts.toFile, including indented lists.
pub fn parse(src: &str) -> (Value, &str) {
    let mut fields = Map::new();
    let mut key = "";
    let mut lines = src.split_inclusive('\n');
    if !matches!(lines.next(), Some("---\n" | "---\r\n")) {
        return (json!({}), src);
    }
    let header_start = src.find('\n').unwrap() + 1;
    let mut offset = header_start;
    for line in lines {
        let start = offset;
        offset += line.len();
        let line = line.trim_end_matches(['\r', '\n']);
        if line.starts_with("---") && start > header_start {
            let end = if line == "---" { offset } else { start + 3 };
            return (Value::Object(fields), &src[end..]);
        }
        if let Some(item) = line.trim_start().strip_prefix('-') {
            if !key.is_empty() && item.starts_with(char::is_whitespace) {
                if !fields[key].is_array() {
                    fields.insert(key.into(), json!([]));
                }
                fields
                    .get_mut(key)
                    .unwrap()
                    .as_array_mut()
                    .unwrap()
                    .push(json!(unquote(item.trim())));
                continue;
            }
        }
        let Some((name, raw)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim_end();
        if !name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
        {
            continue;
        }
        key = name;
        let v = raw.trim();
        let value = match v {
            "" => json!([]),
            "true" => json!(true),
            "false" => json!(false),
            _ if v.starts_with('[') && v.ends_with(']') => json!(v[1..v.len() - 1]
                .split(',')
                .map(|s| unquote(s.trim()))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()),
            _ => json!(unquote(v)),
        };
        fields.insert(key.into(), value);
    }
    (json!({}), src)
}

pub(crate) fn stats(text: &str) -> (usize, usize) {
    let (mut cjk, mut words, mut latin) = (0, 0, false);
    for ch in text.chars() {
        if matches!(ch,'㐀'..='鿿'|'豈'..='﫿') {
            cjk += 1;
        }
        let word = ch.is_ascii_alphanumeric();
        if word && !latin {
            words += 1;
        }
        latin = word;
    }
    let minutes = (cjk as f64 / 400. + words as f64 / 220.).round() as usize;
    (minutes.max(1), cjk + words)
}

pub fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

// The renderer supplies posts in date and locale-aware slug order. Stable indices
// serve as tie breakers and keep cross-references out of the serialized graph.
pub(crate) fn relationships(posts: &[Value]) -> (Vec<Value>, Vec<Vec<usize>>) {
    let mut series = HashMap::new();
    let mut groups: Vec<Vec<usize>> = vec![];
    let mut tags: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, p) in posts.iter().enumerate() {
        let name = text(p, "series");
        if !name.is_empty() {
            let id = *series.entry(name).or_insert_with(|| {
                groups.push(vec![]);
                groups.len() - 1
            });
            groups[id].push(i);
        }
        for tag in p["tags"].as_array().unwrap() {
            tags.entry(tag.as_str().unwrap()).or_default().push(i);
        }
    }
    for group in &mut groups {
        group.reverse();
    }
    let mut rankings = HashMap::new();
    let articles = posts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let name = text(p, "series");
            let group = series.get(name).filter(|&&id| groups[id].len() > 1);
            let mut labels: Vec<_> = p["tags"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap())
                .collect();
            labels.sort_unstable();
            labels.dedup();
            let best = rankings
                .entry((name, labels))
                .or_insert_with_key(|(_, keys)| {
                    let mut scores = HashMap::new();
                    for tag in keys {
                        for &j in &tags[tag] {
                            if name.is_empty() || text(&posts[j], "series") != name {
                                *scores.entry(j).or_insert(0usize) += 1;
                            }
                        }
                    }
                    let mut top = Vec::with_capacity(5);
                    for (j, score) in scores {
                        let item = (Reverse(score), j);
                        let pos = top.partition_point(|v| v < &item);
                        if pos < 4 {
                            top.insert(pos, item);
                            top.truncate(4);
                        }
                    }
                    top
                });
            let related: Vec<_> = best
                .iter()
                .map(|pair| pair.1)
                .filter(|&j| j != i)
                .take(3)
                .collect();
            let (minutes, words) = match (p["stats"][0].as_u64(), p["stats"][1].as_u64()) {
                (Some(m), Some(w)) => (m as usize, w as usize),
                _ => stats(text(p, "text")),
            };
            json!([minutes, words, related, group])
        })
        .collect();
    (articles, groups)
}

fn page(base: &str, i: usize) -> String {
    if i == 0 {
        base.into()
    } else {
        format!("{base}page/{}/", i + 1)
    }
}
fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub struct Plan {
    pub render: Value,
    pub redirects: Vec<(String, String)>,
    pub sitemap: String,
    pub robots: String,
}
pub fn plan(meta: &Value, preview: bool) -> Plan {
    let posts = meta["posts"].as_array().unwrap();
    let albums = meta["albums"].as_array().unwrap();
    let weekly = text(meta, "weekly");
    let origin = text(meta, "origin");
    let archive = "/blog/archive/";
    let wc = (meta["weeks"].as_u64().unwrap() as usize).div_ceil(12);
    let ac = if preview {
        1
    } else {
        posts
            .len()
            .div_ceil(meta["archiveSize"].as_u64().unwrap() as usize)
            .max(1)
    };
    let (articles, groups) = relationships(posts);
    let mut pages = vec![json!(["home", "/"]), json!(["about", "/about/"])];
    let visible = |p: &&Value| p["draft"] != true;
    let latest = posts
        .iter()
        .filter(visible)
        .map(|p| text(p, "modified"))
        .max()
        .unwrap_or("");
    let mut urls = vec![("/".to_string(), latest), ("/about/".into(), "")];
    if meta["work"] == true {
        pages.push(json!(["work", "/work/"]));
        urls.push(("/work/".into(), ""));
    }
    pages.push(json!(["blog", "/blog/"]));
    urls.push(("/blog/".into(), latest));
    urls.push((archive.into(), latest));
    let mut section_extra_urls: Vec<(String, &str)> = vec![];
    if let Some(sections) = meta["sections"].as_array() {
        let mut idx = 0usize;
        for sec in sections {
            let base = text(sec, "path");
            let count = sec["pages"].as_u64().unwrap_or(0) as usize;
            let live = sec["live"] == true;
            if live && count > 0 {
                urls.push((base.into(), latest));
                for i in 1..count {
                    section_extra_urls.push((page(base, i), ""));
                }
            }
            for i in 0..count {
                pages.push(json!(["section", page(base, i), idx]));
                idx += 1;
            }
        }
    } else {
        if posts
            .iter()
            .filter(visible)
            .any(|p| p["series"] == "AI 周报")
        {
            urls.push((weekly.into(), latest));
        }
        for i in 0..wc {
            pages.push(json!(["weekly", page(weekly, i), i]));
        }
        for i in 1..wc {
            section_extra_urls.push((page(weekly, i), ""));
        }
    }
    let mut taken = HashSet::from(["archive"]);
    for (i, p) in posts.iter().enumerate() {
        let slug = text(p, "slug");
        taken.insert(slug);
        pages.push(json!(["article", format!("/blog/{slug}/"), i]));
        if p["draft"] != true {
            urls.push((format!("/blog/{}/", text(p, "url")), text(p, "modified")));
        }
    }
    for i in 0..ac {
        pages.push(json!(["archive", page(archive, i), i]));
    }
    if !albums.is_empty() {
        pages.push(json!(["gallery", "/gallery/"]));
    }
    if albums.iter().any(|a| a[1] == true) {
        urls.push(("/gallery/".into(), ""));
    }
    for (i, a) in albums.iter().enumerate() {
        let url = format!("/gallery/{}/", a[0].as_str().unwrap());
        pages.push(json!(["album", url, i]));
        if a[1] == true {
            urls.push((format!("/gallery/{}/", a[2].as_str().unwrap()), ""));
        }
    }
    for i in 1..ac {
        urls.push((page(archive, i), ""));
    }
    urls.extend(section_extra_urls);
    pages.push(json!(["missing", "/404.html"]));
    if meta["admin"] == true {
        pages.extend([json!(["admin", "/_admin/"]), json!(["trap", "/_trap/"])]);
    }
    let mut redirects = vec![];
    for (i, p) in posts.iter().enumerate() {
        for a in p["aliases"].as_array().unwrap() {
            let alias = a.as_str().unwrap();
            if !taken.insert(alias) {
                continue;
            }
            pages.push(json!(["redirect", format!("/blog/{alias}/"), i]));
            if p["redirectable"] == true {
                redirects.push((alias.into(), text(p, "slug").into()));
            }
        }
    }
    let mut sitemap=String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n");
    for (url, date) in urls {
        sitemap += &format!("<url><loc>{}{}</loc>", xml(origin), xml(&url));
        if !date.is_empty() {
            sitemap += &format!("<lastmod>{date}</lastmod>");
        }
        sitemap += "</url>\n";
    }
    sitemap += "</urlset>\n";
    let robots =
        format!("User-agent: *\nAllow: /\nDisallow: /admin/\nDisallow: /_admin/\nDisallow: /_trap/\nSitemap: {origin}/sitemap.xml\n");
    Plan {
        render: json!({"pages":pages,"weeklyCount":wc,"archiveCount":ac,"articles":articles,"groups":groups}),
        redirects,
        sitemap,
        robots,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_and_mail_headers() {
        let (data, body) = parse("---\r\ntitle: 'AI: 周报'\r\ntags:\r\n  - AI\r\n  - '模型'\r\ndraft: false\r\naliases: [a, b]\r\n---\r\n正文");
        assert_eq!(
            data,
            json!({"title":"AI: 周报","tags":["AI","模型"],"draft":false,"aliases":["a","b"]})
        );
        assert_eq!(body, "正文");
        let broken = "---\n# 无结束符";
        assert_eq!(parse(broken), (json!({}), broken));
    }

    #[test]
    fn mixed_language_counts() {
        assert_eq!(stats("中文 Rust 1.85 hello-world"), (1, 7));
        assert_eq!(stats(&"文".repeat(600)), (2, 600));
        assert_eq!(stats(""), (1, 0));
    }

    #[test]
    fn oldest_first_series_and_related_tie_order() {
        let posts = [
            ("博客使用指南", vec!["ai", "news"]),
            ("博客使用指南", vec!["ai", "news"]),
            ("", vec!["ai"]),
            ("", vec!["ai", "news"]),
            ("", vec!["ai"]),
            ("", vec!["news"]),
        ]
        .map(|(series, tags)| json!({"series":series,"tags":tags,"text":"测试"}));
        let (links, series) = relationships(&posts);
        assert_eq!(series, vec![vec![1, 0]]);
        assert_eq!(links[0][2], json!([3, 2, 4]));
        assert_eq!(links[3][2], json!([0, 1, 2]));
    }

    #[test]
    fn no_alias_overwrite_or_draft_in_sitemap() {
        let meta = json!({"origin":"https://example.org","weekly":"/blog/series/ai-weekly/",
            "weeks":13,"archiveSize":1,"albums":[],"posts":[
             {"slug":"a","url":"a","tags":[],"aliases":["old","b","archive"],"redirectable":true},
             {"slug":"b","url":"b","tags":[],"aliases":["old"],"draft":true}]});
        let built = plan(&meta, false);
        assert_eq!(
            built.redirects,
            vec![(String::from("old"), String::from("a"))]
        );
        assert!(!built.sitemap.contains("/blog/b/"));
        assert_eq!(built.render["archiveCount"], 2);
        assert_eq!(built.render["weeklyCount"], 2);
        assert_eq!(plan(&meta, true).render["archiveCount"], 1);
    }
}
