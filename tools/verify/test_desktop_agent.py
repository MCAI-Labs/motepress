"""No launchctl or real user directory access."""
import datetime
import json
import os
from pathlib import Path
import plistlib
import tempfile
import time
import unittest
from desktop_agent import manage
from analytics_agent import agent


class AgentTest(unittest.TestCase):
    def test_analytics_only(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp).resolve()
            checks = root / "verification workspace"
            drafts = root / "drafts"
            (checks / "schedules").mkdir(parents=True)
            drafts.mkdir()
            exe = root / "motepress-desktop"
            exe.touch()
            (root / "motepress").touch()
            cfg = plistlib.loads(plistlib.dumps(agent(exe, checks, drafts)))
            self.assertEqual(cfg["ProgramArguments"], [
                str(exe), "--collect-daily", "--workspace", str(checks), "--drafts", str(drafts), "--if-due"])
            self.assertEqual(cfg["StartCalendarInterval"], dict(Hour=9, Minute=0))
            self.assertTrue(cfg["RunAtLoad"])
            self.assertEqual(cfg["StartInterval"], 1800)
            self.assertNotIn("KeepAlive", cfg)
            with self.assertRaises(ValueError):
                agent(exe, checks, checks / "schedules")

    def test_agent(self):
        os.environ["TZ"] = "Asia/Shanghai"
        time.tzset()
        with tempfile.TemporaryDirectory() as temp:
            home = Path(temp).resolve()
            root = home / "handoffs/demo"
            (root / "schedules").mkdir(parents=True)
            (root / "verification/demo").mkdir(parents=True)
            task = {"id": "demo"}
            (root / "schedules/demo.schedule.json").write_text(json.dumps(task))
            when = datetime.datetime.now().replace(second=0, microsecond=0) + datetime.timedelta(hours=1)
            job = dict(task=task, account=None, done=False, chrome_home=True,
                       attempts=0, next=int(when.timestamp()), retries=3, interval=300)
            path = root / "verification/demo/job.json"
            path.write_text(json.dumps(job))
            loaded = False
            fail = True

            def fake(cmd, *args):
                nonlocal loaded
                if cmd == "print":
                    return int(not loaded)
                if cmd == "bootstrap":
                    config = plistlib.loads(Path(args[1]).read_bytes())
                    self.assertEqual(len(config["StartCalendarInterval"]), 4)
                    self.assertEqual(config["ProgramArguments"][3:6], ["verify", "handoff-due", "demo"])
                    loaded = not fail
                    return int(fail)
                self.assertEqual(cmd, "bootout")
                loaded = False
                return 0

            def run(action):
                return manage(root, "demo", path, action, home, fake)

            self.assertRaises(ValueError, run, "install")
            self.assertIn("未注册", run("status"))
            fail = False
            run("install")
            self.assertIn("已加载", run("status"))
            self.assertRaises(ValueError, run, "install")
            run("remove")
            self.assertFalse(loaded)
            self.assertEqual(job, json.loads(path.read_text()))
            self.assertRaises(ValueError, run, "remove")


if __name__ == "__main__":
    unittest.main()
