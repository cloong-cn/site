use super::*;
use chrono::Datelike;
use std::{io::Write, os::unix::fs::OpenOptionsExt};
pub fn https(r: &Request) -> Result<()> {
    guard(
        r.remote_addr().is_some_and(|x| x.ip().is_loopback())
            && h(r, "X-Forwarded-Proto") == "https"
            && r.headers()
                .iter()
                .filter(|x| x.field.equiv("X-Forwarded-Proto"))
                .count()
                == 1,
        403,
        "https_required",
        "仅允许 HTTPS",
    )
}
fn source(name: &str, id: &str, key: &str) -> V {
    json!({"name":name,"id":id,"enabled":true,"success":0,"failed":0,"recent":[],"hash":hash(key.as_bytes())})
}
fn load(cfg: &Props) -> Result<V> {
    let path = cfg.base().join(".push-sources.json");
    let mut v = match fs::read(path) {
        Ok(b) => serde_json::from_slice(&b)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({"config":"","sources":[]}),
        Err(e) => return Err(e.into()),
    };
    let key = cfg.get("ingest.token", "");
    let digest = hash(key.as_bytes());
    ensure!(
        v["sources"].is_array() && v["config"].is_string(),
        "invalid push sources"
    );
    if !key.is_empty() && digest != v["config"] {
        v["config"] = json!(digest);
        let list = v["sources"]
            .as_array_mut()
            .context("invalid push sources")?;
        list.retain(|x| x["id"] != "config");
        list.push(source("配置文件接口", "config", key));
        store(cfg, &v)?;
    }
    Ok(v)
}
fn store(cfg: &Props, v: &V) -> Result<()> {
    let path = cfg.base().join(format!(".push-{}", token()));
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&path)?;
    f.write_all(v.to_string().as_bytes())?;
    f.sync_all()?;
    fs::rename(path, cfg.base().join(".push-sources.json"))?;
    Ok(())
}
fn visible(c: &Props, v: &V) -> bool {
    v["id"] != "config" || !c.get("ingest.token", "").is_empty()
}
pub fn sources(a: &App, s: &State, route: &str, input: &V) -> Result<Reply> {
    let _lock = s.sources.checked_lock()?;
    let cfg = &a.cfg;
    let mut v = load(cfg)?;
    let list = v["sources"]
        .as_array_mut()
        .context("invalid push sources")?;
    let name = text(input, "name").trim();
    let id = text(input, "id");
    let issue = matches!(route, "sources/create" | "sources/rotate");
    let key = token();
    if issue {
        guard(
            cfg.origin().starts_with("https://"),
            400,
            "https",
            "请先配置 HTTPS",
        )?
    }
    if matches!(route, "sources/create" | "sources/rename") {
        guard(
            !name.is_empty()
                && name.chars().count() <= 48
                && !name.chars().any(char::is_control)
                && !list
                    .iter()
                    .any(|x| x["id"] != id && text(x, "name").eq_ignore_ascii_case(name)),
            400,
            "name",
            "接口名称无效或已存在",
        )?
    }
    if route == "sources/create" {
        guard(list.len() < 32, 400, "limit", "最多创建 32 个接口")?;
        list.push(source(name, &token()[..16], &key))
    } else if route != "sources" {
        let i = list
            .iter()
            .position(|x| x["id"] == id && visible(cfg, x))
            .ok_or_else(|| fail(404, "missing", "接口不存在"))?;
        match route {
            "sources/delete" => {
                list.remove(i);
            }
            "sources/enable" | "sources/disable" => {
                list[i]["enabled"] = json!(route == "sources/enable")
            }
            "sources/rename" => list[i]["name"] = json!(name),
            "sources/rotate" => {
                list[i]["hash"] = json!(hash(key.as_bytes()));
                if id == "config" {
                    list[i]["id"] = json!(&token()[..16])
                }
            }
            _ => bail!("unknown action"),
        }
    }
    if route != "sources" {
        store(cfg, &v)?;
    }
    let list = v["sources"]
        .as_array_mut()
        .context("invalid push sources")?;
    list.retain(|x| visible(cfg, x));
    for x in list.iter_mut() {
        x.as_object_mut().context("source")?.remove("hash");
    }
    let mut out = json!({"url":format!("{}{}/api/ingest/draft",cfg.origin(),cfg.required("admin.path")?),"sources":list});
    if issue {
        out["token"] = json!(key)
    }
    ok(out)
}
fn auth(cfg: &Props, v: &V, key: &str) -> Result<usize> {
    let digest = hash(key.as_bytes());
    v["sources"]
        .as_array()
        .context("sources")?
        .iter()
        .position(|x| {
            cfg.origin().starts_with("https://")
                && visible(cfg, x)
                && x["enabled"] == true
                && bool::from(digest.as_bytes().ct_eq(text(x, "hash").as_bytes()))
        })
        .ok_or_else(|| fail(401, "auth", "凭据无效"))
}
pub fn receive(a: &App, s: &State, r: &mut Request, route: &str) -> Result<Reply> {
    https(r)?;
    if route != "import/ai-weekly" {
        a.rate(format!("push:{}", ip(r)), 10, 60000)?;
    } else if a.cfg.get("weekly.token", "").is_empty() {
        return Err(fail(404, "not_found", "没有这个地址"));
    }
    let cfg = &a.cfg;
    let key = h(r, "Authorization")
        .strip_prefix("Bearer ")
        .unwrap_or("")
        .to_owned();
    guard(
        !key.is_empty()
            && r.headers()
                .iter()
                .filter(|x| x.field.equiv("Authorization"))
                .count()
                == 1,
        401,
        "auth",
        "凭据无效",
    )?;
    if route == "import/ai-weekly" {
        guard(
            bool::from(key.as_bytes().ct_eq(cfg.get("weekly.token", "").as_bytes())),
            401,
            "auth",
            "凭据无效",
        )?;
        a.rate("weekly".into(), 30, 60000)?;
        let v = input(r, 512 * 1024)?;
        guard(
            v.as_object().is_some_and(|o| o.len() == 4)
                && ["id", "date", "subject", "body"]
                    .iter()
                    .all(|k| v[*k].is_string()),
            400,
            "fields",
            "仅接收字符串 id、date、subject、body",
        )?;
        let bidi = regex::Regex::new(r"[\u202A-\u202E\u2066-\u2069\u200E\u200F]")?;
        let subject = regex::Regex::new(r"[\x00-\x20\x7f]+")?
            .replace_all(&bidi.replace_all(text(&v, "subject"), ""), " ")
            .trim()
            .to_string();
        let body = text(&v, "body")
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .replace('\t', " ");
        let body = bidi.replace_all(&body, "");
        let body = regex::Regex::new(r"[\x00-\x09\x0b-\x1f\x7f]")?.replace_all(&body, "");
        let body = regex::Regex::new(r"[ \u00a0]+\n")?.replace_all(&body, "\n");
        let body = regex::Regex::new(r"\n{3,}")?.replace_all(&body, "\n\n");
        guard(
            subject.chars().count() <= 250 && body.trim().chars().count() <= 120000,
            400,
            "too_long",
            "周报内容过长",
        )?;
        let date = text(&v, "date");
        let week = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
            .map_err(|_| fail(400, "date", "日期格式无效"))?;
        guard(
            (2000..=9999).contains(&week.year()) && date == week.to_string(),
            400,
            "date",
            "日期格式无效",
        )?;
        let week = week.iso_week();
        let year = week.year();
        let n = week.week();
        let topic = regex::Regex::new(r"(?i)^(?:Grok[ ·｜|:：-]*)?AI *周报[ ·｜|:：-]*")?
            .replace(&subject, "");
        let topic = topic.trim();
        let body = regex::Regex::new(r"!\[([^\]\n]*)\]\([^\n)]*\)")?
            .replace_all(body.trim(), "$1")
            .replace("![", "[")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        guard(
            regex::Regex::new("^[A-Za-z0-9._:@-]{1,160}$")?.is_match(text(&v, "id"))
                && !body.trim().is_empty()
                && !subject.is_empty(),
            400,
            "fields",
            "周报内容无效",
        )?;
        let title = format!(
            "AI 周报 · {year} 第 {n:02} 周{}{}",
            if topic.is_empty() { "" } else { "｜" },
            topic
        )
        .chars()
        .take(115)
        .collect::<String>();
        let p = json!({"title":title,"slug":format!("ai-weekly-{year}-w{n:02}"),"date":date,"tags":["AI","每周速报"],"extra":["series: AI 周报"],"body":body});
        return a.db.checked_lock()?.tx(|db| {
            if db.q("INSERT INTO weekly_receipt(digest) VALUES($1) ON CONFLICT DO NOTHING RETURNING digest", &[&hash(text(&v, "id").as_bytes())])?.is_empty() {
                return ok(json!({"status":"duplicate"}));
            }
            posts::save(db, &p, "import")?;
            Ok(reply(201, json!({"status":"draft"})))
        });
    }
    {
        let _lock = s.sources.checked_lock()?;
        auth(cfg, &load(cfg)?, &key)?;
    }
    let data = input(r, 2100000)?;
    let _lock = s.sources.checked_lock()?;
    let mut state = load(cfg)?;
    let i = auth(cfg, &state, &key)?;
    let slug = text(&data, "slug");
    let result = (|| -> Result<Reply> {
        guard(
            regex::Regex::new("^[a-zA-Z0-9][a-zA-Z0-9-]{0,119}$")?.is_match(slug)
                && !slug.contains(&key)
                && slug != "archive",
            400,
            "slug",
            "无效地址",
        )?;
        guard(
            data.as_object().is_some_and(|x| x.len() == 5)
                && data["tags"].as_array().is_some_and(|t| {
                    t.len() <= 10
                        && t.iter()
                            .all(|x| x.as_str().is_some_and(|s| !s.trim().is_empty()))
                })
                && !text(&data, "markdown").trim().is_empty(),
            400,
            "fields",
            "收稿字段不完整",
        )?;
        let mut p = json!({"title":data["title"],"slug":slug,"date":data["date"],"body":data["markdown"],"tags":data["tags"]});
        if slug.starts_with("ai-weekly-")
            || data["tags"]
                .as_array()
                .is_some_and(|tags| tags.contains(&json!("AI 周报")))
        {
            p["extra"] = json!(["series: AI 周报"])
        }
        a.db.checked_lock()?.tx(|db| {
            let old = db.q("SELECT id,version,published_revision,deleted_at,publish_at,description,cover,comments,extra FROM post WHERE slug=$1 ORDER BY id DESC LIMIT 1", &[slug])?.pop();
            let status = if let Some(x) = old {
                guard(x["published_revision"].is_null() && x["deleted_at"].is_null() && x["publish_at"].is_null(), 409, "published", "仅允许更新未定时的草稿")?;
                for k in ["id", "version", "description", "cover", "comments"] {
                    p[k] = x[k].clone();
                }
                if p["extra"].is_null() {
                    p["extra"] = x["extra"].clone()
                }
                200
            } else {
                201
            };
            let saved = posts::save(db, &p, "import")?;
            Ok(reply(status, json!({"slug":slug,"status":"draft","id":saved["id"],"editUrl":format!("{}{}/#/edit/{}",cfg.origin(),cfg.required("admin.path")?,saved["id"])})))
        })
    })();
    let src = &mut state["sources"][i];
    let field = if result.is_ok() { "success" } else { "failed" };
    src[field] = json!(number(src, field) + 1);
    if let Some(recent) = src["recent"].as_array_mut() {
        recent.insert(0, json!({"slug":if safe(slug)&&!slug.contains(&key){slug}else{"-"},"at":now(),"status":match &result{Ok(x)=>x.status_code().0,Err(e)=>e.downcast_ref::<Problem>().map_or(500,|p|p.0)}}));
        recent.truncate(10)
    }
    if store(cfg, &state).is_err() {
        eprintln!("cannot save push history")
    }
    result
}
