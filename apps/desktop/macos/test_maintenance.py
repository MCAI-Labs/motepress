"""Isolated checks. No real launchctl calls or workspace access."""
from pathlib import Path
from types import SimpleNamespace
import tempfile
import unittest
import plistlib

HERE = Path(__file__).resolve().parent
ns = {"__name__": "test"}
exec((HERE.parents[2]/"tools/verify/analytics_agent.py").read_text(), ns)
exec((HERE/"maintenance.py").read_text(), ns)


class Maintenance(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.home = Path(tmp.name).resolve()
        self.drafts = self.home/"drafts"
        self.drafts.mkdir()
        self.root = self.home/"work"
        (self.root/"schedules").mkdir(parents=True)
        self.exe = self.home/"MotePress.app/Contents/MacOS/motepress-desktop"
        self.exe.parent.mkdir(parents=True)
        self.exe.touch()
        self.exe.with_name("motepress").touch()
        self.loaded = False

    def run_agent(self, op):
        def fake(cmd, *args):
            if cmd == "print":
                return SimpleNamespace(returncode=int(not self.loaded), stdout=f"{self.plist}\n{self.exe}")
            self.assertIn(cmd, ["bootstrap", "bootout"])
            self.loaded = cmd == "bootstrap"
            return SimpleNamespace(returncode=0)
        self.plist = self.home/"Library/LaunchAgents/org.mcai-labs.motepress.analytics.plist"
        return ns["service"](op, self.exe, self.root, self.drafts, self.home, fake)

    def test_service(self):
        self.run_agent("install")
        with self.assertRaises(ValueError):
            self.run_agent("install")
        self.run_agent("start")
        self.assertIn("已加载", self.run_agent("status"))
        with self.assertRaises(ValueError):
            self.run_agent("start")
        self.run_agent("stop")
        self.assertFalse(self.loaded)
        config = plistlib.loads(self.plist.read_bytes())
        config["ProgramArguments"].append("--unknown")
        self.plist.write_bytes(plistlib.dumps(config))
        with self.assertRaises(ValueError):
            self.run_agent("start")
        self.assertFalse(self.loaded)

    def test_recovery(self):
        vault = self.home/"store"
        target = self.drafts/"sample"
        target.write_text("原稿")
        snap = ns["backup"](vault, {"drafts": self.drafts}, "0.8.29")
        target.write_text("新版")
        ns["restore"](vault, snap.name, True)
        self.assertEqual(target.read_text(), "新版")
        self.assertEqual(next(vault.glob("restore-*/drafts/sample")).read_text(), "原稿")
        (snap/"data/drafts/sample").write_text("损坏")
        with self.assertRaises(ValueError):
            ns["restore"](vault, snap.name, True)
        (self.drafts/"link").symlink_to(target)
        with self.assertRaises(ValueError):
            ns["backup"](vault, {"drafts": self.drafts}, "test")
        self.assertEqual(len(ns["snapshots"](vault)), 1)


if __name__ == "__main__":
    unittest.main()
