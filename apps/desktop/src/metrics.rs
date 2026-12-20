//! Keep live homepage counters separate from immutable verification evidence.
use super::*;
use std::time::{Duration, Instant};

#[derive(serde::Deserialize)]
struct Counts {
    link: String,
    reading: Option<u64>,
    notified: Option<u64>,
    failed: Option<u64>,
    all: bool,
}
impl Counts {
    fn label(&self, expected: &str) -> Result<String> {
        ensure!(self.link == expected, "wrong article");
        let reading = self.reading.context("no reading count")?;
        let notification = match (self.notified, self.failed) {
            (Some(n), Some(f)) => format!(
                "{}已通知 {n} 人   ·   失败 {f} 人",
                if self.all { "全员 · " } else { "" }
            ),
            _ => "通知待核实".into(),
        };
        Ok(format!("阅读 {reading}   ·   {notification}"))
    }
}
pub(super) fn sample(root: &Path, id: &str, key: &str) -> Result<(i64, daily::Point)> {
    let o = fetch(root, id, key)?;
    Ok((o.when, o.point))
}
fn fetch(root: &Path, id: &str, key: &str) -> Result<Observation> {
    motepress_core::check_id(id)?;
    let out = std::process::Command::new(std::env::current_exe()?.with_file_name("motepress"))
        .arg("--workspace")
        .arg(root)
        .args(["verify", "metrics", id])
        .output()?;
    ensure!(out.status.success(), "homepage unavailable");
    let counts: Counts = serde_json::from_slice(&out.stdout)?;
    let label = counts.label(key)?;
    Ok(Observation {
        label,
        when: time::OffsetDateTime::now_utc().unix_timestamp(),
        point: daily::Point {
            reading: counts.reading.context("missing reading")?,
            notified: counts.notified,
            failed: counts.failed,
            all: counts.all,
            review: None,
        },
    })
}

struct Observation {
    label: String,
    when: i64,
    point: daily::Point,
}
type Batch = Vec<(String, Option<Observation>)>;

#[derive(Default)]
pub struct Feed {
    pub enabled: bool,
    pub background: bool,
    last_sample: Option<i64>,
    refreshed: Option<(std::time::SystemTime, String)>,
    pub archive: daily::Archive,
    last: Option<Instant>,
    values: BTreeMap<String, (String, String)>,
    pending: Option<std::sync::mpsc::Receiver<Batch>>,
}
impl Feed {
    pub fn label(&self, key: &str, checked: &str, report: &str) -> String {
        if let Some((at, value)) = self.values.get(key)
            && at.as_str() >= checked
        {
            return format!("{value}   ·   微信首页 {at}");
        }
        format!("{report}   ·   报告 {checked}")
    }
    pub fn read_background(&mut self, ui: &Desktop, drafts: &Path, today: &str) -> Result<()> {
        let log = catalog::file(drafts, "analytics/collection.log")?;
        let mut event = String::new();
        if log.is_file() {
            use std::io::{Read, Seek, SeekFrom};
            let mut f = fs::File::open(log)?;
            let n = f.metadata()?.len().saturating_sub(100);
            f.seek(SeekFrom::Start(n))?;
            let mut buf = String::new();
            f.read_to_string(&mut buf)?;
            event = buf;
        }
        let file = catalog::file(drafts, "analytics/history.json")?;
        if !file.try_exists()? {
            ui.set_collection_failed(event.trim_end().ends_with("ERROR"));
            self.refreshed = None;
            ui.set_feed_status("等待后台首次采集".into());
            return Ok(());
        }
        let stamp = (file.metadata()?.modified()?, today.to_owned());
        if self.refreshed.as_ref() != Some(&stamp) {
            let mut values = BTreeMap::new();
            let last = daily::read(ui, drafts, today, |key, t, p| {
                let c = Counts {
                    link: key.into(),
                    reading: Some(p.reading),
                    notified: p.notified,
                    failed: p.failed,
                    all: p.all,
                };
                values.insert(key.to_owned(), (catalog::clock(t), c.label(key)?));
                Ok(())
            })?;
            self.values = values;
            self.last_sample = last;
            self.refreshed = Some(stamp);
        }
        let (label, warn) = health(
            &event,
            self.last_sample,
            time::OffsetDateTime::now_utc().unix_timestamp(),
        );
        ui.set_collection_failed(warn);
        ui.set_feed_status(
            self.last_sample
                .map(|t| format!("{} · {label}", catalog::clock(t)))
                .unwrap_or_else(|| "暂无后台读数".into())
                .into(),
        );

        Ok(())
    }
    pub fn tick(&mut self, ui: &Desktop, root: &Path, drafts: &Path) {
        if !self.enabled || self.background {
            return;
        }
        if let Some(rx) = &self.pending {
            let results = match rx.try_recv() {
                Ok(v) => v,
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(_) => Vec::new(),
            };
            let total = results.len();
            let mut ok = 0;
            for (key, value) in results {
                if let Some(value) = value {
                    self.archive
                        .pending
                        .entry(key.clone())
                        .or_default()
                        .insert(value.when, value.point);
                    self.values
                        .insert(key, (catalog::clock(value.when), value.label));
                    ok += 1;
                }
            }
            ui.set_feed_status(
                if total == 0 || ok != total {
                    format!("已同步 {ok}/{total} · 部分未更新，请检查微信首页")
                } else {
                    format!("微信首页已同步 {ok} 篇 · 每 15 分钟")
                }
                .into(),
            );
            self.pending = None;
            self.last = Some(Instant::now());
            ui.invoke_refresh();
            return;
        }
        if ui.get_review_busy()
            || ui.get_stale()
            || self
                .last
                .is_some_and(|t| t.elapsed() < Duration::from_secs(900))
        {
            return;
        }
        let items: Vec<_> = ui
            .get_stories()
            .iter()
            .filter(|s| !s.link_key.is_empty())
            .map(|s| (s.id.to_string(), s.link_key.to_string()))
            .collect();
        if items.is_empty() {
            return;
        }
        let drafts = drafts.to_owned();
        let root = root.to_owned();
        let (tx, rx) = std::sync::mpsc::channel();
        self.pending = Some(rx);
        ui.set_feed_status("正在只读同步微信首页…".into());
        std::thread::spawn(move || {
            let mut results = Vec::new();
            for (id, key) in items {
                let value = tasks::base(&root, &drafts, &id)
                    .and_then(|b| fetch(&b, &id, &key))
                    .ok();
                results.push((key, value));
            }
            let _ = tx.send(results);
        });
    }
}

#[test]
fn counters_require_matching_article_and_never_replace_newer_evidence() {
    let mut c = Counts {
        link: "abc".into(),
        reading: Some(0),
        notified: Some(3),
        failed: Some(1),
        all: true,
    };
    assert!(c.label("other").is_err());
    let label = c.label("abc").unwrap();
    assert!(label.contains("阅读 0") && label.contains("失败 1 人") && !label.contains("送达"));
    c.reading = None;
    assert!(c.label("abc").is_err());
    let mut feed = Feed::default();
    feed.values
        .insert("abc".into(), ("2026-01-01 20:00".into(), label));
    assert!(
        feed.label("abc", "2026-01-01 20:01", "old")
            .contains("报告")
    );
    assert!(
        feed.label("abc", "2026-01-01 19:59", "old")
            .contains("微信首页")
    );
}

fn health(log: &str, last: Option<i64>, now: i64) -> (&'static str, bool) {
    let event = log.trim_end();
    if event.ends_with("ERROR") {
        return ("采集失败", true);
    }
    if last.is_some_and(|t| now - t > 1800) {
        return ("读数超过 30 分钟未更新", true);
    }
    if event.ends_with("SKIP") {
        return ("避让验收", false);
    }
    ("每 15 分钟", false)
}
#[test]
fn collection_health() {
    assert!(health("ERROR", Some(10), 20).1);
    assert!(!health("ERROR\nSKIP", Some(10), 920).1);
    assert!(health("SKIP", Some(10), 2000).1);
    assert!(!health("OK", Some(2000), 2001).1);
}
