use super::*;
use base64::{
    engine::general_purpose::{STANDARD_NO_PAD as B64, URL_SAFE_NO_PAD},
    Engine,
};
use std::{collections::VecDeque, time::Duration};
use subtle::ConstantTimeEq;
mod files;
pub(crate) use files::decode;
mod ingest;
mod jobs;
mod posts;
pub use jobs::{publish_all, start, trial_build};
#[derive(Default)]
pub struct State {
    sessions: Mutex<HashMap<String, i64>>,
    last: Mutex<i64>,
    sources: Mutex<()>,
    // Limit the number of concurrent full-size image decodes and ZIP buffers.
    media: Mutex<()>,
    worker_lock: std::sync::OnceLock<fs::File>,
    journal: std::sync::OnceLock<PathBuf>,
    queue: Mutex<VecDeque<V>>,
}
impl State {
    pub fn is_poisoned(&self) -> bool {
        self.queue.is_poisoned()
            || self.sessions.is_poisoned()
            || self.last.is_poisoned()
            || self.media.is_poisoned()
            || self.sources.is_poisoned()
    }
}

fn token() -> String {
    URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>())
}
fn derive(p: &str, salt: &[u8], rounds: u32) -> [u8; 32] {
    let mut out = [0; 32];
    pbkdf2::pbkdf2_hmac::<Sha256>(p.as_bytes(), salt, rounds, &mut out);
    out
}
pub fn password() -> Result<()> {
    let mut p = String::new();
    std::io::stdin().read_line(&mut p)?;
    let salt = rand::random::<[u8; 16]>();
    let p = p.trim_end_matches(['\n', '\r']);
    ensure!(p.len() >= 12, "password too short");
    println!(
        "{}",
        [
            "pbkdf2-sha256",
            "310000",
            &B64.encode(salt),
            &B64.encode(derive(p, &salt, 310000))
        ]
        .join("$")
    );
    Ok(())
}
fn secret(cfg: &Props) -> Result<Vec<u8>> {
    Ok(data_encoding::BASE32_NOPAD.decode(
        cfg.required("admin.totpSecret")?
            .replace(' ', "")
            .trim_end_matches('=')
            .to_ascii_uppercase()
            .as_bytes(),
    )?)
}
fn credentials(cfg: &Props) -> Result<(u32, Vec<u8>, Vec<u8>)> {
    let f: Vec<_> = cfg.required("admin.passwordHash")?.split('$').collect();
    ensure!(f.len() == 4 && f[0] == "pbkdf2-sha256", "password format");
    let rounds = f[1].parse()?;
    let salt = B64.decode(f[2])?;
    let want = B64.decode(f[3])?;
    ensure!(
        (100000..=2000000).contains(&rounds) && salt.len() >= 16 && want.len() == 32,
        "invalid password hash"
    );
    Ok((rounds, salt, want))
}
pub fn validate(cfg: &Props) -> Result<()> {
    let path = cfg.required("admin.path")?;
    ensure!(
        regex::Regex::new("^/[a-zA-Z0-9_-]{16,80}$")?.is_match(path)
            && ![
                "/blog",
                "/assets",
                "/media",
                "/images",
                "/videos",
                "/api",
                "/admin",
                "/internal",
                "/trap",
                "/_",
                "/rss",
                "/sitemap",
                "/robots"
            ]
            .iter()
            .any(|x| path.to_lowercase().starts_with(x)),
        "invalid admin.path"
    );
    credentials(cfg)?;
    ensure!(
        secret(cfg)?.len() >= 16 && cfg.base().is_dir(),
        "check TOTP and blog.base"
    );
    let t = cfg.get("ingest.token", "");
    for key in [t, cfg.get("weekly.token", "")] {
        ensure!(
            key.is_empty() || key.len() >= 32 && cfg.origin().starts_with("https://"),
            "invalid ingest settings"
        );
    }
    ensure!(
        t.is_empty() || t != cfg.get("weekly.token", ""),
        "use separate tokens"
    );
    Ok(())
}
fn totp(key: &[u8], step: i64) -> String {
    let mut mac = Hmac::<sha1::Sha1>::new_from_slice(key).unwrap();
    mac.update(&step.to_be_bytes());
    let digest = mac.finalize().into_bytes();
    let i = (digest[19] & 15) as usize;
    format!(
        "{:06}",
        (u32::from_be_bytes(digest[i..i + 4].try_into().unwrap()) & 0x7fffffff) % 1000000
    )
}
fn cookie(cfg: &Props, value: &str, n: u32) -> Header {
    header(
        "Set-Cookie",
        &format!(
            "bc_admin={value}; Path={}/api; HttpOnly; SameSite=Strict; Max-Age={n}{}",
            cfg.get("admin.path", ""),
            if cfg.get("admin.cookieSecure", "true") == "false" {
                ""
            } else {
                "; Secure"
            }
        ),
    )
}
fn login(a: &App, s: &State, r: &mut Request) -> Result<Reply> {
    a.rate(format!("login:{}", ip(r)), 5, 900000)?;
    a.rate("login".into(), 20, 60000)?;
    let v = input(r, 4096)?;
    let (rounds, salt, want) = credentials(&a.cfg)?;
    let pass = derive(text(&v, "password"), &salt, rounds);
    let key = secret(&a.cfg)?;
    let t = now() / 30000;
    let mut last = s.last.checked_lock()?;
    let step = (t - 1..=t + 1).find(|i| {
        *i > *last && bool::from(totp(&key, *i).as_bytes().ct_eq(text(&v, "code").as_bytes()))
    });
    guard(
        bool::from(pass.ct_eq(&want)) && step.is_some(),
        401,
        "login",
        "密码或验证码不正确",
    )?;
    *last = step.unwrap();
    let tok = token();
    let mut sessions = s.sessions.checked_lock()?;
    sessions.retain(|_, end| *end > now());
    let seconds = if v.get("remember").and_then(|x| x.as_bool()) == Some(true) {
        30 * 86400
    } else {
        12 * 3600
    };
    sessions.insert(hash(tok.as_bytes()), now() + i64::from(seconds) * 1000);
    Ok(reply(
        200,
        json!({"ok":true,"name":a.cfg.get("owner.name","作者")}),
    )
    .with_header(cookie(&a.cfg, &tok, seconds)))
}
pub fn handle(a: &App, s: &State, r: &mut Request, path: &str, q: &Map) -> Result<Reply> {
    let cfg = &a.cfg;
    let method = r.method().as_str().to_owned();
    let get = matches!(method.as_str(), "GET" | "HEAD");
    if get && path.starts_with("/blog/") {
        let slug = path[6..].trim_end_matches('/');
        if safe(slug) {
            if let Ok(dest) =
                fs::read_to_string(cfg.base().join("live/blog").join(slug).join("redirect.txt"))
            {
                let to = dest
                    .trim()
                    .trim_start_matches("/blog/")
                    .trim_end_matches('/');
                if safe(to) && to != slug {
                    let mut loc = format!(
                        "/blog/{}/",
                        percent_encoding::utf8_percent_encode(to, percent_encoding::CONTROLS)
                    );
                    if let Some((_, suffix)) = r.url().split_once('?') {
                        if suffix.is_ascii() && !suffix.chars().any(char::is_control) {
                            loc.push('?');
                            loc.push_str(suffix);
                        }
                    }
                    return Ok(
                        bytes(301, "text/plain", vec![]).with_header(header("Location", &loc))
                    );
                }
            }
        }
    }
    let route = path
        .strip_prefix(&format!("{}/api/", cfg.required("admin.path")?))
        .ok_or_else(|| fail(404, "not_found", "没有这个地址"))?;
    if !get {
        guard(method == "POST", 405, "method", "方法错误")?;
        if matches!(route, "ingest/draft" | "import/ai-weekly") {
            return ingest::receive(a, s, r, route);
        }
        a.origin(r)?;
        if route == "login" {
            return login(a, s, r);
        }
    }
    let tok = hash(
        h(r, "Cookie")
            .split(';')
            .find_map(|x| x.trim().strip_prefix("bc_admin="))
            .unwrap_or_default()
            .as_bytes(),
    );
    guard(
        s.sessions
            .checked_lock()?
            .get(&tok)
            .is_some_and(|e| *e > now()),
        401,
        "auth",
        "请先登录",
    )?;
    let owner = cfg.get("owner.name", "作者");
    if get {
        if let Some(id) = route.strip_prefix("jobs/") {
            return jobs::status(s, id);
        }
        if route == "sources" {
            return ingest::sources(a, s, route, &V::Null);
        }
        if route.starts_with("files/")
            || matches!(
                route,
                "media" | "backups" | "backups/download" | "deploys" | "export"
            )
        {
            let _media = s.media.checked_lock()?;
            return files::get(a, route, q);
        }
        let db = &mut *a.db.checked_lock()?;
        let id = q.get("id").map_or("0", String::as_str);
        return match route {
            "me" => ok(json!({"name":owner,"site":cfg.origin(),"ip":ip(r),"ready":render::assets(cfg).join("_admin/index.html").is_file()})),
            "posts" => ok(json!({"posts":posts::list(db,q.get("trash").is_some_and(|v|v=="1"))?})),
            "posts/get" => ok(posts::get(db, id)?),
            "posts/revisions" => ok(json!({"revisions":db.q("SELECT r.id,r.kind,r.title,r.slug,r.words,@ms(r.saved_at) AS at,coalesce(p.published_revision=r.id,false) AS live FROM post_revision r JOIN post p ON p.id=r.post_id WHERE p.id=$1::bigint ORDER BY r.id DESC LIMIT 200",&[id])?})),
            "posts/revision" => ok(db.one("SELECT *,post_id AS post,@ms(saved_at) AS at FROM post_revision WHERE id=$1::bigint", &[id])?),
            "site" => ok(posts::site(cfg, db)?),
            "site/revisions" => ok(json!({"revisions":db.q("SELECT id,data,@ms(saved_at) AS at FROM site_revision ORDER BY id DESC LIMIT 50",&[])?})),
            "albums" => ok(json!({"albums":posts::albums(db)?})),
            "albums/get" => ok(db.one("SELECT id,slug,data,draft,version,@ms(updated_at) AS updated FROM album WHERE id=$1::bigint", &[id])?),
            "comments/summary" => ok(db.one("SELECT count(*) AS pending FROM comment WHERE status='pending'", &[])?),
            "comments/list" => {
                let before = q.get("before").and_then(|n| n.parse::<i64>().ok()).filter(|i| *i > 0).unwrap_or(i64::MAX);
                ok(json!({"comments":db.q(r#"SELECT c.id,c.post,c.parent_id AS parent,p.author_name AS "parentName",c.author_name AS name,c.email,c.website AS url,c.content,c.status,c.is_owner AS owner,c.ip_hash AS ip,c.user_agent AS agent,@ms(c.created_at) AS at FROM comment c LEFT JOIN comment p ON p.id=c.parent_id WHERE ($1='all' OR c.status=$1) AND c.id<$2::bigint ORDER BY c.id DESC LIMIT 50"#,&[q.get("status").map_or("pending",String::as_str),&before.to_string()])?}))
            }
            "security" => {
                let mut stats = db.one("SELECT count(*) FILTER (WHERE @ms(at)>$1::bigint) AS day,count(*) FILTER (WHERE kind='login' AND @ms(at)>$1::bigint) AS logins,count(*) AS total FROM trap_hit", &[&(now() - 86400000).to_string()])?;
                stats["hits"] = json!(db.q(r#"SELECT id,ip,kind,method,path,user_agent AS agent,username AS "user",@ms(at) AS at FROM trap_hit ORDER BY id DESC LIMIT 200"#, &[])?);
                stats["you"] = json!(ip(r));
                ok(stats)
            }
            _ => Err(fail(404, "not_found", "没有这个地址")),
        };
    }
    if route == "logout" {
        s.sessions.checked_lock()?.remove(&tok);
        return Ok(reply(200, json!({"ok":true})).with_header(cookie(cfg, "", 0)));
    }
    if matches!(route, "upload" | "import") {
        let _media = s.media.checked_lock()?;
        return files::upload(a, r, route, q);
    }
    let v = if matches!(route, "publish-all" | "security/clear") {
        json!({})
    } else {
        input(
            r,
            if route == "albums/save" {
                4 << 20
            } else {
                2500000
            },
        )?
    };
    if route.starts_with("sources/") {
        if matches!(route, "sources/create" | "sources/rotate") {
            ingest::https(r)?
        }
        return ingest::sources(a, s, route, &v);
    }
    if route == "media/delete" {
        let _media = s.media.checked_lock()?;
        return files::delete(a, text(&v, "path"));
    }
    if route == "albums/save" {
        for photo in v["data"]["photos"].as_array().into_iter().flatten() {
            let path = text(photo, "path")
                .strip_prefix("/media/")
                .ok_or_else(|| fail(400, "album", "照片路径无效"))?;
            guard(
                !path.ends_with(".svg"),
                400,
                "album",
                "图集不支持 SVG，请使用位图",
            )?;
            files::path(&cfg.base().join("media"), path)?;
        }
    }
    let id = number(&v, "id").to_string();
    let mut db = a.db.checked_lock()?;
    match route {
        "posts/save" => return ok(db.tx(|d| posts::save(d, &v, "save"))?),
        "posts/schedule" => {
            let at = number(&v, "at");
            guard(
                at == 0 || (now() + 60000..=now() + 31622400000).contains(&at),
                400,
                "at",
                "定时时间无效",
            )?;
            db.one("UPDATE post SET publish_at=CASE WHEN $1::bigint=0 THEN NULL ELSE $1::timestamp END WHERE id=$2::bigint AND deleted_at IS NULL RETURNING id", &[&at.to_string(), &id])?;
            return ok(json!({"ok":true,"publishAt":at}));
        }
        "posts/restore" => {
            db.tx(|d| posts::restore(d, &id))?;
        }
        "posts/purge" => {
            db.one("DELETE FROM post WHERE id=$1::bigint AND deleted_at IS NOT NULL AND published_revision IS NULL RETURNING id", &[&id])?;
        }
        "posts/publish" | "posts/unpublish" | "posts/trash" | "publish-all"
        | "deploys/rollback" | "site/save" | "albums/save" | "albums/delete" => {
            return jobs::submit(s, &mut db, route, v)
        }
        "security/clear" => {
            db.q("DELETE FROM trap_hit", &[])?;
        }
        "comments/approve" => {
            db.one("UPDATE comment SET status='approved',approved_at=@now WHERE id=$1::bigint RETURNING id", &[&id])?;
        }
        "comments/delete" => {
            db.one(
                "DELETE FROM comment WHERE id=$1::bigint RETURNING id",
                &[&id],
            )?;
        }
        "comments/reply" => {
            let content = text(&v, "content").trim();
            guard(
                (1..=2000).contains(&content.chars().count()),
                400,
                "content",
                "回复内容无效",
            )?;
            db.tx(|d| {
                d.one("UPDATE comment SET status='approved',approved_at=@now WHERE id=$1::bigint RETURNING id", &[&id])?;
                d.one("INSERT INTO comment(post,parent_id,author_name,content,status,is_owner,approved_at) SELECT post,coalesce(parent_id,id),$2,$3,'approved',true,@now FROM comment WHERE id=$1::bigint RETURNING id", &[&id, owner, content])
            })?;
        }
        _ => return Err(fail(404, "not_found", "没有这个地址")),
    }
    ok(json!({"ok":true}))
}
