"""Fault injection for native image promotion and rollback, no Docker required."""
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "deploy"))
import native_update as update

RealRelease = update.Release


class UpdateTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        (self.root / ".production").touch()
        self.old = {"ref": "local:old", "id": "first"}
        self.new = {"ref": "local:new", "id": "second"}
        self.app = Mock(root=self.root)
        self.app.pin.return_value = self.old
        self.app.running.return_value = self.old["id"]
        for key, mock in [("Release", Mock(return_value=self.app)),
                          ("inspect_image", Mock(side_effect=lambda ref:
                            {"Id": "first" if ref == "local:old" else "second"})),
                          ("candidate", Mock(return_value=self.new))]:
            p = patch.object(update, key, mock)
            p.start()
            self.addCleanup(p.stop)

    def invoke(self, action="update"):
        update.update(self.root, [], {}, "test.timer", action, None)

    def state(self):
        return update.read_state(self.root)

    def test_update_and_revert(self):
        self.invoke()
        self.assertEqual(self.state(), {"current": self.new, "previous": self.old})
        self.app.pin.return_value = self.new
        self.app.running.return_value = self.new["id"]
        self.invoke("revert")
        self.assertEqual(self.state(), {"current": self.old, "previous": self.new})

    def test_failed_backup_prevents_replacement(self):
        self.app.preflight.side_effect = RuntimeError("R2 unavailable")
        with self.assertRaisesRegex(RuntimeError, "R2"):
            self.invoke()
        self.app.switch.assert_not_called()
        self.assertEqual(self.state(), {})

    def test_failed_health_restores_image_only(self):
        data = self.root / "data"
        def switch(target):
            self.assertIn("pending", self.state())
            if target == self.new:
                data.write_text("new comment")
                raise RuntimeError("failed health")
        self.app.switch.side_effect = switch
        with self.assertRaisesRegex(RuntimeError, "原镜像已恢复"):
            self.invoke()
        self.assertEqual(data.read_text(), "new comment")
        self.assertEqual(self.state()["current"], self.old)
        self.app.switch.assert_called_with(self.old)

    def test_recover_interrupted_switch(self):
        self.app.switch.side_effect = RuntimeError("daemon unavailable")
        with self.assertRaisesRegex(RuntimeError, "回滚失败"):
            self.invoke()
        self.assertEqual(self.state()["pending"], self.new)
        with self.assertRaisesRegex(RuntimeError, "中断"):
            self.invoke()
        self.app.switch.side_effect = None
        self.invoke("recover")
        self.app.switch.assert_called_with(self.old)
        self.assertNotIn("pending", self.state())

    def test_busy_queue_before_switch(self):
        self.app.idle.side_effect = RuntimeError("发布队列还有任务")
        with self.assertRaisesRegex(RuntimeError, "发布队列"):
            self.invoke()
        self.app.switch.assert_not_called()
        self.assertFalse(self.state())

    def test_stale_backup_not_used(self):
        db = self.root / "backups/db"
        db.mkdir(parents=True)
        (db / "blog-20260101-010101.sqlite").touch()
        with patch.object(update, "run", return_value=""):
            with self.assertRaisesRegex(RuntimeError, "新的备份"):
                RealRelease.preflight(self.app, self.new)

    def test_unknown_or_java_image_refused(self):
        self.assertFalse(update.TARGET.fullmatch("ghcr.io/cloong-cn/site:java"))
        self.assertFalse(update.TARGET.fullmatch("other/image:main"))
        self.assertTrue(update.TARGET.fullmatch("ghcr.io/cloong-cn/site:main"))


if __name__ == "__main__":
    unittest.main()
