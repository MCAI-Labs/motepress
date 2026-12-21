//! Local, explicit post-publication reads. No access to publishing or draft operations.
use super::*;
use motepress_wechat::{Byline, Plan, publication};
use schedule::{Task, stamp};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use time::OffsetDateTime;

#[derive(Subcommand)]
pub enum Command {
    /// Register a local check for an existing plan. Use a scheduler to invoke due.
    Schedule {
        id: String,
        #[arg(long)]
        article: Option<String>,
        #[arg(long)]
        after: Option<String>,
        #[arg(long)]
        account: Option<String>,
        /// Approved HTTPS origin for checking the original link.
        #[arg(long)]
        source_origin: Option<String>,
        /// Inspect matching home tabs on macOS, refreshing stale home data once.
        #[arg(long)]
        chrome_home: bool,
    },
    /// Look up a publication via the official API without launching Chrome or updating tasks.
    Publication {
        id: String,
        #[arg(long)]
        account: String,
    },
    /// Run a single check after the planned publication time.
    Run {
        id: String,
        #[arg(long)]
        url: Option<String>,
    },
    /// Recheck a completed plan from Chrome into a separate private output.
    Recheck {
        id: String,
        #[arg(long)]
        output: PathBuf,
    },
    /// Run pending checks once. Safe to invoke repeatedly.
    Due,
    /// Inspect the Chrome environment for one plan, without registering it.
    Doctor {
        id: String,
    },
    /// Read counters for a completed Chrome job, without opening the article.
    Metrics {
        id: String,
    },
    /// Compare one reservation against the signed-in home page.
    Calendar {
        id: String,
    },
    /// Single handoff only. Never scans other jobs.
    HandoffDue {
        id: String,
        digest: String,
    },
    List,
    Report {
        id: String,
    },
}
#[derive(Serialize, Deserialize)]
struct Job {
    task: Task,
    chrome_home: bool,
    source_origin: Option<String>,
    account: Option<String>,
    links: Option<Vec<String>>,
    mobile: bool,
    dark: bool,
    next: i64,
    interval: i64,
    retries: u8,
    attempts: u8,
    done: bool,
}
fn beijing(seconds: i64) -> String {
    let Ok(t) = OffsetDateTime::from_unix_timestamp(seconds) else {
        return "unknown".into();
    };
    let t = t.to_offset(time::macros::offset!(+8));
    format!(
        "{} {:02}:{:02}:{:02} UTC+8",
        t.date(),
        t.hour(),
        t.minute(),
        t.second()
    )
}
fn minutes(s: &str) -> Result<i64> {
    let n: i64 = s
        .strip_suffix('m')
        .context("use minutes, e.g. 5m")?
        .parse()?;
    ensure!((1..=1440).contains(&n), "invalid duration");
    Ok(n * 60)
}
fn save(path: &Path, data: &[u8]) -> Result<()> {
    let mut f = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    f.write_all(data)?;
    f.as_file().sync_all()?;
    f.persist(path)?;
    Ok(())
}
fn load<T: serde::de::DeserializeOwned>(p: &Path) -> Result<T> {
    serde_json::from_slice(&fs::read(p)?).context("invalid local check data")
}
fn plan(w: &Path, id: &str) -> Result<Task> {
    check_id(id)?;
    let t: Task = load(&w.join(format!("schedules/{id}.schedule.json")))?;
    ensure!(
        t.id == id && t.schema == 2 && !t.brand.is_empty() && !t.title.is_empty(),
        "invalid schedule"
    );
    stamp(&t.at)?;
    Ok(t)
}
fn register(
    task: Task,
    article: Option<Article>,
    account: Option<String>,
    after: Option<String>,
) -> Result<Job> {
    if let Some(a) = &account {
        check_id(a)?;
    }
    let mut prefs = motepress_core::Verification::default();
    let mut links = None;
    if let Some(mut a) = article {
        a.check()?;
        ensure!(
            a.meta.id == task.id
                && a.meta.title == task.title
                && a.meta.brand == task.brand
                && a.meta.author == task.author,
            "article mismatch"
        );
        let (portrait, bio) = profile::resolve(&a, "paper-letter", None)?;
        let p = Plan::with_byline(
            &a,
            "paper-letter",
            "",
            &task.source,
            portrait.as_deref(),
            &bio,
            if task.native_author {
                Byline::Native
            } else {
                Byline::Automatic
            },
        )?;
        ensure!(
            p.text_digest() == task.text_hash && p.images.len() == task.images,
            "article baseline mismatch"
        );
        links = Some(p.link_digests());
        prefs = a.meta.verify.take().unwrap_or_default();
    }
    ensure!(
        prefs.enabled != Some(false),
        "verification disabled in article"
    );
    let next = stamp(&task.at)? + minutes(after.or(prefs.after).as_deref().unwrap_or("5m"))?;
    let retries = prefs.retry.unwrap_or(3);
    ensure!(retries <= 10, "too many retries");
    Ok(Job {
        task,
        source_origin: None,
        chrome_home: false,
        account,
        links,
        next,
        interval: minutes(prefs.interval.as_deref().unwrap_or("5m"))?,
        retries,
        attempts: 0,
        done: false,
        mobile: prefs.mobile.unwrap_or(true),
        dark: prefs.dark_mode.unwrap_or(true),
    })
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Delivery {
    id: String,
    url: String,
    observed_at: i64,
    delivered: u64,
    failed: u64,
}
fn delivery(dir: &Path, j: &Job, url: &str, now: i64) -> Option<Delivery> {
    let d: Delivery = load(&dir.join("delivery.json")).ok()?;
    (d.id == j.task.id
        && d.url == url
        && d.observed_at >= stamp(&j.task.at).ok()?
        && d.observed_at <= now)
        .then_some(d)
}

fn node_bin() -> &'static str {
    if cfg!(target_os = "macos") {
        ["/opt/homebrew/bin/node", "/usr/local/bin/node"]
            .into_iter()
            .find(|p| Path::new(p).is_file())
            .unwrap_or("node")
    } else {
        "node"
    }
}
fn browser(j: &Job, url: &str, out: &Path) -> Result<Value> {
    use std::process::{Command, Stdio};
    let script = std::env::current_exe()?.with_file_name("audit.mjs");
    let bundled = script.with_file_name("../Resources/audit.mjs");
    let script = if bundled.is_file() {
        bundled
    } else if script.is_file() {
        script
    } else {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/verify/audit.mjs")
    };
    let node = node_bin();
    let mut child = Command::new(node)
        .arg(script)
        .current_dir(out)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let input = json!({"url":url,"title":j.task.title,"brand":j.task.brand,"hash":j.task.text_hash,"images":j.task.images,"source":j.task.source,"sourceOrigin":j.source_origin,"links":j.links,"mobile":j.mobile,"dark":j.dark});
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(&input)?)?;
    let output = child.wait_with_output()?;
    ensure!(output.status.success(), "browser failed");
    Ok(serde_json::from_slice(&output.stdout)?)
}
fn lookup_publication(
    account: &str,
    task: &Task,
    planned_at: i64,
    lookup: impl FnOnce(&str, &str, i64) -> Result<Option<String>>,
) -> (&'static str, Option<String>) {
    match lookup(account, &task.title, planned_at) {
        Ok(Some(url)) => ("匹配到官方发表记录", Some(url)),
        Ok(None) => ("官方接口未找到对应记录", None),
        Err(_) => ("官方接口不可用或记录不唯一", None),
    }
}

fn publication_report(
    task: &Task,
    account: &str,
    now: i64,
    lookup: impl FnOnce(&str, &str, i64) -> Result<publication::Evidence>,
) -> Result<Value> {
    check_id(account)?;
    let at = stamp(&task.at)?;
    ensure!(now >= at, "尚未到计划发表时间");
    use publication::Evidence;
    let (status, outcome, url) = match lookup(account, &task.title, at) {
        Ok(Evidence::Matched(url)) => ("匹配到官方发表记录", "matched", Some(url)),
        Ok(Evidence::EmptyList) => ("本次官方接口未返回任何发表记录", "empty_list", None),
        Ok(Evidence::NoMatch) => ("官方列表中未找到这篇文章", "no_match", None),
        Ok(Evidence::Ambiguous) => ("匹配到多条记录，请核对文章", "ambiguous", None),
        Err(_) => (
            "官方发表接口查询失败，请检查权限或稍后重试",
            "unavailable",
            None,
        ),
    };
    Ok(json!({
        "id": task.id,
        "source": "wechat-freepublish",
        "status": status,
        "outcome": outcome,
        "checked_at": now,
        "record_matched": url.is_some(),
        "url": url,
        "page": null,
        "notification": null,
        "delivery": null,
        "complete": false
    }))
}

fn observe(j: &Job, dir: &Path, out: &Path, manual: Option<&str>, now: i64) -> Result<Value> {
    let at = stamp(&j.task.at)?;
    let (status, url) = if let Some(url) = manual {
        ensure!(publication::public_url(url), "invalid public article URL");
        ("手动提供链接", Some(url.to_owned()))
    } else if let Some(account) = &j.account {
        lookup_publication(account, &j.task, at, publication::lookup)
    } else {
        ("缺少账号或公开链接", None)
    };
    let mut problem = None;
    let home = if j.chrome_home {
        home::read_home(&j.task)
            .map_err(|e| problem = Some(e.to_string()))
            .ok()
    } else {
        None
    };
    let home = home.filter(|h| url.as_ref().is_none_or(|u| *u == h.url));
    let (status, url) = match (&home, url) {
        (Some(h), None) => ("首页发表记录", Some(h.url.clone())),
        (_, url) => (status, url),
    };
    let page = url.as_deref().map(|u| {
        browser(j, u, out).unwrap_or_else(|_| json!({"ok":false,"error":"浏览器检查失败"}))
    });
    let d = url
        .as_deref()
        .and_then(|u| delivery(dir, j, u, now))
        .or_else(|| {
            let h = home.as_ref()?;
            Some(Delivery {
                id: j.task.id.clone(),
                url: h.url.clone(),
                delivered: h.delivered?,
                failed: h.failed?,
                observed_at: now,
            })
        });
    let notification = home.as_ref().and_then(|h| {
        Some(json!({"notified":h.notified?,"failed":h.failed?,"observed_at":now,"all":h.all}))
    });
    let notification_ok = notification.as_ref().is_some_and(|v| {
        v["failed"] == 0 && v["notified"].as_u64().is_some_and(|n| n > 0) && v["all"] == true
    });
    let complete = page.as_ref().is_some_and(|v| v["ok"] == true)
        && (j.task.audience == "none"
            || d.is_some()
            || (j.task.audience == "all" && notification.is_some()));
    let passed = complete
        && (j.task.audience != "all" || notification.is_none() || notification_ok)
        && (j.task.audience != "none" || notification.is_none())
        && d.as_ref().is_none_or(|v| v.failed == 0 && v.delivered > 0)
        && home.as_ref().is_none_or(|h| h.at == j.task.at);
    Ok(
        json!({"home_error":problem,"notification":notification,"home":home,"status":status,"url":url,"page":page,"delivery":d,"complete":complete,"passed":passed}),
    )
}
fn classify<'a>(r: &'a Value, at: &str) -> (&'a str, bool) {
    if r["home"]["at"].as_str().is_some_and(|v| v != at) {
        return ("发表时间不一致", false);
    }
    if [&r["notification"], &r["delivery"]]
        .iter()
        .any(|v| v["failed"].as_u64().unwrap_or(0) > 0)
    {
        return ("存在失败通知或送达失败，请核实", false);
    }
    if r["url"].is_null() {
        return (
            r["home_error"]
                .as_str()
                .or_else(|| r["status"].as_str())
                .unwrap_or("未找到发表记录"),
            true,
        );
    }
    let page = &r["page"];
    if page["text"] == false || page["identity"] == false || page["images"] == false {
        return ("公开页账号、正文或图片与基线不一致", false);
    }
    if page["ok"] != true {
        return ("原文入口、链接或排版检查未通过", true);
    }
    if r["complete"] == true && r["notification"]["all"] == false {
        return ("通知范围异常，请人工核对", false);
    }
    (
        r["home_error"]
            .as_str()
            .unwrap_or("通知统计尚未完整，请稍后核实"),
        true,
    )
}
fn render(j: &Job, r: &Value) -> String {
    let d = &r["delivery"];
    let stats = if d.is_null() {
        if j.task.audience == "none" {
            "计划不通知"
        } else {
            "终端实际送达未核实"
        }
        .to_owned()
    } else {
        format!(
            "送达记录显示 {}，失败 {}，读取时间 {}",
            d["delivered"],
            d["failed"],
            beijing(d["observed_at"].as_i64().unwrap())
        )
    };
    let verdict = if r["passed"] == true {
        "通过"
    } else {
        "需复核"
    };
    let mut md = format!(
        "# {} · {}\n\n计划于北京时间 {} 发表。核验时间 {}。\n\n- {}\n- 公开链接 {}\n- 送达核验 {}\n- 首页发表时间 {}\n\n",
        j.task.title,
        verdict,
        j.task.at,
        beijing(r["checked_at"].as_i64().unwrap()),
        r["status"].as_str().unwrap_or_default(),
        r["url"].as_str().unwrap_or("待核实"),
        stats,
        r["home"]["at"].as_str().unwrap_or("待核实")
    );
    if let Some(issue) = r["issue"].as_str() {
        md.push_str(&format!("- 需关注 {issue}\n"));
    }
    let n = &r["notification"];
    if let Some(notified) = n["notified"].as_u64() {
        md.push_str(&format!("- 微信已通知 {notified} 人，失败 {} 人，范围{}，本机读取时间 {}。此计数不证明终端实际送达。\n",n["failed"],if n["all"]==true{"全部用户"}else{"未核实"},beijing(n["observed_at"].as_i64().unwrap_or_default())));
    }
    if let Some(reading) = r["home"]["reading"].as_u64() {
        md.push_str(&format!("- 阅读 {reading}，与通知、送达分别统计。\n\n"));
    }
    if !r["page"].is_null() {
        md.push_str("## 公开页与 Chrome 模拟检查\n\n");
        md.push_str(&format!(
            "```json\n{}\n```\n",
            serde_json::to_string_pretty(&r["page"]).unwrap()
        ));
    }
    md
}

// Preserve the launch schedule's cadence when a machine wakes between slots.
fn next_slot(next: i64, interval: i64, now: i64) -> Result<i64> {
    ensure!((60..=86400).contains(&interval), "invalid retry interval");
    let elapsed = now.saturating_sub(next).max(0);
    next.checked_add(elapsed - elapsed % interval)
        .and_then(|slot| slot.checked_add(interval))
        .context("retry time overflow")
}

fn attempt(dir: &Path, j: &mut Job, now: i64, manual: Option<&str>, automatic: bool) -> Result<()> {
    ensure!(now >= stamp(&j.task.at)?, "not published yet");
    let next = automatic
        .then(|| next_slot(j.next, j.interval, now))
        .transpose()?;
    let tmp = tempfile::Builder::new()
        .prefix(".partial-")
        .tempdir_in(dir)?;
    let mut report = observe(j, dir, tmp.path(), manual, now)?;
    report["checked_at"] = json!(now);
    report["id"] = json!(j.task.id);
    report["plan"] = serde_json::to_value(&j.task)?;
    if report["passed"] != true {
        let (issue, retry) = classify(&report, &j.task.at);
        report["issue"] = json!(issue);
        report["retryable"] = json!(retry);
    }
    let mut md = render(j, &report);
    let name = format!("check-{now}");
    let dest = dir.join(&name);
    let mut summary = md.clone();
    if let Some(views) = report["page"]["views"].as_array() {
        for v in views {
            if let Some(file) = v["file"].as_str() {
                md.push_str(&format!("\n![{file}]({file})\n"));
                summary.push_str(&format!("\n![{file}]({name}/{file})\n"));
            }
        }
    }
    ensure!(!dest.exists(), "already checked this second");
    save(
        &tmp.path().join("report.json"),
        &serde_json::to_vec_pretty(&report)?,
    )?;
    save(&tmp.path().join("report.md"), md.as_bytes())?;
    fs::rename(tmp.path(), &dest)?;
    save(&dir.join("latest.md"), summary.as_bytes())?;
    if let Some(next) = next {
        j.attempts += 1;
        j.done = report["retryable"] != true || j.attempts > j.retries;
        j.next = next;
        save(&dir.join("job.json"), &serde_json::to_vec_pretty(j)?)?;
    }
    if report["passed"] != true {
        save(&dir.join("attention.md"), summary.as_bytes())?;
        eprintln!(
            "REVIEW {} · {} · {}",
            j.task.id,
            report["issue"].as_str().unwrap_or("需复核"),
            if automatic && !j.done {
                "等待计划重试"
            } else {
                "请人工检查"
            }
        );
    } else if dir.join("attention.md").is_file() {
        fs::remove_file(dir.join("attention.md"))?;
    }
    println!("{}", dest.join("report.md").display());
    Ok(())
}

pub fn run(w: &Path, cmd: Command) -> Result<()> {
    if let Command::Publication { id, account } = &cmd {
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let report = publication_report(&plan(w, id)?, account, now, publication::evidence)?;
        println!("{}", serde_json::to_string_pretty(&report)?);
        ensure!(report["record_matched"] == true, "{}", report["status"]);
        return Ok(());
    }
    if let Command::Metrics { id } = &cmd {
        use sha2::{Digest, Sha256};
        let task = plan(w, id)?;
        let job: Job = load(&w.join("verification").join(id).join("job.json"))?;
        ensure!(
            job.done
                && job.chrome_home
                && job.task == task
                && stamp(&task.at)? <= OffsetDateTime::now_utc().unix_timestamp(),
            "expected completed Chrome job"
        );
        let record = home::read_metrics(&task)?;
        println!(
            "{}",
            json!({
                "link":format!("{:x}", Sha256::digest(record.url.as_bytes())),
                "reading":record.reading,"notified":record.notified,"failed":record.failed,
                "all":record.all
            })
        );
        return Ok(());
    }
    if let Command::Recheck { id, output } = cmd {
        check_id(&id)?;
        let mut job: Job = load(&w.join("verification").join(&id).join("job.json"))?;
        ensure!(
            job.done && job.chrome_home && job.task == plan(w, &id)?,
            "expected completed Chrome job and matching plan"
        );
        let now = OffsetDateTime::now_utc().unix_timestamp();
        ensure!(now >= stamp(&job.task.at)?, "not published yet");
        job.account = None;
        let root = w.canonicalize()?;
        let output = output.canonicalize()?;
        ensure!(
            output != root
                && !["verification", "schedules", "articles"]
                    .iter()
                    .any(|k| output.starts_with(root.join(k))),
            "choose a separate existing directory"
        );
        let dir = output.join(&id);
        ensure!(!dir.is_symlink(), "invalid recheck directory");
        fs::create_dir_all(&dir)?;
        ensure!(!dir.join(".lock").is_symlink(), "linked lock");
        let lock = fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join(".lock"))?;
        lock.try_lock().context("recheck busy")?;
        return attempt(&dir, &mut job, now, None, false);
    }
    if let Command::Doctor { id } | Command::Calendar { id } = &cmd {
        let task = plan(w, id)?;
        let doctor = matches!(cmd, Command::Doctor { .. });
        if doctor {
            let dir = std::env::current_exe()?.parent().unwrap().to_owned();
            let mut script = dir.join("audit.mjs");
            if !script.is_file() {
                script = dir.join("../Resources/audit.mjs");
            }
            ensure!(script.is_file(), "缺少 audit.mjs");
            let ok=std::process::Command::new(node_bin()).arg("--input-type=module").arg("-e")
              .arg("import {chromium} from 'playwright-core';const b=await chromium.launch({channel:'chrome',timeout:6000});await b.close()")
              .current_dir(script.parent().unwrap()).output().is_ok_and(|o|o.status.success());
            ensure!(ok, "Node、Playwright 或 Chrome 运行环境不可用");
        }
        let result = home::probe(&task, if doctor { "preflight" } else { "calendar" })?;
        println!("{}", home::explain(&result));
        ensure!(
            matches!(result.as_str(), "ready" | "all" | "quiet"),
            "未核实"
        );
        return Ok(());
    }
    let root = w.join("verification");
    fs::create_dir_all(&root)?;
    let lock = fs::File::create(root.join(".lock"))?;
    lock.try_lock().context("verification busy")?;
    let now = OffsetDateTime::now_utc().unix_timestamp();
    match cmd {
        Command::Doctor { .. } | Command::Calendar { .. } => unreachable!(),
        Command::HandoffDue { id, digest } => {
            use sha2::{Digest, Sha256};
            let plan = plan(w, &id)?;
            let bytes = fs::read(w.join(format!("schedules/{id}.schedule.json")))?;
            ensure!(
                format!("{:x}", Sha256::digest(bytes)) == digest,
                "交接计划已变化"
            );
            let dir = root.join(&id);
            let mut job: Job = load(&dir.join("job.json"))?;
            ensure!(
                job.task == plan && job.account.is_none() && job.chrome_home,
                "交接任务不匹配"
            );
            if !job.done && now >= job.next {
                ensure!(now - job.next < 86400, "stale check");
                attempt(&dir, &mut job, now, None, true)?;
            }
        }
        Command::Metrics { .. } | Command::Recheck { .. } | Command::Publication { .. } => {
            unreachable!()
        }
        Command::Schedule {
            id,
            article,
            account,
            source_origin,
            chrome_home,
            after,
        } => {
            let task = plan(w, &id)?;
            let article = article.map(|s| read(w, &s)).transpose()?;
            let mut job = register(task, article, account, after)?;
            job.chrome_home = chrome_home;
            if let Some(origin) = source_origin {
                let host = origin
                    .strip_prefix("https://")
                    .context("expected HTTPS origin")?;
                ensure!(
                    host.contains('.')
                        && host
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
                        && job.task.source.starts_with(&format!("{origin}/")),
                    "source origin mismatch"
                );
                job.source_origin = Some(origin);
            }
            let dir = root.join(&id);
            ensure!(!dir.join("job.json").exists(), "already registered");
            fs::create_dir_all(&dir)?;
            save(&dir.join("job.json"), &serde_json::to_vec_pretty(&job)?)?;
            println!("{id} local only · due {}", beijing(job.next));
        }
        Command::Report { id } => {
            check_id(&id)?;
            print!("{}", fs::read_to_string(root.join(id).join("latest.md"))?);
        }
        Command::Run { id, url } => {
            check_id(&id)?;
            let dir = root.join(&id);
            let mut j: Job = load(&dir.join("job.json"))?;
            ensure!(j.task == plan(w, &id)?, "plan changed");
            attempt(&dir, &mut j, now, url.as_deref(), false)?;
        }
        Command::List | Command::Due => {
            let mut failed = false;
            for entry in fs::read_dir(&root)? {
                let dir = entry?.path();
                if !dir.join("job.json").is_file() {
                    continue;
                }
                let result = (|| -> Result<()> {
                    let mut j: Job = load(&dir.join("job.json"))?;
                    let id = &j.task.id;
                    check_id(id)?;
                    ensure!(dir == root.join(id), "job ID mismatch");
                    if matches!(cmd, Command::List) {
                        println!(
                            "{id} · {} · attempts {} · next {}",
                            if j.done { "finished" } else { "pending" },
                            j.attempts,
                            if j.done { "-".into() } else { beijing(j.next) }
                        );
                    } else if !j.done && now >= j.next {
                        ensure!(j.task == plan(w, id)?, "plan changed or archived");
                        ensure!(now - j.next < 86400, "stale check");
                        attempt(&dir, &mut j, now, None, true)?;
                    }
                    Ok(())
                })();
                if let Err(e) = result {
                    failed = true;
                    eprintln!("check skipped: {e}");
                }
            }
            ensure!(!failed, "some checks could not run");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Job {
        let task = Task {
            schema: 2,
            id: "demo".into(),
            title: "Example".into(),
            brand: "Test".into(),
            author: "Author".into(),
            source: String::new(),
            native_author: true,
            revision: "0".repeat(64),
            text_hash: "a".repeat(64),
            at: "2026-01-01 20:00".into(),
            audience: "all".into(),
            images: 0,
        };
        register(task, None, None, None).unwrap()
    }
    #[test]
    fn handoff_is_bound_and_does_not_poll_other_jobs() {
        use sha2::{Digest, Sha256};
        let tmp = tempfile::tempdir().unwrap();
        let w = tmp.path();
        let mut j = fixture();
        j.chrome_home = true;
        j.next = OffsetDateTime::now_utc().unix_timestamp() + 3600;
        fs::create_dir_all(w.join("verification/demo")).unwrap();
        fs::create_dir_all(w.join("verification/other")).unwrap();
        fs::create_dir_all(w.join("schedules")).unwrap();
        fs::write(w.join("verification/other/job.json"), b"broken").unwrap();
        let bytes = serde_json::to_vec(&j.task).unwrap();
        fs::write(w.join("schedules/demo.schedule.json"), &bytes).unwrap();
        let job = w.join("verification/demo/job.json");
        let orig = serde_json::to_vec(&j).unwrap();
        fs::write(&job, &orig).unwrap();
        let cmd = |digest| Command::HandoffDue {
            id: "demo".into(),
            digest,
        };
        assert!(run(w, cmd("wrong".into())).is_err());
        run(w, cmd(format!("{:x}", Sha256::digest(bytes)))).unwrap();
        assert_eq!(fs::read(job).unwrap(), orig);
    }
    #[test]
    fn retry_transient_but_stop_on_known_failure() {
        assert!(classify(&json!({"home_error":"Chrome 读取超时"}), "20:00").1);
        assert!(!classify(&json!({"url":"x","notification":{"failed":1}}), "20:00").1);
        assert!(!classify(&json!({"url":"x","page":{"text":false}}), "20:00").1);
        assert!(classify(&json!({"url":"x","page":{"ok":true}}), "20:00").1);
    }
    #[test]
    fn wakeup_keeps_next_slot_on_schedule() -> Result<()> {
        let j = fixture();
        assert_eq!(next_slot(j.next, 300, j.next + 301)?, j.next + 600);
        assert_eq!(next_slot(j.next, 300, j.next + 30)?, j.next + 300);
        assert!(next_slot(j.next, 0, j.next).is_err());
        Ok(())
    }

    #[test]
    fn pending_retry_recovery_and_exhaustion() {
        let tmp = tempfile::tempdir().unwrap();
        let mut j = fixture();
        let at = stamp(&j.task.at).unwrap();
        assert_eq!(j.next, at + 300);
        assert!(attempt(tmp.path(), &mut j, at - 1, None, false).is_err());
        for i in 1..=4 {
            attempt(tmp.path(), &mut j, at + 300 * i, None, true).unwrap();
            j = load(&tmp.path().join("job.json")).unwrap();
            assert_eq!(j.done, i == 4);
            assert_eq!(j.attempts as i64, i);
            let report: Value = load(
                &tmp.path()
                    .join(format!("check-{}/report.json", at + 300 * i)),
            )
            .unwrap();
            assert_eq!(report["passed"], false);
            assert!(report["delivery"].is_null());
        }
        assert!(tmp.path().join("attention.md").exists());
    }
    #[test]
    fn delivery_is_bound_to_article_and_time() {
        let tmp = tempfile::tempdir().unwrap();
        let j = fixture();
        let url = "https://mp.weixin.qq.com/s/public";
        save(
            &tmp.path().join("delivery.json"),
            &serde_json::to_vec(
                &json!({"url":url,"observed_at":j.next,"delivered":0,"failed":1,"id":"demo"}),
            )
            .unwrap(),
        )
        .unwrap();
        assert!(delivery(tmp.path(), &j, url, j.next - 1).is_none());
        assert!(delivery(tmp.path(), &j, "wrong", j.next).is_none());
        assert_eq!(delivery(tmp.path(), &j, url, j.next).unwrap().failed, 1);
        assert!(minutes("0m").is_err());
        assert!(minutes("24h").is_err());
    }
    #[test]
    fn due_skips_duplicates_and_stops_on_archived_plan() {
        let tmp = tempfile::tempdir().unwrap();
        let w = tmp.path();
        let dir = w.join("verification/demo");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(w.join("schedules")).unwrap();
        let mut j = fixture();
        j.next = OffsetDateTime::now_utc().unix_timestamp();
        let job = dir.join("job.json");
        save(&job, &serde_json::to_vec(&j).unwrap()).unwrap();
        assert!(run(w, Command::Due).is_err());
        save(
            &w.join("schedules/demo.schedule.json"),
            &serde_json::to_vec(&j.task).unwrap(),
        )
        .unwrap();
        run(w, Command::Due).unwrap();
        run(w, Command::Due).unwrap();
        assert_eq!(load::<Job>(&job).unwrap().attempts, 1);
    }
    #[test]
    fn official_lookup_only_reports_its_own_evidence() -> Result<()> {
        let task = fixture().task;
        let at = stamp(&task.at)?;
        let lookup = |_: &str, title: &str, time| {
            assert_eq!(title, task.title);
            assert_eq!(time, at);
            Ok(publication::Evidence::Matched(
                "https://mp.weixin.qq.com/s/example".into(),
            ))
        };
        assert!(
            publication_report(&task, "test", at - 1, |_, _, _| panic!("premature query")).is_err()
        );
        let report = publication_report(&task, "test", at + 300, lookup)?;
        assert_eq!(report["record_matched"], true);
        assert_eq!(report["complete"], false);
        let empty = publication_report(&task, "test", at, |_, _, _| {
            Ok(publication::Evidence::EmptyList)
        })?;
        assert_eq!(empty["outcome"], "empty_list");
        assert_eq!(empty["record_matched"], false);
        for key in ["page", "notification", "delivery"] {
            assert!(report[key].is_null());
        }
        let failed = publication_report(&task, "test", at, |_, _, _| {
            anyhow::bail!("private API error")
        })?;
        assert_eq!(failed["record_matched"], false);
        assert!(failed["url"].is_null());
        assert!(!failed.to_string().contains("private API error"));
        Ok(())
    }

    #[test]
    fn pending_recheck_never_updates_job() -> Result<()> {
        let t = tempfile::tempdir()?;
        let job = fixture();
        let dir = t.path().join("verification/demo");
        fs::create_dir_all(&dir)?;
        fs::create_dir(t.path().join("schedules"))?;
        let bytes = serde_json::to_vec(&job)?;
        fs::write(dir.join("job.json"), &bytes)?;
        fs::write(
            t.path().join("schedules/demo.schedule.json"),
            serde_json::to_vec(&job.task)?,
        )?;
        let out = tempfile::tempdir()?;
        assert!(run(t.path(), Command::Metrics { id: "demo".into() }).is_err());
        assert!(
            run(
                t.path(),
                Command::Recheck {
                    id: "demo".into(),
                    output: out.path().into()
                }
            )
            .is_err()
        );
        assert_eq!(fs::read(dir.join("job.json"))?, bytes);
        assert_eq!(fs::read_dir(out.path())?.count(), 0);
        assert!(!t.path().join("verification/.lock").exists());
        Ok(())
    }
}
