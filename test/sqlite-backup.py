"""Exercise online backup, restore and refusal paths without touching a real site."""
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile


def run(*args, fail=False):
    p = subprocess.run([sys.executable, "-I", "deploy/sqlite_backup.py", *args],
                       text=True, capture_output=True, timeout=30)
    assert (p.returncode != 0) == fail, (args, p.stdout, p.stderr)
    if fail:
        assert "备份或恢复检查失败" in p.stderr, p.stderr


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    site = root / "site"
    (site / "media/2026").mkdir(parents=True)
    (site / "content").mkdir()
    (site / "content/site.json").write_text('{"name":"恢复测试"}')
    (site / ".push-sources.json").write_text('{"sources":[]}')
    name = "media/2026/abcdef1234567890.png"
    (site / name).write_bytes(b"original")
    (root / "database").mkdir()
    src = root / "database/blog.sqlite"
    run("backup", root, fail=True)
    assert not src.exists()
    db = sqlite3.connect(src)
    db.executescript(Path("server/sqlite.sql").read_text())
    db.executescript("""
        CREATE TABLE weekly_receipt(digest TEXT PRIMARY KEY) STRICT;
        PRAGMA application_id=0x424c4f47;
        PRAGMA user_version=1;
        PRAGMA journal_mode=WAL;
        PRAGMA wal_autocheckpoint=0;
        INSERT INTO post(slug,title,date,body,created_at,updated_at)
          VALUES('demo','测试','2026-01-02','正文',1,1);
        INSERT INTO comment(post,author_name,content,created_at) VALUES('demo','访客','新留言',1);
    """)
    assert src.with_name("blog.sqlite-wal").stat().st_size > 0
    run("backup", root)
    snap, = (root / "backups/db").glob("*.sqlite")
    run("verify", snap)
    (site / name).unlink()
    db.execute("DELETE FROM comment")
    db.commit()
    db.close()
    restored = root / "restored"
    run("restore", snap, restored)
    run("restore", snap, restored, fail=True)
    with sqlite3.connect(restored / "database/blog.sqlite") as copy:
        assert copy.execute("SELECT content FROM comment").fetchall() == [("新留言",)]
        assert copy.execute("SELECT body FROM post").fetchall() == [("正文",)]
    assert (restored / "site" / name).read_bytes() == b"original"
    assert (restored / "site/.push-sources.json").read_bytes() == (site / ".push-sources.json").read_bytes()
    (root / "backups" / name).write_bytes(b"changed")
    run("verify", snap, fail=True)
    (root / "backups" / name).write_bytes(b"original")
    snap.write_bytes(b"corrupt")
    run("verify", snap, fail=True)
    print("Online backup, WAL restore, missing source and corruption checks passed")
