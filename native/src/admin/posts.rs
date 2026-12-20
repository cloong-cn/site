use super::*;
const SELECT: &str = r#"SELECT p.id,p.slug,p.title,p.date,p.tags,p.extra,p.aliases,p.words,p.version,r.slug AS "liveSlug",@ms(p.updated_at) AS updated,@ms(p.publish_at) AS "publishAt",@ms(p.first_published_at) AS "firstPublished",@ms(p.deleted_at) AS deleted,CASE WHEN r.id IS NULL THEN 'draft' WHEN p.slug<>r.slug OR p.title<>r.title OR p.date<>r.date OR p.description<>r.description OR p.cover<>r.cover OR p.body<>r.body OR p.tags<>r.tags OR p.comments<>r.comments OR p.extra<>r.extra THEN 'changed' ELSE 'published' END AS state"#;
const JOIN: &str = " FROM post p LEFT JOIN post_revision r ON p.published_revision=r.id ";
pub fn list(db: &mut Db, trash: bool) -> Result<Vec<V>> {
    let filter = if trash { "NOT NULL" } else { "NULL" };
    let mut out = db.q(
        &format!(
            "{SELECT}{JOIN}WHERE p.deleted_at IS {filter} ORDER BY p.updated_at DESC,p.id DESC"
        ),
        &[],
    )?;
    let re = regex::Regex::new(r#"^siyuanId\s*[:=]\s*["']?(\d{14}-[a-z0-9]{7})["']?\s*$"#)?;
    for row in &mut out {
        for line in arr(row, "extra") {
            if let Some(m) = re.captures(&line) {
                row["siyuanId"] = json!(&m[1]);
                break;
            }
        }
    }
    Ok(out)
}
pub fn get(db: &mut Db, id: &str) -> Result<V> {
    db.one(
        &format!("{SELECT},p.body,p.cover,p.description,p.comments{JOIN}WHERE p.id=$1::bigint"),
        &[id],
    )
}
fn arr(v: &V, k: &str) -> Vec<String> {
    v[k].as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str())
        .filter(|x| !x.contains(['\n', '\r']) && x.len() < 1000)
        .map(String::from)
        .collect()
}
pub fn valid(slug: &str) -> bool {
    safe(slug) && slug.starts_with(char::is_alphanumeric) && !slug.eq_ignore_ascii_case("archive")
}
fn available(db: &mut Db, id: &str, slug: &str) -> Result<()> {
    guard(db.q("SELECT p.id FROM post p LEFT JOIN post_revision r ON p.published_revision=r.id WHERE p.id<>$1::bigint AND p.deleted_at IS NULL AND (p.slug=$2 OR r.slug=$2)", &[id, slug])?.is_empty(), 409, "slug_taken", "地址已占用")
}

pub fn restore(db: &mut Db, id: &str) -> Result<()> {
    let old = get(db, id)?;
    if !old["deleted"].is_null() {
        available(db, id, text(&old, "slug"))?;
        db.one("UPDATE post SET deleted_at=NULL,version=version+1,updated_at=@now WHERE id=$1::bigint AND deleted_at IS NOT NULL RETURNING id", &[id])?;
    }
    Ok(())
}
pub fn save(db: &mut Db, v: &V, kind: &str) -> Result<V> {
    let id = number(v, "id").to_string();
    let slug = text(v, "slug").trim();
    let title = text(v, "title").trim();
    let date = text(v, "date");
    let desc = text(v, "description");
    let cover = text(v, "cover");
    let content = text(v, "body");
    guard(valid(slug), 400, "slug", "地址无效")?;
    guard(
        !title.is_empty()
            && title.chars().count() <= 120
            && desc.chars().count() <= 300
            && cover.len() <= 300
            && ![title, desc, cover]
                .iter()
                .any(|s| s.contains(['\n', '\r']))
            && content.chars().count() <= 500000
            && chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_ok(),
        400,
        "fields",
        "请检查标题、日期及文章长度",
    )?;
    available(db, &id, slug)?;
    guard(
        cover.is_empty()
            || (!cover.contains("..")
                && !cover.contains("//")
                && regex::Regex::new(
                    r"(?i)^/(images|media)/[\p{L}\p{N}_./ -]{1,200}\.(jpe?g|png|webp|gif|avif)$",
                )?
                .is_match(cover)),
        400,
        "cover",
        "分享图路径无效",
    )?;
    let mut unique = Vec::new();
    for tag in arr(v, "tags") {
        let t = tag.trim();
        guard(
            !t.contains([',', '[', ']', '"', '\'', '#']) && t.chars().count() <= 30,
            400,
            "tags",
            "标签格式无效",
        )?;
        if !t.is_empty() && !unique.iter().any(|item| item == t) {
            unique.push(t.to_owned());
        }
    }
    guard(unique.len() <= 10, 400, "tags", "最多设置十个标签")?;
    let tags = json!(unique).to_string();
    let extra = json!(arr(v, "extra")
        .into_iter()
        .filter(|s| s.split_once(':').is_some_and(|(k, _)| !k.is_empty()
            && k.chars()
                .all(|x| x.is_ascii_alphanumeric() || "_-".contains(x))
            && !matches!(
                k,
                "title"
                    | "date"
                    | "tags"
                    | "description"
                    | "cover"
                    | "draft"
                    | "comments"
                    | "aliases"
                    | "id"
                    | "version"
                    | "slug"
            )))
        .collect::<Vec<_>>())
    .to_string();
    let words = (content
        .chars()
        .filter(|c| !c.is_ascii() && c.is_alphanumeric())
        .count()
        + content
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|w| !w.is_empty())
            .count())
    .to_string();
    let mut args = vec![
        slug,
        title,
        date,
        &tags,
        desc,
        cover,
        if v["comments"] == false { "0" } else { "1" },
        content,
        &extra,
        &words,
    ];
    let version = number(v, "version").to_string();
    let saved = if id == "0" {
        db.one("INSERT INTO post(slug,title,date,tags,description,cover,comments,body,extra,words) VALUES($1,$2,$3::date,$4::jsonb,$5,$6,$7::boolean,$8,$9::jsonb,$10::integer) RETURNING id,version,@ms(updated_at) AS updated", &args)?
    } else {
        args.extend([
            id.as_str(),
            &version,
            if v["force"] == true { "1" } else { "0" },
        ]);
        db.q("UPDATE post SET slug=$1,title=$2,date=$3::date,tags=$4::jsonb,description=$5,cover=$6,comments=$7::boolean,body=$8,extra=$9::jsonb,words=$10::integer,updated_at=@now,version=version+1 WHERE id=$11::bigint AND deleted_at IS NULL AND (version=$12::integer OR $13::boolean) RETURNING id,version,@ms(updated_at) AS updated", &args)?
            .pop()
            .ok_or_else(|| fail(409, "changed", "文章已更新，请刷新"))?
    };
    revision(db, &saved["id"].to_string(), kind)?;
    Ok(saved)
}
pub fn revision(db: &mut Db, id: &str, kind: &str) -> Result<String> {
    // Match Store.revision. Never overwrite a published snapshot or cross an import.
    if kind == "save" {
        let rows=db.q("UPDATE post_revision SET (slug,title,date,tags,description,cover,comments,body,extra,words) =
            (SELECT slug,title,date,tags,description,cover,comments,body,extra,words FROM post WHERE id=$1::bigint),saved_at=@now
            WHERE id=(SELECT max(id) FROM post_revision WHERE post_id=$1::bigint)
            AND kind='save' AND saved_at>$2::timestamp
            AND NOT EXISTS (SELECT 1 FROM post WHERE id=$1::bigint AND published_revision=post_revision.id)
            RETURNING id",&[id,&(now()-600_000).to_string()])?;
        if let Some(row) = rows.first() {
            return Ok(row["id"].to_string());
        }
    }
    Ok(db.one("INSERT INTO post_revision(post_id,kind,slug,title,date,tags,description,cover,comments,body,extra,words) SELECT id,$2,slug,title,date,tags,description,cover,comments,body,extra,words FROM post WHERE id=$1::bigint RETURNING id", &[id, kind])?["id"].to_string())
}
pub fn site(cfg: &Props, db: &mut Db) -> Result<V> {
    if let Some(v) = db
        .q(
            "SELECT id AS base,data FROM site_revision ORDER BY id DESC LIMIT 1",
            &[],
        )?
        .pop()
    {
        return Ok(v);
    }
    for path in ["content/site.json", "src/content/site.json"] {
        let f = cfg.base().join(path);
        if f.is_file() {
            return Ok(json!({"base":0,"data":serde_json::from_slice::<V>(&fs::read(f)?)?}));
        }
    }
    Ok(
        json!({"base":0,"data":serde_json::from_str::<V>(include_str!("../../../content/site.json"))?}),
    )
}
pub fn albums(db: &mut Db) -> Result<Vec<V>> {
    let mut list = db.q("SELECT id,slug,version,draft,data,@ms(updated_at) AS updated FROM album ORDER BY updated_at DESC", &[])?;
    for v in &mut list {
        v["title"] = v["data"]["title"].clone();
        v["photos"] = json!(v["data"]["photos"].as_array().map_or(0, Vec::len));
        v["cover"] = v["data"]["cover"].clone()
    }
    Ok(list)
}
pub fn settings(db: &mut Db, route: &str, v: &V) -> Result<V> {
    let id = number(v, "id").to_string();
    let data = v["data"].to_string();
    let slug = text(v, "slug");
    match route {
        "site/save" => {
            guard(
                v["data"].is_object() && !text(&v["data"], "name").is_empty(),
                400,
                "data",
                "主页数据无效",
            )?;
            guard(
                db.one("SELECT coalesce(max(id),0) AS base FROM site_revision", &[])?["base"]
                    == number(v, "base"),
                409,
                "changed",
                "主页已更新",
            )?;
            db.one(
                "INSERT INTO site_revision(data) VALUES($1::jsonb) RETURNING id AS base",
                &[&data],
            )
        }
        "albums/delete" => db.one(
            "DELETE FROM album WHERE id=$1::bigint RETURNING id,draft",
            &[&id],
        ),
        "albums/save" => {
            guard(
                valid(slug) && slug.chars().count() <= 80 && v["data"]["photos"].is_array(),
                400,
                "album",
                "图集数据无效",
            )?;
            let draft = if v["draft"] == false { "0" } else { "1" };
            if id == "0" {
                db.one("INSERT INTO album(slug,data,draft) VALUES($1,$2::jsonb,$3::boolean) RETURNING id,version,draft", &[slug, &data, draft])
            } else {
                let old = db.one("SELECT draft FROM album WHERE id=$1::bigint", &[&id])?;
                let mut out = db.q("UPDATE album SET slug=$1,data=$2::jsonb,draft=$3::boolean,version=version+1,updated_at=@now WHERE id=$4::bigint AND version=$5::integer RETURNING id,version", &[slug, &data, draft, &id, &v["version"].to_string()])?.pop().ok_or_else(|| fail(409, "changed", "图集已更新"))?;
                out["draft"] = json!(old["draft"] == true && draft == "1");
                Ok(out)
            }
        }
        _ => Ok(json!({})),
    }
}
pub fn markdown(p: &V) -> String {
    let mut out = String::from("---\n");
    for k in ["title", "date", "description", "cover"] {
        let val = text(p, k);
        if !val.is_empty() {
            out += &format!("{k}: \"{val}\"\n")
        }
    }
    for k in ["tags", "aliases"] {
        let values = arr(p, k);
        if !values.is_empty() {
            out += &format!("{k}: [{}]\n", values.join(", "))
        }
    }
    if p["comments"] == false {
        out += "comments: false\n"
    }
    if p["state"] == "draft" {
        out += "draft: true\n"
    }
    for line in arr(p, "extra") {
        out += &line;
        out += "\n"
    }
    out += "---\n\n";
    out += text(p, "body");
    out
}
