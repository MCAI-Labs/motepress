"""Render a user LaunchAgent for a finite set of registered local checks. No installation."""
import datetime as dt
import json
from pathlib import Path
import plistlib
import re
import sys

base = Path(sys.argv[1]).resolve(strict=True)
label = sys.argv[2]
if not re.fullmatch(r"[a-z0-9.-]+", label):
    raise ValueError("invalid label")
node = Path(sys.argv[3]).resolve(strict=True)
binary = (base / "motepress").resolve(strict=True)
times = set()
for path in (base / "verification").glob("*/job.json"):
    j = json.loads(path.read_text())
    if j["done"]:
        continue
    for attempt in range(j["retries"] + 1):
        when = dt.datetime.fromtimestamp(j["next"] + attempt * j["interval"]).astimezone()
        if when.utcoffset() != dt.timedelta(hours=8):
            raise ValueError("use a local UTC+8 calendar")
        times.add((when.month, when.day, when.hour, when.minute))
if not times:
    raise ValueError("nothing to schedule")
agent = dict(
    Label=label,
    ProgramArguments=[str(binary), "--workspace", str(base), "verify", "due"],
    WorkingDirectory=str(base),
    EnvironmentVariables=dict(PATH=str(node.parent) + ":/usr/bin:/bin", HOME=str(Path.home())),
    StartCalendarInterval=[dict(zip(("Month", "Day", "Hour", "Minute"), t)) for t in sorted(times)],
    ProcessType="Background",
    StandardOutPath=str(base / "checks.log"),
    StandardErrorPath=str(base / "alerts.log"),
    Umask=0o077,
)
plistlib.dump(agent, sys.stdout.buffer)
