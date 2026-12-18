//! Optional readback of visible appointment rows. Never navigate or operate Chrome.
use crate::catalog::Catalog;
use serde::Deserialize;
use time::{Date, macros::format_description};

#[derive(Deserialize)]
struct Page {
    brand: String,
    rows: Vec<Row>,
}
#[derive(Deserialize)]
struct Row {
    title: String,
    at: String,
    status: String,
}

fn matches_time(expected: &str, shown: &str, today: &str) -> bool {
    let fmt = format_description!("[year]-[month]-[day]");
    let Some((day, hm)) = expected.split_once(' ') else {
        return false;
    };
    let Some((label, clock)) = shown.split_once(' ') else {
        return false;
    };
    let (Ok(date), Ok(now)) = (Date::parse(day, fmt), Date::parse(today, fmt)) else {
        return false;
    };
    let m = date.month() as u8;
    let d = date.day();
    hm == clock
        && (label == day
            || (label == "今天" && date == now)
            || (label == "明天" && now.next_day() == Some(date))
            || [format!("{m}月{d}日"), format!("{m:02}月{d:02}日")]
                .iter()
                .any(|s| {
                    (date.year() == now.year() && label == s)
                        || label == format!("{}年{s}", date.year())
                }))
}

fn apply(data: &mut Catalog, pages: &[Page]) {
    for e in &mut data.rows {
        if e.at.is_empty() {
            continue;
        }
        if e.state == "已核对公开页" {
            e.booking = "已核对公开页";
            continue;
        }
        if e.at <= data.now {
            e.booking = "已到计划时间";
            continue;
        }
        let pages: Vec<_> = pages
            .iter()
            .filter(|p| p.brand == e.brand && !p.brand.is_empty())
            .collect();
        let [page] = pages.as_slice() else {
            e.booking = "微信首页未核验";
            continue;
        };
        let rows: Vec<_> = page
            .rows
            .iter()
            .filter(|r| {
                !r.title.is_empty() && r.title.split_whitespace().eq(e.title.split_whitespace())
            })
            .collect();
        e.booking = match rows.as_slice() {
            [] => "首页未显示",
            [r] if !matches_time(&e.at, &r.at, &data.now[..10]) => {
                e.review = true;
                "预约时间待核对"
            }
            [r] if (e.audience == "不通知" && r.status == "未开启群发通知")
                || (matches!(e.audience.as_str(), "全部关注用户" | "分组通知")
                    && r.status == "已开启群发通知") =>
            {
                if e.audience == "不通知" {
                    "已预约 · 通知关"
                } else {
                    "已预约 · 通知开"
                }
            }
            [_] => {
                e.review = true;
                "通知待核对"
            }
            _ => {
                e.review = true;
                "同名预约待核对"
            }
        };
    }
}

pub fn read(data: &mut Catalog) {
    let raw = read_visible().unwrap_or_default();
    let pages = raw
        .lines()
        .filter_map(|s| serde_json::from_str(s).ok())
        .collect::<Vec<Page>>();
    apply(data, &pages);
}

#[cfg(not(target_os = "macos"))]
fn read_visible() -> Option<String> {
    None
}

#[cfg(target_os = "macos")]
fn read_visible() -> Option<String> {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let js = serde_json::to_string(include_str!("home.js")).ok()?;
    let script = format!(
        r#"if application "Google Chrome" is not running then return ""
 set results to ""
 set sourceText to {js}
 with timeout of 5 seconds
 tell application "Google Chrome"
 repeat with w in windows
 repeat with t in tabs of w
 if URL of t starts with "https://mp.weixin.qq.com/cgi-bin/home" then
 set v to execute t javascript sourceText
 if v starts with "{{" then set results to results & v & linefeed
 end if
 end repeat
 end repeat
 end tell
 end timeout
 return results"#
    );
    let mut child = Command::new("/usr/bin/osascript")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let sent = child.stdin.take()?.write_all(script.as_bytes());
    let out = child.wait_with_output().ok()?;
    sent.ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8(out.stdout).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn appointments_require_one_matching_visible_row() -> anyhow::Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        std::fs::create_dir(root.join("schedules"))?;
        let plan = serde_json::json!({"schema":2,"id":"DEMO","title":"Sample","author":"Writer","brand":"Demo","at":"2099-12-31 19:00","audience":"all","source":""});
        std::fs::write(root.join("schedules/DEMO.schedule.json"), plan.to_string())?;
        let mut data = crate::catalog::load(root, root)?;
        let row = || Row {
            title: " Sample ".into(),
            at: "2099-12-31 19:00".into(),
            status: "已开启群发通知".into(),
        };
        let mut page = Page {
            brand: "Demo".into(),
            rows: vec![row()],
        };
        apply(&mut data, std::slice::from_ref(&page));
        assert_eq!(data.rows[0].booking, "已预约 · 通知开");
        page.rows[0].status.clear();
        apply(&mut data, std::slice::from_ref(&page));
        assert_eq!(data.rows[0].booking, "通知待核对");
        page.rows.push(row());
        apply(&mut data, std::slice::from_ref(&page));
        assert_eq!(data.rows[0].booking, "同名预约待核对");
        page.brand = "Other".into();
        apply(&mut data, &[page]);
        assert_eq!(data.rows[0].booking, "微信首页未核验");
        Ok(())
    }
    #[test]
    fn compare_beijing_dates() {
        let t = "2026-12-20 20:00";
        for s in ["今天 20:00", "12月20日 20:00", "2026-12-20 20:00"] {
            assert!(matches_time(t, s, "2026-12-20"));
        }
        assert!(matches_time(t, "明天 20:00", "2026-12-19"));
        assert!(!matches_time(t, "今天 20:01", "2026-12-20"));
        assert!(!matches_time(t, "12月20日 20:00", "2027-12-20"));
    }
}
