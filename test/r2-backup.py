"""Round trip through real rclone crypt over an isolated local object directory."""
import os
from pathlib import Path
import secrets
import sqlite3
import subprocess
import sys
import tempfile
import time


def password():
    return subprocess.check_output(["rclone", "obscure", "-"], input=secrets.token_hex(32),
                                   text=True).strip()


def run(*args, fail=False):
    p = subprocess.run([sys.executable, "-I", "deploy/sqlite_backup.py", *args],
                       env=env, capture_output=True, text=True, timeout=120)
    assert (p.returncode != 0) == fail, (args, p.stdout, p.stderr)
    return p.stdout.strip()


with tempfile.TemporaryDirectory() as tmp:
    base = Path(tmp)
    remote = base / "encrypted"
    config = base / "rclone.conf"
    env = dict(os.environ, BLOG_R2_CONFIG=str(config))
    config.write_text(f"[blog-crypt]\ntype = crypt\nremote = {remote}\n"
                      f"password = {password()}\npassword2 = {password()}\n")
    config.chmod(0o600)
    release = base / "source"
    (release / "site/content").mkdir(parents=True)
    (release / "site/content/site.json").write_text('{"name":"site"}')
    (release / "database").mkdir()
    image = Path("site/media/2026/0123456789abcdef.jpg")
    (release / image).parent.mkdir(parents=True)
    (release / image).write_bytes(b"photo-secret")
    with sqlite3.connect(release / "database/blog.sqlite") as db:
        db.executescript(Path("server/sqlite.sql").read_text())
        db.executescript("""
            CREATE TABLE weekly_receipt(digest TEXT PRIMARY KEY) STRICT;
            PRAGMA application_id=0x424c4f47;
            PRAGMA user_version=1;
            INSERT INTO comment(post,author_name,content,created_at) VALUES('test','owner','reply-secret',1);
        """)
    run("backup", release)
    first = run("r2-list")
    assert first == (release / "backups/offsite.ok").read_text().strip()
    assert all(b"photo-secret" not in p.read_bytes() and b"reply-secret" not in p.read_bytes()
               for p in remote.rglob("*") if p.is_file())
    time.sleep(1.1)
    run("backup", release)
    assert len(run("r2-list").splitlines()) == 2
    release.rename(base / "offline")
    restored = base / "new"
    run("r2-restore", first, restored)
    assert (restored / image).read_bytes() == b"photo-secret"
    with sqlite3.connect(restored / "database/blog.sqlite") as db:
        assert db.execute("SELECT content FROM comment").fetchone() == ("reply-secret",)
    run("r2-restore", first, restored, fail=True)
    config.write_text("[blog-crypt]\ntype = local\n")
    previous = (base / "offline/backups/offsite.ok").read_bytes()
    time.sleep(1.1)
    run("backup", base / "offline", fail=True)
    assert (base / "offline/backups/offsite.ok").read_bytes() == previous
    assert len(list((base / "offline/backups/db").glob("*.sqlite"))) == 3
    run("r2-list", fail=True)
    print("Encrypted offsite backup and independent restore passed")
