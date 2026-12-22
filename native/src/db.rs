use super::*;
use postgres::{types::ToSql, Client, NoTls};
use rusqlite::{types::ValueRef, Connection};

// Queries are constant strings. Values always go through the driver's bind API.
// $1..$N are text parameters, cast explicitly when a column is not text.
pub enum Db {
    Pg(Client, postgres::Config, bool),
    Lite(Connection),
}
impl Db {
    pub fn open(p: &Props) -> Result<Self> {
        // Old installations may omit db.engine but still specify PostgreSQL credentials.
        let legacy = ["db.user", "db.host", "db.port", "db.name", "db.password"]
            .iter()
            .any(|k| p.0.contains_key(*k));
        let engine = p.get("db.engine", if legacy { "postgres" } else { "sqlite" });
        ensure!(
            engine != "postgres" || !p.0.contains_key("db.file"),
            "conflicting database settings"
        );
        match engine {
            "postgres" => {
                let mut c = postgres::Config::new();
                c.host(p.get("db.host", "127.0.0.1"))
                    .port(p.get("db.port", "5432").parse()?)
                    .dbname(p.get("db.name", "blog"))
                    .user(p.required("db.user")?)
                    .password(
                        std::env::var("BLOG_DB_PASSWORD")
                            .unwrap_or_else(|_| p.get("db.password", "").into()),
                    )
                    .connect_timeout(std::time::Duration::from_secs(5));
                Ok(Self::Pg(c.connect(NoTls)?, c, false))
            }
            "sqlite" => {
                let path = Path::new(p.required("db.file")?);
                ensure!(path.is_absolute(), "absolute SQLite path required");
                let existing = p.get("db.requireExisting", "false").parse::<bool>()?;
                let c = if existing {
                    Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)?
                } else {
                    Connection::open(path)?
                };
                c.busy_timeout(std::time::Duration::from_secs(5))?;
                c.execute_batch("PRAGMA foreign_keys=ON;BEGIN IMMEDIATE;")?;
                let app: i64 = c.query_row("pragma application_id", [], |r| r.get(0))?;
                let ver: i64 = c.query_row("pragma user_version", [], |r| r.get(0))?;
                if !existing
                    && app == 0
                    && ver == 0
                    && c.query_row("select count(*) from sqlite_master", [], |r| {
                        r.get::<_, i64>(0)
                    })? == 0
                {
                    c.execute_batch(include_str!("../../server/sqlite.sql"))?;
                    c.execute_batch("PRAGMA application_id=0x424c4f47;PRAGMA user_version=1;")?;
                } else {
                    ensure!(app == 0x424c4f47 && ver == 1, "unexpected SQLite schema");
                }
                c.execute_batch("COMMIT; PRAGMA journal_mode=WAL; CREATE TABLE IF NOT EXISTS weekly_receipt (digest TEXT PRIMARY KEY) STRICT;")?;
                Ok(Self::Lite(c))
            }
            _ => bail!("unsupported database"),
        }
    }
    pub fn lite(&self) -> bool {
        matches!(self, Self::Lite(_))
    }
    pub fn batch(&mut self, s: &str) -> Result<()> {
        match self {
            Self::Pg(c, config, in_tx) => {
                if c.is_closed() && !*in_tx {
                    *c = config.connect(NoTls)?;
                }
                let result = c.batch_execute(s);
                *in_tx = match s {
                    "BEGIN" => result.is_ok(),
                    "ROLLBACK" => false,
                    "COMMIT" => result.is_err(),
                    _ => *in_tx,
                };
                result?
            }
            Self::Lite(c) => c.execute_batch(s)?,
        }
        Ok(())
    }
    pub fn tx<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.batch(if self.lite() {
            "BEGIN IMMEDIATE"
        } else {
            "BEGIN"
        })?;
        let result = f(self).and_then(|v| {
            self.batch("COMMIT")?;
            Ok(v)
        });
        if result.is_err() {
            let _ = self.batch("ROLLBACK");
        }
        result
    }
    pub fn q(&mut self, sql: &str, args: &[&str]) -> Result<Vec<V>> {
        let s = self.sql(sql);
        match self {
            Self::Pg(c, config, in_tx) => {
                if c.is_closed() && !*in_tx {
                    *c = config.connect(NoTls)?;
                }
                let params: Vec<&(dyn ToSql + Sync)> =
                    args.iter().map(|x| x as &(dyn ToSql + Sync)).collect();
                if !sql.starts_with("SELECT") && !sql.contains(" RETURNING ") {
                    c.execute(&s, &params)?;
                    return Ok(vec![]);
                }
                let wrap =
                    format!("WITH results AS ({s}) SELECT row_to_json(results)::text FROM results");
                c.query(&wrap, &params)?
                    .iter()
                    .map(|r| Ok(serde_json::from_str(r.try_get::<_, &str>(0)?)?))
                    .collect()
            }
            Self::Lite(c) => {
                let mut statement = c.prepare(&s)?;
                let names: Vec<String> = statement
                    .column_names()
                    .into_iter()
                    .map(String::from)
                    .collect();
                let mut rows = statement.query(rusqlite::params_from_iter(args))?;
                let mut values = vec![];
                while let Some(r) = rows.next()? {
                    let mut v = json!({});
                    for (i, k) in names.iter().enumerate() {
                        v[k] = match r.get_ref(i)? {
                            ValueRef::Integer(n)
                                if matches!(
                                    k.as_str(),
                                    "owner"
                                        | "comments"
                                        | "draft"
                                        | "live"
                                        | "changed"
                                        | "is_owner"
                                ) =>
                            {
                                json!(n != 0)
                            }
                            ValueRef::Integer(n) => json!(n),
                            ValueRef::Real(n) => json!(n),
                            ValueRef::Text(b)
                                if matches!(k.as_str(), "tags" | "extra" | "aliases" | "data") =>
                            {
                                serde_json::from_slice(b)?
                            }
                            ValueRef::Text(b) => json!(std::str::from_utf8(b)?),
                            _ => V::Null,
                        };
                    }
                    values.push(v)
                }
                Ok(values)
            }
        }
    }
    pub fn one(&mut self, s: &str, args: &[&str]) -> Result<V> {
        self.q(s, args)?
            .into_iter()
            .next()
            .ok_or_else(|| fail(404, "not_found", "记录不存在"))
    }
    fn sql(&self, sql: &str) -> String {
        use std::sync::LazyLock;
        static PARAM: LazyLock<regex::Regex> = LazyLock::new(|| {
            regex::Regex::new(r"\$(\d+)(?:::(bigint|integer|jsonb|boolean|date|timestamp))?")
                .unwrap()
        });
        static DATE: LazyLock<regex::Regex> =
            LazyLock::new(|| regex::Regex::new(r"@ms\(([a-z_.]+)\)").unwrap());
        let lite = self.lite();
        let s = PARAM.replace_all(sql, |c: &regex::Captures| {
            let n = &c[1];
            let ty = c.get(2).map_or("", |m| m.as_str());
            match (lite, ty) {
                (true, "integer" | "bigint" | "timestamp" | "boolean") => {
                    format!("CAST(?{n} AS INTEGER)")
                }
                (true, _) => format!("?{n}"),
                (false, "timestamp") => format!("to_timestamp(${n}::text::double precision/1000)"),
                (false, "") => format!("${n}::text"),
                _ => format!("${n}::text::{ty}"),
            }
        });
        DATE.replace_all(
            &s,
            if lite {
                "$1"
            } else {
                "(extract(epoch from $1)*1000)::bigint"
            },
        )
        .replace(
            "@now",
            if lite {
                "(CAST(strftime('%s','now') AS INTEGER)*1000 + CAST(substr(strftime('%f','now'),4,3) AS INTEGER))"
            } else {
                "now()"
            },
        )
    }
}
