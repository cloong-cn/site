"""Requires a disposable PostgreSQL test cluster with server/schema.sql loaded."""
import base64
from datetime import datetime
import os
from pathlib import Path
import secrets
import shutil
import sqlite3
import subprocess
import sys
import tempfile


def test(root):
    port = os.environ["PG_TEST_PORT"]
    pg = ["psql", "-XAt", "-p", port, "-d", "blog", "-v", "ON_ERROR_STOP=1"]
    site, config, out = root / "source", root / "config", root / "trial"
    config.mkdir()
    (site / "media/2026").mkdir(parents=True)
    (site / "content").mkdir()
    shutil.copyfile("content/site.json", site / "content/site.json")
    image = "2026/abcd1234abcd1234.png"
    shutil.copyfile("src/public/apple-touch-icon.png", site / "media" / image)
    (site / ".push-sources.json").write_text('{"configured":true,"sources":[]}')
    slug = "migration-" + secrets.token_hex(4)
    data = (site / "content/site.json").read_text()
    subprocess.run(pg, input=f"""
SET search_path=blog;
INSERT INTO post(slug,title,date,body,aliases,tags,publish_at)
VALUES ('{slug}','迁移测试','2026-01-02',E'正文\\n\\n![图片](/media/{image})','["{slug}-old"]','["标签"]','2099-01-02 00:00:00+08');
INSERT INTO post_revision(post_id,kind,slug,title,date,tags,description,cover,comments,body,extra,words)
SELECT id,'publish',slug,title,date,tags,description,cover,comments,body,extra,words FROM post WHERE slug='{slug}';
UPDATE post SET published_revision=(SELECT id FROM post_revision WHERE slug='{slug}'),body='未发布修改'
WHERE slug='{slug}';
INSERT INTO comment(post,author_name,content,status) VALUES ('{slug}','读者','留言','approved');
INSERT INTO comment(post,parent_id,author_name,content,is_owner)
SELECT post,id,'博主','回复',true FROM comment WHERE post='{slug}';
INSERT INTO trap_hit(ip,kind,method,path) VALUES ('127.0.0.1','visit','GET','/test');
INSERT INTO album(slug,data) VALUES ('{slug}','{{"photos":[]}}');
INSERT INTO weekly_receipt VALUES ('{slug}');
INSERT INTO site_revision(data) VALUES ($site$ {data} $site$);
""", text=True, check=True)
    for mode in ("admin", "comments"):
        props = f"site.origin=https://example.org\ndb.port={port}\ndb.password=unused\n"
        if mode == "admin":
            encoded = "$".join(base64.b64encode(secrets.token_bytes(n)).decode().rstrip("=") for n in (16,32))
            props += ("admin.path=/test-native-login-123\nadmin.passwordHash=pbkdf2-sha256$100000$" +
                      encoded + "\nadmin.totpSecret=" + base64.b32encode(secrets.token_bytes(20)).decode() + "\n")
        else:
            props += "security.ipSalt=" + secrets.token_hex(20) + "\n"
        (config / (mode + ".properties")).write_text(props)
    tool = [sys.executable, "deploy/to_sqlite.py"]
    cmd = tool + ["prepare", out, "--site", site, "--settings", config,
                  "--binary", os.environ["SITE_NATIVE"], "--assets", os.environ["NATIVE_ASSETS"]]
    subprocess.run(cmd, check=True, timeout=180)
    assert subprocess.run(cmd).returncode != 0
    page = (out / "site/live/blog" / slug / "index.html").read_text()
    assert "正文" in page and "未发布修改" not in page
    assert (out / "site/live/media" / image).is_file()
    assert "db.password" not in (out / "settings/admin.properties").read_text()
    assert (out / "backup/blog.dump").stat().st_size > 0
    check = tool + ["rollback-check", out]
    subprocess.run(check, check=True)
    db = out / "database/blog.sqlite"
    with sqlite3.connect(db) as conn:
        assert conn.execute("select body,publish_at from post where slug=?", (slug,)).fetchone() == (
            "未发布修改", int(datetime.fromisoformat("2099-01-02T00:00:00+08:00").timestamp()*1000))
        assert conn.execute("select count(*) from comment c join comment p on c.parent_id=p.id "
                            "where c.post=? and c.is_owner=1", (slug,)).fetchone() == (1,)
        conn.execute("update post set title='新修改' where slug=?", (slug,))
    assert subprocess.run(check).returncode != 0
    cfg = out / "local/comments.properties"
    cfg.write_text(cfg.read_text().replace("db.engine=sqlite\n", ""))
    validate = [os.environ["SITE_NATIVE"], "comments", "check", "--config", cfg]
    subprocess.run(validate, check=True)
    db.rename(db.with_suffix(".moved"))
    assert subprocess.run(validate).returncode != 0 and not db.exists()
    print("PostgreSQL → SQLite migration passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        test(Path(tmp))
