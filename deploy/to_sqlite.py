#!/usr/bin/env python3
"""Prepare and run an isolated SQLite release without changing the PostgreSQL site."""
import argparse
import fcntl
from contextlib import closing, contextmanager
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import sqlite3
import subprocess

import native_update
from host import TABLES, digest, properties, require

ROOT = Path(__file__).resolve().parents[1]
SCHEMA = (ROOT / "server/sqlite.sql").read_text() + """
CREATE TABLE weekly_receipt (digest TEXT PRIMARY KEY) STRICT;
PRAGMA application_id=0x424c4f47;
PRAGMA user_version=1;
"""


@contextmanager
def snapshot(pg, backup):
    # Keep this transaction open until both pg_dump and the row stream finish.
    with subprocess.Popen(pg("psql") + ["-XqAt", "-v", "ON_ERROR_STOP=1"],
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          text=True, encoding="utf-8") as proc:
        def query(sql):
            proc.stdin.write(sql + ";\n\\echo END_ROWS\n")
            proc.stdin.flush()
            for line in proc.stdout:
                if line == "END_ROWS\n":
                    return
                yield line.rstrip("\n")
            raise RuntimeError("PostgreSQL 数据流中断")

        try:
            snap, = query("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY; "
                          "SET LOCAL client_encoding='UTF8'; SET LOCAL DateStyle='ISO, YMD'; "
                          "SELECT pg_export_snapshot()")
            require(re.fullmatch("[0-9A-Fa-f-]+", snap), "无法创建一致快照")
            with backup.open("xb") as f:
                subprocess.run(pg("pg_dump") + ["-Fc", "--snapshot", snap], stdout=f, check=True)
            with backup.open("rb") as f:
                subprocess.run(pg("pg_restore") + ["--exit-on-error", "-f", "/dev/null"],
                               stdin=f, check=True)
            yield query
            list(query("COMMIT"))
        finally:
            proc.stdin.close()
            if proc.poll() is None:
                proc.stdout.close()
                proc.wait()


def checksum(rows):
    h = hashlib.sha256()
    count = 0
    for row in rows:
        h.update(json.dumps(list(row), ensure_ascii=False).encode() + b"\n")
        count += 1
    return [count, h.hexdigest()]


def verify(db, expected):
    require(db.execute("PRAGMA application_id").fetchone() == (0x424C4F47,) and
            db.execute("PRAGMA user_version").fetchone() == (1,), "数据库标识或版本错误")
    require(db.execute("PRAGMA integrity_check").fetchall() == [("ok",)], "SQLite 完整性检查失败")
    require(not db.execute("PRAGMA foreign_key_check").fetchone(), "有失效的外键")
    require(not db.execute("SELECT 1 FROM post p JOIN post_revision r ON r.id=p.published_revision "
                           "WHERE r.post_id<>p.id").fetchone(), "发布版本归属不一致")
    for table in TABLES:
        actual = checksum(db.execute(f'SELECT * FROM "{table}" ORDER BY 1'))
        require(actual == expected[table], f"{table} 逐行校验失败")


def convert(query, target):
    meta = {}
    for line in query("SELECT json_build_array(table_name,column_name,udt_name) "
                      "FROM information_schema.columns WHERE table_schema='blog'"):
        table, name, kind = json.loads(line)
        meta.setdefault(table, {})[name] = kind
    require(set(meta) == set(TABLES), f"请核对 blog 表结构差异 {set(meta) ^ set(TABLES)}")
    expected = {}
    with closing(sqlite3.connect(target)) as db:
        db.executescript("PRAGMA foreign_keys=ON; BEGIN; PRAGMA defer_foreign_keys=ON;" + SCHEMA)
        for table in TABLES:
            fields = [r[1] for r in db.execute(f'PRAGMA table_info("{table}")')]
            require(set(fields) == set(meta[table]), f"{table} 列不匹配，请核对升级脚本")
            expressions = []
            for field in fields:
                col = f'"{field}"'
                kind = meta[table][field]
                if kind == "timestamptz":
                    col = f"floor(extract(epoch FROM {col}) * 1000)::bigint"
                elif kind == "bool":
                    col += "::integer"
                elif kind == "jsonb":
                    col += "::text"
                expressions.append(col)
            order = '"digest" COLLATE "C"' if table == "weekly_receipt" else "id"
            sql = f'SELECT json_build_array({",".join(expressions)}) FROM blog."{table}" ORDER BY {order}'
            insert = f'INSERT INTO "{table}" VALUES ({",".join("?" for _ in fields)})'

            def rows():
                for line in query(sql):
                    row = json.loads(line)
                    db.execute(insert, row)
                    yield row

            expected[table] = checksum(rows())
            if "id" in fields:
                # Preserve identity high-water marks even if the last row was deleted.
                high, = query(f'SELECT CASE WHEN is_called THEN last_value ELSE 0 END FROM blog."{table}_id_seq"')
                db.execute("INSERT INTO sqlite_sequence(name,seq) SELECT ?,? WHERE NOT EXISTS "
                           "(SELECT 1 FROM sqlite_sequence WHERE name=?)", (table, int(high), table))
                db.execute("UPDATE sqlite_sequence SET seq=max(seq,?) WHERE name=?", (int(high), table))
        db.commit()
        verify(db, expected)
    return expected


def files(folder):
    result = {}
    for p in folder.rglob("*"):
        require(not p.is_symlink() and (p.is_file() or p.is_dir()), f"不支持特殊文件 {p}")
        if p.is_file():
            result[str(p.relative_to(folder))] = digest(p)
    return result


def settings(source, dest, base, database, assets=None):
    db = None
    dest.mkdir()
    for mode, port in [("admin", 18788), ("comments", 18787)]:
        filename = mode + ".properties"
        p = properties(source / filename)
        require(p.get("db.engine", "postgres") == "postgres" and
                p.get("db.host", "127.0.0.1") == "127.0.0.1", "只支持本机 PostgreSQL")
        current = (p.get("db.name", "blog"), p.get("db.port", "5432"))
        require(current == (db or current) and re.fullmatch(r"[a-zA-Z0-9_]+", current[0])
                and current[1].isdigit(), "请确认后台和评论使用同一个数据库")
        db = current
        p = {k: v for k, v in p.items() if not k.startswith("db.") and k != "native.assets"}
        p.update({"db.engine": "sqlite", "db.file": str(database), "db.requireExisting": "true",
                  "listen.host": "127.0.0.1", "listen.port": str(port)})
        if mode == "admin":
            p["blog.base"] = str(base)
            p["comments.url"] = "http://127.0.0.1:18787"
            if assets:
                p["native.assets"] = str(assets)
        else:
            p["site.root"] = str(base / "live")
        (dest / filename).write_text("".join(f"{k}={v}\n" for k, v in p.items()))
    return db


def source_files(site, config, dest):
    for name in ["media", "content"]:
        src = site / name
        require(src.is_dir() and not src.is_symlink(), f"需要真实目录 {src}")
        before = files(src)
        shutil.copytree(src, dest / name, symlinks=True)
        require(files(dest / name) == before == files(src), f"复制期间 {name} 发生变化")
    for src in [config / "admin.properties", config / "comments.properties",
                site / ".push-sources.json", config / "backup.conf"]:
        require(not src.is_symlink(), f"不能使用软链接 {src}")
        if src.is_file():
            shutil.copyfile(src, dest / src.name)
            require(digest(src) == digest(dest / src.name), f"请核对 {src}")


def prepare(args, out):
    site, cfg = args.site.resolve(), args.settings.resolve()
    require(not out.is_relative_to(site) and not out.is_relative_to(cfg), "输出不能在原站或配置目录内")
    out.mkdir(mode=0o700)
    backup, work, database = out / "backup", out / "site", out / "database"
    for path in (backup, work, database):
        path.mkdir()
    source_files(site, cfg, backup)
    require((backup / "content/site.json").is_file(), "缺少 content/site.json")
    shutil.copytree(backup / "media", work / "media")
    (work / "content").mkdir()
    shutil.copyfile(backup / "content/site.json", work / "content/site.json")
    if (backup / ".push-sources.json").exists():
        shutil.copyfile(backup / ".push-sources.json", work / ".push-sources.json")
    for name in ("src", ".ssh", "repo.git"):
        (work / name).mkdir()
    dest = database / "blog.sqlite"
    name, port = settings(backup, out / "settings", Path("/srv/blog"), "/database/blog.sqlite")
    socket = "/var/run/postgresql" if os.geteuid() == 0 else os.environ.get("PGHOST", "/var/run/postgresql")
    require(socket in ("/var/run/postgresql", "127.0.0.1"), "只允许本机连接")

    def pg(tool):
        prefix = ["runuser", "-u", "postgres", "--"] if os.geteuid() == 0 else []
        return prefix + [tool] + ([] if tool == "pg_restore" else
                                  ["-h", socket, "-p", port, "-d", name])

    with snapshot(pg, backup / "blog.dump") as query:
        expected = convert(query, dest)
    print("已校验", {k: v[0] for k, v in expected.items()}, flush=True)
    runtime = {}
    if args.binary:
        require(args.assets and args.assets.is_dir(), "本地模式需要 --assets")
        local = out / "local"
        settings(backup, local, work, dest, args.assets.resolve())
        for mode, action in [("comments", "check"), ("admin", "trial-build")]:
            subprocess.run([args.binary, mode, action, "--config", local / (mode + ".properties")], check=True)
    else:
        require(os.geteuid() == 0 and args.db_gid and args.db_gid > 0, "镜像模式请用 root 并指定专用共享组 --db-gid")
        import pwd
        users = {"admin": pwd.getpwnam("blog"), "comments": pwd.getpwnam("blog-comments")}
        admin = users["admin"]
        require(args.db_gid not in [user.pw_gid for user in users.values()], "请使用独立共享组")
        for path in [work, *work.rglob("*")]:
            os.chown(path, admin.pw_uid, admin.pw_gid)
        runtime = {"NATIVE_IMAGE": args.image, "NATIVE_DB_GID": str(args.db_gid)}
        for mode, user in users.items():
            runtime[mode.upper()+"_UID"] = str(user.pw_uid)
            runtime[mode.upper()+"_GID"] = str(user.pw_gid)
        work.chmod(0o755)
        for path, mode in [(database, 0o2770), (dest, 0o660)]:
            os.chown(path, admin.pw_uid, args.db_gid)
            path.chmod(mode)
        for mode, action in [("comments", "check"), ("admin", "trial-build")]:
            user = users[mode]
            config = out / "settings" / (mode + ".properties")
            os.chown(config, 0, user.pw_gid)
            config.chmod(0o640)
            subprocess.run(["docker", "run", "--rm", "--network", "none", "--read-only",
                            "--cap-drop=ALL", "--memory=1g", "--tmpfs", "/tmp",
                            "--user", f"{user.pw_uid}:{user.pw_gid}", "--group-add", str(args.db_gid),
                            "-v", f"{work}:/srv/blog", "-v", f"{database}:/database",
                            "-v", f"{config}:/config:ro", args.image, mode, action, "--config", "/config"], check=True)
    require((work / "live/index.html").is_file(), "试构建未生成首页")
    with closing(sqlite3.connect(dest.as_uri() + "?mode=ro", uri=True)) as db:
        verify(db, expected)
        for slug, in db.execute("SELECT r.slug FROM post p JOIN post_revision r ON p.published_revision=r.id "
                                "WHERE p.deleted_at IS NULL"):
            require((work / "live/blog" / slug / "index.html").is_file(), f"缺少已发布文章 {slug}")
    require(files(work / "media") == files(backup / "media") == files(site / "media"), "媒体发生变化")
    if runtime:
        # A read-only WAL connection can still create sidecars as the verifier.
        for suffix in ("-shm", "-wal"):
            path = database / ("blog.sqlite" + suffix)
            if path.exists():
                require(not path.is_symlink() and path.is_file(), "异常 SQLite 文件")
                os.chown(path, admin.pw_uid, args.db_gid)
                path.chmod(0o660)
        # Nginx traverses only the public tree. Originals may be hard-linked.
        for path in (work / "builds").rglob("*"):
            require(not path.is_symlink(), "构建包含软链接")
            path.chmod(0o755 if path.is_dir() else 0o644)
        out.chmod(0o711)
    record = {"runtime": runtime, "tables": expected, "backup": files(backup), "media": files(work / "media"),
              "sources": digest(work / ".push-sources.json") if (work / ".push-sources.json").exists() else None}
    (out / "verified.json").write_text(json.dumps(record, indent=2))
    print("试构建和校验通过，原服务未更改", out)


def rollback_check(out):
    record = json.loads((out / "verified.json").read_text())
    require(files(out / "backup") == record["backup"], "备份内容已变化")
    with closing(sqlite3.connect((out / "database/blog.sqlite").as_uri() + "?mode=ro", uri=True)) as db:
        verify(db, record["tables"])
    require(files(out / "site/media") == record["media"], "媒体已变化，请保留新增文件")
    sources = out / "site/.push-sources.json"
    require((digest(sources) if sources.exists() else None) == record["sources"], "投稿来源已变化")
    queue = out / "site/.native-queue.json"
    if queue.exists():
        require(all(j["state"] in ("done", "failed") for j in json.loads(queue.read_text())), "还有未结束任务")
    print("SQLite 数据与迁移基线一致。请另行核对旧库和服务状态。")



def containers(out, action, image):
    record = json.loads((out / "verified.json").read_text())
    runtime = record.get("runtime")
    require(runtime, "仅镜像模式生成的目录可启动容器")
    env = dict(os.environ, NATIVE_SITE=str(out / "site"), NATIVE_DB_DIR=str(out / "database"),
               NATIVE_SETTINGS=str(out / "settings"), **runtime)
    project = "blog-sqlite-" + hashlib.sha256(str(out).encode()).hexdigest()[:12]
    cmd = ["docker", "compose", "--env-file", "/dev/null", "-p", project,
           "-f", ROOT / "compose.native.yaml", "-f", ROOT / "compose.native-sqlite.yaml"]
    production = out / ".production"
    timer = subprocess.check_output(["systemd-escape", "--path", "--template=blog-sqlite-backup@.timer",
                                     str(out)], text=True).strip()
    if action == "production" or production.exists():
        env["NATIVE_BACKUPS"] = str(out / "backups")
        cmd.extend(["-f", ROOT / "compose.native-production.yaml"])
    if action in ("update", "revert", "recover"):
        return native_update.update(out, cmd, env, timer, action, image)
    state = native_update.read_state(out)
    require(not state.get("pending"), "有未完成的更新，请先执行 recover")
    if state.get("current"):
        env["NATIVE_IMAGE"] = state["current"]["ref"]
    if action in ("up", "production"):
        require((out / "database/blog.sqlite").is_file(), "缺少数据库")
        if action == "production" or production.exists():
            directory = out / "backups"
            if not directory.exists():
                directory.mkdir(mode=0o700)
                os.chown(directory, int(runtime["ADMIN_UID"]), int(runtime["ADMIN_GID"]))
            require(not directory.is_symlink() and directory.is_dir() and
                    directory.stat().st_uid == int(runtime["ADMIN_UID"]), "备份目录权限异常")
            subprocess.run(cmd + ["config", "--quiet"], env=env, check=True)
            subprocess.run(["systemctl", "start", timer.removesuffix(".timer") + ".service"], check=True)
            production.touch()
            subprocess.run(["systemctl", "enable", "--now", timer], check=True)
        subprocess.run(cmd + ["up", "-d", "--wait"], env=env, check=True)
    else:
        if action == "rollback":
            rollback_check(out)
        subprocess.run(cmd + ["down"], env=env, check=True)
        if action == "rollback":
            rollback_check(out)
            if production.exists():
                subprocess.run(["systemctl", "disable", "--now", timer], check=True)
            print("SQLite 容器已停。确认旧站配置和写入状态后再恢复原服务。")


def main():
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    container_actions = ("up", "production", "down", "rollback", "update", "revert", "recover")
    parser.add_argument("action", choices=["prepare", "rollback-check", *container_actions])
    parser.add_argument("directory", type=Path)
    parser.add_argument("--site", type=Path, default=Path("/srv/blog"))
    parser.add_argument("--settings", type=Path, default=Path("/etc/blog"))
    parser.add_argument("--db-gid", type=int)
    run = parser.add_mutually_exclusive_group()
    run.add_argument("--image")
    run.add_argument("--binary", type=Path)
    parser.add_argument("--assets", type=Path)
    args = parser.parse_args()
    require(not args.directory.is_symlink(), "输出不能是软链接")
    out = args.directory.resolve()
    if args.action in container_actions:
        require(os.geteuid() == 0 and out.stat().st_uid == 0 and out.stat().st_mode & 0o022 == 0,
                "请使用 root 管理受保护的迁移目录")
        with (out / ".deploy-operation.lock").open("a") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            containers(out, args.action, args.image)
    elif args.action == "rollback-check":
        rollback_check(out)
    else:
        require(not args.image or re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9./_:@-]*", args.image), "无效镜像名")
        require(args.image or args.binary, "指定 --image 或 --binary")
        require(not out.exists(), "指定全新目录，禁止覆盖现有库")
        prepare(args, out)


if __name__ == "__main__":
    try:
        main()
    except (OSError, RuntimeError, ValueError, sqlite3.Error, subprocess.SubprocessError) as exc:
        raise SystemExit(f"未通过，请保留原服务和数据并核对差异。{exc}")
