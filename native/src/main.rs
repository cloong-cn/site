use anyhow::{bail, ensure, Context, Result};
use chrono::Utc;
use hmac::{Hmac, Mac};
use serde_json::{json, Value as V};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard,
    },
    thread,
};
use tiny_http::{Header, Request, Response};
mod db;
use db::Db;
mod admin;
mod comments;
mod photos;
mod render;

// A panic may leave a transaction open. Never reuse poisoned state.
trait CheckedLock<T> {
    fn checked_lock(&self) -> Result<MutexGuard<'_, T>>;
}
impl<T> CheckedLock<T> for Mutex<T> {
    fn checked_lock(&self) -> Result<MutexGuard<'_, T>> {
        self.lock()
            .map_err(|_| fail(503, "unavailable", "服务状态异常，请稍后重试"))
    }
}

fn isolate_request(f: impl FnOnce() -> Result<Reply>) -> Result<Reply> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
        .unwrap_or_else(|_| Err(fail(503, "unavailable", "服务暂时不可用")))
}

fn now() -> i64 {
    Utc::now().timestamp_millis()
}
fn text<'a>(v: &'a V, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}
fn number(v: &V, k: &str) -> i64 {
    v[k].as_i64()
        .or_else(|| text(v, k).parse().ok())
        .unwrap_or_default()
}
fn safe(s: &str) -> bool {
    !s.is_empty()
        && s.chars().count() <= 120
        && !s.starts_with('.')
        && !s.contains("..")
        && s.chars().all(|c| c.is_alphanumeric() || "-_.".contains(c))
}
fn hash(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
#[derive(Debug)]
struct Problem(u16, String, String);
impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.2)
    }
}
impl std::error::Error for Problem {}
fn fail(status: u16, k: &str, msg: &str) -> anyhow::Error {
    Problem(status, k.into(), msg.into()).into()
}
fn guard(b: bool, status: u16, k: &str, msg: &str) -> Result<()> {
    if !b {
        return Err(fail(status, k, msg));
    }
    Ok(())
}
type Map = HashMap<String, String>;
struct Props(Map);
impl Props {
    fn get<'a>(&'a self, k: &str, default: &'a str) -> &'a str {
        self.0.get(k).map_or(default, |s| s.as_str())
    }
    fn required(&self, k: &str) -> Result<&str> {
        let v = self.get(k, "");
        ensure!(!v.is_empty(), "missing {k}");
        Ok(v)
    }
    fn num(&self, k: &str, d: usize) -> usize {
        self.get(k, "").parse().unwrap_or(d)
    }
    fn base(&self) -> PathBuf {
        PathBuf::from(self.get("blog.base", "/srv/blog"))
    }
    fn origin(&self) -> &str {
        self.get("site.origin", "")
            .split(',')
            .next()
            .unwrap()
            .trim()
            .trim_end_matches('/')
    }
    fn load(path: &str) -> Result<Self> {
        let mut p = Map::new();
        for line in fs::read_to_string(path)?
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with(['#', '!']))
        {
            let (k, v) = line.split_once('=').context("expected key=value")?;
            ensure!(
                p.insert(k.trim().into(), v.trim().into()).is_none(),
                "duplicate setting {k}"
            );
        }
        let cfg = Self(p);
        ensure!(
            matches!(
                url::Url::parse(cfg.required("site.origin")?.split(',').next().unwrap())?.scheme(),
                "https" | "http"
            ),
            "invalid origin"
        );
        ensure!(
            cfg.get("listen.host", "127.0.0.1") == "127.0.0.1",
            "loopback only"
        );
        Ok(cfg)
    }
}
type Reply = tiny_http::ResponseBox;
fn header(k: &str, v: &str) -> Header {
    Header::from_bytes(k.as_bytes(), v.as_bytes()).expect("HTTP header")
}
fn bytes(status: u16, ct: &str, b: Vec<u8>) -> Reply {
    Response::from_data(b)
        .boxed()
        .with_status_code(status)
        .with_header(header("Content-Type", ct))
        .with_header(header("Cache-Control", "no-store"))
        .with_header(header("X-Content-Type-Options", "nosniff"))
}
fn reply(status: u16, v: V) -> Reply {
    bytes(
        status,
        "application/json; charset=utf-8",
        v.to_string().into_bytes(),
    )
}
fn ok(v: V) -> Result<Reply> {
    Ok(reply(200, v))
}
fn h<'a>(r: &'a Request, k: &'static str) -> &'a str {
    r.headers()
        .iter()
        .find(|v| v.field.equiv(k))
        .map_or("", |v| v.value.as_str())
}
fn ip(r: &Request) -> String {
    h(r, "X-Real-IP")
        .parse::<std::net::IpAddr>()
        .map(|x| x.to_string())
        .unwrap_or_else(|_| "127.0.0.1".into())
}
fn body(r: &mut Request, max: usize) -> Result<Vec<u8>> {
    let mut b = vec![];
    r.as_reader().take(max as u64 + 1).read_to_end(&mut b)?;
    guard(b.len() <= max, 413, "large", "内容太大")?;
    Ok(b)
}
fn input(r: &mut Request, max: usize) -> Result<V> {
    guard(
        h(r, "Content-Type").split(';').next() == Some("application/json"),
        415,
        "type",
        "需要 JSON",
    )?;
    let b = body(r, max)?;
    serde_json::from_slice::<V>(&b)
        .ok()
        .filter(|x| x.is_object())
        .ok_or_else(|| fail(400, "json", "无效 JSON"))
}
struct App {
    cfg: Props,
    db: Mutex<Db>,
    limits: Mutex<HashMap<String, Vec<i64>>>,
    admin: Option<admin::State>,
}
impl App {
    fn origin(&self, r: &Request) -> Result<()> {
        guard(
            self.cfg
                .get("site.origin", "")
                .split(',')
                .any(|s| !s.is_empty() && s.trim().trim_end_matches('/') == h(r, "Origin")),
            403,
            "origin",
            "只接受本站请求",
        )
    }
    fn rate(&self, key: String, n: usize, ms: i64) -> Result<()> {
        let mut limits = self.limits.checked_lock()?;
        let t = now();
        if limits.len() > 8192 {
            limits.retain(|_, l| l.last().is_some_and(|v| *v > t - 86400000));
            guard(limits.len() <= 8192, 429, "rate", "操作太频繁")?;
        }
        let list = limits.entry(key).or_default();
        list.retain(|v| *v > t - ms);
        guard(list.len() < n, 429, "rate", "操作太频繁，请稍后再试")?;
        list.push(t);
        Ok(())
    }
    fn handle(&self, r: &mut Request) -> Result<Reply> {
        let (path, q) = r.url().split_once('?').unwrap_or((r.url(), ""));
        let path = percent_encoding::percent_decode_str(path)
            .decode_utf8()?
            .into_owned();
        let query: Map = url::form_urlencoded::parse(q.as_bytes())
            .into_owned()
            .collect();
        match &self.admin {
            Some(a) => admin::handle(self, a, r, &path, &query),
            None => comments::handle(self, r, &path, &query),
        }
    }
}
fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().map(String::as_str).unwrap_or("");
    if mode == "build" {
        return render::cli();
    }
    if mode == "hash-password" {
        return admin::password();
    }
    ensure!(
        matches!(mode, "comments" | "admin"),
        "site-native comments|admin [check|trial-build|publish-all] --config FILE | build | hash-password"
    );
    let mut cfg = Props::load(
        args.windows(2)
            .find(|a| a[0] == "--config")
            .context("--config required")?[1]
            .as_str(),
    )?;
    let is_admin = mode == "admin";
    let publish = is_admin && args.get(1).is_some_and(|s| s == "publish-all");
    if publish {
        cfg.0.insert("db.requireExisting".into(), "true".into());
    }
    let port = cfg.num("listen.port", if is_admin { 8788 } else { 8787 });
    let mut db = Db::open(&cfg)?;
    let result = db.one(
        if is_admin {
            "SELECT count(*) AS n FROM post WHERE deleted_at IS NULL"
        } else {
            "SELECT count(*) AS n FROM comment WHERE status='approved'"
        },
        &[],
    )?;
    if is_admin {
        admin::validate(&cfg)?;
    } else {
        ensure!(cfg.required("security.ipSalt")?.len() >= 16, "short salt");
    }
    if args.get(1).is_some_and(|s| s == "check") {
        println!("{mode} database ok {result}");
        return Ok(());
    }

    let app = Arc::new(App {
        cfg,
        db: Mutex::new(db),
        limits: Default::default(),
        admin: is_admin.then(admin::State::default),
    });
    if publish {
        return admin::publish_all(&app);
    }
    if is_admin && args.get(1).is_some_and(|s| s == "trial-build") {
        return admin::trial_build(&app);
    }
    let stopping = Arc::new(AtomicBool::new(false));
    for signal in [signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT] {
        signal_hook::flag::register(signal, stopping.clone())?;
    }
    serve(app, port, stopping)
}

fn serve(app: Arc<App>, port: usize, stopping: Arc<AtomicBool>) -> Result<()> {
    let srv = Arc::new(
        tiny_http::Server::http(format!("127.0.0.1:{port}")).map_err(|e| anyhow::anyhow!("{e}"))?,
    );
    let mut workers = Vec::new();
    if app.admin.is_some() {
        workers.push(admin::start(app.clone(), stopping.clone())?);
    }
    for _ in 0..6 {
        let a = app.clone();
        let server = srv.clone();
        let stop = stopping.clone();
        workers.push(thread::spawn(move || {
            while !stop.load(Ordering::Acquire) {
                let Some(mut r) = server.recv_timeout(std::time::Duration::from_millis(200))?
                else {
                    continue;
                };
                if stop.load(Ordering::Acquire) {
                    let _ = r.respond(reply(
                        503,
                        json!({"error":"shutdown","message":"服务正在停止"}),
                    ));
                    break;
                }
                let response = match isolate_request(|| a.handle(&mut r)) {
                    Ok(v) => v,
                    Err(e) => match e.downcast_ref::<Problem>() {
                        Some(p) => reply(p.0, json!({"error":p.1,"message":p.2})),
                        None => {
                            eprintln!("request failed: {e}");
                            reply(
                                503,
                                json!({"error":"unavailable","message":"服务暂时不可用"}),
                            )
                        }
                    },
                };
                let _ = r.respond(response);
            }
            Ok(())
        }));
    }
    drop(srv);
    // A failed publisher must not leave an apparently healthy API accepting jobs.
    let poisoned = || {
        app.db.is_poisoned()
            || app.limits.is_poisoned()
            || app.admin.as_ref().is_some_and(admin::State::is_poisoned)
    };
    while !stopping.load(Ordering::Acquire)
        && !poisoned()
        && !workers.iter().any(thread::JoinHandle::is_finished)
    {
        thread::sleep(std::time::Duration::from_millis(100));
    }
    stopping.store(true, Ordering::Release);
    eprintln!("stopping service; waiting for active requests and publish batch");
    let mut failed = false;
    for worker in workers {
        match worker.join() {
            Ok(Ok(())) => continue,
            Ok(Err(e)) => eprintln!("worker failed: {e:#}"),
            Err(_) => eprintln!("worker panicked"),
        }
        failed = true;
    }
    ensure!(!poisoned(), "service state poisoned; restart required");
    ensure!(!failed, "worker stopped unexpectedly");
    Ok(())
}

#[cfg(test)]
mod stability_tests {
    use super::*;

    #[test]
    fn request_panic_is_isolated_and_poisoned_state_is_rejected() {
        let shared = Mutex::new(());
        let result = isolate_request(|| {
            let _guard = shared.checked_lock()?;
            panic!("test request");
        });
        assert_eq!(
            result.err().unwrap().downcast_ref::<Problem>().unwrap().0,
            503
        );
        assert_eq!(
            shared
                .checked_lock()
                .unwrap_err()
                .downcast_ref::<Problem>()
                .unwrap()
                .0,
            503
        );
        assert!(isolate_request(|| ok(json!({}))).is_ok());
    }
}
