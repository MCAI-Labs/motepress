//! Private, timestamped observations. Never write to the verification workspace.
use super::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Point {
    pub reading: u64,
    pub notified: Option<u64>,
    pub failed: Option<u64>,
    pub all: bool,
    pub review: Option<bool>,
}
type Series = BTreeMap<i64, Point>;
#[derive(Default, Serialize, Deserialize)]
struct Article {
    title: String,
    samples: Series,
}
type Book = BTreeMap<String, Article>;

fn atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().context("no directory")?)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

fn import(
    base: &Path,
    rel: &str,
    story: &Story,
    plan: &serde_json::Value,
    series: &mut Series,
) -> Result<()> {
    let dir = catalog::file(base, rel)?;
    if !dir.exists() {
        return Ok(());
    }
    for file in fs::read_dir(dir)? {
        let file = file?;
        let name = file.file_name();
        let Some(t) = name
            .to_str()
            .and_then(|s| s.strip_prefix("check-"))
            .and_then(|s| s.parse::<i64>().ok())
        else {
            continue;
        };
        if series.contains_key(&t)
            || t > time::OffsetDateTime::now_utc().unix_timestamp()
            || catalog::clock(t).as_str() < story.at.as_str()
        {
            continue;
        }
        let path = format!("{rel}/check-{t}/report.json");
        if !catalog::file(base, &path)?.exists() {
            continue;
        }
        let r: serde_json::Value = serde_json::from_slice(&catalog::bytes(base, &path)?)?;
        let Some(url) = r["url"].as_str() else {
            continue;
        };
        if r["checked_at"] != t
            || r["id"] != story.id.as_str()
            || &r["plan"] != plan
            || r["page"]["identity"] != true
            || r["home"]["url"] != url
            || format!("{:x}", Sha256::digest(url.as_bytes())) != story.link_key.as_str()
        {
            continue;
        }
        if let Some(reading) = r["home"]["reading"].as_u64() {
            series.insert(
                t,
                Point {
                    reading,
                    notified: r["notification"]["notified"].as_u64(),
                    failed: r["notification"]["failed"].as_u64(),
                    all: r["notification"]["all"] == true,
                    review: r["passed"].as_bool(),
                },
            );
        }
    }
    Ok(())
}

fn count(v: Option<u64>) -> String {
    v.map(|n| n.to_string()).unwrap_or_else(|| "—".into())
}
fn growth(samples: &[(i64, &Point)]) -> Option<i128> {
    (samples.len() > 1)
        .then(|| i128::from(samples.last().unwrap().1.reading) - i128::from(samples[0].1.reading))
}
fn change(v: Option<i128>) -> String {
    v.map(|n| if n == 0 { "0".into() } else { format!("{n:+}") })
        .unwrap_or_else(|| "待比较".into())
}
fn scope(p: &Point) -> String {
    format!(
        "{}通知 {}   ·   失败 {}",
        if p.all { "全员" } else { "" },
        count(p.notified),
        count(p.failed)
    )
}
fn clock(t: i64) -> String {
    format!("{}:{:02}", catalog::clock(t), t.rem_euclid(60))
}
fn report(book: &Book, date: &str) -> (Daily, String) {
    let mut rows = Vec::new();
    let mut total = 0u128;
    let mut delta = Some(0i128);
    let mut samples = 0;
    let mut md = format!(
        "# 运营日报 · {date}\n\n北京时间。阅读为各篇当日末次累计值，变化为当日首末采样之差，单次采样待比较。通知不代表终端送达。\n\n"
    );
    let start = time::Date::parse(
        date,
        time::macros::format_description!("[year]-[month]-[day]"),
    )
    .expect("internal Beijing date")
    .midnight()
    .assume_offset(time::macros::offset!(+8))
    .unix_timestamp();
    for article in book.values() {
        let points: Vec<_> = article
            .samples
            .range(start..start + 86400)
            .map(|(&t, p)| (t, p))
            .collect();
        let Some(&(last, p)) = points.last() else {
            continue;
        };
        let diff = growth(&points);
        delta = delta.zip(diff).map(|(a, b)| a + b);
        total += u128::from(p.reading);
        samples += points.len();
        let review = article
            .samples
            .range(..=last)
            .rev()
            .find_map(|(&t, p)| {
                p.review.map(|ok| {
                    format!(
                        "{} · {}",
                        if ok { "复验通过" } else { "需复核" },
                        catalog::clock(t)
                    )
                })
            })
            .unwrap_or_else(|| "暂无复验".into());
        let title = article
            .title
            .replace(['\n', '\r'], " ")
            .replace('<', "&lt;")
            .replace('[', "\\[");
        md.push_str(&format!("## {title}\n\n累计阅读 {} · 变化 {} · {} · {review}\n\n| 采样时间 | 阅读 | 已通知 | 失败 | 来源 |\n|---|---:|---:|---:|---|\n",p.reading,change(diff),scope(p)));
        let peak = points.iter().map(|(_, p)| p.reading).max().unwrap().max(1);
        let mut bars = Vec::new();
        for &(t, s) in &points {
            let stamp = clock(t);
            let source = if s.review.is_some() {
                "验收报告"
            } else {
                "微信首页"
            };
            md.push_str(&format!(
                "| {} | {} | {} | {} | {source} |\n",
                &stamp[11..],
                s.reading,
                count(s.notified),
                count(s.failed)
            ));
            bars.push(ReadingBar {
                stamp: stamp[11..].into(),
                amount: s.reading.to_string().into(),
                ratio: s.reading as f32 / peak as f32,
                source: source.into(),
            });
        }
        md.push('\n');
        let gaps = points.windows(2).filter(|w| w[1].0 - w[0].0 > 1200).count();
        bars.reverse();
        rows.push(Trend {
            title: article.title.as_str().into(),
            value: p.reading.to_string().into(),
            growth: change(diff).into(),
            notice: if gaps == 0 {
                scope(p)
            } else {
                format!("{} · 间隔超 20 分钟 {gaps} 处", scope(p))
            }
            .into(),
            review: review.into(),
            bars: model(bars),
        });
    }
    let summary = format!(
        "{} 篇   ·   累计阅读合计 {total}   ·   采样变化 {}   ·   {samples} 个采样点",
        rows.len(),
        change(delta)
    );
    md.push_str(&summary);
    (
        Daily {
            day: date.into(),
            summary: summary.into(),
            rows: model(rows),
        },
        md,
    )
}

#[derive(Default)]
pub struct Archive {
    pub pending: BTreeMap<String, Series>,
    last: Vec<(String, String, String)>,
    date: String,
}
impl Archive {
    pub fn update(
        &mut self,
        ui: &Desktop,
        workspace: &Path,
        drafts: &Path,
        today: &str,
    ) -> Result<()> {
        let stories: Vec<_> = ui
            .get_stories()
            .iter()
            .filter(|s| !s.link_key.is_empty())
            .collect();
        let keys: Vec<_> = stories
            .iter()
            .map(|s| {
                (
                    s.id.to_string(),
                    s.link_key.to_string(),
                    s.checked.to_string(),
                )
            })
            .collect();
        if self.last == keys && self.pending.is_empty() && self.date == today {
            return Ok(());
        }
        let _guard = lock(drafts)?;
        let reports = self.save(workspace, drafts, today, stories, load(drafts)?)?;
        show(ui, reports);
        self.last = keys;
        self.date = today.into();
        self.pending.clear();
        Ok(())
    }

    fn save(
        &self,
        workspace: &Path,
        drafts: &Path,
        today: &str,
        stories: Vec<Story>,
        mut history: Book,
    ) -> Result<Vec<Daily>> {
        let mut days = std::collections::BTreeSet::new();
        days.insert(today.to_owned());
        if !stories.is_empty() {
            let path = catalog::file(drafts, "analytics/history.json")?;

            for s in stories {
                let path_root = tasks::base(workspace, drafts, &s.id)?;
                let workspace = path_root.as_path();
                let plan = serde_json::from_slice(&catalog::bytes(
                    workspace,
                    &format!("schedules/{}.schedule.json", s.id),
                )?)?;
                let key = s.link_key.to_string();
                let article = history.entry(key.clone()).or_default();
                article.title = s.title.to_string();
                import(
                    workspace,
                    &format!("verification/{}", s.id),
                    &s,
                    &plan,
                    &mut article.samples,
                )?;
                import(
                    drafts,
                    &format!("rechecks/{}", s.id),
                    &s,
                    &plan,
                    &mut article.samples,
                )?;
                if let Some(batch) = self.pending.get(&key) {
                    for (&t, p) in batch {
                        article.samples.entry(t).or_insert_with(|| p.clone());
                    }
                }
                for t in article.samples.keys() {
                    let stamp = catalog::clock(*t);
                    ensure!(
                        stamp.len() == 16
                            && *t >= 0
                            && *t <= time::OffsetDateTime::now_utc().unix_timestamp(),
                        "bad sample"
                    );
                    days.insert(stamp[..10].into());
                }
            }
            atomic(&path, &serde_json::to_vec_pretty(&history)?)?;
        }
        render(&history, days, Some(drafts))
    }
}
fn render(
    book: &Book,
    days: std::collections::BTreeSet<String>,
    output: Option<&Path>,
) -> Result<Vec<Daily>> {
    let mut reports = Vec::new();
    for day in days.into_iter().rev() {
        let (daily, md) = report(book, &day);
        if let Some(drafts) = output
            && daily.rows.row_count() > 0
        {
            let path = catalog::file(drafts, &format!("analytics/{day}.md"))?;
            if fs::read(&path).ok().as_deref() != Some(md.as_bytes()) {
                atomic(&path, md.as_bytes())?;
            }
        }
        reports.push(daily);
    }
    Ok(reports)
}
fn show(ui: &Desktop, reports: Vec<Daily>) {
    let previous = ui.get_reports().row_data(ui.get_day_index() as usize);
    if ui.get_day_index() > 0 {
        let index = reports
            .iter()
            .position(|r| previous.as_ref().is_some_and(|x| x.day == r.day))
            .unwrap_or(0);
        ui.set_day_index(index as i32);
    }
    ui.set_dates(model(reports.iter().map(|r| r.day.clone()).collect()));
    ui.set_reports(model(reports));
    if ui.get_span() > 1
        && let Some(r) = ui.get_reports().row_data(ui.get_day_index() as usize)
    {
        ui.invoke_period(r.day, ui.get_span());
    }
}
fn lock(drafts: &Path) -> Result<fs::File> {
    fs::create_dir_all(catalog::file(drafts, "analytics")?)?;
    let f = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(catalog::file(drafts, "analytics/collect.lock")?)?;
    f.try_lock().context("collector busy")?;
    Ok(f)
}
fn load(drafts: &Path) -> Result<Book> {
    let mut b = Book::new();
    if catalog::file(drafts, "analytics/history.json")?.try_exists()? {
        b = serde_json::from_slice(&catalog::bytes(drafts, "analytics/history.json")?)?;
        for a in b.values() {
            for &t in a.samples.keys() {
                ensure!(
                    t >= 0
                        && t <= time::OffsetDateTime::now_utc().unix_timestamp()
                        && catalog::clock(t).len() == 16,
                    "bad history"
                );
            }
        }
    }
    Ok(b)
}
pub fn read(
    ui: &Desktop,
    drafts: &Path,
    today: &str,
    mut visit: impl FnMut(&str, i64, &Point) -> Result<()>,
) -> Result<Option<i64>> {
    let b = load(drafts)?;
    let mut days = std::collections::BTreeSet::from([today.to_owned()]);
    let mut latest = None;
    for (key, a) in &b {
        for t in a.samples.keys() {
            days.insert(catalog::clock(*t)[..10].to_owned());
        }
        if let Some((&t, p)) = a.samples.iter().rev().find(|(_, p)| p.review.is_none()) {
            visit(key, t, p)?;
            latest = latest.max(Some(t));
        }
    }
    show(ui, render(&b, days, None)?);
    Ok(latest)
}
fn now() -> i64 {
    time::OffsetDateTime::now_utc().unix_timestamp()
}
fn protected(due: &[i64], at: i64) -> bool {
    due.iter().any(|&t| t.abs_diff(at) <= 180)
}
pub fn collect(root: &Path, drafts: &Path) -> Result<()> {
    let _guard = lock(drafts)?;
    let result = collect_locked(root, drafts);
    let status = if result.is_err() {
        "ERROR"
    } else if matches!(result, Ok(true)) {
        "SKIP"
    } else {
        "OK"
    };
    let dir = catalog::file(drafts, "analytics")?;
    fs::create_dir_all(dir)?;
    let path = catalog::file(drafts, "analytics/collection.log")?;
    let mut out = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)?;
    writeln!(out, "{} {status}", catalog::clock(now()))?;
    result.map(|_| ())
}
fn collect_locked(root: &Path, drafts: &Path) -> Result<bool> {
    let data = tasks::load(root, root, drafts)?;
    ensure!(data.invalid == 0, "invalid catalog");
    let mut stories = vec![];
    let mut due = vec![];
    for mut row in data.rows {
        let base = tasks::base(root, drafts, &row.id)?;
        let root = base.as_path();
        if !row.next.is_empty() {
            let job: serde_json::Value = serde_json::from_slice(&catalog::bytes(
                root,
                &format!("verification/{}/job.json", row.id),
            )?)?;
            due.push(job["next"].as_i64().context("bad next")?);
            continue;
        }
        if row.attempts == 0 || row.at.is_empty() {
            continue;
        }
        catalog::overlay(root, drafts, &mut row)?;
        if row.state != "已核对公开页" {
            continue;
        }
        let key = catalog::published_key(root, drafts, &row)?;
        stories.push(Story {
            id: row.id.into(),
            title: row.title.into(),
            at: row.at.into(),
            link_key: key.into(),
            ..Default::default()
        });
    }
    batch(root, drafts, stories, &due, metrics::sample)
}
fn batch(
    root: &Path,
    drafts: &Path,
    stories: Vec<Story>,
    due: &[i64],
    mut fetch: impl FnMut(&Path, &str, &str) -> Result<(i64, Point)>,
) -> Result<bool> {
    let history = load(drafts)?;
    let mut archive = Archive::default();
    let mut skipped = protected(due, now());
    let mut failed = 0;
    for s in &stories {
        if protected(due, now()) {
            skipped = true;
            break;
        }
        let key = s.link_key.as_str();
        if history.get(key).is_some_and(|a| {
            a.samples
                .range(now() / 900 * 900..)
                .any(|(_, p)| p.review.is_none())
        }) || archive.pending.contains_key(key)
        {
            continue;
        }
        match fetch(&tasks::base(root, drafts, &s.id)?, &s.id, key) {
            Ok((t, p)) => {
                archive.pending.entry(key.into()).or_default().insert(t, p);
            }
            Err(_) => failed += 1,
        }
    }
    let n = archive.pending.len();
    archive.save(root, drafts, &catalog::clock(now())[..10], stories, history)?;
    println!("collected={n} failed={failed}");
    ensure!(failed == 0, "incomplete collection");
    Ok(skipped)
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn point(n: u64) -> Point {
        Point {
            reading: n,
            notified: Some(3),
            failed: Some(0),
            all: true,
            review: None,
        }
    }
    #[test]
    fn background_retry_dedup_and_recovery() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let drafts = root.join("copies");
        let guard = lock(&drafts)?;
        assert!(lock(&drafts).is_err());
        fs::create_dir(root.join("schedules"))?;
        let stories = ["a", "b"]
            .map(|id| Story {
                id: id.into(),
                title: id.into(),
                link_key: id.into(),
                ..Default::default()
            })
            .to_vec();
        for id in ["a", "b"] {
            fs::write(root.join(format!("schedules/{id}.schedule.json")), "{}")?;
        }
        batch(root, &drafts, stories.clone(), &[now()], |_, _, _| {
            panic!("protected")
        })?;
        assert!(
            batch(root, &drafts, stories.clone(), &[], |_, id, _| {
                ensure!(id == "a", "offline");
                Ok((now(), point(7)))
            })
            .is_err()
        );
        let before = load(&drafts)?;
        assert_eq!(before["a"].samples.len(), 1);
        assert!(before["b"].samples.is_empty());
        drop(guard);
        let _guard = lock(&drafts)?;
        batch(root, &drafts, stories.clone(), &[], |_, id, _| {
            assert_eq!(id, "b");
            Ok((now(), point(3)))
        })?;
        let md = drafts.join(format!("analytics/{}.md", &catalog::clock(now())[..10]));
        let expected = fs::read_to_string(&md)?;
        assert!(expected.contains("累计阅读合计 10"));
        fs::remove_file(&md)?;
        batch(root, &drafts, stories, &[], |_, _, _| panic!("duplicate"))?;
        assert_eq!(fs::read_to_string(md)?, expected);
        Ok(())
    }
    #[test]
    fn midnight_and_corrections() {
        let mut b = Book::new();
        let a = b.entry("a".into()).or_default();
        a.samples.insert(57599, point(7));
        a.samples.insert(57600, point(6));
        a.samples.insert(57601, point(8));
        a.samples.insert(57601, point(5));
        let (_, first) = report(&b, "1970-01-01");
        assert!(first.contains("待比较") && first.contains("23:59:59"));
        let (_, next) = report(&b, "1970-01-02");
        assert!(
            next.contains("变化 -1") && next.contains("2 个采样点") && !next.contains("23:59:59")
        );
        assert_eq!(report(&b, "1970-01-03").0.rows.row_count(), 0);
    }

    #[test]
    fn only_matching_verified_reports_survive_restart() -> Result<()> {
        let root = tempfile::tempdir()?;
        let url = "https://mp.weixin.qq.com/s/example";
        let s = Story {
            id: "demo".into(),
            at: "1970-01-01 08:00".into(),
            link_key: format!("{:x}", Sha256::digest(url.as_bytes())).into(),
            ..Default::default()
        };
        let plan = serde_json::json!({"id":"demo"});
        let mut series = Series::new();
        for t in 1..=4 {
            let path = root.path().join(format!("checks/check-{t}"));
            fs::create_dir_all(&path)?;
            let r = serde_json::json!({"id":"demo","checked_at":t,"plan":if t==2 {serde_json::Value::Null}else{plan.clone()},
                "url":url,"page":{"identity":t!=3},"home":{"url":if t==4 {"foreign"}else{url},"reading":0},"passed":true});
            fs::write(path.join("report.json"), serde_json::to_vec(&r)?)?;
        }
        import(root.path(), "checks", &s, &plan, &mut series)?;
        let path = root.path().join("history.json");
        atomic(&path, &serde_json::to_vec(&series)?)?;
        let mut restored: Series = serde_json::from_slice(&fs::read(path)?)?;
        import(root.path(), "checks", &s, &plan, &mut restored)?;
        assert_eq!(restored, series);
        assert_eq!(restored.len(), 1);
        assert_eq!(restored[&1].reading, 0);
        assert!(restored[&1].notified.is_none());
        Ok(())
    }
}

fn period(book: &Book, date: &str, days: i64) -> Daily {
    let end = calendar::parse(date)
        .expect("report date")
        .midnight()
        .assume_offset(time::macros::offset!(+8))
        .unix_timestamp()
        + 86400;
    let mut rows = vec![];
    for a in book.values() {
        let mut observed = vec![];
        let mut bars = vec![];
        for i in 1..=days {
            let t = end - i * 86400;
            let mut bar = ReadingBar {
                stamp: catalog::clock(t)[5..10].into(),
                amount: "—".into(),
                source: "无采样".into(),
                ratio: 0.,
            };
            if let Some((&when, p)) = a.samples.range(t..t + 86400).next_back() {
                observed.push((when, p));
                bar.amount = p.reading.to_string().into();
                bar.source = "当日末次".into();
            }
            bars.push(bar);
        }
        let Some(&(_, latest)) = observed.first() else {
            continue;
        };
        let max = observed
            .iter()
            .map(|(_, p)| p.reading)
            .max()
            .unwrap()
            .max(1);
        for b in &mut bars {
            if let Ok(v) = b.amount.parse::<u64>() {
                b.ratio = v as f32 / max as f32
            }
        }
        observed.reverse();
        rows.push(Trend {
            title: a.title.as_str().into(),
            value: latest.reading.to_string().into(),
            growth: change(growth(&observed)).into(),
            notice: format!("有记录 {} / {days} 天", observed.len()).into(),
            review: "按每日末次读数比较".into(),
            bars: model(bars),
        });
    }
    Daily {
        day: date.into(),
        summary: format!(
            "截至 {date}   ·   近 {days} 天   ·   {} 篇有数据",
            rows.len()
        )
        .into(),
        rows: model(rows),
    }
}
pub fn connect(ui: &Desktop, drafts: PathBuf) {
    let weak = ui.as_weak();
    ui.on_period(move |day, days| {
        let ui = weak.unwrap();
        if days == 1 {
            ui.set_span(1);
            return;
        }
        if !matches!(days, 7 | 30) || calendar::parse(&day).is_none() {
            return;
        }
        match load(&drafts) {
            Ok(b) => {
                ui.set_range_report(period(&b, &day, days.into()));
                ui.set_span(days)
            }
            Err(_) => ui.set_report_error(true),
        }
    });
}
#[test]
fn missing_days_are_not_zeros() {
    let mut b = Book::new();
    let a = b.entry("x".into()).or_default();
    a.samples.insert(0, tests::point(4));
    a.samples.insert(172800, tests::point(6));
    let row = period(&b, "1970-01-03", 7).rows.row_data(0).unwrap();
    assert_eq!(row.growth, "+2");
    assert_eq!(row.bars.row_data(1).unwrap().amount, "—");
}
