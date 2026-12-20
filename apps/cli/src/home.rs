//! Read only the intended account. Refresh stale home pages at most once.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Record {
    pub url: String,
    pub at: String,
    pub delivered: Option<u64>,
    pub failed: Option<u64>,
    pub notified: Option<u64>,
    pub reading: Option<u64>,
    pub all: bool,
}

#[cfg(not(target_os = "macos"))]
pub(super) fn probe(_: &schedule::Task, _: &str) -> Result<String> {
    anyhow::bail!("仅支持 macOS Chrome")
}

#[cfg(target_os = "macos")]
pub(super) fn probe(task: &schedule::Task, mode: &str) -> Result<String> {
    use std::process::{Command, Stdio};
    let code = include_str!("../../../extensions/wechat/publication.mjs")
        .replace("export function", "function");
    let args = serde_json::json!({"brand":task.brand,"title":task.title,"at":task.at,"audience":task.audience});
    let js = format!("(()=>{{{code}\nreturn inspectHome({args},'{mode}')}})()");
    let mut file = tempfile::NamedTempFile::new()?;
    file.write_all(js.as_bytes())?;
    let script = r#"on run argv
      set sourceText to read (POSIX file (item 1 of argv)) as «class utf8»
      if application "Google Chrome" is not running then return "offline"
      set answer to "absent"
      -- Allow time for the first macOS permission prompt, separate from page reads.
      with timeout of 60 seconds
        tell application "Google Chrome" to count windows
      end timeout
      with timeout of 8 seconds
        tell application "Google Chrome"
          repeat with w in windows
            repeat with t in tabs of w
              if URL of t starts with "https://mp.weixin.qq.com/cgi-bin/home" then
                set v to execute t javascript sourceText
                if v is "stale" then
                  set v to execute t javascript ("(() => { if (" & sourceText & " === 'stale') {location.reload();return 'loading'} return 'skip'})()")
                  delay 0.5
                  repeat 16 times
                    if URL of t does not start with "https://mp.weixin.qq.com/cgi-bin/home" then return "absent"
                    try
                      set v to execute t javascript sourceText
                    end try
                    if v is not "loading" and v is not "stale" and v is not "missing" then exit repeat
                    delay 0.35
                  end repeat
                end if
                if v is not "skip" and v is not "foreign" then
                  if answer is not "absent" and answer is not v then return "ambiguous"
                  set answer to v
                end if
              end if
            end repeat
          end repeat
          return answer
        end tell
      end timeout
    end run"#;
    let mut child = Command::new("/usr/bin/osascript")
        .args(["-e", script])
        .arg(file.path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let start = std::time::Instant::now();
    while child.try_wait()?.is_none() {
        if start.elapsed().as_secs() >= 80 {
            let _ = child.kill();
            let _ = child.wait();
            anyhow::bail!("Chrome 读取超时，请检查系统授权弹窗")
        }
        std::thread::sleep(std::time::Duration::from_millis(80));
    }
    let output = child.wait_with_output()?;
    if !output.status.success() {
        anyhow::bail!(
            "{}",
            automation_error(&String::from_utf8_lossy(&output.stderr))
        )
    }
    let s = String::from_utf8(output.stdout)?.trim().to_owned();
    Ok(s)
}

pub(super) fn explain(s: &str) -> &'static str {
    match s {
        "ready" => "已连接目标账号首页",
        "offline" => "请启动 Chrome",
        "absent" | "foreign" | "skip" => "请登录目标账号并打开公众号首页",
        "stale" | "loading" => "首页尚未更新，请稍后重试",
        "missing" => "未找到匹配记录，请核对首页，勿重复提交",
        "ambiguous" => "记录不唯一或页面数据冲突",
        "time" => "同名预约时间不一致",
        "scope" => "通知设置不匹配或无法核验",
        "unknown" => "时间匹配，已开启通知，范围未核实",
        "quiet" => "预约时间匹配，未开启通知",
        "all" => "预约时间匹配，已开启全员通知",
        _ => "首页读取异常，请检查 Chrome 权限",
    }
}

pub(super) fn read_home(task: &schedule::Task) -> Result<Record> {
    read_record(task, "published")
}

pub(super) fn read_metrics(task: &schedule::Task) -> Result<Record> {
    read_record(task, "metrics")
}

fn read_record(task: &schedule::Task, mode: &str) -> Result<Record> {
    let s = probe(task, mode)?;
    ensure!(s.starts_with('{'), "{}", explain(&s));
    let item: Record = serde_json::from_str(&s).map_err(|_| anyhow::anyhow!("首页记录格式异常"))?;
    ensure!(
        motepress_wechat::publication::public_url(&item.url)
            && schedule::stamp(&item.at)?.abs_diff(schedule::stamp(&task.at)?) <= 3600,
        "公开链接或发表时间不匹配"
    );
    Ok(item)
}

#[cfg(any(target_os = "macos", test))]
fn automation_error(error: &str) -> &'static str {
    if error.contains("-1743") || error.contains("-1744") {
        "未获 Chrome 自动化权限，请检查系统设置中的自动化授权"
    } else if error.contains("-1712") {
        "Chrome 响应超时，请确认授权弹窗及浏览器状态"
    } else if error.contains("JavaScript") {
        "请在 Chrome 开发者菜单允许 Apple 事件执行 JavaScript"
    } else {
        "无法读取 Chrome，请检查自动化权限与 Apple Events JavaScript 设置"
    }
}

#[test]
fn automation_errors_are_specific_and_redacted() {
    for (raw, expected) in [
        ("(-1743)", "权限"),
        ("(-1744)", "权限"),
        ("(-1712)", "超时"),
        ("JavaScript", "开发者菜单"),
        ("other", "无法读取"),
    ] {
        let message = automation_error(&format!("secret {raw}"));
        assert!(message.contains(expected) && !message.contains("secret"));
    }
}
