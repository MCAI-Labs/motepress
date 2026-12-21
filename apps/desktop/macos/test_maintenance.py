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

    def test_daily_copy(self):
        vault=self.home/"copies"
        now=ns["time"].time()
        self.assertFalse(ns["due"](vault,self.drafts,now))
        ns["switch"](self.drafts)
        self.assertTrue(ns["due"](vault,self.drafts,now))
        (self.drafts/"settings/wechat.json").write_text('{"account":"sample"}')
        snap=ns["backup"](vault,{"drafts":self.drafts},"0.8.81")
        self.assertFalse(ns["due"](vault,self.drafts,now))
        self.assertTrue(ns["due"](vault,self.drafts,now+90000))
        ns["migrate"](vault,snap.name)
        new=next(vault.glob("workspace-*"))
        self.assertFalse(ns["enabled"](new/"drafts"))
        self.assertEqual((new/"drafts/settings/wechat.json").read_text(),"null")
        self.assertTrue((new/"desktop.json").exists())
        ns["restore"](vault,snap.name,False)
        (snap/"data/drafts/settings/wechat.json").write_text("broken")
        self.assertTrue(ns["due"](vault,self.drafts,now))
        with self.assertRaises(ValueError):
            ns["migrate"](vault,snap.name)

    def run_agent(self, op):
        def fake(cmd, *args):
            if cmd == "print":
                return SimpleNamespace(returncode=int(not self.loaded), stdout=f"{self.plist}\n{self.exe}")
            self.assertIn(cmd, ["bootstrap", "bootout"])
            self.loaded = cmd == "bootstrap"
            return SimpleNamespace(returncode=0)
        self.plist = self.home/"Library/LaunchAgents/org.mcai-labs.motepress.official.plist"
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

    def test_upgrade_offline_only(self):
        self.run_agent("install")
        data = plistlib.dumps(ns["agent"](self.exe, self.root, self.drafts, False))
        self.plist.write_bytes(data)
        def upgrade(code):
            return ns["service"]("upgrade", self.exe, self.root, self.drafts, self.home,
                                 lambda *a: SimpleNamespace(returncode=code, stdout=f"{self.plist}\n{self.exe}"))
        for code in (0, 1):
            with self.assertRaises(ValueError):
                upgrade(code)
        upgrade(113)
        self.assertEqual(next(self.plist.parent.glob("*.previous-*")).read_bytes(), data)
        self.assertTrue(plistlib.loads(self.plist.read_bytes())["RunAtLoad"])

    def test_legacy_guards_backup_and_rollback(self):
        import json
        import sqlite3
        import time
        self.run_agent("install")
        self.exe.parents[1].joinpath("Info.plist").write_bytes(
            plistlib.dumps(dict(CFBundleShortVersionString="0.8.29")))
        cfg = ns["legacy_config"](self.root, self.drafts)
        old = self.plist.with_name(cfg["Label"]+".plist")
        old.write_bytes(plistlib.dumps(cfg))
        plan = dict(id="demo", at="2026-01-01 12:00", title="Demo")
        (self.root/"schedules/demo.schedule.json").write_text(json.dumps(plan))
        folder = self.root/"verification/demo"
        folder.mkdir(parents=True)
        task = folder/"job.json"
        task.write_text(json.dumps(dict(task=plan, done=False, attempts=0)))
        stats = self.drafts/"analytics/official"
        stats.mkdir(parents=True)
        db = sqlite3.connect(stats/"stats.sqlite3")
        db.execute("CREATE TABLE legacy(article TEXT, stamp INTEGER, point TEXT, PRIMARY KEY(article,stamp))")
        db.close()
        (stats/"agent.json").write_text(json.dumps(dict(ok=True, finished=time.time(), attempts=1)))
        (stats/"status.txt").write_text("today OK")
        history = stats.parent/"history.json"
        history.write_text(json.dumps({"demo":{"samples":{"1":{"reading":4}}}}))
        calls = []
        busy, stopped, confirm = True, False, False
        def fake(cmd, target, *args):
            nonlocal stopped
            if cmd == "print":
                if stopped:
                    return SimpleNamespace(returncode=113 if confirm else 1)
                state = "running" if busy else "not running"
                return SimpleNamespace(returncode=0, stdout=f"{old}\n{self.exe}\nstate = {state}")
            calls.append(cmd)
            stopped = cmd == "bootout"
            return SimpleNamespace(returncode=0)
        def retire():
            return ns["migration"](self.root, self.drafts, self.home, fake, True)
        with self.assertRaisesRegex(ValueError, "等待验收"):
            retire()
        task.write_text(json.dumps(dict(task=plan, done=True, attempts=1)))
        with self.assertRaisesRegex(ValueError, "需复核"):
            retire()
        (folder/"latest.md").write_text("# Demo · 通过\n\n计划于北京时间 2026-01-01 12:00 发表。核验时间 2026-01-01 12:05:00 UTC+8。")
        with self.assertRaisesRegex(ValueError, "运行"):
            retire()
        self.assertFalse(calls)
        busy = False
        with self.assertRaisesRegex(ValueError, "未确认"):
            retire()
        self.assertEqual(calls, ["bootout","bootstrap"])
        confirm = True
        self.assertIn("已停用", retire())
        self.assertFalse(old.exists())
        self.assertTrue(task.exists() and self.plist.exists())
        self.assertEqual(next(self.home.glob("drafts-backups/legacy-*/history.json")).read_bytes(),history.read_bytes())
        db = sqlite3.connect(stats/"stats.sqlite3")
        self.assertEqual(db.execute("SELECT count(*) FROM legacy").fetchone(),(1,))
        db.close()
        self.assertIn("无旧配置", retire())
        task.write_text(json.dumps(dict(task=plan, done=False, attempts=0)))
        before = task.read_bytes()
        actions = calls.copy()
        report = ns["dashboard"](self.root, self.drafts, self.home, fake)
        self.assertIn("等待验收", report)
        self.assertNotIn("保留旧服务", report)
        self.assertEqual(task.read_bytes(), before)
        self.assertEqual(calls, actions)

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
