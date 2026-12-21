"""Cold starts with a checkpoint chain, using only offline, disposable copies."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

exe, workspace, library = map(Path, sys.argv[1:])
previous = "-"
with tempfile.TemporaryDirectory(prefix="motepress-restart-") as tmp:
    for index in range(10):
        out = Path(tmp) / str(index)
        subprocess.run([exe, "--workspace", workspace, "--library", library,
                        "--verify-ui", out, "--verify-restart", previous],
                       check=True, timeout=90)
        previous = out / "drafts/settings/studio-session.json"
        saved = json.loads(previous.read_text(encoding="utf-8"))
        tabs = saved["open"]
        if (len(tabs) != 3 or saved["active"] != tabs[(index+1) % 3]
                or saved["pinned"] != 1 or set(saved["positions"]) != set(tabs)):
            raise ValueError("tab checkpoint mismatch")
        for key, ratio in zip(tabs, (0.28, 0.47, 0.63)):
            pos, mark, point = saved["positions"][key]
            if abs(pos-ratio) > 0.01 or mark <= 0 or point != 0:
                raise ValueError("selection or scroll drift")
        print(f"cold start {index+1}, switches {(index+1)*10} OK", flush=True)
