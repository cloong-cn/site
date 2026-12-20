use super::*;
pub fn notify(app: &App, title: &str, msg: &str, target: &str) {
    let endpoint = app.cfg.get("notify.url", "").to_owned();
    if endpoint.is_empty() || app.rate("notify".into(), 20, 3600000).is_err() {
        return;
    }
    let mut data = app
        .cfg
        .get(
            "notify.template",
            r#"{"title":"{{title}}","text":"{{text}}","url":"{{url}}"}"#,
        )
        .to_owned();
    for (k, v) in [("title", title), ("text", msg), ("url", target)] {
        let q = json!(v).to_string();
        data = data.replace(&format!("{{{{{k}}}}}"), &q[1..q.len() - 1]);
    }
    thread::spawn(move || {
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(std::time::Duration::from_secs(8))
            .build();
        if agent
            .post(&endpoint)
            .set("Content-Type", "application/json")
            .send_string(&data)
            .is_err()
        {
            eprintln!("notification failed");
        }
    });
}
fn post(app: &App, slug: &str) -> Result<()> {
    guard(safe(slug), 400, "post", "文章地址无效")?;
    let blog = Path::new(app.cfg.get("site.root", "/srv/blog/live")).join("blog");
    guard(
        blog.join(slug).join("index.html").is_file(),
        404,
        "post",
        "文章不存在",
    )
}
pub fn handle(app: &App, r: &mut Request, path: &str, q: &Map) -> Result<Reply> {
    let method = r.method().as_str().to_owned();
    let get = matches!(method.as_str(), "GET" | "HEAD");
    if path == "/api/comments/health" && get {
        app.db.lock().unwrap().one("SELECT 1 AS ok", &[])?;
        return ok(json!({"ok":true}));
    }
    if path == "/internal/flush" && method == "POST" {
        return Ok(bytes(204, "text/plain", vec![]));
    }
    let addr = ip(r);
    let agent: String = h(r, "User-Agent").chars().take(300).collect();
    if path == "/trap" {
        let orig: String = h(r, "X-Trap-Path").chars().take(300).collect();
        guard(get || method == "POST", 405, "method", "方法错误")?;
        let username = if method == "POST" {
            let form = body(r, 8192).unwrap_or_default();
            form.split(|c| *c == b'&')
                .filter_map(|f| std::str::from_utf8(f).ok()?.split_once('='))
                .find(|(k, _)| {
                    matches!(
                        *k,
                        "log"
                            | "user"
                            | "username"
                            | "account"
                            | "email"
                            | "login"
                            | "name"
                            | "uname"
                    )
                })
                .map(|(_, v)| {
                    percent_encoding::percent_decode_str(v)
                        .decode_utf8_lossy()
                        .chars()
                        .filter(|c| !c.is_control())
                        .take(100)
                        .collect::<String>()
                })
                .unwrap_or_default()
        } else {
            String::new()
        };
        let kind = if method == "POST" { "login" } else { "visit" };
        if app.rate(format!("trap:{addr}"), 30, 60000).is_ok() {
            app.db.lock().unwrap().q("INSERT INTO trap_hit(ip,kind,method,path,user_agent,username) VALUES ($1,$2,$3,$4,$5,NULLIF($6,''))", &[&addr, kind, &method, &orig, &agent, &username])?;
            if kind == "login" && app.rate(format!("trap-notify:{addr}"), 1, 21600000).is_ok() {
                notify(app, "后台访问提醒", &orig, app.cfg.origin());
            }
        }
        let file = Path::new(app.cfg.get("site.root", "/srv/blog/live")).join("_trap/index.html");
        return Ok(bytes(200, "text/html; charset=utf-8", fs::read_to_string(file)?.replace("<!--trap-status-->", if kind == "login" { r#"<p class="cm-status is-error trap-status" role="alert">系统错误，请稍后再试。</p>"# } else { "" }).into_bytes()));
    }
    guard(
        path.trim_end_matches('/') == "/api/comments",
        404,
        "not_found",
        "页面不存在",
    )?;
    if get {
        let slug = q.get("post").map_or("", String::as_str);
        post(app, slug)?;
        let rows = app.db.lock().unwrap().q("SELECT id,parent_id AS parent,author_name AS name,website AS url,content,is_owner AS owner,@ms(created_at) AS at FROM comment WHERE post=$1 AND status='approved' ORDER BY created_at,id LIMIT 2000", &[slug])?;
        let data = json!({"post":slug,"count":rows.len(),"comments":rows})
            .to_string()
            .into_bytes();
        let tag = format!("\"{}\"", &hash(&data)[..20]);
        let res = if h(r, "If-None-Match") == tag {
            Response::from_data(vec![]).with_status_code(304)
        } else {
            Response::from_data(data)
        };
        return Ok(res
            .boxed()
            .with_header(header("ETag", &tag))
            .with_header(header("Cache-Control", "no-cache"))
            .with_header(header("Content-Type", "application/json; charset=utf-8")));
    }
    guard(method == "POST", 405, "method", "方法不支持")?;
    app.origin(r)?;
    let v = input(r, 32768)?;
    if !text(&v, "website2").is_empty() || number(&v, "t") < 3000 {
        return Ok(reply(202, json!({"status":"pending"})));
    }
    let mut mac = Hmac::<Sha256>::new_from_slice(app.cfg.required("security.ipSalt")?.as_bytes())?;
    mac.update(addr.as_bytes());
    let digest = format!("{:x}", mac.finalize().into_bytes());
    let key = &digest[..24];
    app.rate(
        format!("short:{key}"),
        app.cfg.num("limits.perIpPer10Minutes", 5),
        600000,
    )?;
    app.rate(
        format!("day:{key}"),
        app.cfg.num("limits.perIpPerDay", 20),
        86400000,
    )?;
    let slug = text(&v, "post");
    post(app, slug)?;
    let name = text(&v, "name").trim();
    let email = text(&v, "email").trim();
    let content = text(&v, "content").trim();
    guard(
        !name.is_empty() && name.chars().count() <= 40 && !name.contains(['\r', '\n']),
        400,
        "name",
        "请检查昵称",
    )?;
    guard(
        email.is_empty()
            || (email.len() <= 120
                && regex::Regex::new(r"^[^@\s]+@[^@\s]+\.[^@\s]+$")?.is_match(email)),
        400,
        "email",
        "邮箱格式不对",
    )?;
    guard(
        !content.is_empty() && content.chars().count() <= 2000,
        400,
        "content",
        "请检查评论长度",
    )?;
    guard(
        regex::Regex::new("(?i)https?://|www\\.")?
            .find_iter(content)
            .count()
            <= 3,
        400,
        "links",
        "链接太多",
    )?;
    let mut website = text(&v, "url").trim().to_owned();
    if !website.is_empty() {
        if !website.contains("://") {
            website = format!("https://{website}")
        }
        let u = url::Url::parse(&website).map_err(|_| fail(400, "url", "网址格式不对"))?;
        guard(
            matches!(u.scheme(), "http" | "https")
                && u.has_host()
                && website.len() <= 200
                && u.username().is_empty()
                && u.password().is_none(),
            400,
            "url",
            "网址格式不对",
        )?;
    }
    let id = app.db.lock().unwrap().tx(|db| {
        let mut parent = number(&v, "parent");
        if parent > 0 {
            let rows = db.q("SELECT parent_id FROM comment WHERE id=$1::bigint AND post=$2 AND status='approved'", &[&parent.to_string(), slug])?;
            guard(!rows.is_empty(), 400, "parent", "回复的评论不存在")?;
            parent = rows[0]["parent_id"].as_i64().unwrap_or(parent);
        }
        guard(db.q("SELECT id FROM comment WHERE ip_hash=$1 AND content=$2 AND @ms(created_at)>$3::bigint LIMIT 1", &[key, content, &(now() - 86400000).to_string()])?.is_empty(), 409, "duplicate", "评论已经提交")?;
        let count = db.one("SELECT count(*) AS n FROM comment WHERE status='pending'", &[])?;
        guard(number(&count, "n") < app.cfg.num("limits.maxPending", 500) as i64, 503, "busy", "待审核评论太多")?;
        db.one("INSERT INTO comment(post,parent_id,author_name,email,website,content,ip_hash,user_agent) VALUES($1,NULLIF($2::bigint,0),$3,NULLIF($4,''),NULLIF($5,''),$6,$7,$8) RETURNING id", &[slug, &parent.max(0).to_string(), name, email, &website, content, key, &agent])
    })?;
    notify(
        app,
        "新评论待审核",
        &format!(
            "{name} 评论了《{slug}》：{}",
            content.chars().take(100).collect::<String>()
        ),
        &format!("{}/blog/{slug}/", app.cfg.origin()),
    );
    Ok(reply(202, json!({"status":"pending","id":id["id"]})))
}
