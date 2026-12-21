"""Image-only upgrades for the two native SQLite services, never restore data in place."""
import http.client
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import time

from host import properties, require

REPO = "ghcr.io/cloong-cn/site"
SHA = r"sha256:[0-9a-f]{64}"
TARGET = re.compile(re.escape(REPO) + rf"(?::main|:native-[0-9a-f]{{40}}|@{SHA})")


def run(cmd, *, env=None, timeout=120):
    return subprocess.run(cmd, check=True, text=True, stdout=subprocess.PIPE,
                          env=env, timeout=timeout).stdout.strip()


def write_state(root, data):
    with tempfile.NamedTemporaryFile("w", dir=root, delete=False) as f:
        json.dump(data, f)
        f.flush()
        os.fsync(f.fileno())
    os.replace(f.name, root / "images.json")
    fd = os.open(root, os.O_DIRECTORY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def read_state(root):
    path = root / "images.json"
    if not path.exists():
        return {}
    require(not path.is_symlink() and path.stat().st_uid == root.stat().st_uid, "更新记录不可信")
    return json.loads(path.read_text())


def inspect_image(ref):
    data = json.loads(run(["docker", "image", "inspect", ref]))[0]
    require(data["Config"]["Entrypoint"] == ["/usr/local/bin/site-native"] and
            re.fullmatch(SHA, data["Id"]), "需要全 Rust 镜像")
    return data


def candidate(ref):
    require(TARGET.fullmatch(ref), "仅允许本项目 main、native-完整提交号或固定摘要")
    run(["docker", "pull", ref], timeout=900)
    image = inspect_image(ref)
    digest = ref if "@" in ref else next(
        (s for s in image["RepoDigests"] if s.startswith(REPO + "@")), None)
    require(digest and TARGET.fullmatch(digest) and inspect_image(digest)["Id"] == image["Id"],
            "无法锁定目标镜像")
    return {"ref": digest, "id": image["Id"]}


def probe(port, path, status):
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
    try:
        conn.request("GET", path)
        res = conn.getresponse()
        require(res.status == status, f"端口 {port} 返回 HTTP {res.status}")
        if status == 200:
            require(json.loads(res.read(4096)).get("ok") is True, "评论数据库异常")
    finally:
        conn.close()


class Release:
    def __init__(self, root, cmd, env, timer):
        self.root, self.cmd, self.env = root, cmd, env
        self.unit = timer.removesuffix(".timer") + ".service"
        self.admin = properties(root / "settings/admin.properties")["admin.path"]

    def running(self):
        ids = []
        for service in ("admin", "comments"):
            container = run(self.cmd + ["ps", "-q", service], env=self.env)
            require(re.fullmatch("[a-f0-9]{12,64}", container), f"{service} 未正常运行")
            data = json.loads(run(["docker", "inspect", container]))[0]
            require(data["State"]["Running"] and data["State"]["Health"]["Status"] == "healthy",
                    f"{service} 未通过容器健康检查")
            ids.append(data["Image"])
        require(ids[0] == ids[1], "两个服务的镜像不一致")
        return ids[0]

    def health(self, expected):
        require(self.running() == expected, "运行镜像与预期不一致")
        probe(18787, "/api/comments/health", 200)
        probe(18788, self.admin + "/api/me", 401)
        require((self.root / "site/live/index.html").is_file(), "缺少线上首页")

    def pin(self):
        old = self.running()
        self.health(old)
        inspect_image(old)
        ref = "blog-rollback:" + old.split(":")[1]
        run(["docker", "tag", old, ref])
        return {"ref": ref, "id": old}

    def idle(self):
        queue = self.root / "site/.native-queue.json"
        if queue.exists():
            require(all(j["state"] in ("done", "failed") for j in json.loads(queue.read_text())),
                    "发布队列还有任务，请稍后更新")

    def preflight(self, image):
        root, env = self.root, self.env
        self.idle()
        before = set((root / "backups/db").glob("blog-????????-??????.sqlite"))
        # The installed unit performs restore verification and optional encrypted upload.
        run(["systemctl", "start", self.unit], timeout=1900)
        snapshots = sorted(set((root / "backups/db").glob("blog-????????-??????.sqlite")) - before)
        require(snapshots and snapshots[-1].is_file() and not snapshots[-1].is_symlink(), "没有生成新的备份快照")
        name = snapshots[-1].name
        require((root / "backups/manifests" / (name + ".json")).is_file(), "快照未验证")
        uid, gid = int(env["ADMIN_UID"]), int(env["ADMIN_GID"])
        # Isolated copy, no live queue, network or writes to the real site.
        with tempfile.TemporaryDirectory(dir=root) as tmp:
            work = Path(tmp)
            (work / "content").mkdir()
            (work / "media").mkdir()
            shutil.copyfile(snapshots[-1], work / "blog.sqlite")
            src = root / "site/content/site.json"
            require(src.resolve() == src, "站点配置路径异常")
            shutil.copyfile(src, work / "content/site.json")
            for p in [*work.rglob("*"), work]:
                os.chown(p, uid, gid)
            run(["docker", "run", "--rm", "--network", "none", "--read-only",
                 "--cap-drop=ALL", "--memory=1g", "--tmpfs", "/tmp",
                 "--user", f"{uid}:{gid}", "-v", f"{work}:/srv/blog", "-v", f"{work}:/database",
                 "-v", f"{root}/site/media:/srv/blog/media:ro",
                 "-v", f"{root}/settings/admin.properties:/config:ro",
                 image["ref"], "admin", "trial-build", "--config", "/config"], timeout=900)
            require((work / "live/index.html").is_file(), "试构建缺少首页")
        print("已验证快照并完成隔离试构建", name, flush=True)

    def switch(self, image):
        require(inspect_image(image["ref"])["Id"] == image["id"], "本机镜像已改变")
        run(self.cmd + ["up", "-d", "--no-build", "--pull", "never", "--force-recreate",
                        "--wait", "--wait-timeout", "120"],
            env=dict(self.env, NATIVE_IMAGE=image["ref"]), timeout=300)
        for _ in range(3):
            self.health(image["id"])
            time.sleep(2)


def transition(release, state, target):
    old = release.pin()
    if old["id"] == target["id"]:
        print("两个服务已经运行目标镜像")
        return
    require(inspect_image(target["ref"])["Id"] == target["id"], "候选镜像不存在或已改变")
    release.preflight(target)
    require(release.running() == old["id"], "试构建期间服务发生变化")
    release.idle()
    previous = {"current": old, "previous": state.get("previous")}
    write_state(release.root, dict(previous, pending=target))
    try:
        release.switch(target)
        write_state(release.root, {"current": target, "previous": old})
    except BaseException as exc:
        print("更新未通过，正在恢复原镜像", old["id"], flush=True)
        try:
            release.switch(old)
            write_state(release.root, previous)
        except BaseException as rollback:
            raise RuntimeError("自动回滚失败，已保留更新记录，请检查 Docker 并执行 recover") from rollback
        raise RuntimeError("更新失败，原镜像已恢复并通过健康检查") from exc
    print("已更新并通过健康检查", target["ref"])


def update(root, cmd, env, timer, action, ref):
    require((root / ".production").is_file(), "仅支持已启用生产模式的 Rust + SQLite 部署")
    state = read_state(root)
    release = Release(root, cmd, env, timer)
    if action == "recover":
        require(state.get("pending"), "没有中断的更新")
        release.switch(state["current"])
        state.pop("pending")
        write_state(root, state)
        print("已恢复中断前的镜像")
        return
    require(not state.get("pending"), "上次更新中断，请先执行 recover")
    if action == "revert":
        target = state.get("previous")
        require(target, "没有可回退的上一镜像")
    else:
        target = candidate(ref or REPO + ":main")
    transition(release, state, target)
