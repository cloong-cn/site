use super::*;
use std::io::{Cursor, Seek, Write};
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
    let mut db = a.db.checked_lock()?;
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
struct Archive(ZipWriter<fs::File>, usize);
fn add_file(z: &mut Archive, name: &str, path: &Path) -> Result<()> {
    let mut file = fs::File::open(path)?;
    let size = file.metadata()?.len();
    guard(
        size <= (1 << 30) - z.1 as u64,
        413,
        "large",
        "导出超过 1 GiB，请使用主机备份",
    )?;
    z.1 += size as usize;
    z.0.start_file(
        name,
        SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
    )?;
    ensure!(
        std::io::copy(&mut Read::by_ref(&mut file).take(size), &mut z.0)? == size,
        "file changed during export"
    );
    Ok(())
}
fn add(z: &mut Archive, name: &str, b: &[u8]) -> Result<()> {
    guard(
        z.1 + b.len() <= 1 << 30,
        413,
        "large",
        "导出太大，请使用主机备份",
    )?;
    z.1 += b.len();
    z.0.start_file(
        name,
        SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
    )?;
    z.0.write_all(b)?;
    Ok(())
}
pub fn get(a: &App, route: &str, q: &Map) -> Result<Reply> {
    let base = a.cfg.base();
    let dir = base.join("media");
    if let Some(file) = route.strip_prefix("files/") {
        if let Some(name) = file.strip_prefix("images/") {
            let missing = || fail(404, "not_found", "没有这个文件");
            guard(
                !name.contains("..")
                    && !name.contains("//")
                    && !name.starts_with('/')
                    && regex::Regex::new(
                        r"(?i)^[\p{L}\p{N}_./ -]{1,200}\.(jpe?g|png|webp|gif|avif|svg)$",
                    )?
                    .is_match(name),
                404,
                "not_found",
                "没有这个文件",
            )?;
            let images = render::assets(&a.cfg)
                .join("images")
                .canonicalize()
                .map_err(|_| missing())?;
            let p = images.join(name).canonicalize().map_err(|_| missing())?;
            if !p.starts_with(&images) || !p.is_file() {
                return Err(missing());
            }
            let mime = match name
                .rsplit('.')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str()
            {
                "png" => "image/png",
                "gif" => "image/gif",
                "svg" => "image/svg+xml",
                "webp" => "image/webp",
                "avif" => "image/avif",
                _ => "image/jpeg",
            };
            return Ok(bytes(200, mime, fs::read(p)?).with_header(header(
                "Content-Security-Policy",
                "default-src 'none'; sandbox",
            )));
        }
        let rel = file
            .trim_start_matches("thumb/")
            .strip_prefix("media/")
            .ok_or_else(|| fail(404, "not_found", "没有这个文件"))?;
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
        return ok(json!({"files":library(&mut *a.db.checked_lock()?,&dir)?}));
    }
    if route == "deploys" {
        let b = base.join("builds");
        let live = fs::read_link(base.join("live"))
            .ok()
            .and_then(|x| x.file_name().map(|s| s.to_string_lossy().to_string()));
        let builds = names(&b)?.into_iter().filter(|x| jobs::build_name(x)).map(|n| json!({"name":n,"code":&n[16..],"label":fs::read_to_string(b.join(format!("{n}.label"))).unwrap_or_default()})).collect::<Vec<_>>();
        return ok(json!({"live":live,"builds":builds}));
    }
    let mut z = Archive(ZipWriter::new(tempfile::tempfile_in(&base)?), 0);
    let mut selected = std::collections::HashSet::new();
    let media_re = regex::Regex::new(r"/media/([0-9]{4}/[a-f0-9]{16}\.(?:jpg|png|webp|gif|svg))")?;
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
        prefix = format!("blog-backup-{}/", &n[5..20]);
        add_file(&mut z, &format!("{prefix}{n}"), &d.join(n))?;
    } else {
        let mut db = a.db.checked_lock()?;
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
            selected.extend(media_re.captures_iter(&md).map(|c| c[1].to_string()));
        }
        if ids.is_none() {
            let site = posts::site(&a.cfg, &mut db)?["data"].to_string();
            add(&mut z, "site.json", site.as_bytes())?;
            selected.extend(media_re.captures_iter(&site).map(|c| c[1].to_string()));
        }
    }
    for n in files {
        if backup || selected.contains(&n) {
            add_file(&mut z, &format!("{prefix}media/{n}"), &media_dir.join(n))?
        }
    }
    let mut archive = z.0.finish()?;
    archive.rewind()?;
    if backup {
        let _ = fs::write(base.join(".backup-downloaded"), "");
    }
    Ok(Response::from_file(archive)
        .boxed()
        .with_header(header("Content-Type", "application/zip"))
        .with_header(header("Cache-Control", "no-store"))
        .with_header(header(
            "Content-Disposition",
            "attachment; filename=blog.zip",
        )))
}
pub(crate) fn decode(b: &[u8]) -> Result<image::DynamicImage> {
    if photos::avif(b) {
        return decode(&photos::read_avif(b)?);
    }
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
    let taken = photos::taken(b);
    let (data, width, height, ext) = photos::normalize(b)
        .map_err(|_| fail(400, "image", "不支持的图片、含活动内容的 SVG 或图片过大"))?;
    let dir = base.join("media").join(Utc::now().format("%Y").to_string());
    fs::create_dir_all(&dir)?;
    let file = format!("{}.{ext}", &hash(&data)[..16]);
    let target = dir.join(file);
    if !target.exists() {
        let tmp = dir.join(token());
        fs::write(&tmp, data)?;
        fs::rename(tmp, &target)?;
    }
    Ok(
        json!({"path":format!("/{}",target.strip_prefix(base)?.display()),"width":width,"height":height,"taken":taken}),
    )
}
pub fn upload(a: &App, r: &mut Request, route: &str, q: &Map) -> Result<Reply> {
    if route == "upload" {
        return ok(picture(&a.cfg.base(), &body(r, 25 << 20)?)?);
    }
    let mut input = tempfile::Builder::new()
        .prefix(".native-import-")
        .tempfile_in(a.cfg.base())?;
    let size = std::io::copy(&mut r.as_reader().take((300 << 20) + 1), &mut input)?;
    guard(size <= 300 << 20, 413, "large", "上传超过 300 MiB")?;
    let name = q.get("name").map_or("import.md", String::as_str);
    guard(name.len() <= 512, 400, "name", "文件名太长")?;
    input.as_file().sync_all()?;
    let key = input
        .path()
        .file_name()
        .context("missing temporary file name")?
        .to_string_lossy()
        .to_string();
    let mode = q.get("mode").map_or("overwrite", String::as_str);
    guard(
        matches!(mode, "copy" | "skip" | "overwrite" | "replace"),
        400,
        "mode",
        "导入方式无效",
    )?;
    let data =
        json!({"file":key,"name":name,"mode":mode,"site":q.get("site").is_some_and(|v|v=="1")});
    let state = a.admin.as_ref().context("admin state missing")?;
    let mut db = a.db.checked_lock()?;
    let (_, path) = input.keep()?;
    let res = jobs::submit(state, &mut db, "import", data);
    if res.is_err() {
        let _ = fs::remove_file(path);
    }
    res
}
pub(super) fn import(a: &App, job: &V) -> Result<V> {
    let _media = a
        .admin
        .as_ref()
        .context("admin state missing")?
        .media
        .checked_lock()?;
    let key = text(job, "file");
    ensure!(
        key.strip_prefix(".native-import-").is_some_and(safe),
        "invalid import path"
    );
    let path = a.cfg.base().join(key);
    ensure!(!path.is_symlink(), "invalid import file");
    let input = fs::File::open(&path)?;
    let result = read_import(a, job, input);
    let _ = fs::remove_file(path);
    result
}
fn read_import(a: &App, job: &V, mut input: fs::File) -> Result<V> {
    let size = input.metadata()?.len();
    let name = text(job, "name");
    let mut spool = tempfile::tempfile_in(a.cfg.base())?;
    let mut docs = vec![];
    let mut images = Map::new();
    let mut site = None;
    if name.to_lowercase().ends_with(".zip") {
        let mut zip = zip::ZipArchive::new(input)?;
        guard(zip.len() <= 5000, 413, "large", "文件太多")?;
        let mut left = 1024u64 << 20;

        for i in 0..zip.len() {
            let file = zip.by_index(i)?;
            let rel = file.enclosed_name().context("invalid zip path")?;
            let path = rel.to_string_lossy().to_string();
            let mut data = vec![];
            let limit = left.min(25 << 20);
            file.take(limit + 1).read_to_end(&mut data)?;
            guard(data.len() as u64 <= limit, 413, "large", "单个文件过大")?;
            if matches!(
                rel.extension()
                    .and_then(|x| x.to_str())
                    .unwrap_or("")
                    .to_lowercase()
                    .as_str(),
                "md" | "markdown" | "json"
            ) {
                guard(data.len() <= 2 << 20, 413, "large", "单篇文档超过 2 MiB")?;
            }
            guard(data.len() as u64 <= left, 413, "large", "解压后太大")?;
            left -= data.len() as u64;
            match rel
                .extension()
                .and_then(|x| x.to_str())
                .unwrap_or("")
                .to_lowercase()
                .as_str()
            {
                "md" | "markdown" => {
                    docs.push((path, data.len()));
                    spool.write_all(&data)?;
                }
                "json" if rel.ends_with("site.json") && job["site"] == true => {
                    site = Some(serde_json::from_slice::<V>(&data)?)
                }
                "png" | "jpg" | "jpeg" | "webp" | "avif" | "gif" | "svg" => {
                    let p = picture(&a.cfg.base(), &data)?;
                    images.insert(path, text(&p, "path").into());
                }
                _ => {}
            }
        }
    } else {
        guard(size <= 2 << 20, 413, "large", "文档太大")?;
        let mut text = String::new();
        input.read_to_string(&mut text)?;
        docs.push((name.into(), text.len()));
        spool.write_all(text.as_bytes())?;
    }
    let replace = |mut src: String, doc: &str| {
        let parent = Path::new(doc).parent().unwrap_or(Path::new(""));
        for (path, new) in &images {
            if let Ok(local) = Path::new(path).strip_prefix(parent) {
                let rel = local.to_string_lossy();
                for prefix in ["", "./"] {
                    let original = format!("{prefix}{rel}");
                    let encoded = original.replace(' ', "%20");
                    for p in [original, encoded] {
                        src = src
                            .replace(&format!("]({p})"), &format!("]({new})"))
                            .replace(&format!("]({p} "), &format!("]({new} "))
                            .replace(&format!("\"{p}\""), &format!("\"{new}\""));
                    }
                }
            }
        }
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
    let mode = text(job, "mode");
    spool.rewind()?;
    let mut db = a.db.checked_lock()?;
    db.tx(|d| {
        for (file, len) in docs {
            let mut bytes=vec![0;len];
            spool.read_exact(&mut bytes)?;
            let src=String::from_utf8(bytes)?;
            let src = replace(src,&file);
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
            posts::settings(d, "site/save", &json!({"data":serde_json::from_str::<V>(&replace(data.to_string(),"site.json"))?,"base":base}))?;
        }
        Ok(())
    })?;
    Ok(json!({"added":added,"report":report,"site":site.is_some()}))
}
