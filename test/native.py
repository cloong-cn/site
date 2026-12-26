"""Rust service integration test. Only use an isolated, disposable database."""
import base64
import contextlib
import errno
import hashlib
import hmac
import io
import json
import os
from pathlib import Path
import secrets
import signal
import socket
import shutil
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
        if path == "login" and status == 200:
            assert "Max-Age=2592000" in res.headers["Set-Cookie"]
        if res.headers.get("Set-Cookie"):
            cookie = res.headers["Set-Cookie"].split(";")[0]
        return body if raw else json.loads(body)


def job(task, state="done"):
    for _ in range(2400):
        j = call("jobs/" + task["job"])
        if j["state"] in ("done", "failed"):
            assert j["state"] == state, j
            return j if state == "failed" else j["result"]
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
    if pg:
        import psycopg
        db = psycopg.connect(host="127.0.0.1", port=int(pg), dbname="blog",
                             user="blog_admin", password=os.environ["NATIVE_FIXTURE_PASSWORD"])
        if db.execute("SELECT count(*) FROM post").fetchone()[0]:
            raise RuntimeError("PostgreSQL benchmark needs an empty disposable database")
    else:
        db = sqlite3.connect(root / "site.db")
    rows = []
    for n in range(count):
        s = (path / f"post-{n}.md").read_text()
        _, title, date, tags, _, body = s.split("\n", 5)
        fields = (f"post-{n}", title[7:], date[6:], json.dumps(tags[7:-1].split(", ")), body)
        if pg:
            rows.append(fields)
            continue
        pid = db.execute("INSERT INTO post(slug,title,date,tags,body) VALUES (?,?,?,?,?)", fields).lastrowid
        rev = db.execute("INSERT INTO post_revision(post_id,kind,slug,title,date,tags,body,description,cover,comments,extra,words) VALUES (?,'publish',?,?,?,?,?,'','',1,'[]',1100)", (pid,*fields)).lastrowid
        db.execute("UPDATE post SET published_revision=? WHERE id=?", (rev,pid))
    if pg:
        with db.cursor().copy("COPY post(slug,title,date,tags,body) FROM STDIN") as copy:
            for row in rows:
                copy.write_row(row)
        db.execute("""INSERT INTO post_revision(post_id,kind,slug,title,date,tags,body,description,cover,comments,extra,words)
                    SELECT id,'publish',slug,title,date,tags,body,'','',true,'[]',1100 FROM post""")
        db.execute("UPDATE post p SET published_revision=r.id FROM post_revision r WHERE p.id=r.post_id")
        if db.execute("SELECT slug FROM post WHERE id=1").fetchone()!=("post-0",):
            raise RuntimeError("Expected fresh fixture identity sequence")
    db.commit()
    if pg:
        print("PG database bytes", db.execute("SELECT pg_database_size(current_database())").fetchone()[0], flush=True)
    else:
        db.execute("PRAGMA wal_checkpoint(TRUNCATE)")
        print("SQLite database bytes", (root / "site.db").stat().st_size, flush=True)
    db.close()
    del rows
    for mode in ["full"] + ["single"] * int(os.getenv("NATIVE_REPEATS", "1")):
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
        else:
            comments_process = proc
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
    login["remember"] = True
    call("login", login)
    call("login", login, 401)
    assert call("me")["ready"]
    if os.getenv("NATIVE_BENCH"):
        return bench(root, int(os.environ["NATIVE_BENCH"]), admin_process)
    call("posts/save", {}, 403, expected_origin="https://other.test")
    post = dict(slug=slug, title="原始文章", extra=["updated: 2026-02-03"], date="2026-01-01", tags=["技术"],
                body="## 一\n\n正文\n\n## 二\n\n<script>alert(1)</script>")
    saved = call("posts/save", post)
    pid = saved["id"]
    saved = call("posts/save", dict(post, **saved, body="自动保存"))
    saved = call("posts/save", dict(post, **saved))
    history = call("posts/revisions?id=" + str(pid))["revisions"]
    assert len(history) == 1
    assert call("posts/revision?id=" + str(history[0]["id"]))["body"] == post["body"]
    call("posts/save", dict(post, id=pid, version=99), 409)
    call("posts/publish", dict(id=pid, version=42), 409)
    first = job(call("posts/publish", saved, 202))["live"]
    file = root / "live/blog" / slug / "index.html"
    html = file.read_text()
    assert not list((root / "live").rglob("sc-*.ttf"))
    assert "font-family:" in html
    fonts = {p.name: p.stat().st_ino for p in (root / "live/assets").glob("sc-*.woff2") if p.name in html}
    assert fonts and all((root / "live/assets" / n).read_bytes().startswith(b"wOF2") for n in fonts)
    assert "data-comments " in html and "orbit-caption" in html and "<script>alert(1)" not in html
    assert "@@" not in html
    doc = json.loads(html.split('<script type="application/ld+json">', 1)[1].split('</script>', 1)[0])
    article, crumbs = doc["@graph"]
    assert article["@type"] == "BlogPosting" and crumbs["@type"] == "BreadcrumbList"
    assert article["isPartOf"]["breadcrumb"]["@id"] == crumbs["@id"]
    assert crumbs["itemListElement"][-1]["item"] == article["url"]
    assert "article:tag" in html and "article-foot" in html
    assert '"@type":"WebSite"' in (root / "live/index.html").read_text()
    assert '"@type":"Blog"' in (root / "live/blog/index.html").read_text()
    assert 'article:modified_time' in html and '"dateModified":"2026-02-03"' in html
    rss = ElementTree.parse(root / "live/rss.xml")
    assert rss.findtext("channel/item/category") == "技术"
    assert rss.find("channel/{http://www.w3.org/2005/Atom}link").get("href") == origin + "/rss.xml"
    urls = ElementTree.parse(root / "live/sitemap.xml")
    dates = {u.findtext("{*}loc"): u.findtext("{*}lastmod") for u in urls.getroot()}
    assert dates[origin + "/blog/" + slug + "/"] == "2026-02-03"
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
    assert all((root / "live/assets" / n).stat().st_ino == inode for n, inode in fonts.items())
    assert call("posts/get?id=" + str(pid))["state"] == "changed"
    job(call("posts/publish", saved, 202))
    assert file.with_name("redirect.txt").read_text() == slug+"-new"
    assert call("/api/comments?post=" + slug+"-new")["count"] == 2
    job(call("deploys/rollback", dict(build=first), 202))
    assert file.read_text() == html
    job(call("publish-all", {}, 202))
    assert len(call("posts/revisions?id=" + str(pid))["revisions"]) >= 4
    more(root, post, pid)
    offline = [binary, 'admin', 'publish-all', '--config', root / 'admin']
    assert subprocess.run(offline, capture_output=True).returncode != 0
    stop_services(admin_process, comments_process)
    previous = (root / 'live').resolve()
    journal = root / '.native-queue.json'
    snapshot = journal.read_bytes()
    subprocess.run(offline, check=True)
    assert (root / 'live').resolve() != previous and journal.read_bytes() == snapshot
    journal.write_text('[{"state":"queued","ended":null}]')
    assert subprocess.run(offline, capture_output=True).returncode != 0
    journal.write_bytes(snapshot)
    if not pg:
        check_publish_shutdown(root)


def more(root, post, pid):
    data = dict(slug=slug+"-draft", title="外部草稿", date="2026-01-04", tags=["AI 周报"],
                markdown="## 新闻\n\n内容")
    call("ingest/draft", dict(data, tags="AI 周报"), 400, push)
    draft = call("ingest/draft", data, 201, push)
    call("ingest/draft", dict(data, slug=slug+"-new"), 409, push)
    call("sources/disable", {"id": "config"})
    call("ingest/draft", data, 401, push)
    assert "hash" not in call("sources")["sources"][0]
    call("sources/enable", {"id": "config"})
    call("ingest/draft", data, 200, push)
    daily = dict(id=slug, date="2026-06-01", subject="AI 周报", body="新闻")
    call("import/ai-weekly", dict(daily, publish=True), 400, weekly)
    call("import/ai-weekly", dict(daily, subject="字"*251), 400, weekly)
    call("import/ai-weekly", daily, 201, weekly)
    assert call("import/ai-weekly", daily, 200, weekly)["status"] == "duplicate"
    other = call("posts/get?id=" + str(draft["id"]))
    job(call("posts/publish", other, 202))
    assert "2026-01-04" in (root / "live/blog/series/ai-weekly/index.html").read_text()
    export = call("export?ids=" + str(pid), raw=True)
    assert "posts/" + slug + "-new.md" in zipfile.ZipFile(io.BytesIO(export)).namelist()
    assert job(call("import?name=copy.zip&mode=copy", export, 202))["added"] == 1
    assert call("files/images/demo-1.jpg", raw=True) == (front / "images/demo-1.jpg").read_bytes()
    call("files/images/%2e%2e/og.jpg", status=404)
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
    # Safe static SVG is normalized. Active or external content must never be hosted.
    svg = b'<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="20" height="10" fill="#123456"/></svg>'
    vector = call("upload", svg)
    assert vector["path"].endswith(".svg")
    for unsafe in [b'<svg onload="alert(1)"/>', b'<svg><script>alert(1)</script></svg>',
                   b'<svg><image href="https://example.org/"/></svg>', b'<svg><path fill="url(https://example.org/a)"/></svg>']:
        call("upload", unsafe, 400)
    gif = base64.b64decode("R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw==")
    assert call("upload", gif)["path"].endswith(".gif")
    if shutil.which("avifenc"):
        avif = root / "input.avif"
        subprocess.run(["avifenc","-j","1","-s","9","src/public/apple-touch-icon.png",str(avif)],check=True,stdout=subprocess.DEVNULL)
        assert call("upload", avif.read_bytes())["width"] > 0
    archive = io.BytesIO()
    with zipfile.ZipFile(archive,"w") as z:
        z.writestr("notes/note.md", "---\ntitle: 思源附件\n---\n\n![图](assets/my%20image.png)")
        z.write("src/public/apple-touch-icon.png", "notes/assets/my image.png")
    note = job(call("import?name=notes.zip&mode=copy",archive.getvalue(),202))["report"][0]
    assert upload["path"] in call("posts/get?id="+str(note["id"]))["body"]
    site = call("site")
    site["data"]["name"] = "新主页"
    job(call("site/save", site, 202))
    assert "新主页" in (root / "live/index.html").read_text()
    for folder in ('_admin', '_trap'):
        html = (root / 'live' / folder / 'index.html').read_text()
        assert '新主页' in html and '@@NAME@@' not in html and '@@BRAND@@' not in html
    hidden = call("upload", Path("src/public/images/demo-1.jpg").read_bytes())
    al = dict(slug=slug, draft=False, data=dict(title="图集", timeline="month",
              days={"2026-05": "五月"}, cover=hidden["path"],
              photos=[dict(upload, date="2026-05-02"), dict(hidden, hidden=True)]))
    call("albums/save", dict(al, data=dict(al["data"], photos=[vector])), 400)
    album = call("albums/save", al, 202)
    job(album)
    gallery = (root / "live/gallery" / slug / "index.html").read_text()
    assert 'id="d-2026-05"' in gallery and "五月" in gallery and "album-photo" in gallery
    assert hidden["path"] not in gallery and not (root / "live" / hidden["path"][1:]).exists()
    embed = call("posts/save", dict(post, slug=slug+"-embed", body="::gallery["+slug+"]{show=1}"))
    job(call("posts/publish", embed, 202))
    embedded = root / ("live/blog/" + slug + "-embed/index.html")
    assert "album-embed" in embedded.read_text() and upload["path"] in embedded.read_text()
    al["data"]["title"] = "新图集"
    job(call("albums/save", dict(al, id=album["id"], version=album["version"]), 202))
    assert "新图集" in embedded.read_text()
    assert (root / "live" / upload["path"][1:]).exists()
    call("media/delete", {"path": upload["path"]}, 409)
    job(call("albums/delete", {"id": album["id"]}, 202))
    assert "album-embed" not in embedded.read_text()
    card = call("posts/save", dict(post, slug=slug+"-photos", cover=hidden["path"],
                                   body="![预览](" + hidden["path"] + ")"))
    job(call("posts/publish", card, 202))
    rendered = (root / "live/blog" / (slug+"-photos") / "index.html").read_text()
    assert 'image/webp' in rendered and '/assets/share-' in rendered
    if shutil.which("avifenc"):
        assert 'image/avif' in rendered
    picture = next((root / "live/assets").glob("img-*.webp"))
    inode = picture.stat().st_ino
    job(call("publish-all", {}, 202))
    assert picture.stat().st_ino == inode
    # The next container test reuses PostgreSQL with a fresh media directory.
    job(call("posts/unpublish", dict(id=card["id"]), 202))
    before = (root / "live").resolve()
    bad = call("posts/save", dict(post, slug=slug+"-bad", body="![](/media/2026/aaaaaaaaaaaaaaaa.jpg)"))
    failed = job(call("posts/publish", bad, 202), "failed")
    assert failed["code"] == "missing_media" and "渲染静态页面" in failed["error"], failed
    assert "aaaaaaaaaaaaaaaa" not in failed["error"] and str(root) not in failed["error"]
    assert before == (root / "live").resolve()
    assert call("posts/get?id=" + str(bad["id"]))["state"] == "draft"
    job(call("posts/unpublish", dict(id=pid), 202))
    call("posts/trash", dict(id=pid))
    trashed = call("posts/get?id=" + str(pid))
    rival = call("posts/save", dict(post, slug=trashed["slug"]))
    call("posts/restore", dict(id=pid), 409)
    call("posts/trash", dict(id=rival["id"]))
    call("posts/restore", dict(id=pid))
    assert call("posts/get?id=" + str(pid))["version"] == trashed["version"] + 1
    call("posts/save", dict(post, id=pid, version=trashed["version"]), 409)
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


def stop_services(admin_process, comments_process):
    # 100 Continue proves the request handler is already reading the body.
    with socket.create_connection(("127.0.0.1", admin), 5) as sock:
        sock.sendall((f"POST {route}login HTTP/1.1\r\nHost: localhost\r\nOrigin: {origin}\r\n"
                      "Content-Type: application/json\r\nExpect: 100-continue\r\n"
                      "Content-Length: 2\r\nConnection: close\r\n\r\n").encode())
        with sock.makefile("rb") as stream:
            assert stream.readline().startswith(b"HTTP/1.1 100 ")
            while stream.readline() not in (b"\r\n", b""):
                pass
            admin_process.terminate()
            time.sleep(.35)
            assert admin_process.poll() is None, "dropped an active request on SIGTERM"
            sock.sendall(b"[]")
            assert stream.readline().startswith(b"HTTP/1.1 400 ")
    assert admin_process.wait(timeout=10) == 0
    comments_process.send_signal(signal.SIGINT)
    assert comments_process.wait(timeout=10) == 0


def check_publish_shutdown(root):
    # Pause a real build at frontend.json without changing the shared assets.
    # A controlled render failure must be journaled before exit. The next job
    # must remain queued, not start another build while the service stops.
    control = root / "shutdown"
    control.mkdir()
    fifo = control / "frontend.json"
    os.mkfifo(fifo)
    props = control / "admin"
    props.write_text((root / "admin").read_text().replace(
        f"native.assets={front}", f"native.assets={control}").replace(
        f"blog.base={root}", f"blog.base={control}"))
    journal = control / ".native-queue.json"
    journal.write_text(json.dumps([dict(id=str(i), route="publish-all", state="queued")
                                   for i in range(2)]))
    with subprocess.Popen([binary, "admin", "--config", props]) as proc:
        try:
            for _ in range(200):
                assert proc.poll() is None
                try:
                    writer = os.open(fifo, os.O_WRONLY | os.O_NONBLOCK)
                    break
                except OSError as e:
                    if e.errno != errno.ENXIO:
                        raise
                    time.sleep(.05)
            else:
                raise AssertionError("publish did not start")
            with os.fdopen(writer, "wb") as stream:
                proc.terminate()
                time.sleep(.35)
                assert proc.poll() is None, "publisher abandoned running build"
                stream.write(b"invalid JSON")
            assert proc.wait(timeout=10) == 0
            active, pending = json.loads(journal.read_text())
            assert active["state"] == "failed" and "JSON" in active["error"], active
            assert pending["state"] == "queued", pending
        finally:
            if proc.poll() is None:
                proc.kill()


with tempfile.TemporaryDirectory() as tmp, contextlib.ExitStack() as stack:
    run(Path(tmp), stack)
    print("PASS", "PostgreSQL" if pg else "SQLite")
