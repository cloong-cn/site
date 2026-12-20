use super::*;

// Filesystem albums are CLI inputs only. Never publish the original camera file.
pub(super) fn folders(dir: &Path, root: &Path, albums: &mut Vec<V>) -> Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let slug = entry.file_name().to_string_lossy().to_string();
        if !entry.file_type()?.is_dir() || !safe(&slug) || albums.iter().any(|v| v["slug"] == slug)
        {
            continue;
        }
        let path = entry.path().join("album.json");
        ensure!(!path.is_symlink(), "album metadata symlink");
        let mut album: V = if path.exists() {
            serde_json::from_str(fs::read_to_string(path)?.trim_start_matches('\u{feff}'))?
        } else {
            json!({})
        };
        ensure!(album.is_object(), "invalid album metadata");
        if album["draft"] == true {
            continue;
        }
        let mut photos = vec![];
        for file in fs::read_dir(entry.path())? {
            let file = file?;
            let name = file.file_name().to_string_lossy().to_string();
            if !file.file_type()?.is_file()
                || !matches!(
                    name.rsplit('.')
                        .next()
                        .unwrap_or("")
                        .to_ascii_lowercase()
                        .as_str(),
                    "jpg" | "jpeg" | "png" | "webp" | "avif"
                )
            {
                continue;
            }
            let mut photo = album["photos"][&name].clone();
            if photo["hidden"] == true {
                continue;
            }
            if !photo.is_object() {
                photo = json!({})
            }
            ensure!(file.metadata()?.len() <= 32 << 20, "album image too large");
            let bytes = fs::read(file.path())?;
            if text(&photo, "date").is_empty() {
                static DATE: LazyLock<Regex> = LazyLock::new(|| {
                    Regex::new(r"(20[0-9]{2})[-_.]?([0-9]{2})[-_.]?([0-9]{2})").unwrap()
                });
                photo["date"] = json!(photos::taken(&bytes).or_else(|| DATE
                    .captures(&name)
                    .map(|c| format!("{}-{}-{}", &c[1], &c[2], &c[3]))));
            }
            let id = hash(&bytes);
            let target = format!("assets/photo.{id}.jpg");
            if !root.join(&target).exists() {
                let img = crate::admin::decode(&bytes)?;
                let img = if img.width().max(img.height()) > 2560 {
                    img.thumbnail(2560, 2560)
                } else {
                    img
                };
                fs::create_dir_all(root.join("assets"))?;
                img.to_rgb8().save(root.join(&target))?;
            }
            photo["path"] = json!(format!("/{target}"));
            if album["cover"] == name {
                album["cover"] = photo["path"].clone()
            }
            photos.push(photo)
        }
        album["slug"] = json!(slug);
        album["photos"] = json!(photos);
        albums.push(album)
    }
    Ok(())
}

pub(super) fn prepare(root: &Path, albums: &[V]) -> Result<Vec<V>> {
    let mut out = vec![];
    for album in albums.iter().filter(|a| a["draft"] != true) {
        let mut album = album.clone();
        let slug = text(&album, "slug").to_string();
        ensure!(safe(&slug), "invalid album slug");
        if text(&album, "title").is_empty() {
            album["title"] = json!(slug)
        }
        let mut photos = vec![];
        for p in items(&album, "photos").filter(|p| p["hidden"] != true) {
            let src = text(p, "path");
            ensure!(
                local(src)
                    && (src.starts_with("/media/") || src.starts_with("/assets/photo."))
                    && !src.ends_with(".svg"),
                "invalid album photo"
            );
            let path = root.join(&src[1..]);
            ensure!(path.is_file(), "missing album photo {src}");
            let (w, h) = if src.ends_with(".gif") {
                let gif = gif::DecodeOptions::new().read_info(fs::File::open(path)?)?;
                (u32::from(gif.width()), u32::from(gif.height()))
            } else {
                image::image_dimensions(path)?
            };
            let mut photo = p.clone();
            photo["width"] = json!(w);
            photo["height"] = json!(h);
            let date = text(p, "date")
                .get(..10)
                .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
            photo["day"] = json!(date.map(|d| d.to_string()).unwrap_or_default());
            photos.push(photo)
        }
        if photos.is_empty() {
            continue;
        }
        photos.sort_by_key(|p| {
            (
                text(p, "day").is_empty(),
                field(p, "day"),
                field(p, "date"),
                field(p, "path"),
            )
        });
        album["latest"] = json!(photos.iter().map(|p| text(p, "day")).max());
        album["photos"] = V::Array(photos);
        out.push(album)
    }
    out.sort_by(|a, b| {
        text(b, "latest")
            .cmp(text(a, "latest"))
            .then(text(a, "slug").cmp(text(b, "slug")))
    });
    Ok(out)
}

fn img(p: &V) -> String {
    let alt = if text(p, "alt").is_empty() {
        field(p, "note")
    } else {
        field(p, "alt")
    };
    format!(
        r#"<picture><img loading="lazy" src="{}" alt="{alt}" width="{}" height="{}"></picture>"#,
        field(p, "path"),
        p["width"],
        p["height"]
    )
}
fn figure(p: &V) -> String {
    let mut cap = field(p, "note");
    if !cap.is_empty() {
        cap = format!(r#"<figcaption class="media-cap">{cap}</figcaption>"#)
    }
    let ratio = number(p, "width") as f64 / number(p, "height").max(1) as f64;
    format!(
        r#"<figure class="media is-image album-photo" tabindex="0" role="button" aria-label="放大查看照片" style="--ar:{ratio:.4}">{}{cap}</figure>"#,
        img(p)
    )
}
fn cover(a: &V) -> &V {
    items(a, "photos")
        .find(|p| p["path"] == a["cover"])
        .unwrap_or(&a["photos"][0])
}
pub(super) fn pages(site: &mut Site, albums: &[V]) -> Result<()> {
    if albums.is_empty() {
        return Ok(());
    }
    let total: usize = albums.iter().map(|a| items(a, "photos").count()).sum();
    let mut gallery = format!(
        r#"<main id="main" class="page-main"><div class="container"><header class="archive-head"><h1 class="archive-title">图集</h1><p class="archive-sub">{} 个图集，{total} 张照片</p></header><div class="albums">"#,
        albums.len()
    );
    for a in albums {
        let title = field(a, "title");
        let path = format!("/gallery/{}/", text(a, "slug"));
        let count = items(a, "photos").count();
        let description = field(a, "description");
        gallery += &format!(
            r#"<a class="album-card" href="{path}"><span class="album-cover">{}<span class="tile-name t">{title}</span></span><span class="album-info">{count} 张</span><span class="album-desc">{description}</span></a>"#,
            img(cover(a))
        );
        let mut body = format!(
            r#"<main id="main" class="page-main"><div class="album-page"><a class="back" href="/gallery/">全部图集</a><header class="album-head"><h1 class="album-title" id="album-title">{title}</h1><p class="album-lead">{description}</p><p class="album-info">{count} 张</p></header><ol class="timeline" data-album>"#
        );
        let month = a["timeline"] == "month";
        let photos = a["photos"].as_array().context("photos")?;
        let group = |p: &V| {
            text(p, "day")
                .get(..if month { 7 } else { 10 })
                .unwrap_or("")
                .to_string()
        };
        let mut ticks = String::new();
        let mut links = String::new();
        let mut groups = 0;
        for (i, g) in photos.chunk_by(|a, b| group(a) == group(b)).enumerate() {
            let day = group(&g[0]);
            let id = if day.is_empty() {
                format!("other-{i}")
            } else {
                day.clone()
            };
            let label = if day.is_empty() {
                "没有日期".into()
            } else {
                day.clone()
            };
            groups += 1;
            ticks += &format!(r#"<span class="tick" style="--k:{groups}"></span>"#);
            links += &format!(
                r##"<li><a class="dial-item" href="#d-{id}" aria-current="false"><span class="dial-zh">{label}</span></a></li>"##
            );
            let note = field(&a["days"], &day);
            let class = if g.len() == 1 { " is-one" } else { "" };
            body += &format!(
                r#"<li class="tl-day" id="d-{id}"><div class="tl-date"><span class="tl-dot"></span><h2 class="tl-label num">{label}</h2><span class="tl-count num">{} 张</span></div><div class="tl-body"><p class="tl-note">{note}</p><div class="photos{class}">{}</div></div></li>"#,
                g.len(),
                g.iter().map(|p| figure(p)).collect::<String>()
            );
        }
        body += "</ol></div></main>";
        if groups >= 2 {
            body += &fill(
                text(&site.parts, "ruler"),
                json!({"TITLE":title,"TICKS":ticks,"LINKS":links,"COUNT":(groups+1).to_string()}),
            );
        }
        site.page(
            &path,
            text(a, "title"),
            "album",
            body,
            "site-media.js",
            None,
        )?;
    }
    site.page(
        "/gallery/",
        "图集",
        "gallery",
        gallery + "</div></div></main>",
        "",
        None,
    )
}

pub(super) fn embed(html: String, albums: &[V]) -> String {
    static RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"<p>::gallery\[([\p{L}\p{N}._-]+)\](?:\{show=([0-9]+)\})?</p>").unwrap()
    });
    if !html.contains("::gallery[") {
        return html;
    }
    RE.replace_all(&html,|c:&regex::Captures|{
        let Some(a)=albums.iter().find(|v|v["slug"]==c[1]) else{return String::new()};
        let count=c.get(2).and_then(|s|s.as_str().parse::<usize>().ok()).unwrap_or(4).clamp(1,12);
        let first=cover(a);
        let rest=items(a,"photos").filter(|p|p["path"]!=first["path"]).collect::<Vec<_>>();
        let mut pictures=vec![figure(first)];
        let n=(count-1).min(rest.len());
        for i in 0..n{pictures.push(figure(rest[i*rest.len()/n]))}
        let pictures=if n>0{
            let ratio=number(first,"width") as f64/number(first,"height").max(1) as f64;
            let cards=pictures.iter().enumerate().map(|(i,p)|p.replace("album-photo\"", &format!("stack-card\" data-depth=\"{}\"",i.min(3)))).collect::<String>();
            format!(r#"<div class="stack" style="--ar:{ratio:.4}" data-count="{}">{cards}</div>"#,n+1)
        }else{pictures.remove(0)};
        format!(r#"<div class="album-embed">{pictures}<p class="album-more"><a href="/gallery/{}/"><span>{}</span><span class="album-more-go">打开图集</span></a></p></div>"#,field(a,"slug"),field(a,"title"))
    }).into_owned()
}
