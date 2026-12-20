"""Exercise the host migration without controlling systemd or a live database."""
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

    def test_limits_required(self):
        for result in ('false true', 'true false', 'false false'):
            with patch.object(host, 'read', return_value=result), self.assertRaises(RuntimeError):
                host.check_resources()
        with patch.object(host, 'read', return_value='true true'):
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
            self.assertEqual(int(service['pids_limit']), 512 if name == 'admin' else 256)
            self.assertIn('-Xmx128m', service['environment']['JAVA_TOOL_OPTIONS'])
            self.assertEqual(service['ulimits']['nofile'], 4096)
            self.assertFalse(set(service) & {'ports', 'build', 'privileged'})
            mounts = {v['target']: v for v in service['volumes']}
            self.assertEqual(mounts['/srv/blog']['source'], '/srv/blog')
            self.assertEqual(mounts['/srv/blog'].get('read_only', False), name == 'comments')
            self.assertTrue(mounts['/settings/service.properties']['read_only'])
            self.assertTrue(mounts['/settings/service.properties']['source'].endswith(name + '.properties'))

    def simulate(self, error=None):
        self.calls = []
        def run(*args, **kwargs):
            self.calls.append(args)
            if args[0] == 'docker' and 'up' in args and error == 'start':
                raise RuntimeError('start')
        def backup(folder):
            self.calls.append(('backup',))
            if error == 'backup':
                raise RuntimeError('backup')
            return {'post': 1, 'comment': 2}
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
        for error in ['backup', 'start', 'counts']:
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
        host.restore({}, json.loads(self.record.read_text()))
        self.assert_restored()
        self.assertEqual(photo.read_bytes(), b'after migration')

    def test_standalone_failure(self):
        self.simulate('backup')
        with self.assertRaises(RuntimeError):
            host.standalone_backup({}, self.root, False)
        self.assertEqual(self.calls[-1], ('systemctl', 'start', *host.UNITS))


if __name__ == '__main__':
    unittest.main()
