//! A projection of the workspace. Never serialize receipts, raw jobs or account aliases.
use anyhow::{Context, Result, ensure};
use motepress_core::{Article, check_id};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
use time::{
    OffsetDateTime, PrimitiveDateTime,
    macros::{format_description, offset},
};

pub fn file(root: &Path, rel: &str) -> Result<PathBuf> {
    let mut p = root.to_owned();
    for part in rel.split('/') {
        ensure!(
            !part.is_empty() && !part.starts_with('.') && !part.contains(['\\', ':']),
            "bad path"
        );
        p.push(part);
        ensure!(!p.is_symlink(), "linked file");
    }
    Ok(p)
}
pub fn bytes(root: &Path, rel: &str) -> Result<Vec<u8>> {
    let p = file(root, rel)?;
    ensure!(
        p.is_file() && p.metadata()?.len() <= 96 * 1024 * 1024,
        "missing or oversized file"
    );
    Ok(fs::read(p)?)
}
fn json(root: &Path, rel: &str) -> Result<Value> {
    Ok(serde_json::from_slice(&bytes(root, rel)?)?)
}
pub fn article(root: &Path, id: &str) -> Result<Article> {
    check_id(id)?;
    let a: Article = serde_json::from_slice(&bytes(root, &format!("articles/{id}.json"))?)?;
    a.check()?;
    ensure!(a.meta.id == id, "wrong article");
    Ok(a)
}
pub fn clock(t: i64) -> String {
    let Ok(dt) = OffsetDateTime::from_unix_timestamp(t) else {
        return String::new();
    };
    let Some(dt) = dt.checked_to_offset(offset!(+8)) else {
        return String::new();
    };
    format!("{} {:02}:{:02}", dt.date(), dt.hour(), dt.minute())
}
#[derive(Deserialize)]
struct Plan {
    schema: u8,
    id: String,
    title: String,
    brand: String,
    author: String,
    at: String,
    audience: String,
    source: String,
}
pub struct Entry {
    pub id: String,
    pub title: String,
    pub brand: String,
    pub author: String,
    pub at: String,
    pub audience: String,
    pub source: String,
    pub next: String,
    pub check: String,
    pub state: &'static str,
    pub count: usize,
    pub cover: Option<usize>,
    pub local: bool,
    pub channels: String,
    pub delivery: String,
    pub attempts: u64,
    pub checked: String,
    pub review: bool,
    pub booking: &'static str,
}
/// A valid next run may be the first check, a retry, or already due.
pub fn is_pending_check(status: &str) -> bool {
    matches!(status, "等待验收" | "等待复查" | "已到检查时间")
}

pub struct Catalog {
    pub rows: Vec<Entry>,
    pub invalid: usize,
    pub now: String,
}
fn channel_status(root: &Path, id: &str) -> Result<String> {
    let rel = format!("channels/{id}");
    let head = format!("{rel}/HEAD.json");
    if !file(root, &head)?.try_exists()? {
        return Ok("未同步".into());
    }
    let state = json(root, &head)?;
    for name in ["github", "wechat", "zola"] {
        let index: BTreeMap<String, String> =
            serde_json::from_value(state["current"][name].clone())?;
        ensure!(!index.is_empty(), "empty channel");
        let key = format!("{:x}", Sha256::digest(serde_json::to_vec(&index)?));
        for (path, hash) in index {
            let data = bytes(root, &format!("{rel}/{name}-{key}/{path}"))?;
            ensure!(
                format!("{:x}", Sha256::digest(data)) == hash,
                "modified output"
            );
        }
    }
    Ok(format!(
        "本地版本 {}",
        state["generation"].as_u64().context("missing generation")?
    ))
}
fn latest(root: &Path, id: &str) -> Result<Option<Value>> {
    latest_in(root, &format!("verification/{id}"), id)
}
fn latest_in(root: &Path, rel: &str, id: &str) -> Result<Option<Value>> {
    let dir = file(root, rel)?;
    if !dir.try_exists()? {
        return Ok(None);
    }
    let mut newest = None;
    for item in fs::read_dir(dir)? {
        let item = item?;
        if let Some(stamp) = item
            .file_name()
            .to_str()
            .and_then(|s| s.strip_prefix("check-"))
            .and_then(|s| s.parse::<u64>().ok())
        {
            newest = Some(stamp.max(newest.unwrap_or(0)));
        }
    }
    let Some(t) = newest else { return Ok(None) };
    let report = json(root, &format!("{rel}/check-{t}/report.json"))?;
    ensure!(
        report["id"] == id && report["checked_at"] == t,
        "wrong report"
    );
    Ok(Some(report))
}
/// Bind live counters to the exact published article behind the displayed review.
pub fn published_key(root: &Path, copies: &Path, row: &Entry) -> Result<String> {
    check_id(&row.id)?;
    ensure!(
        row.next.is_empty() && row.state == "已核对公开页",
        "not published"
    );
    let plan = json(root, &format!("schedules/{}.schedule.json", row.id))?;
    let job = json(root, &format!("verification/{}/job.json", row.id))?;
    ensure!(
        job["done"] == true && job["task"] == plan && job["chrome_home"] == true,
        "inactive"
    );
    let report = [
        latest(root, &row.id)?,
        latest_in(copies, &format!("rechecks/{}", row.id), &row.id)?,
    ]
    .into_iter()
    .flatten()
    .filter(|r| {
        r["plan"] == plan
            && r["page"]["identity"] == true
            && r["checked_at"].as_i64().map(clock).as_deref() == Some(row.checked.as_str())
    })
    .max_by_key(|r| r["checked_at"].as_i64())
    .context("no matching report")?;
    let url = report["url"].as_str().context("missing URL")?;
    Ok(format!("{:x}", Sha256::digest(url.as_bytes())))
}

fn metrics(r: &Value) -> String {
    if let Some(issue) = r["issue"].as_str() {
        return format!("需关注 · {issue}");
    }
    let mut fields = vec![];
    if let Some(n) = r["notification"]["notified"].as_u64() {
        let at = r["notification"]["observed_at"]
            .as_i64()
            .map(clock)
            .unwrap_or_else(|| "采样时间未知".into());
        fields.push(format!("微信后台 {at} · 已通知 {n} 人"));
        if let Some(f) = r["notification"]["failed"].as_u64() {
            fields.push(format!("失败 {f} 人"));
        }
    }
    if let Some(d) = r["delivery"]["delivered"].as_u64() {
        let at = r["delivery"]["observed_at"]
            .as_i64()
            .map(clock)
            .unwrap_or_else(|| "采样时间未知".into());
        fields.push(format!("送达记录 {at} · 送达 {d} 人"));
        if let Some(f) = r["delivery"]["failed"].as_u64() {
            fields.push(format!("送达失败 {f} 人"));
        }
    } else {
        fields.push("实际送达未核实".into());
    }
    fields.join(" · ")
}

/// Project a newer manual review only when its full plan still matches a completed job.
pub fn overlay(root: &Path, copies: &Path, row: &mut Entry) -> Result<()> {
    let id = &row.id;
    check_id(id)?;
    let Some(report) = latest_in(copies, &format!("rechecks/{id}"), id)? else {
        return Ok(());
    };
    let plan = json(root, &format!("schedules/{id}.schedule.json"))?;
    let job = json(root, &format!("verification/{id}/job.json"))?;
    let t = report["checked_at"].as_i64().context("invalid timestamp")?;
    if job["done"] != true
        || job["task"] != plan
        || report["plan"] != plan
        || t > OffsetDateTime::now_utc().unix_timestamp()
        || clock(t) < row.at
        || latest(root, id)?.is_some_and(|r| r["checked_at"].as_i64().unwrap_or_default() >= t)
    {
        return Ok(());
    }
    let ok = report["passed"] == true
        && report["page"]["ok"] == true
        && report["page"]["identity"] == true;
    row.checked = clock(t);
    row.delivery = metrics(&report);
    row.state = if report["page"]["identity"] == true {
        "已核对公开页"
    } else {
        "待核实"
    };
    row.review = !ok || row.channels == "文件异常" || row.check == "原稿信息不一致";
    row.check = if ok {
        "复验通过"
    } else {
        "复验待核实"
    }
    .into();
    Ok(())
}
pub fn entry(root: &Path, library: &Path, id: String, now: &str) -> Result<Entry> {
    let plan_path = format!("schedules/{id}.schedule.json");
    let raw = if file(root, &plan_path)?.try_exists()? {
        json(root, &plan_path)?
    } else {
        Value::Null
    };
    let a = if file(library, &format!("articles/{id}.json"))?.try_exists()? {
        Some(article(library, &id)?)
    } else {
        None
    };
    let p = if raw.is_null() {
        let m = &a.as_ref().context("missing article")?.meta;
        Plan {
            schema: 2,
            id: id.clone(),
            title: m.title.clone(),
            author: m.author.clone(),
            brand: m.brand.clone(),
            at: String::new(),
            audience: String::new(),
            source: String::new(),
        }
    } else {
        let p: Plan = serde_json::from_value(raw.clone())?;
        PrimitiveDateTime::parse(
            &p.at,
            format_description!("[year]-[month]-[day] [hour]:[minute]"),
        )?;
        ensure!(p.at.len() == 16 && p.at.is_ascii(), "bad time");
        p
    };
    ensure!(p.id == id && p.schema == 2, "invalid plan");
    let mismatch = a.as_ref().is_some_and(|a| {
        a.meta.title != p.title || a.meta.brand != p.brand || a.meta.author != p.author
    });
    let mut review = mismatch;
    let channels = channel_status(library, &id).unwrap_or_else(|_| {
        review = true;
        "文件异常".into()
    });
    let mut check = "未配置".to_string();
    let mut delivery = "暂无送达数据".to_string();
    let mut next = String::new();
    let mut attempts = 0;
    let mut checked = String::new();
    if !p.at.is_empty() {
        check = "未注册验收".into();
    }
    let mut state = if p.at.is_empty() {
        "未排期"
    } else if p.at.as_str() > now {
        "已排期"
    } else {
        "待核实"
    };
    let job_path = format!("verification/{id}/job.json");
    if file(root, &job_path)?.try_exists()? {
        let job = json(root, &job_path)?;
        let done = job["done"].as_bool().context("bad job")?;
        attempts = job["attempts"].as_u64().context("bad count")?;
        if job["task"] != raw || raw.is_null() {
            check = "排期不一致".into();
            review = true;
        } else {
            if !done {
                next = clock(job["next"].as_i64().context("missing next")?);
                ensure!(next.len() == 16 && next >= p.at, "invalid time");
                check = if next.as_str() <= now {
                    "已到检查时间"
                } else if attempts == 0 {
                    "等待验收"
                } else {
                    "等待复查"
                }
                .into();
            }
            match latest(root, &id) {
                Err(_) => {
                    if done {
                        check = "报告读取失败".into();
                    } else {
                        delivery = "上次验收报告读取失败".into();
                    }
                    review = true;
                }
                Ok(Some(r))
                    if r["plan"] == raw
                        && r["checked_at"]
                            .as_i64()
                            .map(clock)
                            .is_some_and(|s| s >= p.at && s.as_str() <= now) =>
                {
                    checked = clock(r["checked_at"].as_i64().context("missing timestamp")?);
                    if r["page"]["identity"] == true {
                        state = "已核对公开页";
                    }
                    if done {
                        check = if r["passed"] == true {
                            "验收通过"
                        } else {
                            "需复核"
                        }
                        .into();
                    }
                    review |= r["passed"] != true;
                    delivery = metrics(&r);
                    review |= r["delivery"]["failed"].as_u64().unwrap_or_default() > 0
                        || r["notification"]["failed"].as_u64().unwrap_or_default() > 0;
                }
                _ if done || attempts > 0 => {
                    if done {
                        check = "缺少有效报告".into();
                    } else {
                        delivery = "上次验收缺少有效报告".into();
                    }
                    review = true;
                }
                _ => {}
            }
        }
    }
    if !next.is_empty() && next.as_str() < now {
        review = true;
    }
    if mismatch {
        check = "原稿信息不一致".into();
    }
    if !is_pending_check(&check) {
        next.clear();
    }
    let source = url::Url::parse(&p.source)
        .ok()
        .filter(|u| {
            u.scheme() == "https"
                && u.username().is_empty()
                && u.password().is_none()
                && u.query().is_none()
                && u.fragment().is_none()
        })
        .map(|u| u.to_string())
        .unwrap_or_default();
    let audience = match p.audience.as_str() {
        "all" => "全部关注用户",
        "none" => "不通知",
        s if s.starts_with("group:") => "分组通知",
        _ => "未设置",
    }
    .to_string();
    let cover = a.as_ref().and_then(|a| {
        a.assets
            .keys()
            .position(|k| Some(k) == a.meta.cover.as_ref())
    });
    Ok(Entry {
        id,
        title: p.title,
        author: p.author,
        brand: p.brand,
        at: p.at,
        audience,
        source,
        next,
        check,
        state,
        count: a.as_ref().map_or(0, |a| a.assets.len()),
        cover,
        local: a.is_some(),
        channels,
        delivery,
        attempts,
        checked,
        review,
        booking: "仅本地记录",
    })
}
pub fn load(root: &Path, library: &Path) -> Result<Catalog> {
    ensure!(root.is_dir() && library.is_dir(), "workspace unavailable");
    let now = clock(OffsetDateTime::now_utc().unix_timestamp());
    let mut ids = BTreeSet::new();
    let mut invalid = 0;
    for (dir, suffix) in [("articles", ".json"), ("schedules", ".schedule.json")] {
        let path = file(if dir == "articles" { library } else { root }, dir)?;
        if !path.try_exists()? {
            continue;
        }
        for item in fs::read_dir(path)? {
            let item = item?;
            let name = item.file_name();
            if let Some(id) = name.to_str().and_then(|s| s.strip_suffix(suffix)) {
                if check_id(id).is_ok() {
                    ids.insert(id.to_owned());
                } else {
                    invalid += 1;
                }
            }
        }
    }
    let mut rows = vec![];
    for id in ids {
        match entry(root, library, id, &now) {
            Ok(row) => rows.push(row),
            Err(_) => invalid += 1,
        }
    }
    rows.sort_by_key(|r| (r.at.is_empty(), r.at.clone()));
    Ok(Catalog { rows, invalid, now })
}

#[test]
fn notification_is_not_delivery() {
    let r = serde_json::json!({"notification":{"notified":3,"failed":0},"home":{"reading":7}});
    let label = metrics(&r);
    assert!(
        label.contains("已通知 3 人")
            && label.contains("失败 0 人")
            && !label.contains("阅读 7")
            && label.contains("实际送达未核实")
    );
}

#[test]
fn verification_state_across_midnight() -> Result<()> {
    use serde_json::json;
    let t = tempfile::tempdir()?;
    let root = t.path();
    fs::create_dir(root.join("schedules"))?;
    let dir = root.join("verification/demo");
    fs::create_dir_all(&dir)?;
    let plan = json!({
        "id":"demo","schema":2,"title":"Example","author":"Author",
        "brand":"Test","at":"2026-01-01 23:59","audience":"all","source":""
    });
    fs::write(root.join("schedules/demo.schedule.json"), plan.to_string())?;
    let entry = |now| crate::entry(root, root, "demo".into(), now);
    assert_eq!(entry("2026-01-01 23:58")?.check, "未注册验收");
    let next = PrimitiveDateTime::parse(
        "2026-01-02 00:04",
        format_description!("[year]-[month]-[day] [hour]:[minute]"),
    )?
    .assume_offset(time::macros::offset!(+8))
    .unix_timestamp();
    let mut job = json!({"task":plan,"next":next,"done":false,"attempts":0});
    let write_job = |job: &Value| fs::write(dir.join("job.json"), job.to_string());
    write_job(&job)?;
    let initial = entry("2026-01-01 23:58")?;
    assert_eq!(
        (initial.state, initial.check.as_str()),
        ("已排期", "等待验收")
    );
    let due = entry("2026-01-02 00:04")?;
    assert_eq!((due.state, due.check.as_str()), ("待核实", "已到检查时间"));
    assert!(is_pending_check(&due.check));
    job["attempts"] = json!(1);
    job["next"] = json!(next + 300);
    write_job(&job)?;
    let report = dir.join(format!("check-{next}"));
    fs::create_dir(&report)?;
    let mut evidence = json!({"id":"demo","checked_at":next,"plan":plan,"passed":false});
    fs::write(report.join("report.json"), evidence.to_string())?;
    let retry = entry("2026-01-02 00:05")?;
    assert_eq!(retry.check, "等待复查");
    assert!(is_pending_check(&retry.check));
    evidence["plan"]["title"] = json!("Stale");
    evidence["page"] = json!({"identity":true});
    fs::write(report.join("report.json"), evidence.to_string())?;
    let stale = entry("2026-01-02 00:05")?;
    assert_eq!((stale.state, stale.check.as_str()), ("待核实", "等待复查"));
    assert!(stale.review && is_pending_check(&stale.check));
    assert_eq!(stale.delivery, "上次验收缺少有效报告");
    job["done"] = json!(true);
    write_job(&job)?;
    let finished = entry("2026-01-02 00:10")?;
    assert_eq!(finished.check, "缺少有效报告");
    assert!(!is_pending_check(&finished.check));
    Ok(())
}
