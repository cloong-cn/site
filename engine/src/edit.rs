// A release is immutable. Bind the renderer snapshot to the actual previous
// output and all non-article inputs before attempting a local body edit.
use super::*;
use std::collections::BTreeMap;

type Index = BTreeMap<PathBuf, String>;
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
// Stream large media instead of buffering several originals per worker.
fn file_digest(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}
// Distribute subdirectories (including thousands of article directories)
// across workers. Only link into the unpublished output. The renderer owns
// assets/fonts until it has computed which subsets changed.
fn walk(root: &Path, rel: &Path, stage: Option<&Path>) -> Result<Index> {
    let stage = stage.filter(|_| !rel.starts_with("assets/fonts"));
    let mut index = Index::new();
    let mut dirs = Vec::new();
    let mut created = false;
    for item in fs::read_dir(root.join(rel))? {
        let item = item?;
        let kind = item.file_type()?;
        let name = rel.join(item.file_name());
        if kind.is_dir() {
            dirs.push(name);
        } else if kind.is_file() {
            let hash = file_digest(&item.path())?;
            if let Some(out) = stage {
                if !created {
                    fs::create_dir_all(out.join(rel))?;
                    created = true;
                }
                fs::hard_link(item.path(), out.join(&name))?;
            }
            index.insert(name, hash);
        } else {
            return Err("unsupported file type".into());
        }
    }
    let children = dirs
        .par_iter()
        .map(|dir| walk(root, dir, stage))
        .collect::<Result<Vec<_>>>()?;
    for child in children {
        index.extend(child);
    }
    Ok(index)
}
fn inventory(root: &Path) -> Result<Index> {
    walk(root, Path::new(""), None)
}
fn stamp(index: &Index) -> Result<String> {
    Ok(digest(&serde_json::to_vec(index)?))
}
pub struct Snapshot {
    cache: PathBuf,
    articles: Index,
    inputs: String,
}
impl Snapshot {
    pub fn prepare(cache: PathBuf, input: &Path, gallery: &Path, args: &[String]) -> Result<Self> {
        let mut inputs = vec![format!("{args:?}")];
        for path in [Path::new("scripts"), Path::new("src"), gallery] {
            inputs.push(if path.try_exists()? {
                stamp(&inventory(path)?)?
            } else {
                String::new()
            });
        }
        // Media are referenced by path and may be replaced independently.
        if let Some(media) = env::var_os("MEDIA_DIR").filter(|v| !v.is_empty()) {
            if Path::new(&media).try_exists()? {
                inputs.push(stamp(&inventory(Path::new(&media))?)?);
            }
        }
        for path in [
            "site.config.mjs".into(),
            "content/site.json".into(),
            "package.json".into(),
            "node_modules/.package-lock.json".into(),
            input.join("site.json"),
            input.join("albums.json"),
        ] {
            inputs.push(if path.try_exists()? {
                digest(&fs::read(path)?)
            } else {
                String::new()
            });
        }
        let sources = fs::read_dir(input.join("blog"))?.collect::<io::Result<Vec<_>>>()?;
        let articles = sources
            .par_iter()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".md"))
            .map(|e| -> Result<_> {
                let src = fs::read_to_string(e.path())?;
                let (_, body) = content::parse(&src);
                Ok((
                    PathBuf::from(e.file_name()),
                    format!(
                        "{}:{}",
                        digest(&src.as_bytes()[..src.len() - body.len()]),
                        digest(body.as_bytes())
                    ),
                ))
            })
            .collect::<Result<Index>>()?;
        Ok(Self {
            cache,
            articles,
            inputs: digest(&serde_json::to_vec(&inputs)?),
        })
    }
    fn record(&self, out: &Path, index: &Index) -> Result<()> {
        let marker = self.cache.join("release.json");
        let tmp = marker.with_extension(format!("{}.tmp", std::process::id()));
        let data = json!({
            "release": out.canonicalize()?,
            "inputs": self.inputs,
            "articles": self.articles,
            "snapshot": file_digest(&self.cache.join("edit.json"))?,
            "tree": stamp(index)?
        });
        let mut options = fs::OpenOptions::new();
        options.create(true).write(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(&tmp)?.write_all(&serde_json::to_vec(&data)?)?;
        fs::rename(tmp, marker)?;
        Ok(())
    }
    pub fn save(&self, out: &Path) -> Result<()> {
        self.record(out, &inventory(out)?)
    }
    pub fn attempt(
        &self,
        previous: &Path,
        input: &Path,
        out: &Path,
        args: &[String],
    ) -> Result<bool> {
        let manifest: Value = serde_json::from_slice(&fs::read(self.cache.join("release.json"))?)?;
        if manifest["release"] != json!(previous.canonicalize()?)
            || manifest["inputs"] != self.inputs
            || manifest["articles"].as_object().map(|m| m.len()) != Some(self.articles.len())
        {
            return Ok(false);
        }
        let mut changed = None;
        for (file, hash) in &self.articles {
            let old = &manifest["articles"][file.to_str().ok_or("invalid file")?];
            if old != hash {
                if changed.is_some() || old.as_str().and_then(|h| h.get(..64)) != hash.get(..64) {
                    return Ok(false);
                }
                changed = Some(file);
            }
        }
        let Some(file) = changed else {
            return Ok(false);
        };
        if manifest["snapshot"] != file_digest(&self.cache.join("edit.json"))? {
            return Ok(false);
        }
        let src = fs::read_to_string(input.join("blog").join(file))?;
        let (data, body) = content::parse(&src);
        // Validation and staging overlap rendering. A failed check discards
        // all staged links before the normal builder can write anything.
        let (checked, rendered) = rayon::join(
            || walk(previous, Path::new(""), Some(out)),
            || -> Result<Value> {
                let mut child = Command::new("node")
                    .args(["scripts/build.mjs", "--render-worker", "--edit-one"])
                    .args(args)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .spawn()?;
                push(
                    &mut child.stdin.take().unwrap(),
                    &json!({"file":file,"data":data,"body":body}),
                )?;
                let output = child.wait_with_output()?;
                if !output.status.success() {
                    return Err("single article renderer failed".into());
                }
                Ok(serde_json::from_slice(&output.stdout)?)
            },
        );
        let response = rendered?;
        if response.is_null() {
            return Ok(false);
        }
        let mut index = checked?;
        if manifest["tree"] != stamp(&index)? {
            return Ok(false);
        }
        let slug = response["slug"].as_str().ok_or("missing slug")?;
        if slug.is_empty() || slug.contains(['/', '\\']) || matches!(slug, "." | "..") {
            return Ok(false);
        }
        println!("生成页面和字体");
        let article = PathBuf::from("blog").join(slug).join("index.html");
        let feed = PathBuf::from("rss.xml");
        for path in [&article, &feed] {
            if index.remove(path).is_none() {
                return Ok(false);
            }
            // Detach every file that may be written, including compression
            // sidecars. Never write through a link to the prior release.
            fs::remove_file(out.join(path))?;
            for suffix in [".gz", ".br"] {
                let name = sidecar(path, suffix);
                if index.remove(&name).is_some() {
                    fs::remove_file(out.join(name))?;
                }
            }
        }
        for removed in response["removed"].as_array().ok_or("missing cuts")? {
            index.remove(&Path::new("assets").join(removed.as_str().ok_or("invalid font")?));
        }
        for rel in index.keys().filter(|p| p.starts_with("assets/fonts")) {
            let dest = out.join(rel);
            if !dest.is_file() {
                fs::create_dir_all(dest.parent().unwrap())?;
                fs::hard_link(previous.join(rel), dest)?;
            }
        }
        println!("压缩站点文件");
        for (rel, key) in [(article, "html"), (feed, "rss")] {
            let bytes = response[key].as_str().ok_or("invalid page")?.as_bytes();
            let dest = out.join(&rel);
            publish_file(&dest, bytes)?;
            index.insert(rel.clone(), digest(bytes));
            if bytes.len() >= 600 {
                compress(&dest, None, 5)?;
                for suffix in [".gz", ".br"] {
                    index.insert(
                        sidecar(&rel, suffix),
                        digest(&fs::read(sidecar(&dest, suffix))?),
                    );
                }
            }
        }
        for cut in response["cuts"].as_array().ok_or("missing fonts")? {
            let rel = Path::new("assets").join(cut.as_str().ok_or("invalid font")?);
            index.insert(rel.clone(), digest(&fs::read(out.join(rel))?));
        }
        self.record(out, &index)?;
        Ok(true)
    }
}
