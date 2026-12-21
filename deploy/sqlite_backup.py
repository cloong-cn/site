#!/usr/bin/env python3
"""Online SQLite backups for one native release. Run as the blog service user."""
import argparse
import configparser
import subprocess
from contextlib import closing
from datetime import datetime, timezone
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import sqlite3
import tempfile

TABLES = ("post", "post_revision", "album", "site_revision", "comment", "trap_hit", "weekly_receipt")
NAME = re.compile(r"blog-[0-9]{8}-[0-9]{6}\.sqlite")


def check(condition, message):
    if not condition:
        raise ValueError(message)


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def inspect(db):
    check(db.execute("PRAGMA application_id").fetchone() == (0x424C4F47,) and
          db.execute("PRAGMA user_version").fetchone() == (1,), "不是支持的博客数据库")
    check(db.execute("PRAGMA integrity_check").fetchall() == [("ok",)], "数据库完整性检查失败")
    check(not db.execute("PRAGMA foreign_key_check").fetchone(), "外键检查失败")
    check(not db.execute("SELECT 1 FROM post p JOIN post_revision r ON p.published_revision=r.id "
                         "WHERE r.post_id<>p.id").fetchone(), "发布版本归属错误")
    return {name: db.execute(f'SELECT count(*) FROM "{name}"').fetchone()[0] for name in TABLES}


def copy_verified(src, dest):
    check(src.is_file() and not src.is_symlink(), "数据库不存在或为软链接")
    with closing(sqlite3.connect(src.resolve().as_uri() + "?mode=ro", uri=True)) as db:
        with closing(sqlite3.connect(dest)) as copy:
            db.backup(copy, pages=256)
            copy.execute("PRAGMA journal_mode=DELETE")
            return inspect(copy)


def safe_path(directory, name):
    path = directory / name
    check(not Path(name).is_absolute() and ".." not in Path(name).parts and
          path.resolve() == path.absolute(), f"不安全的备份路径 {name}")
    return path


def save_file(src, target):
    target.parent.mkdir(parents=True, exist_ok=True)
    expected = digest(src)
    if not target.exists():
        with tempfile.TemporaryDirectory(dir=target.parent) as tmp:
            staged = Path(tmp) / "file"
            shutil.copyfile(src, staged)
            check(digest(staged) == expected, "复制期间文件发生变化")
            os.link(staged, target)
    check(digest(target) == expected, f"备份文件已损坏或同名内容不同 {target}")
    return expected


def check_media(db_path, files):
    pattern = re.compile(r"/(media/\d{4}/[a-f0-9]{16}\.(?:jpg|png|gif|svg|webp|avif))")
    with closing(sqlite3.connect(db_path)) as db:
        rows = db.execute("""SELECT r.cover || char(10) || r.body FROM post p
                             JOIN post_revision r ON p.published_revision=r.id WHERE p.deleted_at IS NULL
                             UNION ALL SELECT data FROM album WHERE NOT draft
                             UNION ALL SELECT data FROM site_revision WHERE id=(SELECT max(id) FROM site_revision)""")
        for row, in rows:
            for key in pattern.findall(row):
                check(key in files, f"缺少已发布媒体 {key}")


def verify(root, snapshot, manifest, restore=None):
    check(digest(snapshot) == manifest["sha256"], "数据库摘要不匹配")
    with tempfile.TemporaryDirectory(dir=restore.parent if restore else None) as tmp:
        staged = Path(tmp)
        db = staged / "database/blog.sqlite"
        db.parent.mkdir()
        check(copy_verified(snapshot, db) == manifest["counts"], "恢复后记录数不一致")
        check_media(db, manifest["files"])
        (staged / "site/media").mkdir(parents=True)
        for name, expected in manifest["files"].items():
            check(name.startswith("media/") or name in ("content/site.json", ".push-sources.json"),
                  "文件清单含未知路径")
            src = safe_path(root, name if name.startswith("media/") else "objects/" + expected)
            if restore:
                target = safe_path(staged / "site", name)
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(src, target)
                src = target
            check(digest(src) == expected, f"文件校验失败 {name}")
        if restore:
            check(not restore.exists() and not restore.is_symlink(), "恢复必须使用新目录")
            staged.rename(restore)
    print("恢复验证通过", manifest["counts"])


def prune(root):
    names = sorted(p.name for p in (root / "db").iterdir() if NAME.fullmatch(p.name))
    monthly = {}
    for name in names:
        monthly.setdefault(name[5:11], name)
    keep = set(names[-14:] + list(monthly.values())[-12:])
    for name in set(names) - keep:
        (root / "db" / name).unlink()
        (root / "manifests" / (name + ".json")).unlink(missing_ok=True)


# One dedicated rclone crypt remote per site. The underlying S3 credentials
# and the crypt key are provided only to this host-side process.
REMOTE = "blog-crypt:"


def rclone(*args, output=False):
    config = Path(os.environ["BLOG_R2_CONFIG"])
    check(config.is_file() and not config.stat().st_mode & 0o077, "rclone 配置必须仅属主可读")
    cfg = configparser.ConfigParser(interpolation=None)
    cfg.read(config)
    check(cfg.get("blog-crypt", "type", fallback="") == "crypt" and
          cfg.get("blog-crypt", "filename_encryption", fallback="standard") == "standard" and
          cfg.get("blog-crypt", "password", fallback=""), "必须配置 blog-crypt 加密存储")
    # Do not let ambient RCLONE_* variables override the selected destination.
    env = {k: v for k, v in os.environ.items() if not k.startswith("RCLONE_")}
    result = subprocess.run(["rclone", "--config", str(config), "--retries", "3",
                             "--transfers", "2", "--checkers", "3", *args],
                            env=env, check=True, stdout=subprocess.PIPE if output else None)
    return result.stdout


def payload(name, manifest):
    check(NAME.fullmatch(name), "无效的快照名")
    paths = {"db/" + name}
    for key, value in manifest["files"].items():
        check(re.fullmatch("[0-9a-f]{64}", value), "无效摘要")
        if key.startswith("media/"):
            check(re.fullmatch(r"media/[0-9]{4}/[a-zA-Z0-9_-]+\.[a-zA-Z0-9]+", key), "无效媒体文件名")
            paths.add(key)
        else:
            check(key in ("content/site.json", ".push-sources.json"), "未知的配置文件")
            paths.add("objects/" + value)
    return "\n".join(sorted(paths)) + "\n"


def upload(root, name, manifest, tmp):
    listing = tmp / "files"
    listing.write_text(payload(name, manifest))
    selection = ["--files-from-raw", listing, "--no-traverse"]
    # Never sync or delete remote files. Commit the manifest last so that a
    # partially transferred backup isn't listed as a recovery point.
    rclone("copy", root, REMOTE, "--immutable", "--size-only", *selection)
    rclone("check", root, REMOTE, "--download", "--one-way", "--files-from-raw", listing)
    key = "manifests/" + name + ".json"
    rclone("copyto", root / key, REMOTE + key, "--immutable", "--size-only")
    check(rclone("cat", REMOTE + key, output=True) == (root / key).read_bytes(), "异机清单不一致")
    marker = tmp / "verified"
    marker.write_text(name + "\n")
    marker.replace(root / "offsite.ok")
    print("异机备份已回读校验", name)


def remote_restore(name, destination):
    check(NAME.fullmatch(name), "无效的快照名")
    check(not destination.exists() and not destination.is_symlink(), "恢复必须使用新目录")
    with tempfile.TemporaryDirectory(dir=destination.parent) as tmp:
        root = Path(tmp)
        manifest = json.loads(rclone("cat", REMOTE + "manifests/" + name + ".json", output=True))
        listing = root / "files"
        listing.write_text(payload(name, manifest))
        rclone("copy", REMOTE, root, "--files-from-raw", listing, "--no-traverse")
        verify(root, root / "db" / name, manifest, destination)


def backup(release):
    root = release / "backups"
    root.mkdir(exist_ok=True)
    with (root / ".lock").open("a") as lock, tempfile.TemporaryDirectory(dir=root) as tmp:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        for sub in ("db", "manifests"):
            (root / sub).mkdir(exist_ok=True)
        name = datetime.now(timezone.utc).strftime("blog-%Y%m%d-%H%M%S.sqlite")
        staged = Path(tmp) / name
        counts = copy_verified(release / "database/blog.sqlite", staged)
        site = release / "site"
        media = site / "media"
        check(media.is_dir() and not media.is_symlink(), "缺少媒体目录")
        files = {}
        for path in media.rglob("*"):
            check(not path.is_symlink(), "媒体目录不能有软链接")
            if path.is_file():
                key = path.relative_to(site).as_posix()
                files[key] = save_file(path, safe_path(root, key))
        # Mutable side files use content-addressed storage, never the public download directory.
        for key in ("content/site.json", ".push-sources.json"):
            src = safe_path(site, key)
            if key == ".push-sources.json" and not src.exists():
                continue
            json.loads(src.read_text())
            value = digest(src)
            check(save_file(src, root / "objects" / value) == value, "复制期间站点配置改变")
            files[key] = value
        manifest = {"counts": counts, "sha256": digest(staged), "files": files}
        record = Path(tmp) / "manifest"
        record.write_text(json.dumps(manifest, ensure_ascii=False))
        verify(root, staged, json.loads(record.read_text()))
        # Sync the verified snapshot before exposing it or removing older snapshots.
        for path in (staged, record):
            with path.open("rb") as f:
                os.fsync(f.fileno())
        os.link(record, root / "manifests" / (name + ".json"))
        os.link(staged, root / "db" / name)
        print("已备份", name)
        if "BLOG_R2_CONFIG" in os.environ:
            upload(root, name, manifest, Path(tmp))
        prune(root)


def main():
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest="action", required=True)
    actions.add_parser("backup").add_argument("release", type=Path)
    for cmd in ("verify", "restore"):
        action = actions.add_parser(cmd)
        action.add_argument("snapshot", type=Path)
        if cmd == "restore":
            action.add_argument("destination", type=Path)
    actions.add_parser("r2-list")
    remote = actions.add_parser("r2-restore")
    remote.add_argument("name")
    remote.add_argument("destination", type=Path)
    args = parser.parse_args()
    if args.action.startswith("r2-"):
        check(os.environ.get("BLOG_R2_CONFIG"), "请设置 BLOG_R2_CONFIG")
    if args.action == "r2-list":
        names = rclone("lsf", REMOTE + "manifests", "--files-only", output=True).decode()
        for item in sorted(names.splitlines()):
            if item.endswith(".json") and NAME.fullmatch(item[:-5]):
                print(item[:-5])
    elif args.action == "r2-restore":
        remote_restore(args.name, args.destination.absolute())
    elif args.action == "backup":
        backup(args.release.resolve())
    else:
        snapshot = args.snapshot.absolute()
        check(NAME.fullmatch(snapshot.name) and snapshot.parent.name == "db", "请选择 db 下的快照")
        root = snapshot.parent.parent
        record = root / "manifests" / (snapshot.name + ".json")
        verify(root, snapshot, json.loads(record.read_text()), getattr(args, "destination", None))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, sqlite3.Error, KeyError, subprocess.CalledProcessError, configparser.Error) as exc:
        raise SystemExit(f"备份或恢复检查失败。{exc}")
