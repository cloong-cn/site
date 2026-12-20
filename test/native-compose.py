"""Boot both containers against a disposable local PostgreSQL 15 fixture only."""
import base64
import hashlib
import hmac
import json
import os
from pathlib import Path
import secrets
import subprocess
import tempfile
import time
from urllib.request import Request, urlopen

image = os.getenv("NATIVE_IMAGE", "site-native:local")
secret = secrets.token_bytes(20)
password = secrets.token_hex(16)
origin = "https://example.org"
route = "/test-native-compose-123"
cookie = ""


def call(endpoint, args=None):
    global cookie
    headers = {"Cookie": cookie, "Content-Type": "application/json", "Origin": origin}
    data = None if args is None else json.dumps(args).encode()
    url = "http://127.0.0.1:18788" + route + "/api/" + endpoint
    with urlopen(Request(url, data, headers), timeout=30) as r:
        if r.headers.get("Set-Cookie"):
            cookie = r.headers["Set-Cookie"].split(";")[0]
        return json.load(r)


def run(root):
    site = root / "site"
    settings = root / "settings"
    site.mkdir()
    settings.mkdir()
    for folder in ("src", ".ssh", "repo.git", "media"):
        (site / folder).mkdir()
    salt = secrets.token_bytes(16)
    digest = hashlib.pbkdf2_hmac("sha256", password.encode(), salt, 310000)
    encoded = "$".join(base64.b64encode(x).decode().rstrip("=") for x in (salt, digest))
    for mode, port, user in [("admin", 18788, "blog_admin"), ("comments", 18787, "blog_web")]:
        config = settings / (mode + ".properties")
        config.write_text(f"""db.port={int(os.environ['PG_TEST_PORT'])}
db.user={user}
db.password={os.environ['NATIVE_FIXTURE_PASSWORD']}
listen.port={port}
site.origin={origin}
""")
        with config.open("a") as f:
            if mode == "admin":
                f.write(f"""admin.passwordHash=pbkdf2-sha256$310000{chr(36)}{encoded}
admin.totpSecret={base64.b32encode(secret).decode()}
admin.path={route}
""")
            else:
                f.write(f"security.ipSalt={secrets.token_hex(24)}\n")

    env = dict(os.environ, NATIVE_SITE=str(site), NATIVE_SETTINGS=str(settings),
               ADMIN_UID="999", ADMIN_GID="999", COMMENTS_UID="997", COMMENTS_GID="997",
               NATIVE_IMAGE=image)
    cmd = ["docker", "compose", "-p", "site-native-test-" + secrets.token_hex(4),
           "-f", "compose.native.yaml"]
    helper = ["docker", "run", "--rm", "--network", "none", "--user", "0:0",
              "-v", f"{root}:/fixture", "--entrypoint", "sh", image, "-ec"]
    subprocess.run(helper + ["""cd /fixture
chown -R 999:999 site
chmod 755 site
chgrp 999 settings/admin.properties
chgrp 997 settings/comments.properties
chmod 640 settings/*.properties"""], check=True)
    try:
        subprocess.run(cmd + ["up", "-d", "--wait", "--wait-timeout", "100"], env=env, check=True)
        with urlopen("http://127.0.0.1:18787/api/comments/health", timeout=10) as res:
            assert json.load(res)["ok"]
        mac = hmac.digest(secret, int(time.time() // 30).to_bytes(8, "big"), "sha1")
        i = mac[-1] & 15
        code = "%06d" % ((int.from_bytes(mac[i:i+4], "big") & 0x7fffffff) % 1000000)
        call("login", dict(password=password, code=code))
        assert call("me")["ready"]
        task = call("publish-all", {})
        for _ in range(300):
            result = call("jobs/" + task["job"])
            assert result["state"] != "failed", result
            if result["state"] == "done":
                break
            time.sleep(.1)
        assert result["state"] == "done"
        assert (site / "live").resolve().parent == site / "builds"
        assert (site / "live/index.html").is_file()
        print("Native container publication passed")
    except Exception:
        subprocess.run(cmd + ["logs", "--tail", "30"], env=env)
        raise
    finally:
        subprocess.run(cmd + ["down"], env=env, check=True)
        subprocess.run(helper + ['cd /fixture; chown -R "$(stat -c %u:%g .)" site settings'], check=True)


with tempfile.TemporaryDirectory() as tmp:
    run(Path(tmp))
