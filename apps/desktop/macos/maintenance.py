"""Local maintenance. No remote credentials, browser commands or scheduler edits."""
import datetime
import hashlib
import json
import os
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile
import time


def check(ok, reason):
    if not ok:
        raise ValueError(reason)


def inventory(root):
    result = {}
    for parent, dirs, files in os.walk(root, onerror=raise_io):
        for name in dirs + files:
            path = Path(parent) / name
            check(not path.is_symlink(), "检测到符号链接，已停止")
            if name in dirs:
                continue
            check(path.is_file(), "存在特殊文件")
            digest = hashlib.sha256()
            with path.open("rb") as stream:
                for block in iter(lambda: stream.read(1024 * 1024), b""):
                    digest.update(block)
            result[str(path.relative_to(root))] = digest.hexdigest()
    return result


def raise_io(error):
    raise error


def copy_verified(src, dest):
    check(src.is_dir() and not src.is_symlink(), "源目录异常")
    before = inventory(src)
    shutil.copytree(src, dest, symlinks=True)
    check(before == inventory(dest) == inventory(src), "复制期间内容变化，请重试")
    return before


def snapshots(vault):
    return sorted((p for p in vault.glob("snapshot-*") if p.is_dir()
                   and not p.is_symlink() and re.fullmatch("snapshot-[0-9]+", p.name)), reverse=True)


def backup(vault, roots, version):
    check(not vault.is_symlink(), "备份位置异常")
    vault.mkdir(mode=0o700, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=vault) as tmp:
        stage = Path(tmp) / "stage"
        stage.mkdir()
        manifests = {}
        for key, path in roots.items():
            check(path != vault and path not in vault.parents, "备份目录必须独立")
            manifests[key] = copy_verified(path, stage / "data" / key)
        for key, path in roots.items():
            check(inventory(path) == manifests[key], "备份期间数据变化，请重试")
        meta = dict(version=version, files=inventory(stage / "data"))
        (stage / "manifest.json").write_text(json.dumps(meta, ensure_ascii=False))
        out = vault / ("snapshot-%d" % time.time_ns())
        stage.rename(out)
        return out


def restore(vault, name, write):
    check(not vault.is_symlink(), "备份位置异常")
    src = vault / name
    check(src in snapshots(vault), "请选择有效快照")
    manifest = src / "manifest.json"
    data = src / "data"
    check(not manifest.is_symlink() and not data.is_symlink(), "快照异常")
    meta = json.loads(manifest.read_text())
    check(data.is_dir() and inventory(data) == meta["files"], "校验失败，禁止恢复")
    note = "v%s · %d 个文件校验通过" % (meta["version"], len(meta["files"]))
    if write:
        with tempfile.TemporaryDirectory(dir=vault) as tmp:
            stage = Path(tmp) / "restore"
            check(copy_verified(data, stage) == meta["files"], "恢复副本异常")
            out = vault / ("restore-%d" % time.time_ns())
            stage.rename(out)
            note += "\n已恢复至独立目录 " + str(out)
    return note


def control(*args):
    return subprocess.run(["/bin/launchctl", *args], capture_output=True, text=True, timeout=10)


def version_of(exe):
    info = exe.parents[1] / "Info.plist"
    return plistlib.loads(info.read_bytes()).get("CFBundleShortVersionString", "未知") if info.is_file() else "未打包"


def service(op, exe, workspace, drafts, home, run=control):
    label = "org.mcai-labs.motepress.analytics"
    folder = home / "Library/LaunchAgents"
    plist = folder / (label + ".plist")
    domain = "gui/%d" % os.getuid()
    target = domain + "/" + label
    check(not plist.is_symlink() and not folder.is_symlink(), "代理目录异常")
    probe = run("print", target)
    loaded = probe.returncode == 0
    if not plist.exists():
        if op == "status":
            return "代理已加载但配置缺失" if loaded else "尚未安装采集服务"
        check(op == "install" and not loaded, "请先安装或核对服务")
        check(exe.parents[2].name == "MotePress.app", "需要打包应用")
        config = agent(exe, workspace, drafts)
        folder.mkdir(parents=True, exist_ok=True)
        with plist.open("xb") as fp:
            plistlib.dump(config, fp)
        return "已安装，尚未启动"
    config = plistlib.loads(plist.read_bytes())
    binary = Path(config["ProgramArguments"][0])
    check(binary in (exe, drafts.parent / "MotePress.app/Contents/MacOS/motepress-desktop")
          and config == agent(binary, workspace, drafts), "代理版本或目录不匹配，未操作")
    if loaded:
        check(str(plist) in probe.stdout and str(binary) in probe.stdout, "已加载的代理身份不匹配")
    if op == "start":
        check(not loaded and run("bootstrap", domain, str(plist)).returncode == 0, "无法启动或已启动")
        check(run("print", target).returncode == 0, "未确认加载")
        return "已加载，首次采样结果请刷新查看"
    if op == "stop":
        check(loaded and "state = running" not in probe.stdout, "代理未加载或正在采集")
        check(run("bootout", target).returncode == 0, "停用失败")
        check(run("print", target).returncode != 0, "尚未停止")
        return "本次登录已停用，保留配置，重新登录后可自动加载"
    check(op == "status", "已安装，禁止覆盖")
    fields = [s.strip() for s in probe.stdout.splitlines()
              if s.strip().startswith(("runs =", "last exit code =", "state ="))]
    return "采集程序 v%s · %s\n%s" % (version_of(binary), "已加载" if loaded else "未加载", "   ".join(fields[:3]))


def main(args):
    op, binary, root, lib, copies, version, choice, receipts = args
    exe, workspace, library, drafts = map(Path, (binary, root, lib, copies))
    vault = drafts.parent / (drafts.name + "-backups")
    check(not vault.is_symlink(), "备份路径异常")
    if op == "list":
        note = "备份位置 " + str(vault)
    elif op == "backup":
        roots = {"drafts": drafts}
        for path, keys in [(library, ("articles", "channels", "previews")),
                           (workspace, ("schedules", "verification"))]:
            for key in keys:
                if (path / key).exists():
                    roots[key] = path / key
        if receipts:
            roots["receipts"] = Path(receipts)
        if exe.parents[2].name == "MotePress.app":
            roots["MotePress.app"] = exe.parents[2]
        note = "已校验并备份 " + str(backup(vault, roots, version))
    elif op in ("verify", "restore"):
        note = restore(vault, choice, op == "restore")
    else:
        check(sys.platform == "darwin", "后台服务需要 macOS")
        try:
            note = service(op, exe, workspace, drafts, Path.home())
        except (ValueError, OSError, KeyError, IndexError, plistlib.InvalidFileException):
            if op != "status":
                raise
            note = "代理与当前工作区不匹配或无法读取，请核对版本与路径"
        now = datetime.datetime.now()
        next_run = now.replace(second=0, microsecond=0) + datetime.timedelta(minutes=15-now.minute % 15)
        note += "\n下个计划时段 " + next_run.strftime("%H:%M") + " · 仅加载时有效"
        log = drafts / "analytics" / "collection.log"
        if not log.parent.is_symlink() and not log.is_symlink() and log.is_file():
            with log.open("rb") as f:
                f.seek(max(0, log.stat().st_size-2048))
                events = [l for l in f.read().decode(errors="ignore").splitlines()
                          if re.fullmatch(r"[0-9 :\-]+ (OK|ERROR|SKIP)", l)]
            note += "\n" + "\n".join(events[-4:])
    print(json.dumps([note, [p.name for p in snapshots(vault)]]))


if __name__ == "__main__":
    os.umask(0o077)
    try:
        main(sys.argv[1:])
    except ValueError as e:
        print(str(e) if type(e) is ValueError and not str(e).isascii() else "配置或快照异常", file=sys.stderr)
        sys.exit(1)
    except Exception:
        print("操作失败，请检查路径、后台程序、权限及可用空间", file=sys.stderr)
        sys.exit(1)
