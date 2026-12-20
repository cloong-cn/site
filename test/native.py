"""Rust service integration test. Only use an isolated, disposable database."""
import base64
import contextlib
import hashlib
import hmac
import io
import json
import os
from pathlib import Path
import secrets
import socket
import subprocess
import tempfile
import time
from urllib.request import Request, urlopen
from urllib.error import HTTPError
from xml.etree import ElementTree
import zipfile

binary = Path(os.getenv("SITE_NATIVE", "native/target/debug/site-native")).resolve()
front = Path(os.environ["NATIVE_ASSETS"]).resolve()
origin = "https://example.org"
secret = secrets.token_bytes(20)
password = secrets.token_hex(16)
push = secrets.token_hex(32)
weekly = secrets.token_hex(32)
route = "/test-native-login-123/api/"
cookie = ""
pg = os.getenv("NATIVE_FIXTURE_PG_PORT")
slug = "native-" + secrets.token_hex(4)


def port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


admin, web = port(), port()


def call(path, data=None, status=200, bearer=None, raw=False, expected_origin=origin):
    global cookie
    addr = f"http://127.0.0.1:{web if path.startswith('/') else admin}"
    url = addr + (path if path.startswith("/") else route + path)
    headers = {"Origin": expected_origin, "Content-Type": "application/json",
               "X-Forwarded-Proto": "https", "Cookie": cookie}
    if bearer:
        headers["Authorization"] = "Bearer " + bearer
    if data is not None and not isinstance(data, bytes):
        data = json.dumps(data).encode()
    try:
        response = urlopen(Request(url, data, headers), timeout=60)
    except HTTPError as error:
        response = error
    with response as res:
        body = res.read()
        assert res.code == status, (path, status, res.code, body[:300])
        if res.headers.get("Set-Cookie"):
            cookie = res.headers["Set-Cookie"].split(";")[0]
        return body if raw else json.loads(body)


def job(task, state="done"):
    for _ in range(2400):
        j = call("jobs/" + task["job"])
        if j["state"] in ("done", "failed"):
            assert j["state"] == state, j
            return j["result"]
        time.sleep(.1)
    raise RuntimeError("publish timeout")


def bench(root, count, proc):
    from runpy import run_path
    import sqlite3
    import re
    import threading
    monitor = Path(f"/proc/{proc.pid}/status")
    generate = run_path("test/publish-bench.py")["generate"]
    path = generate(root, count)
    db = sqlite3.connect(root / "site.db")
    for n in range(count):
        s = (path / f"post-{n}.md").read_text()
        _, title, date, tags, _, body = s.split("\n", 5)
        fields = (f"post-{n}", title[7:], date[6:], json.dumps(tags[7:-1].split(", ")), body)
        pid = db.execute("INSERT INTO post(slug,title,date,tags,body) VALUES (?,?,?,?,?)", fields).lastrowid
        rev = db.execute("INSERT INTO post_revision(post_id,kind,slug,title,date,tags,body,description,cover,comments,extra,words) VALUES (?,'publish',?,?,?,?,?,'','',1,'[]',1100)", (pid,*fields)).lastrowid
        db.execute("UPDATE post SET published_revision=? WHERE id=?", (rev,pid))
    db.commit()
    db.close()
    for mode in ["full","single"]:
        if mode == "single":
            old = (root / "live/blog/post-1/index.html").stat().st_ino
            p = call("posts/get?id=1")
            p["body"] += "\n\n文章更新"
            saved = call("posts/save", p)
        peak = []
        done = threading.Event()

        def sample():
            while not done.is_set():
                peak.append(int(re.search(r"VmRSS:\s+(\d+)", monitor.read_text())[1]))
                done.wait(.02)
        t = threading.Thread(target=sample, daemon=True)
        t.start()
        start = time.monotonic()
        try:
            job(call("publish-all", {}, 202) if mode == "full" else call("posts/publish", saved, 202))
        finally:
            done.set()
            t.join()
        print(f"{mode} {time.monotonic()-start:.2f}s, peak admin RSS {max(peak)/1024:.1f} MiB", flush=True)
        if mode == "single":
            assert old == (root / "live/blog/post-1/index.html").stat().st_ino
            assert "文章更新" in (root / "live/blog/post-0/index.html").read_text()


def run(root, stack):
    salt = secrets.token_bytes(16)
    digest = hashlib.pbkdf2_hmac("sha256", password.encode(), salt, 100000)
    encoded = "$".join(base64.b64encode(x).decode().rstrip("=") for x in (salt, digest))
    for mode, port_num, role in [("admin", admin, "blog_admin"), ("comments", web, "blog_web")]:
        db = f"db.engine=sqlite\ndb.file={root}/site.db"
        if pg:
            db = f"db.port={pg}\ndb.user={role}\ndb.password={os.environ['NATIVE_FIXTURE_PASSWORD']}"
        props = root / mode
        props.write_text(f"""{db}
site.origin={origin}
listen.port={port_num}
admin.passwordHash=pbkdf2-sha256$100000{chr(36)}{encoded}
admin.totpSecret={base64.b32encode(secret).decode()}
admin.path={route[:-5]}
security.ipSalt={secrets.token_hex(24)}
weekly.token={weekly}
ingest.token={push}
blog.base={root}
site.root={root}/live
native.assets={front}
""")
        proc = stack.enter_context(subprocess.Popen([binary, mode, "--config", props]))
        stack.callback(proc.terminate)
        if mode == "admin":
            admin_process = proc
        for _ in range(100):
            assert proc.poll() is None
            try:
                socket.create_connection(("127.0.0.1", port_num), .5).close()
                break
            except OSError:
                time.sleep(.05)
    call("me", status=401)
    mac = hmac.digest(secret, int(time.time() // 30).to_bytes(8, "big"), "sha1")
    i = mac[-1] & 15
    login = dict(password=password, code="%06d" % ((int.from_bytes(mac[i:i+4], "big") & 0x7fffffff) % 1000000))
    call("login", login)
    call("login", login, 401)
    assert call("me")["ready"]
    if os.getenv("NATIVE_BENCH"):
        assert not pg
        return bench(root, int(os.environ["NATIVE_BENCH"]), admin_process)
    call("posts/save", {}, 403, expected_origin="https://other.test")
    post = dict(slug=slug, title="原始文章", date="2026-01-01", tags=["技术"],
                body="## 一\n\n正文\n\n## 二\n\n<script>alert(1)</script>")
    saved = call("posts/save", post)
    pid = saved["id"]
    call("posts/save", dict(post, id=pid, version=99), 409)
    call("posts/publish", dict(id=pid, version=42), 409)
    first = job(call("posts/publish", saved, 202))["live"]
    file = root / "live/blog" / slug / "index.html"
    html = file.read_text()
    assert "data-comments " in html and "orbit-caption" in html and "<script>alert(1)" not in html
    assert "BlogPosting" in html and "@@" not in html
    for item in ["rss.xml", "sitemap.xml"]:
        ElementTree.parse(root / "live" / item)
    call("/api/comments", dict(post=slug, name="访客", content="留言", t=10000), 202)
    assert call("/api/comments?post=" + slug)["count"] == 0
    c = next(c for c in call("comments/list")["comments"] if c["post"] == slug)
    call("comments/approve", dict(id=c["id"]))
    call("comments/reply", dict(id=c["id"], content="回复"))
    assert call("/api/comments?post=" + slug)["count"] == 2
    call("/trap", b"username=visitor&password=privatevalue", raw=True)
    audit = call("security")
    assert audit["logins"] and audit["hits"][0]["user"] == "visitor" and "privatevalue" not in str(audit)
    saved = call("posts/save", dict(post, **saved, slug=slug+"-new", title="未发布改动"))
    job(call("publish-all", {}, 202))
    assert file.read_text() == html
    assert call("posts/get?id=" + str(pid))["state"] == "changed"
    job(call("posts/publish", saved, 202))
    assert file.with_name("redirect.txt").read_text() == slug+"-new"
    assert call("/api/comments?post=" + slug+"-new")["count"] == 2
    job(call("deploys/rollback", dict(build=first), 202))
    assert file.read_text() == html
    job(call("publish-all", {}, 202))
    assert len(call("posts/revisions?id=" + str(pid))["revisions"]) >= 4
    more(root, post, pid)


def more(root, post, pid):
    data = dict(slug=slug+"-draft", title="外部草稿", date="2026-01-04", tags=["AI 周报"],
                markdown="## 新闻\n\n内容")
    draft = call("ingest/draft", data, 201, push)
    call("ingest/draft", dict(data, slug=slug+"-new"), 409, push)
    call("sources/disable", {"id": "config"})
    call("ingest/draft", data, 401, push)
    assert "hash" not in call("sources")["sources"][0]
    call("sources/enable", {"id": "config"})
    call("ingest/draft", data, 200, push)
    daily = dict(id=slug, date="2026-06-01", subject="AI 周报", body="新闻")
    call("import/ai-weekly", daily, 201, weekly)
    assert call("import/ai-weekly", daily, 200, weekly)["status"] == "duplicate"
    other = call("posts/get?id=" + str(draft["id"]))
    job(call("posts/publish", other, 202))
    assert "2026-01-04" in (root / "live/blog/series/ai-weekly/index.html").read_text()
    export = call("export?ids=" + str(pid), raw=True)
    assert "posts/" + slug + "-new.md" in zipfile.ZipFile(io.BytesIO(export)).namelist()
    assert job(call("import?name=copy.zip&mode=copy", export, 202))["added"] == 1
    upload = call("upload", Path("src/public/apple-touch-icon.png").read_bytes())
    assert upload["path"] == call("media")["files"][0]["path"]
    assert call("files/thumb" + upload["path"], raw=True)
    snapshots = root / "backups/db"
    snapshots.mkdir(parents=True)
    snapshot = snapshots / "blog-20260101-010101.dump"
    snapshot.write_bytes(b"test snapshot")
    assert call("backups")["mediaFiles"] == 1
    backup = call("backups/download?name=" + snapshot.name, raw=True)
    with zipfile.ZipFile(io.BytesIO(backup)) as z:
        prefix = "blog-backup-20260101-010101/"
        assert z.read(prefix + snapshot.name) == snapshot.read_bytes()
        assert z.read(prefix + upload["path"][1:]) == (root / upload["path"][1:]).read_bytes()
    site = call("site")
    site["data"]["name"] = "新主页"
    job(call("site/save", site, 202))
    assert "新主页" in (root / "live/index.html").read_text()
    al = dict(slug=slug, draft=False, data=dict(title="图集", photos=[upload]))
    album = call("albums/save", al, 202)
    job(album)
    assert (root / "live/gallery" / slug / "index.html").exists()
    assert (root / "live" / upload["path"][1:]).exists()
    call("media/delete", {"path": upload["path"]}, 409)
    job(call("albums/delete", {"id": album["id"]}, 202))
    before = (root / "live").resolve()
    bad = call("posts/save", dict(post, slug=slug+"-bad", body="![](/media/2026/aaaaaaaaaaaaaaaa.jpg)"))
    job(call("posts/publish", bad, 202), "failed")
    assert before == (root / "live").resolve()
    assert call("posts/get?id=" + str(bad["id"]))["state"] == "draft"
    job(call("posts/unpublish", dict(id=pid), 202))
    call("posts/trash", dict(id=pid))
    call("posts/restore", dict(id=pid))
    call("posts/schedule", dict(id=pid, at=int(time.time() * 1000 + 3600000)))
    assert call("posts/get?id=" + str(pid))["publishAt"]
    call("posts/schedule", dict(id=pid, at=0))
    assert not call("posts/get?id=" + str(pid))["publishAt"]
    docs = [call("posts/save", dict(post, slug=slug+"-batch-"+str(i))) for i in range(4)]
    tasks = [call("posts/publish", doc, 202) for doc in docs]
    versions = {job(task)["live"] for task in tasks}
    assert len(versions) < len(tasks), "expected at least two articles in a single build"
    assert len(call("deploys")["builds"]) <= 5
    if os.getenv("NATIVE_CHECK_LEGACY"):
        for service in ("admin", "comments"):
            subprocess.run(["java", "-jar", "server/build/blog-server.jar", service, "check",
                            "--config", root / service], check=True)
    call("logout", {})
    call("me", status=401)


with tempfile.TemporaryDirectory() as tmp, contextlib.ExitStack() as stack:
    run(Path(tmp), stack)
    print("PASS", "PostgreSQL" if pg else "SQLite")
