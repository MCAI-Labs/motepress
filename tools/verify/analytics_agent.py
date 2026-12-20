"""Render a macOS user agent. No installation, verification or publishing commands."""
from pathlib import Path
import plistlib
import sys


def agent(binary, workspace, drafts):
    exe, root, output = (Path(p).resolve(strict=True) for p in (binary, workspace, drafts))
    if (exe.name != "motepress-desktop" or not exe.is_file()
            or not exe.with_name("motepress").is_file()
            or not (root / "schedules").is_dir() or not output.is_dir()
            or output == root or root in output.parents):
        raise ValueError("expected packaged Desktop, verification workspace and separate drafts")
    return dict(
        Label="org.mcai-labs.motepress.analytics",
        ProgramArguments=[str(exe), "--collect-daily", "--workspace", str(root),
                          "--drafts", str(output)],
        WorkingDirectory=str(output),
        EnvironmentVariables=dict(HOME=str(Path.home()), PATH="/usr/bin:/bin"),
        RunAtLoad=True,
        StartCalendarInterval=[dict(Minute=m) for m in (0, 15, 30, 45)],
        ProcessType="Background",
        Umask=0o077,
    )


if __name__ == "__main__":
    plistlib.dump(agent(*sys.argv[1:]), sys.stdout.buffer)
