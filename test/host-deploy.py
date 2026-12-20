"""Exercise the host migration without controlling systemd or a live database."""
import io
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch
from types import SimpleNamespace

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from deploy import host


class HostTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.record = self.root / 'systemd.json'
        self.state = dict(enabled=['blog-admin'], hook=0o755)
        for name in ['SITE', 'SETTINGS', 'STATE']:
            self.replace(name, self.root)
        (self.root / '.deploy.lock').touch()
        self.write('admin', '8788')
        self.write('comments', '8787')

    def replace(self, name, value):
        p = patch.object(host, name, value)
        p.start()
        self.addCleanup(p.stop)

    def write(self, service, port, db='blog'):
        (self.root / (service + '.properties')).write_text(f'listen.port={port}\ndb.name={db}\n')

    def test_config(self):
        self.assertEqual(host.database()[-1], 'blog')
        self.write('comments', '8787', 'wrong_db')
        with self.assertRaises(RuntimeError):
            host.database()
        self.write('comments', '8787')
        self.write('admin', '8788\nlisten.host=0.0.0.0')
        with self.assertRaises(RuntimeError):
            host.database()

    def test_busy(self):
        with host.publish_lock(), self.assertRaises(BlockingIOError):
            host.publish_lock()

    def test_trap_count(self):
        with patch.object(host, 'pg', return_value='24|51|1|0|0|0|650') as pg:
            self.assertEqual(host.counts()['trap_hit'], 650)
            self.assertIn('FROM blog.trap_hit', pg.call_args.args[-1])

    def test_reinstalled_hook(self):
        self.record.write_text('{}')
        hook = (host.COMPOSE.parent / 'deploy/post-receive').read_text()
        hook = hook.replace('/var/lib/blog-host/systemd.json', str(self.record))
        # No actual checkout, build, or systemctl is allowed in this test.
        guard = hook.split('while read -r old new ref; do')[0] + '\nexit 47\n'
        result = host.subprocess.run(['bash', '-ec', guard], cwd=self.root,
                                     env=dict(os.environ, BLOG_BASE=str(self.root), GIT_DIR=str(self.root)),
                                     capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('Docker', result.stdout)

    def test_trial_rejects_late_fallback(self):
        # Exercise the real wrapper with a binary that reports success but omits RSS.
        for name in ('src/scripts', 'src/engine/target/release', 'content', 'media', 'builds', '.cache'):
            (self.root / name).mkdir(parents=True)
        scripts = self.root / 'src/scripts'
        (scripts / 'build-site.mjs').write_bytes((host.COMPOSE.parent / 'scripts/build-site.mjs').read_bytes())
        (scripts / 'build.mjs').write_text("""
import {writeFileSync, mkdirSync} from 'node:fs';
const out = process.env.OUT_DIR;
mkdirSync(out, {recursive: true});
for (const name of ['index.html', 'rss.xml', 'sitemap.xml', 'robots.txt'])
    writeFileSync(out + '/' + name, 'ok');
""")
        binary = self.root / 'src/engine/target/release/site-build'
        binary.write_text("""#!/bin/sh
set -e
node scripts/build.mjs
echo 'Rust built 1 pages, 0 precompressed, 0 reused in 1 ms'
if [ "$MISS_RSS" = 1 ]; then mv "$OUT_DIR/rss.xml" "$OUT_DIR/other"; fi
""")
        binary.chmod(0o755)
        check = host.BUILD_CHECK.replace('/app/engine', '/srv/blog/src/engine')
        check = check.replace('/srv/blog', str(self.root)).replace('/app/.cache', str(self.root / '.cache'))
        for missing in ('0', '1'):
            result = host.subprocess.run(['bash', '-c', check], capture_output=True, text=True,
                                         env=dict(os.environ, SITE_PREBUILT='1', MISS_RSS=missing))
            self.assertIn('Rust built', result.stdout)
            self.assertFalse(list((self.root / '.cache').glob('preflight.*')))
            if missing == '1':
                self.assertIn('自动回退到 Node.js', result.stdout)
                self.assertIn('不能用回退结果代替', result.stderr)
                self.assertNotEqual(result.returncode, 0)
            else:
                self.assertEqual(result.returncode, 0, result.stderr)

    def test_limits_required(self):
        for result in ('false true true', 'true false true', 'true true false'):
            with patch.object(host, 'read', return_value=result), self.assertRaises(RuntimeError):
                host.check_resources()
        with patch.object(host, 'read', return_value='true true true'):
            host.check_resources()

    def test_separate_groups(self):
        users = {'blog': SimpleNamespace(pw_uid=999, pw_gid=910),
                 'blog-comments': SimpleNamespace(pw_uid=997, pw_gid=920)}
        with patch.object(host.pwd, 'getpwnam', side_effect=users.get):
            env = host.prepare('example:local')
        self.assertEqual((env['ADMIN_UID'], env['COMMENTS_UID']), ('999', '997'))
        def settings(gid):
            return SimpleNamespace(st_gid=gid, st_uid=0, st_mode=0o100640)
        with patch.object(Path, 'stat', side_effect=[settings(910), settings(920)]):
            host.check_accounts(env)
        with patch.object(Path, 'stat', return_value=settings(910)), self.assertRaises(RuntimeError):
            host.check_accounts(env)

    def test_compose(self):
        env = dict(os.environ, BLOG_IMAGE='example:local', ADMIN_UID='888', ADMIN_GID='888',
                   COMMENTS_UID='889', COMMENTS_GID='889')
        data = json.loads(host.compose(env, 'config', '--format', 'json', output=host.subprocess.PIPE))
        self.assertEqual(set(data['services']), {'admin', 'comments'})
        for name, service in data['services'].items():
            self.assertEqual(service['network_mode'], 'host')
            self.assertEqual(service['user'], '888:888' if name == 'admin' else '889:889')
            self.assertEqual(int(service['mem_limit']), (1024 if name == 'admin' else 300) * 1024**2)
            self.assertEqual(int(service['memswap_limit']), int(service['mem_limit']))
            self.assertEqual(int(service['pids_limit']), 512 if name == 'admin' else 256)
            self.assertIn('-Xmx128m', service['environment']['JAVA_TOOL_OPTIONS'])
            self.assertEqual(service['ulimits']['nofile'], 4096)
            self.assertFalse(set(service) & {'ports', 'build', 'privileged'})
            mounts = {v['target']: v for v in service['volumes']}
            self.assertEqual(mounts['/srv/blog']['source'], '/srv/blog')
            self.assertEqual(mounts['/srv/blog'].get('read_only', False), name == 'comments')
            self.assertTrue(mounts['/settings/service.properties']['read_only'])
            self.assertTrue(mounts['/settings/service.properties']['source'].endswith(name + '.properties'))

    def test_java_diagnostic(self):
        for failed in (False, True):
            log = '后台地址：https://example.org/secret-path/\n连不上数据库：连接超时'
            with patch.object(host, 'compose', return_value=log) as cmd, patch('sys.stderr', new=io.StringIO()) as err:
                if failed:
                    cmd.side_effect = host.subprocess.CalledProcessError(1, 'java', output=log.encode())
                    with self.assertRaises(RuntimeError):
                        host.java_check({}, 'admin')
                else:
                    host.java_check({}, 'admin')
                self.assertNotIn('secret-path', err.getvalue())
                self.assertIn('连接超时', err.getvalue())

    def test_busy_does_not_interrupt(self):
        self.simulate()
        self.record.write_text(json.dumps(self.state))
        with host.publish_lock():
            for op in (lambda: host.switch({}, self.root, self.state),
                       lambda: host.rollback({}),
                       lambda: host.standalone_backup({}, self.root, False),
                       lambda: host.standalone_backup({}, self.root, True)):
                with self.assertRaises(BlockingIOError):
                    op()
        self.assertEqual(self.calls, [])
        self.assertTrue(self.record.exists())

    def assert_locked(self):
        with self.assertRaises(BlockingIOError):
            with host.publish_lock():
                pass

    def simulate(self, error=None):
        self.calls = []
        def run(*args, **kwargs):
            self.assert_locked()
            self.calls.append(args)
            if 'exec' in args and error == 'db':
                raise RuntimeError('database unreachable')
            if 'ps' in args:
                return 'admin\ncomments'
            if 'exec' in args:
                return 'database ok'
            if args[0] == 'docker' and 'up' in args and error == 'start':
                raise RuntimeError('start')
        def backup(folder):
            self.assert_locked()
            self.calls.append(('backup',))
            if error == 'backup':
                raise RuntimeError('backup')
            return {'post': 1, 'comment': 2}
        self.replace('original_state', lambda: self.state)
        self.replace('run', run)
        self.replace('backup', backup)
        self.replace('counts', lambda: {'post': 1, 'comment': 0 if error == 'counts' else 2})

    def assert_restored(self):
        self.assertFalse(self.record.exists())
        self.assertIn(('systemctl', 'enable', 'blog-admin'), self.calls)
        self.assertIn(('systemctl', 'start', *host.UNITS), self.calls)
        self.assertIn('755', self.calls[-1])
        self.assertFalse(any('pg_restore' in args for args in self.calls))

    def test_failure(self):
        for error in ['backup', 'start', 'db', 'counts']:
            with self.subTest(error=error):
                self.simulate(error)
                with self.assertRaises(RuntimeError):
                    host.switch({}, self.root, self.state)
                self.assert_restored()
                if error == 'backup':
                    self.assertFalse(any('up' in args for args in self.calls))

    def test_rollback(self):
        self.simulate()
        host.switch({}, self.root, self.state)
        self.assertIn('644', self.calls[0])
        self.assertLess(self.calls.index(('systemctl', 'stop', *host.UNITS)), self.calls.index(('backup',)))
        self.assertLess(self.calls.index(('backup',)), next(i for i, c in enumerate(self.calls) if 'up' in c))
        photo = self.root / 'new.jpg'
        photo.write_bytes(b'after migration')
        host.rollback({})
        self.assert_restored()
        self.assertEqual(photo.read_bytes(), b'after migration')

    def test_docker_backup(self):
        self.simulate()
        host.standalone_backup({}, self.root, True)
        self.assertIn('stop', self.calls[1])
        self.assertIn('up', self.calls[-1])
        with host.publish_lock():
            pass

    def test_standalone_failure(self):
        self.simulate('backup')
        with self.assertRaises(RuntimeError):
            host.standalone_backup({}, self.root, False)
        self.assertEqual(self.calls[-1], ('systemctl', 'start', *host.UNITS))


if __name__ == '__main__':
    unittest.main()
