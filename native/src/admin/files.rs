use super::*;
use std::io::{Cursor, Write};
use zip::{write::SimpleFileOptions, ZipWriter};
fn names(dir: &Path) -> Result<Vec<String>> {
    if !dir.is_dir() {
        return Ok(vec![]);
    }
    let mut entries = vec![];
    for f in fs::read_dir(dir)? {
        let f = f?;
        if !f.file_type()?.is_symlink() {
            entries.push(f.file_name().to_string_lossy().to_string())
        }
    }
    entries.sort_by(|a, b| b.cmp(a));
    Ok(entries)
}
fn info(path: &Path, name: &str) -> Result<V> {
    let m = path.metadata()?;
    Ok(
        json!({"name":name,"size":m.len(),"at":m.modified()?.duration_since(std::time::UNIX_EPOCH)?.as_millis() as i64}),
    )
}
fn media(dir: &Path) -> Result<Vec<String>> {
    let mut out = vec![];
    for y in names(dir)? {
        if y.len() == 4 && y.bytes().all(|b| b.is_ascii_digit()) {
            for file in names(&dir.join(&y))? {
                if safe(&file) && dir.join(&y).join(&file).is_file() {
                    out.push(format!("{y}/{file}"))
                }
            }
        }
    }
    Ok(out)
}
pub(super) fn path(dir: &Path, name: &str) -> Result<PathBuf> {
    guard(
        regex::Regex::new(r"^\d{4}/[a-f0-9]{16}\.(jpg|png|webp|gif|svg)$")?.is_match(name),
        400,
        "file",
        "图片地址无效",
    )?;
    let p = dir.join(name);
    guard(
        p.is_file() && !p.is_symlink() && p.canonicalize()?.starts_with(dir.canonicalize()?),
        404,
        "file",
        "找不到图片",
    )?;
    Ok(p)
}
fn library(db: &mut Db, dir: &Path) -> Result<Vec<V>> {
    let mut refs: HashMap<String, Vec<String>> = HashMap::new();
    let re = regex::Regex::new(r"/media/\d{4}/[a-f0-9]{16}\.(jpg|png|webp|gif|svg)")?;
    for sql in [
        "SELECT title,body,cover FROM post",
        "SELECT title,body,cover FROM post_revision",
        "SELECT data FROM album",
        "SELECT data FROM site_revision",
    ] {
        for row in db.q(sql, &[])? {
            for m in re.find_iter(&row.to_string()) {
                let list = refs.entry(m.as_str().into()).or_default();
                let title = if row["title"].is_null() {
                    "图集或主页"
                } else {
                    text(&row, "title")
                };
                if !list.iter().any(|x| x == title) {
                    list.push(title.into())
                }
            }
        }
    }
    let mut out = vec![];
    for file in media(dir)? {
        let mut v = info(&dir.join(&file), &file)?;
        let url = format!("/media/{file}");
        v["path"] = json!(url);
        v["usedBy"] = json!(refs.remove(&url).unwrap_or_default());
        v["history"] = json!(false);
        out.push(v)
    }
    out.sort_by_key(|x| -number(x, "at"));
    Ok(out)
}
pub fn delete(a: &App, url: &str) -> Result<Reply> {
    let dir = a.cfg.base().join("media");
    let name = url.trim_start_matches("/media/");
    let p = path(&dir, name)?;
    let mut db = a.db.lock().unwrap();
    let entries = library(&mut db, &dir)?;
    guard(
        entries
            .iter()
            .any(|x| x["path"] == format!("/media/{name}") && x["usedBy"] == json!([])),
        409,
        "used",
        "历史版本或当前内容仍使用此图",
    )?;
    let trash = a.cfg.base().join(".media-trash");
    fs::create_dir_all(&trash)?;
    fs::rename(p, trash.join(token()))?;
    ok(json!({"ok":true}))
}
struct Archive(ZipWriter<Cursor<Vec<u8>>>, usize);
fn add(z: &mut Archive, name: &str, b: &[u8]) -> Result<()> {
    guard(
        z.1 + b.len() <= 128 * 1024 * 1024,
        413,
        "large",
        "导出太大，请使用主机备份",
    )?;
    z.1 += b.len();
    z.0.start_file(
        name,
        SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
    )?;
    z.0.write_all(b)?;
    Ok(())
}
pub fn get(a: &App, route: &str, q: &Map) -> Result<Reply> {
    let base = a.cfg.base();
    let dir = base.join("media");
    if let Some(file) = route.strip_prefix("files/") {
        let rel = file
            .trim_start_matches("thumb/")
            .strip_prefix("media/")
            .context("media")?;
        let p = path(&dir, rel)?;
        if file.starts_with("thumb/") && p.extension().is_some_and(|s| s != "svg" && s != "gif") {
            let thumb = base.join("thumbs").join(rel).with_extension("thumb.jpg");
            if !thumb.is_file() {
                let img = decode(&fs::read(&p)?)?.thumbnail(360, 360);
                fs::create_dir_all(thumb.parent().context("thumb")?)?;
                let tmp = thumb.with_extension(token());
                img.save_with_format(&tmp, image::ImageFormat::Jpeg)?;
                fs::rename(tmp, &thumb)?;
            }
            return Ok(bytes(200, "image/jpeg", fs::read(thumb)?));
        }
        let mime = match p.extension().and_then(|x| x.to_str()) {
            Some("png") => "image/png",
            Some("webp") => "image/webp",
            Some("gif") => "image/gif",
            Some("svg") => "image/svg+xml",
            _ => "image/jpeg",
        };
        return Ok(bytes(200, mime, fs::read(p)?).with_header(header(
            "Content-Security-Policy",
            "default-src 'none'; sandbox",
        )));
    }
    if route == "media" {
        return ok(json!({"files":library(&mut a.db.lock().unwrap(),&dir)?}));
    }
    if route == "deploys" {
        let b = base.join("builds");
        let live = fs::read_link(base.join("live"))
            .ok()
            .and_then(|x| x.file_name().map(|s| s.to_string_lossy().to_string()));
        let builds = names(&b)?.into_iter().filter(|x| jobs::build_name(x)).map(|n| json!({"name":n,"code":&n[16..],"label":fs::read_to_string(b.join(format!("{n}.label"))).unwrap_or_default()})).collect::<Vec<_>>();
        return ok(json!({"live":live,"builds":builds}));
    }
    let mut z = Archive(ZipWriter::new(Cursor::new(vec![])), 0);
    let mut selected = String::new();
    let backup = route.starts_with("backups");
    let media_dir = dir;
    let mut prefix = String::new();
    let files = media(&media_dir)?;
    if backup {
        let d = base.join("backups/db");
        let re = regex::Regex::new(r"^blog-\d{8}-\d{6}\.(dump|sqlite)$")?;
        let mut dumps = vec![];
        for n in names(&d)?.into_iter().filter(|n| re.is_match(n)) {
            dumps.push(info(&d.join(&n), &n)?)
        }
        if route == "backups" {
            let size = files
                .iter()
                .map(|n| media_dir.join(n).metadata().map(|x| x.len()))
                .collect::<std::io::Result<Vec<_>>>()?
                .iter()
                .sum::<u64>();
            return ok(
                json!({"enabled":d.is_dir(),"dumps":dumps,"mediaFiles":files.len(),"mediaBytes":size,"offsite":info(&base.join("backups/offsite.ok"),"").ok().map(|x|x["at"].clone()),"downloaded":info(&base.join(".backup-downloaded"),"").ok().map(|x|x["at"].clone())}),
            );
        }
        let n = q.get("name").context("name")?;
        guard(
            dumps.iter().any(|x| x["name"] == *n) && media_dir.is_dir(),
            404,
            "backup",
            "找不到完整备份",
        )?;
        ensure!(
            d.join(n).metadata()?.len() <= 128 * 1024 * 1024,
            "backup too large"
        );
        prefix = format!("blog-backup-{}/", &n[5..20]);
        add(&mut z, &format!("{prefix}{n}"), &fs::read(d.join(n))?)?;
    } else {
        let mut db = a.db.lock().unwrap();
        let ids = q.get("ids");
        for row in posts::list(&mut db, false)? {
            let id = row["id"].to_string();
            if ids.is_some_and(|x| !x.split(',').any(|i| i == id)) {
                continue;
            }
            let p = posts::get(&mut db, &id)?;
            let slug = text(&p, "slug");
            ensure!(posts::valid(slug), "invalid slug");
            let md = posts::markdown(&p);
            add(&mut z, &format!("posts/{slug}.md"), md.as_bytes())?;
            selected += &md;
        }
        if ids.is_none() {
            let site = posts::site(&a.cfg, &mut db)?["data"].to_string();
            add(&mut z, "site.json", site.as_bytes())?;
            selected += &site;
        }
    }
    for n in files {
        if backup || selected.contains(&n) {
            add(
                &mut z,
                &format!("{prefix}media/{n}"),
                &fs::read(media_dir.join(n))?,
            )?
        }
    }
    let archive = z.0.finish()?.into_inner();
    if backup {
        let _ = fs::write(base.join(".backup-downloaded"), "");
    }
    Ok(bytes(200, "application/zip", archive).with_header(header(
        "Content-Disposition",
        "attachment; filename=blog.zip",
    )))
}
fn decode(b: &[u8]) -> Result<image::DynamicImage> {
    let mut reader = image::ImageReader::new(Cursor::new(b)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(12000);
    limits.max_image_height = Some(12000);
    limits.max_alloc = Some(128 << 20);
    reader.limits(limits);
    use image::ImageDecoder;
    let mut decoder = reader
        .into_decoder()
        .map_err(|_| fail(400, "image", "图片无效"))?;
    let orientation = decoder.orientation()?;
    let mut img = image::DynamicImage::from_decoder(decoder)
        .map_err(|_| fail(400, "image", "图片无效或过大"))?;
    img.apply_orientation(orientation);
    Ok(img)
}
fn picture(base: &Path, b: &[u8]) -> Result<V> {
    let img = decode(b)?;
    let img = if img.width().max(img.height()) > 2560 {
        img.thumbnail(2560, 2560)
    } else {
        img
    };
    let mut data = Cursor::new(vec![]);
    let (fmt, ext) = if img.color().has_alpha() {
        (image::ImageFormat::Png, "png")
    } else {
        (image::ImageFormat::Jpeg, "jpg")
    };
    img.write_to(&mut data, fmt)?;
    let dir = base.join("media").join(Utc::now().format("%Y").to_string());
    fs::create_dir_all(&dir)?;
    let file = format!("{}.{ext}", &hash(data.get_ref())[..16]);
    let target = dir.join(file);
    if !target.exists() {
        let tmp = dir.join(token());
        fs::write(&tmp, data.into_inner())?;
        fs::rename(tmp, &target)?;
    }
    Ok(
        json!({"path":format!("/{}",target.strip_prefix(base)?.display()),"width":img.width(),"height":img.height()}),
    )
}
pub fn upload(a: &App, r: &mut Request, route: &str, q: &Map) -> Result<Reply> {
    if route == "upload" {
        return ok(picture(&a.cfg.base(), &body(r, 16 << 20)?)?);
    }
    let b = body(r, 32 << 20)?;
    let name = q.get("name").map_or("import.md", String::as_str);
    let mut docs = vec![];
    let mut images = Map::new();
    let mut site = None;
    if name.to_lowercase().ends_with(".zip") {
        let mut zip = zip::ZipArchive::new(Cursor::new(b))?;
        guard(zip.len() <= 3000, 413, "large", "文件太多")?;
        let mut left = 64 << 20;
        for i in 0..zip.len() {
            let file = zip.by_index(i)?;
            let rel = file.enclosed_name().context("invalid zip path")?;
            let path = rel.to_string_lossy().to_string();
            let mut data = vec![];
            file.take(left + 1).read_to_end(&mut data)?;
            guard(data.len() as u64 <= left, 413, "large", "解压后太大")?;
            left -= data.len() as u64;
            match rel
                .extension()
                .and_then(|x| x.to_str())
                .unwrap_or("")
                .to_lowercase()
                .as_str()
            {
                "md" | "markdown" => docs.push((path, String::from_utf8(data)?)),
                "json" if rel.ends_with("site.json") && q.get("site").is_some_and(|x| x == "1") => {
                    site = Some(serde_json::from_slice::<V>(&data)?)
                }
                "png" | "jpg" | "jpeg" | "webp" => {
                    let p = picture(&a.cfg.base(), &data)?;
                    images.insert(path, text(&p, "path").into());
                }
                _ => {}
            }
        }
    } else {
        docs.push((name.into(), String::from_utf8(b)?))
    }
    let replace = |mut src: String| {
        for (old, new) in &images {
            let old = old
                .split_once("media/")
                .map_or(old.clone(), |(_, s)| format!("media/{s}"));
            for prefix in ["../", "/", ""] {
                src = src
                    .replace(&format!("]({prefix}{old})"), &format!("]({new})"))
                    .replace(&format!("\"{prefix}{old}\""), &format!("\"{new}\""));
            }
        }
        src
    };
    let mut report = vec![];
    let mut added = 0;
    let mode = q.get("mode").map_or("overwrite", String::as_str);
    let mut db = a.db.lock().unwrap();
    db.tx(|d| {
        for (file, src) in docs {
            let src = replace(src);
            let (mut p, body) = render::parse(&src);
            let stem = Path::new(&file).file_stem().and_then(|x| x.to_str()).unwrap_or("import");
            let mut slug = if posts::valid(text(&p, "slug")) {
                text(&p, "slug").into()
            } else if posts::valid(stem) {
                stem.to_string()
            } else {
                format!("post-{}", &hash(src.as_bytes())[..10])
            };
            let mut result = "新建";
            if let Some(old) = d.q("SELECT id,version FROM post WHERE slug=$1 AND deleted_at IS NULL", &[&slug])?.pop() {
                match mode {
                    "skip" => result = "跳过",
                    "copy" => slug = format!("{slug}-{}", &token()[..6]),
                    _ => {
                        result = "覆盖";
                        p["id"] = old["id"].clone();
                        p["version"] = old["version"].clone();
                    }
                }
            }
            let mut extra=vec![];
            for (k,value) in p.as_object().context("front matter")? {
                if let Some(t)=value.as_str(){extra.push(format!("{k}: {t}"))}
                else if value.is_boolean(){extra.push(format!("{k}: {value}"))}
            }
            p["extra"]=json!(extra);
            p["slug"] = json!(slug);
            p["body"] = json!(body.trim());
            if p["title"].is_null() {
                p["title"] = json!(stem)
            }
            if p["date"].is_null() {
                p["date"] = json!(Utc::now().date_naive().to_string())
            }
            let saved = if result != "跳过" {
                added += 1;
                posts::save(d, &p, "import")?
            } else {
                V::Null
            };
            report.push(json!({"file":file,"title":p["title"],"slug":slug,"result":result,"notes":[],"id":saved["id"]}));
        }
        if let Some(data) = &site {
            let base = posts::site(&a.cfg, d)?["base"].clone();
            posts::settings(d, "site/save", &json!({"data":serde_json::from_str::<V>(&replace(data.to_string()))?,"base":base}))?;
        }
        Ok(())
    })?;
    let id = token();
    let mut queue = a.admin.as_ref().unwrap().queue.lock().unwrap();
    queue.push_back(json!({"id":id,"state":"done","step":6,"created":now(),"ended":now(),"label":"导入","log":"导入完成","result":{"added":added,"report":report,"site":site.is_some()}}));
    Ok(reply(202, json!({"job":id})))
}
