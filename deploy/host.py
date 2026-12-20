#!/usr/bin/env python3
"""Switch the existing Linux blog services between systemd and Docker."""
import argparse
import fcntl
import hashlib
import json
import os
from pathlib import Path
import pwd
import re
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
import time

SITE = Path('/srv/blog')
SETTINGS = Path('/etc/blog')
NGINX = Path('/etc/nginx')
STATE = Path('/var/lib/blog-host')
CACHE = Path('/var/cache/blog-host')
COMPOSE = Path(__file__).resolve().parents[1] / 'compose.nginx.yaml'
UNITS = ('blog-admin', 'blog-comments')
SERVICES = ('admin', 'comments')
# Published by main ca88b74. Pin the multi-platform manifest for both check and migrate.
DEFAULT_IMAGE = 'ghcr.io/cloong-cn/site@sha256:7619bf77e863567c6ed9e5571ee799e11b6f969a049a6fa553dec5433e7a019c'
TABLES = ('post', 'post_revision', 'site_revision', 'album', 'comment', 'weekly_receipt', 'trap_hit')


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


def run(*args, output=None, **kw):
    result = subprocess.run(args, check=True, stdout=output, **kw)
    if output == subprocess.PIPE:
        return result.stdout.decode().strip()


def read(*args):
    return run(*args, output=subprocess.PIPE)


def system(*args):
    run('systemctl', *args, *UNITS)


def properties(path):
    # Accept only unambiguous, single-line values for the routing and DB keys.
    require(not path.is_symlink(), f'配置文件必须在备份目录内，不能是软链接 {path}')
    fields = {}
    for line in path.read_text().splitlines():
        line = line.strip()
        if not line or line.startswith(('#', '!')):
            continue
        key, sep, value = line.partition('=')
        key = key.strip()
        require(sep and re.fullmatch(r'[\w.]+', key) and key not in fields
                and not value.endswith('\\'), f'{path} 需要单行且不重复的 key=value 配置')
        fields[key] = value.strip()
    return fields


def database():
    db = None
    for service, port in [('admin', '8788'), ('comments', '8787')]:
        p = properties(SETTINGS / (service + '.properties'))
        for key, expected in [('listen.host', '127.0.0.1'), ('listen.port', port),
                              ('db.engine', 'postgres'), ('db.host', '127.0.0.1'),
                              ('blog.base', '/srv/blog'), ('site.root', '/srv/blog/live')]:
            require(p.get(key, expected) == expected, f'{service} 配置不兼容，请核对 {key}')
        current = (p.get('db.port', '5432'), p.get('db.name', 'blog'))
        require(re.fullmatch('[0-9]{1,5}', current[0]) and re.fullmatch('[a-zA-Z0-9_]+', current[1])
                and db in (None, current), '两个服务必须使用同一个本机 PostgreSQL 库')
        db = current
    return ['-h', '/var/run/postgresql', '-p', db[0], '-d', db[1]]


def pg(tool, *args, **kw):
    return run('runuser', '-u', 'postgres', '--', tool, *database(), *args, cwd='/', **kw)


def counts():
    sql = 'SELECT ' + ','.join('(SELECT count(*) FROM blog.' + t + ')' for t in TABLES)
    row = pg('psql', '-XAt', '-v', 'ON_ERROR_STOP=1', '-c', sql, output=subprocess.PIPE)
    values = row.split('|')
    require(len(values) == len(TABLES), '无法核对数据库计数')
    return dict(zip(TABLES, map(int, values)))


def digest(path):
    h = hashlib.sha256()
    with path.open('rb') as f:
        for block in iter(lambda: f.read(1024 * 1024), b''):
            h.update(block)
    return h.hexdigest()


def data_paths():
    paths = [SITE / 'content', SITE / 'media', SETTINGS, NGINX]
    extra = SITE / '.push-sources.json'
    if extra.exists() or extra.is_symlink():
        paths.append(extra)
    for path in paths:
        require(path.exists() and path.resolve() == path, f'缺少目录或使用了外部链接 {path}')
    return paths


def space(dest):
    for path in data_paths():
        require(not dest.resolve().is_relative_to(path), '备份目录不能在待归档的目录内')
    size = int(pg('psql', '-XAt', '-c', 'SELECT pg_database_size(current_database())',
                  output=subprocess.PIPE))
    size += sum(int(line.split()[0]) for line in
                read('du', '-sb', *data_paths()).splitlines())
    free = shutil.disk_usage(dest).free
    require(free > size + 256 * 1024**2, f'备份空间不足，估计需 {size // 1024**2 + 256} MiB')
    return counts()


def backup(dest):
    before = space(dest)
    folder = Path(tempfile.mkdtemp(prefix=time.strftime('%Y%m%d-%H%M%S-'), dir=dest))
    dump = folder / 'blog.dump'
    with dump.open('xb') as f:
        pg('pg_dump', '-Fc', output=f)
    run('pg_restore', '--exit-on-error', '--file=/dev/null', dump)
    archive = folder / 'files.tar'
    run('tar', '-cf', archive, '-C', '/', *(p.relative_to('/') for p in data_paths()))
    run('tar', '-df', archive, '-C', '/')
    require(before == counts(), '备份期间数据库计数发生变化，请检查其他写入来源')
    info = folder / 'counts.json'
    info.write_text(json.dumps(before) + '\n')
    (folder / 'SHA256SUMS').write_text(''.join(
        f'{digest(p)}  {p.name}\n' for p in (dump, archive, info)))
    run('sha256sum', '--check', 'SHA256SUMS', cwd=folder)
    print('备份已校验', folder, before, flush=True)
    return before


def compose(env, *args, **kw):
    return run('docker', 'compose', '--env-file', '/dev/null', '-p', 'blog-host',
               '-f', COMPOSE, *args, env=env, **kw)


def prepare(image):
    env = dict(os.environ, BLOG_IMAGE=image, HOST_SITE=str(SITE), HOST_SETTINGS=str(SETTINGS),
               HOST_CACHE=str(CACHE), HOST_LINKS=str(STATE / 'links'))
    for service, user in zip(SERVICES, ('blog', 'blog-comments')):
        account = pwd.getpwnam(user)
        require(account.pw_uid and account.pw_gid, '服务账号不能使用 root')
        env[service.upper() + '_UID'] = str(account.pw_uid)
        env[service.upper() + '_GID'] = str(account.pw_gid)
    return env


def check_accounts(env):
    require(env['ADMIN_UID'] != env['COMMENTS_UID'] and env['ADMIN_GID'] != env['COMMENTS_GID'],
            '后台和评论需要独立的服务账号和用户组')
    for service in SERVICES:
        config = (SETTINGS / (service + '.properties')).stat()
        require(config.st_gid == int(env[service.upper() + '_GID']) and config.st_uid == 0
                and stat.S_IMODE(config.st_mode) == 0o640,
                f'{service}.properties 需要 root 属主、对应服务组和 0640 权限')


def check_resources():
    limits = read('docker', 'info', '--format', '{{.MemoryLimit}} {{.PidsLimit}} {{.SwapLimit}}')
    require(limits == 'true true true', 'Docker 无法执行内存、任务数或交换空间限制，请先检查 cgroup 配置')


def java_check(env, service, *, running=False):
    action = ('exec', '-T') if running else ('run', '--rm', '--no-deps', '--pull', 'never', '-T')
    try:
        log = compose(env, *action, service, 'java', '-jar', '/opt/blog.jar', service,
                      'check', '--config', '/settings/service.properties',
                      output=subprocess.PIPE, stderr=subprocess.STDOUT)
    except subprocess.CalledProcessError as error:
        report_check((error.output or b'').decode(errors='replace'))
        raise RuntimeError(f'{service} Java 自检失败，退出码 {error.returncode}') from None
    report_check(log)


def report_check(log):
    for line in log.splitlines():
        if '后台地址' not in line and 'admin.path' not in line:
            print(line, file=sys.stderr)


# Build outside the release tree. Do not invoke the deployment script or touch live.
BUILD_CHECK = r"""
set -euo pipefail
cd /srv/blog/src
test -x /app/engine/target/release/site-build
for d in /app/.cache /srv/blog{,/media,/builds,/content}; do test -w "$d"; done
scratch=$(mktemp -d /app/.cache/preflight.XXXXXXXX)
trap 'rm -rf -- "$scratch"' EXIT
export SITE_PUBLISH=1 CONTENT_DIR=/srv/blog/content MEDIA_DIR=/srv/blog/media
export SOURCE_DATE_EPOCH=$(date +%s)
for engine in rust node; do
    export SITE_BUILD_ENGINE="$engine" OUT_DIR="$scratch/$engine" SITE_CACHE_DIR="$scratch/cache-$engine"
    node scripts/build-site.mjs 2>&1 | tee "$scratch/$engine.log"
    if [ "$engine" = rust ]; then
        # The wrapper may retry after Rust prints its summary but fails output validation.
        if ! grep -Eq '^Rust built [0-9]+ pages,' "$scratch/rust.log" ||
           grep -Fq -e '自动回退到 Node.js' -e '使用 Node.js 构建站点' "$scratch/rust.log"; then
            echo 'Rust 试构建未独立完成，不能用回退结果代替' >&2
            exit 1
        fi
    fi
    for file in index.html rss.xml sitemap.xml robots.txt; do test -s "$OUT_DIR/$file"; done
done
"""


def trial_build(env):
    origin = properties(SETTINGS / 'admin.properties')['site.origin'].split(',')[0].strip()
    compose(env, 'run', '--rm', '--no-deps', '--pull', 'never', '-T',
            '-e', 'BLOG_ORIGIN=' + origin, 'admin', 'bash', '-ec', BUILD_CHECK)


def check(env):
    check_resources()
    check_accounts(env)
    require((SITE / 'live/index.html').is_file() and (SITE / 'live').is_symlink()
            and (SITE / 'live').resolve().parent == SITE / 'builds', '无法确认原站 live 和 builds')
    require((SITE / 'content/blog').is_dir(), '请先确认已导出的文章目录')
    for name in ('src', 'repo.git', '.ssh', 'media', 'content', 'builds'):
        path = SITE / name
        require(path.is_dir() and not path.is_symlink(), f'请核对原部署目录 {path}')
    require(not any(p.is_symlink() for root in (SITE / 'content', SITE / 'media')
                    for p in root.rglob('*')), '媒体或内容含软链接，请先单独核对备份范围')
    database()
    run('systemctl', 'is-active', '--quiet', 'nginx')
    run('nginx', '-t')
    run('install', '-d', '-m', '700', '-o', 'blog', '-g', 'blog', CACHE)
    links = STATE / 'links'
    links.mkdir(exist_ok=True)
    links.chmod(0o755)
    for name in ('scripts', 'deploy', 'content', 'src'):
        link = links / name
        if not link.is_symlink():
            link.symlink_to('/app/' + name)
        require(os.readlink(link) == '/app/' + name, f'错误的镜像链接 {link}')
    compose(env, 'config', '-q')
    policy = 'missing' if '@sha256:' in env['BLOG_IMAGE'] else 'always'
    compose(env, 'pull', '--policy', policy, 'admin')
    for service in SERVICES:
        java_check(env, service)
    trial_build(env)
    print('Nginx、镜像、配置、目录权限和数据库连接检查通过', flush=True)


def set_hook(mode):
    if mode is None:
        return
    hook = SITE / 'repo.git/hooks/post-receive'
    # Run as the hook owner, never chmod a path under a user-controlled tree as root.
    run('runuser', '-u', 'blog', '--', 'chmod', format(mode, 'o'), hook)


def original_state():
    for unit in UNITS:
        run('systemctl', 'is-active', '--quiet', unit)
    enabled = []
    for unit in UNITS:
        r = subprocess.run(['systemctl', 'is-enabled', unit], capture_output=True, text=True)
        require(r.stdout.strip() in ('enabled', 'disabled'), f'请检查 {unit} 的启动方式')
        if not r.returncode:
            enabled.append(unit)
    hook = SITE / 'repo.git/hooks/post-receive'
    mode = None
    if hook.exists():
        info = hook.lstat()
        require(stat.S_ISREG(info.st_mode) and info.st_uid == pwd.getpwnam('blog').pw_uid,
                '部署钩子必须是 blog 用户的普通文件')
        mode = info.st_mode & 0o777
    return dict(enabled=enabled, hook=mode)


def rollback(env):
    with publish_lock():
        restore_locked(env, json.loads((STATE / 'systemd.json').read_text()))


def restore_locked(env, state):
    # Never restore a stale dump over a live database, even after a failed switch.
    compose(env, 'down', '--timeout', '45')
    if state['enabled']:
        run('systemctl', 'enable', *state['enabled'])
    system('start')
    for unit in UNITS:
        run('systemctl', 'is-active', unit)
    set_hook(state['hook'])
    (STATE / 'systemd.json').unlink()
    print('已恢复 systemd 服务，沿用当前数据库、原图和 live 目录。')


def switch(env, dest, state):
    with publish_lock():
        require(original_state() == state, '检查期间旧服务或钩子状态改变，请重试')
        switch_locked(env, dest, state)


def switch_locked(env, dest, state):
    record = STATE / 'systemd.json'
    with record.open('x') as f:
        json.dump(state, f)
        f.flush()
        os.fsync(f.fileno())
    try:
        if state['hook'] is not None:
            set_hook(state['hook'] & ~0o111)
        system('disable')
        system('stop')
        before = backup(dest)
        compose(env, 'up', '-d', '--no-build', '--pull', 'never', '--wait', '--wait-timeout', '120')
        for service in SERVICES:
            java_check(env, service, running=True)
        after = counts()
        require(all(after[k] >= n for k, n in before.items()), '迁移后表记录减少，请核对备份')
        print('Docker 已接管后台和评论。数据库计数', after)
    except BaseException:
        print('迁移未完成，正在恢复原服务。', file=sys.stderr)
        restore_locked(env, state)
        raise


def publish_lock():
    # Open the existing lock only. Never create a root-owned file in the site.
    fd = os.open(SITE / '.deploy.lock', os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    f = os.fdopen(fd, 'rb')
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        return f
    except BaseException:
        f.close()
        raise


def standalone_backup(env, dest, docker):
    with publish_lock():
        backup_locked(env, dest, docker)


def backup_locked(env, dest, docker):
    # Start the existing containers, even if the registry is offline or main moved.
    if docker:
        running = compose(env, 'ps', '--services', '--status', 'running', output=subprocess.PIPE)
        require(set(running.splitlines()) == set(SERVICES), '请先检查 Docker 服务状态')
    else:
        for unit in UNITS:
            run('systemctl', 'is-active', '--quiet', unit)
    try:
        if docker:
            compose(env, 'stop')
        else:
            system('stop')
        backup(dest)
    finally:
        if docker:
            compose(env, 'up', '-d', '--no-recreate', '--no-build', '--pull', 'never',
                    '--wait', '--wait-timeout', '120')
        else:
            system('start')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=['check', 'migrate', 'backup', 'rollback', 'status'])
    parser.add_argument('--backup-dir', type=Path, default=Path('/var/backups/blog-host'))
    parser.add_argument('--image', default=DEFAULT_IMAGE)
    args = parser.parse_args()
    require(os.geteuid() == 0, '请用 sudo 运行')
    require(not os.getenv('DOCKER_HOST') and not os.getenv('DOCKER_CONTEXT')
            and read('docker', 'context', 'show') == 'default', '仅支持本机 Docker 默认上下文')
    os.umask(0o077)
    STATE.mkdir(mode=0o700, exist_ok=True)
    # Allow the blog hook to stat the marker, never list this directory or read the record.
    STATE.chmod(0o711)
    lock = (STATE / 'lock').open('a')
    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    env = prepare(args.image)
    record = STATE / 'systemd.json'
    if args.action == 'status':
        print('迁移记录', record.exists())
        compose(env, 'ps', '-a')
        print(counts())
        return
    if args.action == 'rollback':
        require(record.exists(), '没有迁移记录，未修改服务')
        rollback(env)
        return
    dest = args.backup_dir
    require(dest.is_absolute() and not dest.resolve().is_relative_to(SITE), '请使用站点外的绝对备份路径')
    if dest == Path('/var/backups/blog-host'):
        dest.mkdir(mode=0o700, parents=True, exist_ok=True)
    require(dest.is_dir(), '备份目录不存在，请检查挂载')
    print('现有记录', space(dest), flush=True)
    with publish_lock():
        pass
    if args.action == 'backup':
        standalone_backup(env, dest, record.exists())
        return
    require(not record.exists(), '已有迁移记录，请先检查 status 或使用 rollback')
    state = original_state()
    require(not compose(env, 'ps', '-aq', output=subprocess.PIPE), '已有同名 Compose 项目')
    check(env)
    space(dest)
    if args.action == 'migrate':
        switch(env, dest, state)


if __name__ == '__main__':
    def interrupted(*_):
        raise KeyboardInterrupt
    signal.signal(signal.SIGTERM, interrupted)
    signal.signal(signal.SIGHUP, interrupted)
    try:
        main()
    except (OSError, KeyError, RuntimeError, ValueError, subprocess.CalledProcessError, KeyboardInterrupt) as e:
        sys.exit(f'操作失败，请检查服务状态和迁移记录。{e}')
