"""Desktop-owned handoffs only. Never revise a shared verify-due agent."""
import datetime as dt
import fcntl
import hashlib
import json
import os
from pathlib import Path
import plistlib
import subprocess
import sys


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def launch(*args):
    return subprocess.run(["/bin/launchctl", *args], capture_output=True, timeout=10).returncode


def manage(root, article, binary, action, home, call=launch):
    require(root.name == article and root.parent.name == "handoffs"
            and root.resolve(strict=True) == root and article not in ("", ".", ".."), "交接目录异常")
    label = "org.mcai-labs.motepress.desktop." + hashlib.sha256(os.fsencode(root)).hexdigest()[:24]
    domain = f"gui/{os.getuid()}"
    service = domain + "/" + label
    directory = home / "Library/LaunchAgents"
    path = directory / (label + ".plist")
    require(not path.is_symlink(), "任务路径异常")
    exists = path.exists()
    if exists:
        agent = plistlib.loads(path.read_bytes())
        args = agent["ProgramArguments"]
        require(agent["Label"] == label and args[1:6] == ["--workspace", str(root), "verify",
                                                          "handoff-due", article], "任务归属不匹配")
    loaded = call("print", service) == 0
    if action == "status":
        state = ("已加载" if loaded else "已配置，未加载") if exists else ("检测到同名服务" if loaded else "未注册")
        job = json.loads((root / "verification" / article / "job.json").read_bytes())
        pending = dt.datetime.fromtimestamp(job["next"]).strftime("下次 %m-%d %H:%M")
        info = "已结束" if job["done"] else pending
        report = root / "verification" / article / "latest.md"
        if report.is_file():
            info += " · " + report.read_text().splitlines()[0][:100]
        return state + " · " + info + f" · 已执行 {job['attempts']} 次"
    if action == "remove":
        require(exists, "没有由本工作台注册的任务")
        if loaded:
            require(call("bootout", service) == 0, "未能卸载，保留原配置")
        path.unlink()
        return "已移除本机触发器，保留交接包与报告"
    require(action == "install" and not exists and not loaded, "已有任务，禁止重复注册")
    schedule = root / "schedules" / (article + ".schedule.json")
    job_path = root / "verification" / article / "job.json"
    require(all(f.resolve(strict=True) == f for f in (job_path, schedule)), "交接文件异常")
    data = schedule.read_bytes()
    job = json.loads(job_path.read_bytes())
    require(job["task"] == json.loads(data) and job["task"]["id"] == article and not job["done"]
            and job["chrome_home"] and job["account"] is None and job["attempts"] == 0, "请重新核对交接包")
    now = dt.datetime.now().astimezone()
    require(0 <= job["retries"] <= 10 and 60 <= job["interval"] <= 86400
            and job["interval"] % 60 == 0, "重试计划无效")
    times = []
    for i in range(job["retries"] + 1):
        when = dt.datetime.fromtimestamp(job["next"] + i*job["interval"]).astimezone()
        require(now < when < now + dt.timedelta(days=365) and when.second == 0
                and when.utcoffset() == dt.timedelta(hours=8), "需使用未来一年内的东八区整分钟时间")
        times.append(dict(Month=when.month, Day=when.day, Hour=when.hour, Minute=when.minute))
    args = [str(binary.resolve(strict=True)), "--workspace", str(root), "verify", "handoff-due",
            article, hashlib.sha256(data).hexdigest()]
    config = dict(Label=label, ProgramArguments=args, StartCalendarInterval=times, Umask=0o077,
                  StandardErrorPath=str(root / "alerts.log"), ProcessType="Background")
    directory.mkdir(parents=True, exist_ok=True)
    with path.open("xb") as f:
        plistlib.dump(config, f)
    try:
        require(call("bootstrap", domain, str(path)) == 0, "注册失败")
    except Exception:
        if call("print", service) != 0:
            path.unlink()
        raise
    require(call("print", service) == 0, "已保存配置，加载未核实")
    return "本机验收已注册，未提交微信预约"


if __name__ == "__main__":
    os.umask(0o077)
    try:
        root, article, binary, action = sys.argv[1:]
        root = Path(root).resolve(strict=True)
        with os.fdopen(os.open(root / ".desktop-agent.lock",
                os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600), "r+") as guard:
            fcntl.flock(guard, fcntl.LOCK_EX | fcntl.LOCK_NB)
            print(manage(root, article, Path(binary), action, Path.home()))
    except Exception as error:
        print(str(error) if type(error) is ValueError and str(error).startswith(("交接", "任务", "没有", "未能", "已有", "请", "重试", "需", "注册", "已保存")) else "无法管理任务，请检查交接包、权限或服务状态")
        sys.exit(1)
