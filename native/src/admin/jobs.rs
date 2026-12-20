use super::*;
use fs2::FileExt;
use std::os::unix::fs::symlink;
pub fn submit(s: &State, db: &mut Db, route: &str, mut v: V) -> Result<Reply> {
    let id = number(&v, "id").to_string();
    let mut label = match route {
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
    let mut q = s.queue.lock().unwrap();
    q.retain(|j| number(j, "ended") == 0 || number(j, "ended") > now() - 3600000);
    while q.len() >= 256 && q.front().is_some_and(|j| number(j, "ended") > 0) {
        q.pop_front();
    }
    guard(q.len() < 256, 429, "busy", "队列已满")?;
    let mut out = db.tx(|d| posts::settings(d, route, &v))?;
    if out["draft"] == true {
        return ok(out);
    }
    let key = token();
    out["job"] = json!(key);
    if !route.starts_with("posts/") && route != "deploys/rollback" {
        v = V::Null
    }
    q.push_back(json!({"id":key,"label":label,"state":"queued","step":0,"created":now(),"ended":null,"log":"","error":null,"code":null,"result":{},"route":route,"input":v}));
    Ok(reply(202, out))
}
pub fn status(s: &State, id: &str) -> Result<Reply> {
    let q = s.queue.lock().unwrap();
    let mut job = q
        .iter()
        .find(|x| x["id"] == id)
        .ok_or_else(|| fail(404, "not_found", "任务不存在"))?
        .clone();
    job.as_object_mut().unwrap().remove("input");
    job["queue"] = json!(q
        .iter()
        .filter(|x| x["ended"].is_null())
        .map(|x| json!({"id":x["id"],"label":x["label"],"state":x["state"]}))
        .collect::<Vec<_>>());
    ok(job)
}
pub fn start(a: Arc<App>) {
    thread::spawn(move || {
        let s = a.admin.as_ref().unwrap();
        let mut next = 0;
        loop {
            thread::sleep(Duration::from_millis(250));
            if now() >= next {
                next = now() + 60000;
                let mut d = a.db.lock().unwrap();
                if let Ok(due) = d.q("SELECT id,version,@ms(publish_at) AS at FROM post WHERE deleted_at IS NULL AND publish_at<=@now ORDER BY publish_at,id LIMIT 64", &[]) {
                    for p in due {
                        let _ = submit(s, &mut d, "posts/publish", p);
                    }
                }
            }
            let mut batch = vec![];
            {
                let mut q = s.queue.lock().unwrap();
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
            }
            if batch.is_empty() {
                continue;
            }
            let update = |f: &dyn Fn(&mut V)| {
                for j in s
                    .queue
                    .lock()
                    .unwrap()
                    .iter_mut()
                    .filter(|j| j["state"] == "running")
                {
                    f(j)
                }
            };
            let progress = |n: i32, msg: &str| {
                update(&|j| {
                    j["step"] = json!(n);
                    j["log"] = json!(format!("{}{msg}\n", text(j, "log")))
                })
            };
            progress(1, &format!("准备构建，共 {} 个任务", batch.len()));
            let result = run(&a, &batch, progress);
            if let Err(e) = &result {
                eprintln!("build failed: {e:#}");
            }
            update(&|j| {
                j["ended"] = json!(now());
                match &result {
                    Ok(name) => {
                        j["state"] = json!("done");
                        j["step"] = json!(6);
                        j["result"]["live"] = json!(name);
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
                        let (code, msg) = e
                            .downcast_ref::<Problem>()
                            .map_or(("build", "发布失败，请查看服务日志"), |p| {
                                (&p.1, &p.2)
                            });
                        j["error"] = json!(msg);
                        j["code"] = json!(code);
                    }
                }
            });
        }
    });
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
fn run(a: &App, batch: &[V], step: impl Fn(i32, &str)) -> Result<String> {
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
        let mut db = a.db.lock().unwrap();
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
    step(2, "写入文章和图集");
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
        step(3, "渲染静态页面");
        render::build(
            &render::assets(cfg),
            &dir,
            cfg.origin(),
            &site,
            &mut all,
            &albums,
            Some(&live),
        )?;
        step(5, "核对版本并切换网站");
        a.db.lock().unwrap().tx(|db| {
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
