use super::*;
use image::imageops::FilterType;

#[derive(Default)]
pub(super) struct Pictures {
    pub old: Option<PathBuf>,
    pub files: Vec<String>,
    seen: HashMap<String, (String, u32, u32)>,
}
impl Pictures {
    fn source(&mut self, root: &Path, src: &str) -> Result<Option<(String, u32, u32)>> {
        if let Some(found) = self.seen.get(src) {
            return Ok(Some(found.clone()));
        }
        if !local(src)
            || !["/images/", "/media/", "/assets/photo."]
                .iter()
                .any(|p| src.starts_with(p))
        {
            return Ok(None);
        }
        let path = root.join(&src[1..]);
        if !path.is_file()
            || !matches!(
                src.rsplit('.').next().unwrap_or("").to_lowercase().as_str(),
                "jpg" | "jpeg" | "png" | "webp"
            )
        {
            return Ok(None);
        }
        let (w, h) = image::image_dimensions(&path)?;
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 24_000_000 {
            return Ok(None);
        }
        let id = hash(&fs::read(path)?)[..24].to_owned();
        self.seen.insert(src.into(), (id.clone(), w, h));
        Ok(Some((id, w, h)))
    }
    fn file(&mut self, root: &Path, name: String) -> Result<(PathBuf, bool)> {
        let dest = root.join("assets").join(&name);
        self.files.push(name.clone());
        if !dest.is_file() {
            if let Some(prev) = &self.old {
                let path = prev.join("assets").join(&name);
                if path.is_file() && !path.is_symlink() {
                    link(&path, &dest)?;
                }
            }
        }
        let exists = dest.exists();
        Ok((dest, exists))
    }
    pub fn share(&mut self, root: &Path, src: &str) -> Result<Option<String>> {
        let Some((id, _, _)) = self.source(root, src)? else {
            return Ok(None);
        };
        let name = format!("share-{id}.jpg");
        let (dest, exists) = self.file(root, name.clone())?;
        if !exists {
            let image = crate::admin::decode(&fs::read(root.join(&src[1..]))?)?;
            image
                .resize_to_fill(1200, 630, FilterType::Triangle)
                .to_rgb8()
                .save(dest)?;
        }
        Ok(Some(format!("/assets/{name}")))
    }
    fn tag(&mut self, root: &Path, tag: &str, src: &str, wrapped: bool) -> Result<String> {
        let Some((id, w, h)) = self.source(root, src)? else {
            return Ok(tag.into());
        };
        if w < 320 {
            return Ok(tag.into());
        }
        let mut sets = [Vec::new(), Vec::new()];
        let mut full = None;
        for width in [480, 960, 1600] {
            let width = width.min(w);
            let mut scaled = None;
            for (i, ext) in ["webp", "avif"].iter().enumerate() {
                let name = format!("img-{id}-{width}.{ext}");
                let (dest, exists) = self.file(root, name.clone())?;
                if !exists {
                    if full.is_none() {
                        full = Some(crate::admin::decode(&fs::read(root.join(&src[1..]))?)?)
                    }
                    let img = scaled.get_or_insert_with(|| {
                        full.as_ref()
                            .unwrap()
                            .resize(width, h, FilterType::Triangle)
                    });
                    if i == 0 {
                        let rgba = img.to_rgba8();
                        let data =
                            webp::Encoder::from_rgba(rgba.as_raw(), rgba.width(), rgba.height())
                                .encode(80.);
                        fs::write(dest, &*data)?;
                    } else if let Err(e) = photos::encode_avif(img, &dest) {
                        eprintln!("AVIF unavailable, using WebP: {e}");
                        self.files.pop();
                        continue;
                    }
                }
                sets[i].push(format!("/assets/{name} {width}w"));
            }
            if width == w {
                break;
            }
        }
        let mut out = if wrapped {
            String::new()
        } else {
            "<picture>".into()
        };
        for (set, fmt) in sets.iter().zip(["webp", "avif"]).rev() {
            if !set.is_empty() {
                out += &format!(
                    r#"<source type="image/{fmt}" sizes="(max-width: 760px) 100vw, 760px" srcset="{}">"#,
                    set.join(", ")
                )
            }
        }
        if tag.contains(" width=") {
            out += tag
        } else {
            out += &tag.replacen(
                "<img ",
                &format!("<img width=\"{w}\" height=\"{h}\" decoding=\"async\" "),
                1,
            )
        }
        if !wrapped {
            out += "</picture>"
        }
        Ok(out)
    }
    pub fn enhance(&mut self, root: &Path, html: String) -> Result<String> {
        if !html.contains("<img ") {
            return Ok(html);
        }
        static RE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"<img [^>]*?\bsrc="(/(?:images/|media/|assets/photo\.)[^"]+)"[^>]*>"#)
                .unwrap()
        });
        let mut out = String::new();
        let mut offset = 0;
        for c in RE.captures_iter(&html) {
            let m = c.get(0).unwrap();
            out += &html[offset..m.start()];
            let src = &c[1];
            if src.ends_with(".svg") && local(src) && src.starts_with("/images/") {
                let dark = format!("{}.dark.svg", src.trim_end_matches(".svg"));
                if root.join(&dark[1..]).is_file() && out.ends_with("class=\"media is-raw\">") {
                    out.truncate(out.len() - 2);
                    out += " is-svg has-dark\">";
                    out += &m.as_str().replacen("<img ", "<img class=\"svg-light\" ", 1);
                    out += &m
                        .as_str()
                        .replacen("<img ", "<img class=\"svg-dark\" ", 1)
                        .replace(src, &dark);
                    offset = m.end();
                    continue;
                }
            }
            out += &self.tag(root, m.as_str(), src, out.ends_with("<picture>"))?;
            offset = m.end();
        }
        out += &html[offset..];
        Ok(out)
    }
}
