// Run at the repository root. One long-lived JS renderer per build handles the
// site-specific Markdown, assets, templates and font subsetting.
mod content;
mod edit;
use flate2::{write::GzEncoder, Compression};
use rayon::prelude::*;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    env, fs,
    io::{self, BufRead, BufReader, BufWriter, Write},
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    time::Instant,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

fn push(w: &mut impl Write, data: &Value) -> Result<()> {
    serde_json::to_writer(&mut *w, data)?;
    w.write_all(b"\n")?;
    Ok(())
}
fn read(reader: &mut impl BufRead) -> Result<Value> {
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        return Err("renderer exited before completing the build".into());
    }
    Ok(serde_json::from_str(&line)?)
}
// The worker advertises only complete cache entries. Always check the bytes:
// publishing from the database can replace every file, even on a one-post edit.
fn send_sources(dir: &Path, known: &Value, w: &mut impl Write) -> Result<()> {
    let mut sent = 0;
    let mut reused = 0;
    if dir.try_exists()? {
        let mut files: Vec<_> = fs::read_dir(dir)?
            .map(|r| r.map(|e| e.file_name()))
            .collect::<io::Result<_>>()?;
        files.retain(|s| s.to_string_lossy().ends_with(".md"));
        files.sort_by(|a, b| {
            a.to_string_lossy()
                .encode_utf16()
                .cmp(b.to_string_lossy().encode_utf16())
        });
        for file in files {
            let src = fs::read_to_string(dir.join(&file))?;
            let file = file.to_str().ok_or("invalid file name")?;
            let key = format!("{:x}", Sha256::digest(src.as_bytes()));
            let (data, body) = content::parse(&src);
            if known[file] == key {
                reused += 1;
                push(w, &json!({"file":file,"data":data,"sourceKey":key}))?;
            } else {
                sent += 1;
                push(
                    w,
                    &json!({"file":file,"data":data,"sourceKey":key,"body":body}),
                )?;
            }
        }
    }
    println!("Rust sources: {sent} bodies sent, {reused} reused");
    push(w, &Value::Null)?;
    w.flush()?;
    Ok(())
}
fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}
fn publish_file(path: &Path, data: &[u8]) -> io::Result<()> {
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(path, data)
}
fn collect(dir: &Path, skip: &HashSet<PathBuf>, files: &mut Vec<PathBuf>) -> io::Result<()> {
    for e in fs::read_dir(dir)? {
        let e = e?;
        let kind = e.file_type()?;
        if kind.is_dir() {
            if !skip.contains(&e.path()) {
                collect(&e.path(), skip, files)?;
            }
        } else if kind.is_file()
            && matches!(
                e.path().extension().and_then(|s| s.to_str()),
                Some("html" | "js" | "css" | "json" | "svg" | "txt" | "xml")
            )
            && e.metadata()?.len() >= 600
        {
            files.push(e.path());
        }
    }
    Ok(())
}
fn compress(path: &Path, previous: Option<&Path>, quality: u32) -> Result<bool> {
    let data = fs::read(path)?;
    let br = sidecar(path, ".br");
    let gz = sidecar(path, ".gz");
    if let Some(old) = previous {
        if fs::read(old).is_ok_and(|before| before == data)
            && fs::hard_link(sidecar(old, ".br"), &br).is_ok()
        {
            if fs::hard_link(sidecar(old, ".gz"), &gz).is_ok() {
                return Ok(true);
            }
            fs::remove_file(&br)?;
        }
    }
    let mut gzip = GzEncoder::new(Vec::new(), Compression::best());
    gzip.write_all(&data)?;
    fs::write(gz, gzip.finish()?)?;
    let mut output = Vec::new();
    {
        let mut enc = brotli::CompressorWriter::new(&mut output, 16384, quality, 22);
        enc.write_all(&data)?;
    }
    fs::write(br, output)?;
    Ok(false)
}

fn run() -> Result<()> {
    let started = Instant::now();
    let args: Vec<_> = env::args().skip(1).collect();
    let preview = args.iter().any(|a| a == "--preview");
    let dev = args.iter().any(|a| a == "--dev");
    let publish = env::var("SITE_PUBLISH").as_deref() == Ok("1");
    let root = env::current_dir()?;
    if !root.join("scripts/build.mjs").is_file() {
        return Err("run from the project root".into());
    }
    let path = |name: &str, default: &str| {
        root.join(
            env::var(name)
                .ok()
                .filter(|s| !s.is_empty())
                .as_deref()
                .unwrap_or(default),
        )
    };
    let out = path("OUT_DIR", "dist");
    let input = path("CONTENT_DIR", "content");
    let previous = env::var_os("SITE_PREVIOUS")
        .filter(|s| {
            !s.is_empty()
                && publish
                && !dev
                && !preview
                && env::var_os("SITE_FULL_BUILD")
                    .unwrap_or_default()
                    .is_empty()
        })
        .map(PathBuf::from);
    if out.is_symlink() {
        return Err("output directory cannot be a symlink".into());
    }
    if out.exists() {
        let dst = out.canonicalize()?;
        if root.starts_with(&dst)
            || input.canonicalize()?.starts_with(&dst)
            || dst.starts_with(input.canonicalize()?.join("blog"))
            || previous
                .as_ref()
                .and_then(|p| p.canonicalize().ok())
                .is_some_and(|p| p.starts_with(&dst) || dst.starts_with(p))
        {
            return Err("output overlaps build inputs or previous release".into());
        }
        if fs::read_dir(&dst)?.next().is_some()
            && !["index.html", "sitemap.xml", "robots.txt"]
                .iter()
                .all(|name| dst.join(name).is_file())
        {
            return Err("use an empty output directory or a previous site build".into());
        }
        fs::remove_dir_all(&out)?;
    }
    fs::create_dir_all(&out)?;
    // Also reject a new subdirectory inside the previous release. The
    // parallel verifier must never traverse its own staging directory.
    if let Some(old) = previous.as_ref().and_then(|p| p.canonicalize().ok()) {
        if out.canonicalize()?.starts_with(old) {
            return Err("output overlaps previous release".into());
        }
    }
    let snapshot = if publish
        && !preview
        && !dev
        && env::var_os("SITE_FULL_BUILD")
            .unwrap_or_default()
            .is_empty()
        && env::var("COMMENTS_DEMO").as_deref() != Ok("1")
    {
        edit::Snapshot::prepare(
            path("SITE_CACHE_DIR", ".cache"),
            &input,
            &path("GALLERY_DIR", "content/gallery"),
            &args,
        )
        .ok()
    } else {
        None
    };
    if let (Some(state), Some(old)) = (&snapshot, &previous) {
        if state.attempt(old, &input, &out, &args).unwrap_or(false) {
            println!(
                "Rust single edit: article and RSS rebuilt in {} ms",
                started.elapsed().as_millis()
            );
            return Ok(());
        }
        // A failed link or an invalid previous build can leave partial output.
        // Never render over a hard link to an immutable release.
        if fs::read_dir(&out)?.next().is_some() {
            fs::remove_dir_all(&out)?;
            fs::create_dir_all(&out)?;
        }
    }
    let mut child = Command::new("node")
        .arg("scripts/build.mjs")
        .arg("--render-worker")
        .env(
            "SITE_EDIT_SNAPSHOT",
            if snapshot.is_some() { "1" } else { "0" },
        )
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut w = BufWriter::new(child.stdin.take().unwrap());
    let mut r = BufReader::new(child.stdout.take().unwrap());
    let mut linked = HashSet::new();
    let mut snapshot_saved = false;
    let mut skip = HashSet::new();
    let blog = out.join("blog");
    // Custom public files can share article directories. In that case walk them too.
    let isolated = !root.join("src/public/blog").try_exists()?;
    let result = (|| -> Result<usize> {
        send_sources(&input.join("blog"), &read(&mut r)?, &mut w)?;
        let meta = read(&mut r)?;
        let plan = content::plan(&meta, preview);
        drop(meta);
        push(&mut w, &plan.render)?;
        drop(w);
        fs::write(out.join("sitemap.xml"), plan.sitemap)?;
        fs::write(out.join("robots.txt"), plan.robots)?;
        if publish {
            for (alias, slug) in plan.redirects {
                publish_file(
                    &out.join("blog").join(alias).join("redirect.txt"),
                    slug.as_bytes(),
                )?;
            }
        }
        let mut count = 0;
        loop {
            let item = read(&mut r)?;
            if item["snapshotSaved"] == true {
                snapshot_saved = true;
                break;
            }
            if item.is_null() {
                break;
            }
            let file = Path::new(item[0].as_str().ok_or("missing page path")?);
            if !file.components().all(|c| matches!(c, Component::Normal(_))) {
                return Err("invalid page path".into());
            }
            let dest = out.join(file);
            // The renderer can link an unchanged page together with both
            // sidecars directly from the previous immutable release.
            if item.get(1).is_some_and(Value::is_null) {
                if previous.is_none()
                    || !dest.is_file()
                    || !sidecar(&dest, ".br").is_file()
                    || !sidecar(&dest, ".gz").is_file()
                {
                    return Err("missing linked page or sidecar".into());
                }
                if isolated {
                    if let Some(dir) = dest.parent() {
                        if dir.parent() == Some(blog.as_path())
                            && !dir.ends_with("archive")
                            && !dir.ends_with("series")
                        {
                            skip.insert(dir.to_owned());
                        }
                    }
                }
                linked.insert(dest);
            } else {
                if linked.contains(&dest) {
                    return Err("cannot overwrite linked page".into());
                }
                publish_file(
                    &dest,
                    item[1].as_str().ok_or("missing page HTML")?.as_bytes(),
                )?;
            }
            count += 1;
        }
        if count != plan.render["pages"].as_array().unwrap().len() {
            return Err("incomplete page set".into());
        }
        Ok(count)
    })();
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    let pages = result?;
    if !status.success() {
        return Err(format!("renderer failed: {status}").into());
    }
    let mut files = Vec::new();
    if !preview && !dev {
        collect(&out, &skip, &mut files)?;
    }
    let reused = skip.len()
        + files
            .par_iter()
            .map(|f| {
                if linked.contains(f) {
                    return Ok(1);
                }
                let old = previous
                    .as_ref()
                    .map(|dir| dir.join(f.strip_prefix(&out).unwrap()));
                compress(f, old.as_deref(), if publish { 5 } else { 11 }).map(usize::from)
            })
            .sum::<Result<usize>>()?;
    if let Some(state) = snapshot.filter(|_| snapshot_saved) {
        if let Err(e) = state.save(&out) {
            eprintln!("Edit snapshot skipped: {e}");
        }
    }
    println!(
        "Rust built {pages} pages, {} precompressed, {reused} reused in {} ms",
        files.len() + skip.len(),
        started.elapsed().as_millis()
    );
    Ok(())
}
fn main() -> Result<()> {
    let threads = std::thread::available_parallelism()?.get().min(8);
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build_global()?;
    run()
}
