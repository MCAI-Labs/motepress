"""Local maintenance. No remote credentials, browser commands or scheduler edits."""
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


def migrate(vault,name):
    """Openable copy. Keep the source snapshot intact and turn off live access."""
    restore(vault,name,False)
    source=vault/name
    meta=json.loads((source/"manifest.json").read_text())
    out=vault/("workspace-%d" % time.time_ns())
    check(not out.exists(),"目标已存在")
    with tempfile.TemporaryDirectory(dir=vault) as tmp:
        stage=Path(tmp)/"workspace"
        check(copy_verified(source/"data",stage)==meta["files"],"迁移时内容变化")
        check((stage/"drafts").is_dir(),"缺少文章目录")
        for key in ("articles","schedules","verification"):
            (stage/key).mkdir(exist_ok=True)
        settings=stage/"drafts/settings"
        settings.mkdir(exist_ok=True)
        (settings/"wechat.json").write_text("null")
        (settings/"account-list.json").write_text("{}")
        (settings/"auto-backup.json").write_text("false")
        profile=dict(workspace=str(out),library=str(out),drafts=str(out/"drafts"))
        (stage/"desktop.json").write_text(json.dumps(profile))
        stage.rename(out)
    return "已创建独立工作区，未启用微信写入、备份或定时服务 "+str(out/"desktop.json")


def preference(drafts):
    folder=drafts/"settings"
    path=folder/"auto-backup.json"
    check(not folder.is_symlink() and not path.is_symlink(),"备份设置路径异常")
    return path


def enabled(drafts):
    path=preference(drafts)
    return path.exists() and json.loads(path.read_bytes()) is True


def switch(drafts):
    value=not enabled(drafts)
    path=preference(drafts)
    path.parent.mkdir(exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent,delete=False) as f:
        f.write(json.dumps(value).encode())
    os.replace(f.name,path)
    return "每日自动备份已"+("开启" if value else "关闭")


def due(vault,drafts,now):
    if not enabled(drafts):
        return False
    for snap in snapshots(vault):
        if time.localtime(snap.stat().st_mtime)[:3]==time.localtime(now)[:3]:
            try:
                restore(vault,snap.name,False)
                return False
            except (ValueError, OSError,KeyError):
                continue
    return True


def control(*args):
    return subprocess.run(["/bin/launchctl", *args], capture_output=True, text=True, timeout=10)


def version_of(exe):
    info = exe.parents[1] / "Info.plist"
    return plistlib.loads(info.read_bytes()).get("CFBundleShortVersionString", "未知") if info.is_file() else "未打包"


def read_bytes(path):
    check(path.resolve(strict=True) == path and path.is_file(), "文件缺失或路径异常")
    return path.read_bytes()


def next_daily(now):
    from datetime import datetime, timedelta
    dt = datetime.fromtimestamp(now)
    due = dt.replace(hour=9, minute=0, second=0, microsecond=0)
    if due <= dt:
        due += timedelta(days=1)
    return due.strftime("%m-%d %H:%M")


def progress(drafts):
    path = drafts / "analytics/official/agent.json"
    if not path.exists():
        return None, "暂无补偿运行记录"
    row = json.loads(read_bytes(path))
    stamp = lambda t: time.strftime("%m-%d %H:%M", time.localtime(t))
    retry = "成功" if row["ok"] else "失败 · 最早重试 " + stamp(row["retry"])
    return row, "后台最近完成 %s · 第 %d 次 · %s" % (stamp(row["finished"]), row["attempts"], retry)


def verify_gate(workspace, drafts):
    roots = [workspace]
    handoffs = drafts / "handoffs"
    if handoffs.exists():
        check(handoffs.resolve() == handoffs, "交接目录异常")
        roots.extend(p for p in handoffs.iterdir() if p.name != ".DS_Store")
    passed = 0
    for root in roots:
        plans = {p.name[:-len(".schedule.json")] for p in (root/"schedules").glob("*.schedule.json")}
        jobs = {p.parent.name for p in (root/"verification").glob("*/job.json")}
        check(plans and plans == jobs, "排期和任务不完整，保留旧服务")
        for key in sorted(jobs):
            plan = json.loads(read_bytes(root/"schedules"/(key+".schedule.json")))
            folder = root/"verification"/key
            job = json.loads(read_bytes(folder/"job.json"))
            check(plan["id"] == key and job["task"] == plan, "验收任务与排期不符")
            check(job["done"] is True and job["attempts"] > 0, key+" 等待验收，保留旧服务")
            reports = [folder/"latest.md", drafts/"rechecks"/key/"latest.md"]
            valid = []
            for report in reports:
                if not report.exists():
                    continue
                lines = read_bytes(report).decode().splitlines()
                check(len(lines) >= 3 and lines[2].startswith("计划于北京时间 "+plan["at"]+" 发表。核验时间 "),
                      key+" 报告时间不匹配")
                stamp = lines[2].split("核验时间 ")[1]
                checked = time.strptime(stamp, "%Y-%m-%d %H:%M:%S UTC+8。")
                check(checked >= time.strptime(plan["at"], "%Y-%m-%d %H:%M"), "报告早于排期")
                valid.append((checked, lines[0] == "# "+plan["title"]+" · 通过"))
            check(valid and all(ok for t, ok in valid if t == max(x[0] for x in valid)),
                  key+" 需复核，保留旧服务")
            passed += 1
    return passed


def legacy_config(workspace, drafts):
    exe = drafts.parent / "MotePress.app/Contents/MacOS/motepress-desktop"
    cfg = agent(exe, workspace, drafts, recovery=False)
    cfg.update(Label="org.mcai-labs.motepress.analytics", RunAtLoad=True,
               StartCalendarInterval=[dict(Minute=m) for m in (0, 15, 30, 45)])
    return cfg


def import_history(drafts, content, saved):
    import sqlite3
    from contextlib import closing
    path = drafts/"analytics/official/stats.sqlite3"
    check(path.resolve(strict=True) == path, "统计路径异常")
    with closing(sqlite3.connect(path.as_uri()+"?mode=rw", uri=True)) as db:
        db.execute("PRAGMA trusted_schema=OFF")
        check(db.execute("PRAGMA quick_check").fetchone() == ("ok",), "统计库异常")
        with closing(sqlite3.connect(saved/"stats.sqlite3")) as copy:
            db.backup(copy)
            check(copy.execute("PRAGMA quick_check").fetchone() == ("ok",), "统计备份异常")
        with db:
            for article, series in json.loads(content).items():
                for stamp, point in series["samples"].items():
                    key = (article, int(stamp))
                    db.execute("INSERT OR IGNORE INTO legacy VALUES(?,?,?)", (*key, json.dumps(point)))
                    row = db.execute("SELECT point FROM legacy WHERE article=? AND stamp=?", key).fetchone()
                    check(row and json.loads(row[0]) == point, "历史记录冲突，保留旧服务")


def migration(workspace, drafts, home, run, apply=False):
    folder = home / "Library/LaunchAgents"
    old = folder / "org.mcai-labs.motepress.analytics.plist"
    if not old.exists() and not old.is_symlink():
        return "旧采集 · 无旧配置"
    data = read_bytes(old)
    check(not any(p.is_symlink() for p in [workspace, drafts, folder]), "目录异常")
    cfg = legacy_config(workspace, drafts)
    check(plistlib.loads(data) == cfg and version_of(Path(cfg["ProgramArguments"][0])) == "0.8.29", "旧采集身份不符，保留原件")
    target = "gui/%d/%s" % (os.getuid(), cfg["Label"])
    probe = run("print", target)
    check(probe.returncode == 0 and str(old) in probe.stdout and cfg["ProgramArguments"][0] in probe.stdout,
          "旧采集未加载或身份不符")
    passed = verify_gate(workspace, drafts)
    row, _ = progress(drafts)
    check(row and row["ok"] is True and 0 <= time.time()-row["finished"] < 36*3600,
          "请先确认新版后台采集成功")
    check(read_bytes(drafts/"analytics/official/status.txt").strip().endswith(b" OK"), "最近同步失败")
    if not apply:
        return "旧采集 · %d 项验收通过，可备份停用" % passed
    check("state = running" not in probe.stdout, "旧采集正在运行")
    import fcntl
    with tempfile.TemporaryDirectory(dir=folder) as tmp:
        vault = drafts.parent / (drafts.name+"-backups")
        check(not vault.is_symlink(), "备份目录异常")
        vault.mkdir(mode=0o700, exist_ok=True)
        saved = Path(tempfile.mkdtemp(prefix="legacy-", dir=vault))
        (saved/old.name).write_bytes(data)
        check(read_bytes(saved/old.name) == data, "配置备份失败")
        history = drafts/"analytics/history.json"
        with old.open("rb") as fp:
            fcntl.flock(fp, fcntl.LOCK_EX | fcntl.LOCK_NB)
            content = read_bytes(history)
            (saved/history.name).write_bytes(content)
            check(read_bytes(saved/history.name) == content and read_bytes(old) == data, "备份校验失败")
            import_history(drafts, content, saved)
            verify_gate(workspace, drafts)
            current = run("print", target)
            check(current.returncode == 0 and str(old) in current.stdout and "state = not running" in current.stdout
                  and cfg["ProgramArguments"][0] in current.stdout and read_bytes(history) == content
                  and read_bytes(old) == data, "旧服务或历史已变化，未停用")
            check(run("bootout", target).returncode == 0, "旧采集停用失败")
            try:
                check(run("print", target).returncode == 113, "未确认旧采集已停止")
                check(read_bytes(old) == data and read_bytes(history) == content, "文件已变化")
                old.rename(Path(tmp)/old.name)
            except Exception:
                if old.exists() and read_bytes(old) == data:
                    run("bootstrap", target.rsplit("/",1)[0], str(old))
                raise
    return "旧采集已停用，历史及验收保留。备份 "+str(saved)


def compatibility(exe, bundled):
    if bundled is None:
        return ""
    try:
        def sha(path):
            check(path.is_file() and path.resolve(strict=True) == path, "路径异常")
            h = hashlib.sha256()
            with path.open("rb") as stream:
                for chunk in iter(lambda: stream.read(1024*1024), b""):
                    h.update(chunk)
            return h.digest()
        return " · 与桌面同构建" if sha(exe) == sha(bundled) else " · 构建不同，升级前检查兼容性"
    except (OSError, ValueError):
        return " · 组件身份未知"


def dashboard(workspace, drafts, home, run, bundled=None):
    out = []
    folder = home / "Library/LaunchAgents"
    for path in sorted(folder.glob("org.mcai-labs.motepress.*.plist")):
        try:
            config = plistlib.loads(read_bytes(path))
            args = config["ProgramArguments"]
            label = config["Label"]
            if label+".plist" != path.name:
                continue
            if label.endswith(".analytics") and str(drafts) in args and str(workspace) in args:
                name = "旧版采集 v"+version_of(Path(args[0]))
            elif "verify" in args and (str(workspace) in args or any(a.startswith(str(drafts/"handoffs")+"/") for a in args)):
                name = "自动验收 · "+label.rsplit(".", 1)[-1]+compatibility(Path(args[0]), bundled)
            else:
                continue
            probe = run("print", "gui/%d/%s" % (os.getuid(), label))
            state = "已加载" if probe.returncode == 0 and str(path) in probe.stdout else "未确认加载"
            last = re.search(r"last exit code = (-?\d+)", probe.stdout)
            health = " · 尚无退出记录"
            if last:
                health = " · 上次退出码 " + last[1]
                if last[1] != "0":
                    health += "（需检查）"
            out.append(name + " · " + state + health)
        except (ValueError, OSError, KeyError, IndexError, TypeError, plistlib.InvalidFileException):
            out.append("后台配置读取异常")
    try:
        if any(s.startswith("旧版采集") for s in out):
            out.append(migration(workspace, drafts, home, run))
        else:
            out.append("旧版采集 · 未发现旧配置")
            try:
                out.append("验收全部通过 · %d 项" % verify_gate(workspace, drafts))
            except ValueError as err:
                out.append(str(err).removesuffix("，保留旧服务") if type(err) == ValueError else "验收记录异常")
            except (KeyError, OSError, IndexError, TypeError):
                out.append("验收记录异常")
    except ValueError as err:
        out.append(str(err) if type(err) == ValueError else "旧服务资料异常，保留原件")
    except (KeyError, OSError, IndexError, TypeError, plistlib.InvalidFileException):
        out.append("迁移条件未确认，保留旧服务")
    return "\n".join(out)


def service(op, exe, workspace, drafts, home, run=control):
    label = "org.mcai-labs.motepress.official"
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
    if op == "status" and (str(workspace) not in config["ProgramArguments"] or str(drafts) not in config["ProgramArguments"]):
        return "当前副本未注册官方代理 · 其他工作区的代理保持独立"
    old = config == agent(binary, workspace, drafts, recovery=False)
    allowed = [exe, drafts.parent / "MotePress.app/Contents/MacOS/motepress-desktop"]
    if op == "status":
        allowed.append(drafts.parent/"desktop/MotePress.app/Contents/MacOS/motepress-desktop")
    check(binary in allowed
          and (old or config == agent(binary, workspace, drafts)), "代理版本或目录不匹配，未操作")
    if loaded:
        check(str(plist) in probe.stdout and str(binary) in probe.stdout, "已加载的代理身份不匹配")
    if op == "upgrade":
        check(old and not loaded and probe.returncode == 113 and exe == binary,
              "需要暂停旧版官方统计并使用同路径的新版应用")
        original = read_bytes(plist)
        check(plistlib.loads(original) == config, "配置已变化")
        with tempfile.TemporaryDirectory(dir=folder) as tmp:
            new = Path(tmp)/"new"
            new.write_bytes(plistlib.dumps(agent(exe, workspace, drafts)))
            saved = folder/(plist.name+".previous-"+str(time.time_ns()))
            with saved.open("xb") as fp:
                fp.write(original)
            check(read_bytes(saved) == read_bytes(plist) == original and run("print", target).returncode == 113, "备份不匹配")
            new.replace(plist)
        return "已备份并升级官方配置，请点击启动采集"
    if op == "retire":
        check(not old and loaded and exe == binary and "--if-due" in probe.stdout
              and "state = not running" in probe.stdout,
              "请先启用新版补偿代理")
        import fcntl
        lock = drafts/"analytics/official/sync.lock"
        check(lock.resolve(strict=True) == lock, "统计锁异常")
        with lock.open("r+b") as fp:
            fcntl.flock(fp, fcntl.LOCK_EX | fcntl.LOCK_NB)
            return migration(workspace, drafts, home, run, True)
    if op == "start":
        check(not loaded and run("bootstrap", domain, str(plist)).returncode == 0, "无法启动或已启动")
        check(run("print", target).returncode == 0, "未确认加载")
        return "已加载，每日 09:00 同步"
    if op == "stop":
        check(loaded and "state = running" not in probe.stdout, "代理未加载或正在采集")
        check(run("bootout", target).returncode == 0, "停用失败")
        check(run("print", target).returncode != 0, "尚未停止")
        return "本次登录已停用，保留配置，重新登录后可自动加载"
    check(op == "status", "已安装，禁止覆盖")
    fields = [s.strip() for s in probe.stdout.splitlines()
              if s.startswith("\t") and not s.startswith("\t\t") and s.strip().startswith(("runs =", "last exit code =", "state ="))]
    mode = "仅定时 · 可升级" if old else "登录及唤醒补偿"
    due = "下次计划 "+next_daily(time.time()) if loaded else "暂无计划"
    return "官方统计 v%s · %s · %s · %s    %s" % (
        version_of(binary), "已加载" if loaded else "未加载", mode, due, "  ".join(fields[:3]).replace("state = not running","空闲").replace("state = running","采集中").replace("runs =","运行次数").replace("last exit code =","退出码"))


def main(args):
    op, binary, root, lib, copies, version, choice, receipts = args
    exe, workspace, library, drafts = map(Path, (binary, root, lib, copies))
    vault = drafts.parent / (drafts.name + "-backups")
    check(not vault.is_symlink(), "备份路径异常")
    if op == "list":
        note = "备份位置 " + str(vault)+" · 每日自动备份"+("已开启" if enabled(drafts) else "已关闭")
    elif op == "migrate":
        note=migrate(vault,choice)
    elif op == "switch":
        note=switch(drafts)
    elif op == "daily" and not due(vault,drafts,time.time()):
        note=""
    elif op in ("backup","daily"):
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
        except (ValueError, OSError, KeyError, IndexError, TypeError, plistlib.InvalidFileException):
            if op != "status":
                raise
            note = "代理与当前工作区不匹配或无法读取，请核对版本与路径"
        if op != "status":
            note += "\n计划每天 09:00 · 本机时区 · 仅加载时有效"
        status = drafts / "analytics/official/status.txt"
        if not any(p.is_symlink() for p in (status, status.parent, status.parent.parent)) and status.is_file():
            note += "\n最近同步 " + status.read_text()[:240]
        else:
            note += "\n请先在运营分析绑定账号并同步"
        if op == "status":
            try:
                note += "\n"+progress(drafts)[1]
            except (ValueError, OSError, KeyError, TypeError, OverflowError):
                note += "\n后台记录异常"
            note += "\n桌面 v"+version
            if note.startswith("官方统计 v") and not note.startswith("官方统计 v"+version+" "):
                note += " · 统计版本不同，保留原服务"
            note += "\n"+dashboard(workspace, drafts, Path.home(), control, exe.with_name("motepress"))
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
