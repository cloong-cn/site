use super::*;
use fs2::FileExt;
use std::io::Write;
use std::os::unix::fs::symlink;

fn persist(s: &State, q: &VecDeque<V>) -> Result<()> {
    let path = s.journal.get().context("queue not initialized")?;
    let base = path.parent().context("queue path")?;
    let mut tmp = tempfile::NamedTempFile::new_in(base)?;
    // Upload reports are large and not replayable. Only the publish worker owns this journal.
    let jobs = q
        .iter()
        .filter(|j| {
            j["route"].is_string() && (j["ended"].is_null() || number(j, "ended") > now() - 3600000)
        })
        .collect::<Vec<_>>();
    let mut jobs = jobs.into_iter().cloned().collect::<Vec<_>>();
    for j in &mut jobs {
        if j["route"] == "import" && !j["ended"].is_null() {
            j["result"]["report"] = json!([]);
            j["input"] = V::Null;
        }
    }
    serde_json::to_writer(&mut tmp, &jobs)?;
    tmp.flush()?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    fs::File::open(base)?.sync_all()?;
    Ok(())
}

fn recover(s: &State, base: &Path) -> Result<()> {
    let path = base.join(".native-queue.json");
    let mut q = s.queue.checked_lock()?;
    if path.exists() {
        ensure!(
            !path.is_symlink() && path.metadata()?.len() < 8 << 20,
            "invalid queue journal"
        );
        *q = serde_json::from_slice(&fs::read(&path)?)?;
        ensure!(q.len() <= 256, "invalid queue length");
        for j in q.iter_mut() {
            ensure!(
                j["id"].is_string()
                    && matches!(
                        text(j, "route"),
                        "posts/publish"
                            | "posts/unpublish"
                            | "posts/trash"
                            | "import"
                            | "publish-all"
                            | "site/save"
                            | "albums/delete"
                            | "albums/save"
                            | "deploys/rollback"
                    ),
                "invalid journal job"
            );
            if j["state"] == "running" {
                // A crash could have occurred on either side of COMMIT. Never replay a mutation blindly.
                j["state"] = json!("failed");
                j["code"] = json!("interrupted");
                j["error"] = json!("发布时服务中断，请核对线上版本和数据库后重新提交");
                j["ended"] = json!(now());
            }
        }
    }
    s.journal
        .set(path)
        .map_err(|_| anyhow::anyhow!("queue already loaded"))?;
    persist(s, &q)
}

pub fn submit(s: &State, db: &mut Db, route: &str, mut v: V) -> Result<Reply> {
    let id = number(&v, "id").to_string();
    let mut label = match route {
        "import" => "导入",
        "site/save" => "更新主页",
        "albums/save" => "更新图集",
        "albums/delete" => "删除图集",
        "deploys/rollback" => "版本回滚",
        _ => "重新发布全部",
    }
    .to_owned();
    if route.starts_with("posts/") {
        let p = posts::get(db, &id)?;
        guard(p["deleted"].is_null(), 409, "trashed", "文章在回收站")?;
        let action = match route {
            "posts/publish" => {
                guard(v["version"] == p["version"], 409, "changed", "文章已经修改")?;
                "发布"
            }
            "posts/trash" if p["state"] == "draft" => {
                db.one("UPDATE post SET deleted_at=@now,publish_at=NULL WHERE id=$1::bigint RETURNING id", &[&id])?;
                return ok(json!({"ok":true}));
            }
            "posts/trash" => "删除",
            _ => {
                guard(p["state"] != "draft", 409, "not_published", "文章未发布")?;
                "撤下"
            }
        };
        label = format!("{action}：{}", text(&p, "title"));
        v = json!({"id":p["id"],"version":p["version"],"slug":p["slug"],"at":v["at"]});
    } else if route == "deploys/rollback" {
        guard(build_name(text(&v, "build")), 400, "build", "无效版本")?
    }
    let mut q = s.queue.checked_lock()?;
    q.retain(|j| number(j, "ended") == 0 || number(j, "ended") > now() - 3600000);
    while q.len() >= 256 && q.front().is_some_and(|j| number(j, "ended") > 0) {
        q.pop_front();
    }
    if !v["at"].is_null()
        && q.iter().any(|j| {
            j["ended"].is_null()
                && j["route"] == route
                && j["input"]["id"] == v["id"]
                && j["input"]["at"] == v["at"]
        })
    {
        return ok(json!({"ok":true}));
    }
    guard(q.len() < 256, 429, "busy", "队列已满")?;
    let mut out = db.tx(|d| posts::settings(d, route, &v))?;
    if out["draft"] == true {
        return ok(out);
    }
    let key = token();
    out["job"] = json!(key);
    if !route.starts_with("posts/") && route != "deploys/rollback" && route != "import" {
        v = V::Null
    }
    q.push_back(json!({"id":key,"label":label,"state":"queued","step":0,"created":now(),"ended":null,"log":"","error":null,"code":null,"result":{},"route":route,"input":v}));
    if let Err(e) = persist(s, &q) {
        q.pop_back();
        return Err(e);
    }
    Ok(reply(202, out))
}
pub fn status(s: &State, id: &str) -> Result<Reply> {
    let q = s.queue.checked_lock()?;
    let mut job = q
        .iter()
        .find(|x| x["id"] == id)
        .ok_or_else(|| fail(404, "not_found", "任务不存在"))?
        .clone();
    job.as_object_mut().context("invalid job")?.remove("input");
    job["queue"] = json!(q
        .iter()
        .filter(|x| x["ended"].is_null())
        .map(|x| json!({"id":x["id"],"label":x["label"],"state":x["state"]}))
        .collect::<Vec<_>>());
    ok(job)
}
// Only expose reviewed messages. I/O and database errors can contain paths,
// connection details and private document text.
fn failure<'a>(job: &V, err: &'a anyhow::Error) -> (&'a str, String) {
    let stage = match (text(job, "route"), number(job, "step")) {
        ("import", _) => "导入文档",
        ("deploys/rollback", _) => "回滚版本",
        (_, 2) => "写入文章和图集",
        (_, 3) => "渲染静态页面",
        (_, 5) => "核对版本并切换网站",
        _ => "准备发布",
    };
    if let Some(p) = err.downcast_ref::<Problem>() {
        return (&p.1, format!("{stage}失败：{}", p.2));
    }
    let hint = if let Some(io) = err.downcast_ref::<std::io::Error>() {
        match io.kind() {
            std::io::ErrorKind::NotFound => "所需文件或目录不存在",
            std::io::ErrorKind::PermissionDenied => "文件或目录权限不足",
            std::io::ErrorKind::StorageFull => "存储空间不足",
            std::io::ErrorKind::WouldBlock => "资源正被占用，请稍后再试",
            _ => "文件读写异常，请查看服务日志",
        }
    } else if err.is::<chrono::ParseError>() {
        "请检查文章日期是否为 YYYY-MM-DD"
    } else if err.is::<serde_json::Error>() {
        "请检查站点或图集的 JSON 格式"
    } else if err.is::<postgres::Error>() || err.is::<rusqlite::Error>() {
        "数据库操作失败，请查看服务日志"
    } else {
        "请查看服务日志"
    };
    ("build", format!("{stage}失败：{hint}"))
}

fn worker_lock(base: &Path) -> Result<fs::File> {
    let lock = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(base.join(".native-worker.lock"))?;
    lock.try_lock_exclusive()
        .context("another admin already owns this queue")?;
    Ok(lock)
}

// Offline only. Never mutate the HTTP worker's journal or publish drafts.
pub fn publish_all(a: &App) -> Result<()> {
    let base = a.cfg.base().canonicalize()?;
    let _lock = worker_lock(&base)?;
    ensure!(base.join("live/index.html").is_file(), "no active site");
    let journal = base.join(".native-queue.json");
    if journal.try_exists()? {
        let jobs: Vec<V> = serde_json::from_slice(&fs::read(journal)?)?;
        ensure!(
            jobs.iter().all(|j| !j["ended"].is_null()),
            "unfinished publish jobs"
        );
    }
    let name = run(a, &[json!({"route":"publish-all"})], |_, _| Ok(()))?;
    println!("Published {name}");
    Ok(())
}

pub fn start(a: Arc<App>, stop: Arc<AtomicBool>) -> Result<thread::JoinHandle<Result<()>>> {
    let base = a.cfg.base().canonicalize()?;
    let lock = worker_lock(&base)?;
    let state = a.admin.as_ref().context("admin state missing")?;
    // Hold the exclusive journal lock through the last in-flight HTTP submission.
    state
        .worker_lock
        .set(lock)
        .map_err(|_| anyhow::anyhow!("worker already started"))?;
    recover(state, &base)?;
    Ok(thread::spawn(move || {
        let s = a.admin.as_ref().context("admin state missing")?;
        let mut next = 0;
        while !stop.load(Ordering::Acquire) {
            thread::sleep(Duration::from_millis(250));
            if stop.load(Ordering::Acquire) {
                break;
            }
            if now() >= next {
                next = now() + 60000;
                let mut d = a.db.checked_lock()?;
                if let Ok(due) = d.q("SELECT id,version,@ms(publish_at) AS at FROM post WHERE deleted_at IS NULL AND publish_at<=@now ORDER BY publish_at,id LIMIT 64", &[]) {
                    for p in due {
                        if stop.load(Ordering::Acquire) {
                            break;
                        }
                        if let Err(e) = submit(s, &mut d, "posts/publish", p) {
                            eprintln!("scheduled publish submission failed: {e:#}");
                        }
                    }
                }
            }
            let mut batch = vec![];
            {
                let mut q = s.queue.checked_lock()?;
                if stop.load(Ordering::Acquire) {
                    break;
                }
                for j in q.iter_mut().filter(|x| x["state"] == "queued").take(64) {
                    if !batch.is_empty()
                        && (j["route"] != "posts/publish"
                            || batch.iter().any(|x: &V| {
                                x["route"] != "posts/publish"
                                    || x["input"]["id"] == j["input"]["id"]
                            }))
                    {
                        break;
                    }
                    j["state"] = json!("running");
                    batch.push(j.clone());
                }
                if !batch.is_empty() {
                    if let Err(e) = persist(s, &q) {
                        for j in q.iter_mut().filter(|j| j["state"] == "running") {
                            j["state"] = json!("queued")
                        }
                        eprintln!("queue write failed: {e}");
                        drop(q);
                        thread::sleep(Duration::from_secs(5));
                        continue;
                    }
                }
            }
            if batch.is_empty() {
                continue;
            }
            let update = |f: &dyn Fn(&mut V)| -> Result<()> {
                for j in s
                    .queue
                    .checked_lock()?
                    .iter_mut()
                    .filter(|j| j["state"] == "running")
                {
                    f(j)
                }
                Ok(())
            };
            let progress = |n: i32, msg: &str| {
                update(&|j| {
                    j["step"] = json!(n);
                    j["log"] = json!(format!("{}{msg}\n", text(j, "log")))
                })
            };
            progress(1, &format!("准备构建，共 {} 个任务", batch.len()))?;
            let result = if batch[0]["route"] == "import" {
                progress(2, "检查文档和附件")?;
                files::import(&a, &batch[0]["input"]).and_then(|result| {
                    update(&|j| j["result"] = result.clone())?;
                    Ok(String::new())
                })
            } else {
                run(&a, &batch, progress)
            };
            if let Err(e) = &result {
                eprintln!("build failed: {e:#}");
            }
            update(&|j| {
                j["ended"] = json!(now());
                match &result {
                    Ok(name) => {
                        j["state"] = json!("done");
                        j["step"] = json!(6);
                        if !name.is_empty() {
                            j["result"]["live"] = json!(name);
                        }
                        if j["route"] == "posts/publish" {
                            j["result"]["url"] = json!(format!(
                                "{}/blog/{}/",
                                a.cfg.origin(),
                                text(&j["input"], "slug")
                            ))
                        }
                    }
                    Err(e) => {
                        j["state"] = json!("failed");
                        let (code, msg) = failure(j, e);
                        j["error"] = json!(msg);
                        j["code"] = json!(code);
                    }
                }
            })?;
            persist(s, &*s.queue.checked_lock()?).context("queue completion")?;
        }
        Ok(())
    }))
}
pub fn build_name(name: &str) -> bool {
    regex::Regex::new(r"^[0-9]{8}-[0-9]{6}-[0-9a-z]{1,12}$")
        .unwrap()
        .is_match(name)
}
fn switch(base: &Path, target: &Path) -> Result<()> {
    let tmp = base.join(format!(".link-{}", token()));
    // A relative link works both inside the container and under a host staging path.
    symlink(target.strip_prefix(base).unwrap_or(target), &tmp)?;
    fs::rename(tmp, base.join("live"))?;
    Ok(())
}
fn check(p: &V, v: &V) -> Result<()> {
    guard(
        p["version"] == v["version"]
            && p["deleted"].is_null()
            && (v["at"].is_null() || p["publishAt"] == v["at"]),
        409,
        "changed",
        "发布前文章已改动，请重新发布",
    )
}
// Rehearse a migrated database without starting HTTP or the scheduled publisher.
pub fn trial_build(a: &App) -> Result<()> {
    let base = a.cfg.base();
    ensure!(a.db.checked_lock()?.lite(), "trial requires SQLite");
    for name in [
        "live",
        "builds",
        ".native-queue.json",
        ".native-worker.lock",
    ] {
        ensure!(
            !base.join(name).try_exists()? && !base.join(name).is_symlink(),
            "use a fresh isolated site directory"
        );
    }
    run(a, &[json!({"route":"publish-all"})], |_, _| Ok(()))?;
    Ok(())
}

fn run(a: &App, batch: &[V], step: impl Fn(i32, &str) -> Result<()>) -> Result<String> {
    let cfg = &a.cfg;
    let base = cfg.base().canonicalize()?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(base.join(".deploy.lock"))?;
    lock.try_lock_exclusive()?;
    let builds = base.join("builds");
    fs::create_dir_all(&builds)?;
    if batch[0]["route"] == "deploys/rollback" {
        let name = text(&batch[0]["input"], "build");
        let target = builds.join(name);
        ensure!(
            build_name(name) && !target.is_symlink() && target.join("index.html").is_file(),
            "missing build"
        );
        switch(&base, &target)?;
        return Ok(name.into());
    }
    let (mut all, site, albums) = {
        let mut db = a.db.checked_lock()?;
        let mut all = db.q("SELECT p.id,p.aliases,r.slug,r.title,r.date,r.tags,r.description,r.cover,r.comments,r.body,r.extra,r.words,@ms(p.first_published_at) AS published FROM post p JOIN post_revision r ON r.id=p.published_revision WHERE p.deleted_at IS NULL", &[])?;
        for job in batch
            .iter()
            .filter(|j| text(j, "route").starts_with("posts/"))
        {
            let v = &job["input"];
            let mut p = posts::get(&mut db, &v["id"].to_string())?;
            check(&p, v)?;
            all.retain(|x| x["id"] != v["id"]);
            if job["route"] == "posts/publish" {
                let slug = p["slug"].clone();
                let old = p["liveSlug"].clone();
                let aliases = p["aliases"].as_array_mut().context("invalid aliases")?;
                aliases.retain(|x| *x != slug);
                if old.is_string() && old != slug && !aliases.contains(&old) {
                    aliases.push(old)
                }
                p["published"] = json!(p["firstPublished"].as_i64().unwrap_or_else(now));
                p["state"] = json!("published");
                all.push(p);
            }
        }
        let albums = db
            .q(
                "SELECT slug,data FROM album WHERE NOT draft ORDER BY id DESC",
                &[],
            )?
            .into_iter()
            .map(|r| {
                let mut v = r["data"].clone();
                v["slug"] = r["slug"].clone();
                v
            })
            .collect::<Vec<_>>();
        (all, posts::site(cfg, &mut db)?["data"].clone(), albums)
    };
    step(2, "写入文章和图集")?;
    let name = format!(
        "{}-{:08x}",
        Utc::now().format("%Y%m%d-%H%M%S"),
        rand::random::<u32>()
    );
    let dir = builds.join(&name);
    let stage = base.join(format!(".content-{name}"));
    let content = base.join("content");
    let before = base.join(format!(".previous-{name}"));
    let live = base.join("live");
    ensure!(!live.exists() || live.is_symlink(), "expected live symlink");
    let prev = if live.is_symlink() {
        Some(fs::read_link(&live)?)
    } else {
        None
    };
    fs::create_dir(&stage)?;
    fs::create_dir(&dir)?;
    let mut switched = false;
    let mut moved = false;
    let result = (|| -> Result<()> {
        fs::write(stage.join(".native-content"), &name)?;
        fs::create_dir(stage.join("blog"))?;
        for p in &all {
            let slug = text(p, "slug");
            ensure!(posts::valid(slug), "invalid slug");
            fs::write(stage.join(format!("blog/{slug}.md")), posts::markdown(p))?;
        }
        fs::write(stage.join("site.json"), site.to_string())?;
        fs::write(stage.join("albums.json"), serde_json::to_vec(&albums)?)?;
        step(3, "渲染静态页面")?;
        render::build(
            &render::assets(cfg),
            &dir,
            cfg.origin(),
            &site,
            &mut all,
            &albums,
            Some(&live),
        )?;
        step(5, "核对版本并切换网站")?;
        a.db.checked_lock()?.tx(|db| {
            for j in batch.iter().filter(|j| text(j, "route").starts_with("posts/")) {
                let v = &j["input"];
                let id = v["id"].to_string();
                let p = posts::get(db, &id)?;
                check(&p, v)?;
                match text(j, "route") {
                    "posts/publish" => {
                        let rev = posts::revision(db, &id, "publish")?;
                        let new = all.iter().find(|x| x["id"] == v["id"]).context("missing selected article")?;
                        db.one("UPDATE post SET published_revision=$1::bigint,aliases=$2::jsonb,publish_at=NULL,first_published_at=coalesce(first_published_at,@now) WHERE id=$3::bigint AND version=$4::integer RETURNING id", &[&rev, &new["aliases"].to_string(), &id, &v["version"].to_string()])?;
                        if p["liveSlug"].is_string() && p["liveSlug"] != p["slug"] {
                            db.q("UPDATE comment SET post=$1 WHERE post=$2", &[text(&p, "slug"), text(&p, "liveSlug")])?;
                        }
                    }
                    _ => {
                        db.one("UPDATE post SET published_revision=NULL,publish_at=NULL,deleted_at=CASE WHEN $2::boolean THEN @now ELSE NULL END WHERE id=$1::bigint RETURNING id", &[&id, if j["route"] == "posts/trash" { "1" } else { "0" }])?;
                    }
                }
            }
            if content.exists() {
                fs::rename(&content, &before)?;
            }
            fs::rename(&stage, &content)?;
            moved = true;
            switch(&base, &dir)?;
            switched = true;
            Ok(())
        })
    })();
    if let Err(e) = result {
        if switched {
            if let Some(p) = prev {
                switch(&base, &p)?
            } else {
                fs::remove_file(&live)?
            }
        }
        if moved {
            fs::rename(&content, &stage)?
        }
        if before.exists() {
            fs::rename(&before, &content)?
        }
        let _ = fs::remove_dir_all(stage);
        let _ = fs::remove_file(dir.with_extension("native.json"));
        let _ = fs::remove_dir_all(dir);
        return Err(e);
    }
    // Only retire content snapshots created by this service. Keep the original host export.
    if before.join(".native-content").is_file() && !before.is_symlink() {
        let _ = fs::remove_dir_all(before);
    }
    let _ = fs::write(
        builds.join(format!("{name}.label")),
        text(&batch[0], "label"),
    );
    if let Err(e) = prune(&builds, &name, cfg.num("native.keepBuilds", 5).max(2)) {
        eprintln!("release cleanup: {e}")
    }
    Ok(name)
}

// Never prune a legacy build or an unrecognized directory.
fn prune(dir: &Path, current: &str, keep: usize) -> Result<()> {
    let mut owned = vec![];
    for f in fs::read_dir(dir)? {
        let f = f?;
        let name = f.file_name().to_string_lossy().into_owned();
        if name != current
            && build_name(&name)
            && f.file_type()?.is_dir()
            && f.path().with_extension("native.json").is_file()
        {
            owned.push((f.metadata()?.modified()?, f.path()));
        }
    }
    owned.sort_by_key(|x| std::cmp::Reverse(x.0));
    for (_, path) in owned.into_iter().skip(keep - 1) {
        fs::remove_dir_all(&path)?;
        fs::remove_file(path.with_extension("native.json"))?;
        let _ = fs::remove_file(path.with_extension("label"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failures_include_stage_without_private_details() {
        let job = json!({"step":3});
        let e = std::io::Error::new(std::io::ErrorKind::NotFound, "/private/token").into();
        assert_eq!(
            failure(&job, &e).1,
            "渲染静态页面失败：所需文件或目录不存在"
        );
        let e = anyhow::anyhow!("private content");
        assert_eq!(failure(&job, &e).1, "渲染静态页面失败：请查看服务日志");
        assert_eq!(
            failure(&job, &fail(409, "changed", "文章已经修改")).0,
            "changed"
        );
    }

    #[test]
    fn restart_preserves_order_but_not_uncertain_mutations() {
        let base = tempfile::tempdir().unwrap();
        let s = State::default();
        recover(&s, base.path()).unwrap();
        let q = VecDeque::from([
            json!({"id":"1","route":"posts/trash","state":"running"}),
            json!({"id":"2","route":"posts/publish","state":"queued","input":{"id":7,"version":4}}),
            json!({"id":"3","route":"publish-all","state":"queued"}),
        ]);
        persist(&s, &q).unwrap();
        let next = State::default();
        recover(&next, base.path()).unwrap();
        let read = next.queue.lock().unwrap();
        assert_eq!(read[0]["code"], "interrupted");
        assert_eq!(read[1], q[1]);
        assert_eq!(read[2], q[2]);
    }
}
