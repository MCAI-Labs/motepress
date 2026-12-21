"""Temporary folders only. Never operate on the user's agents."""
from pathlib import Path
from types import SimpleNamespace
import json
import plistlib
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
ns = {"__name__": "test"}
exec((HERE/"components.py").read_text(), ns)
fingerprint, swap, idle = (ns[key] for key in ("fingerprint", "swap", "idle"))


class Components(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.target = self.root/"motepress"
        self.src = self.root/"candidate"
        self.target.write_bytes(b"v1")
        self.src.write_bytes(b"v2")
        self.new, self.old = map(fingerprint, (self.src, self.target))

    def test_upgrade_and_rollback(self):
        backup = swap(self.src, self.target, self.new, self.old, lambda: None, fingerprint)
        self.assertEqual(self.target.read_bytes(), b"v2")
        with self.assertRaises(ValueError):
            swap(self.src, self.target, self.new, self.new, lambda: None, fingerprint)
        swap(backup, self.target, self.old, self.new, lambda: None, fingerprint)
        self.assertEqual(self.target.read_bytes(), b"v1")

    def test_failure_after_swap(self):
        def broken(path):
            if path == self.target:
                raise RuntimeError()
        with self.assertRaises(RuntimeError):
            swap(self.src, self.target, self.new, self.old, lambda: None, broken)
        self.assertEqual(self.target.read_bytes(), b"v1")
        self.assertFalse(list(self.root.glob('.mp-*')))

    def test_drift_and_links(self):
        self.src.write_bytes(b"corrupt")
        with self.assertRaises(ValueError):
            swap(self.src, self.target, self.new, self.old, lambda: None, fingerprint)
        (self.root/"alias").symlink_to(self.src)
        with self.assertRaises(ValueError):
            fingerprint(self.root)

    def test_pinned_update(self):
        def fake(which,version):
            folder=self.root/which/"MotePress.app"
            exe=folder/"Contents/MacOS/motepress-desktop"
            exe.parent.mkdir(parents=True)
            exe.write_text("#!/bin/sh\necho motepress-desktop "+version+"\n")
            exe.chmod(0o700)
            return folder
        app=fake("app","0.8.65")
        staged=fake("staged","0.8.82")
        wanted=fingerprint(staged)
        def inspect(path):
            return ("0.8.82" if fingerprint(path)==wanted else "0.8.65","test")
        def apply(digest):
            return ns["automatic"](staged.parent,app,digest,lambda *_:None,inspect)
        with self.assertRaises(ValueError):
            apply("a"*64)
        self.assertIn("已更新",apply(wanted))
        self.assertIn("已是指定",apply(wanted))

    def test_pending_and_loaded(self):
        folder = self.root/"Library/LaunchAgents"
        folder.mkdir(parents=True)
        label = "org.mcai-labs.motepress.test"
        plist = folder/(label+".plist")
        def register(path):
            plist.write_bytes(plistlib.dumps(dict(Label=label, ProgramArguments=[str(path)])))
        register(self.target)
        job = self.root/"verification/WX-001/job.json"
        job.parent.mkdir(parents=True)
        plan = dict(id="WX-001")
        (self.root/"schedules").mkdir()
        (self.root/"schedules/WX-001.schedule.json").write_text(json.dumps(plan))
        def simulate(args, **kw):
            return SimpleNamespace(returncode=status if "print" in args else 1, stdout=b"", stderr=b"")
        for done, status in [(False, 113), (True, 0), (True, 1)]:
            job.write_text(json.dumps(dict(task=plan, done=done, attempts=1)))
            with self.assertRaises(ValueError):
                idle(self.target, 'verify', simulate, self.root)
        status = 113
        idle(self.target, 'verify', simulate, self.root)
        app = self.root/"MotePress.app"
        register(app/"Contents/MacOS/motepress-desktop")
        with self.assertRaises(ValueError):
            idle(app, 'desktop', simulate, self.root)
        idle(app, 'official', simulate, self.root)


if __name__ == "__main__":
    unittest.main()
