//! Optional readback from an already open Chrome home tab. No login, navigation or clicks.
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
pub(super) fn read_home(_: &schedule::Task) -> Option<Record> {
    None
}

#[cfg(target_os = "macos")]
pub(super) fn read_home(task: &schedule::Task) -> Option<Record> {
    use std::process::{Command, Stdio};
    let code = include_str!("../../../extensions/wechat/publication.mjs")
        .replace("export function", "function");
    let args = serde_json::json!({"brand":task.brand,"title":task.title,"at":task.at});
    let js = format!("(()=>{{{code}\nreturn inspectPublication({args},true)}})()");
    let mut file = tempfile::NamedTempFile::new().ok()?;
    file.write_all(js.as_bytes()).ok()?;
    let script = r#"on run argv
      set sourceText to read (POSIX file (item 1 of argv)) as «class utf8»
      if application "Google Chrome" is not running then return ""
      with timeout of 8 seconds
        tell application "Google Chrome"
          set results to ""
          repeat with w in windows
            repeat with t in tabs of w
              if URL of t starts with "https://mp.weixin.qq.com/cgi-bin/home" then
                set v to execute t javascript sourceText
                if v starts with "{" then set results to results & v & linefeed
              end if
            end repeat
          end repeat
          return results
        end tell
      end timeout
    end run"#;
    let child = Command::new("/usr/bin/osascript")
        .args(["-e", script])
        .arg(file.path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    let output = child.wait_with_output().ok()?;
    if !output.status.success() {
        return None;
    }
    let mut record = None;
    for line in output
        .stdout
        .split(|b| *b == b'\n')
        .filter(|s| !s.is_empty())
    {
        let item: Record = serde_json::from_slice(line).ok()?;
        if !motepress_wechat::publication::public_url(&item.url)
            || schedule::stamp(&item.at)
                .ok()?
                .abs_diff(schedule::stamp(&task.at).ok()?)
                > 3600
            || record.as_ref().is_some_and(|r| r != &item)
        {
            return None;
        }
        record = Some(item);
    }
    record
}
