//! Official statistics live in a separate store. Never write schedules or legacy reports.
use super::*;
#[path = "insights.rs"]
mod insights;
use motepress_wechat::{SERIES, Statistics};
use rusqlite::{Connection, params};
use serde_json::Value;
use time::{Date, Duration};

pub(super) fn export_report(base: &Path, request: &[String]) -> Result<PathBuf> {
    let [date, span, mode] = request else {
        anyhow::bail!("需要截止日、天数和导出模式")
    };
    let end = insights::center::parse_day(date, yesterday())?;
    let days = span.parse::<i64>()?;
    ensure!(
        matches!(days, 1 | 7 | 30) && matches!(mode.as_str(), "saved" | "rebuilt"),
        "仅支持 1/7/30 天与 saved/重算 rebuilt 模式"
    );
    let c = Connection::open_with_flags(
        catalog::file(base, "analytics/official/stats.sqlite3")?,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    let tx = c.unchecked_transaction()?;
    insights::center::export(&tx, base, end, days, mode == "saved")
}
pub(super) fn yesterday() -> Date {
    (time::OffsetDateTime::now_utc() + Duration::hours(8)).date() - Duration::DAY
}
fn dir(base: &Path) -> Result<PathBuf> {
    let p = catalog::file(base, "analytics/official")?;
    fs::create_dir_all(&p)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&p, fs::Permissions::from_mode(0o700))?;
    }
    Ok(p)
}
fn db(base: &Path) -> Result<Connection> {
    let p = dir(base)?;
    let c = Connection::open(catalog::file(&p, "stats.sqlite3")?)?;
    c.execute_batch("PRAGMA trusted_schema=OFF;
 CREATE TABLE IF NOT EXISTS failures(day TEXT,kind TEXT,reason TEXT,PRIMARY KEY(day,kind));
 CREATE TABLE IF NOT EXISTS binding(id INTEGER PRIMARY KEY CHECK(id=1),account TEXT,app TEXT);
 CREATE TABLE IF NOT EXISTS metrics(day TEXT,kind TEXT,data TEXT,PRIMARY KEY(day,kind));
 CREATE TABLE IF NOT EXISTS legacy(article TEXT,stamp INTEGER,point TEXT,PRIMARY KEY(article,stamp));")?;
    Ok(c)
}
fn bind(c: &mut Connection, base: &Path, account: &str, app: &str) -> Result<()> {
    let tx = c.transaction()?;
    tx.execute(
        "INSERT OR IGNORE INTO binding VALUES(1,?,?)",
        params![account, app],
    )?;
    ensure!(
        tx.query_row(
            "SELECT app=? AND account=? FROM binding",
            params![app, account],
            |r| r.get::<_, bool>(0)
        )?,
        "账号不匹配，请使用独立目录"
    );
    let old = catalog::file(base, "analytics/history.json")?;
    if old.exists() {
        let v: Value = serde_json::from_slice(&catalog::bytes(base, "analytics/history.json")?)?;
        for (id, row) in v.as_object().context("invalid history")? {
            for (t, p) in row["samples"].as_object().context("invalid samples")? {
                tx.execute(
                    "INSERT OR IGNORE INTO legacy VALUES(?,?,?)",
                    params![id, t.parse::<i64>()?, p.to_string()],
                )?;
            }
        }
    }
    tx.commit()?;
    Ok(())
}
fn save(c: &Connection, date: Date, kind: &str, v: Value) -> Result<()> {
    ensure!(v["is_delay"].as_bool() != Some(true), "{kind} 数据延迟");
    let mut rows = v["list"].as_array().context("缺少统计列表")?.clone();
    if rows.is_empty()
        && c.query_row(
            "SELECT EXISTS(SELECT 1 FROM metrics WHERE day=? AND kind=? AND data!='[]')",
            params![date.to_string(), kind],
            |r| r.get::<_, bool>(0),
        )?
    {
        anyhow::bail!("空响应，已保留上次统计");
    }
    for r in &mut rows {
        ensure!(r["ref_date"] == date.to_string(), "日期不匹配");
        if kind == "getarticletotaldetail" {
            ensure!(
                r["detail_list"].is_array() && r["title"].is_string(),
                "无效的文章详情"
            );
        }
        // Public URLs aren't needed and may carry tracking parameters.
        r.as_object_mut()
            .context("invalid row")?
            .remove("content_url");
    }
    c.execute(
        "INSERT OR REPLACE INTO metrics VALUES(?,?,?)",
        params![date.to_string(), kind, serde_json::to_string(&rows)?],
    )?;
    Ok(())
}
fn first_day(c: &Connection, end: Date, days: i64) -> Result<String> {
    let oldest: Option<String> = c.query_row(
        "SELECT min(day) FROM (SELECT day FROM metrics UNION ALL SELECT day FROM failures)",
        [],
        |r| r.get(0),
    )?;
    let start = (end - Duration::days(days - 1)).to_string();
    Ok(oldest.map_or(start.clone(), |v| v.min(start)))
}
fn missing(c: &Connection, day: &str, kind: &str) -> Result<bool> {
    Ok(c.query_row("SELECT NOT EXISTS(SELECT 1 FROM metrics WHERE day=?1 AND kind=?2) OR EXISTS(SELECT 1 FROM failures WHERE day=?1 AND kind=?2)",params![day,kind],|r|r.get(0))?)
}
pub(super) fn binding(base: &Path) -> Result<Option<String>> {
    use rusqlite::OptionalExtension;
    let p = catalog::file(base, "analytics/official/stats.sqlite3")?;
    if !p.is_file() {
        return Ok(None);
    }
    let c = Connection::open_with_flags(p, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    Ok(c.query_row("SELECT account FROM binding", [], |r| r.get(0))
        .optional()?)
}
pub(super) fn inspect(base: &Path, optimize: bool) -> Result<String> {
    let path = catalog::file(base, "analytics/official/stats.sqlite3")?;
    ensure!(path.is_file(), "请先同步官方统计");
    let c = Connection::open_with_flags(
        path,
        if optimize {
            rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE
        } else {
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
        },
    )?;
    let check: String = c.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    ensure!(check == "ok", "数据库完整性异常，请先备份");
    if optimize {
        c.execute_batch("PRAGMA optimize;")?;
    }
    let has_failures: bool = c.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='failures')",
        [],
        |r| r.get(0),
    )?;
    let end = yesterday();
    let mut out = String::from(if optimize {
        "SQLite 完整性正常 · 优化已执行"
    } else {
        "SQLite 完整性正常"
    });
    let first = if has_failures {
        first_day(&c, end, 1)?
    } else {
        c.query_row(
            "SELECT coalesce(min(day),?1) FROM metrics",
            [end.to_string()],
            |r| r.get(0),
        )?
    };
    for k in SERIES {
        let mut gaps = vec![];
        for n in 0..30 {
            let date = (end - Duration::days(n)).to_string();
            if date < first {
                break;
            }
            if !c.query_row(
                "SELECT EXISTS(SELECT 1 FROM metrics WHERE day=? AND kind=?)",
                params![date, k],
                |r| r.get::<_, bool>(0),
            )? {
                gaps.push(date);
            }
        }
        out.push_str(&format!(
            "\n{k}   ·   {}",
            if gaps.is_empty() {
                "无缺日".into()
            } else {
                format!("缺 {} 天   {}", gaps.len(), gaps.join("、"))
            }
        ));
    }
    if has_failures {
        let mut q = c.prepare("SELECT day,kind,reason FROM failures ORDER BY day DESC,kind")?;
        for row in q.query_map([], |r| {
            Ok(format!(
                "\n{}  {}  {}",
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?
            ))
        })? {
            out.push_str(&row?);
        }
    }
    Ok(out)
}
fn collect(
    c: &Connection,
    end: Date,
    days: i64,
    mut fetch: impl FnMut(&str, &str) -> Result<Value>,
) -> Result<()> {
    let mut errors = vec![];
    let mut budget = 18;
    let first = first_day(c, end, days)?;
    c.execute(
        "DELETE FROM failures WHERE day<?",
        [(end - Duration::days(29)).to_string()],
    )?;
    for n in 0..30 {
        let date = end - Duration::days(n);
        let day = date.to_string();
        for kind in SERIES {
            if n >= days {
                let refresh = kind == "getarticletotaldetail" && c.query_row(
                    "SELECT EXISTS(SELECT 1 FROM metrics WHERE day=? AND kind=? AND data!='[]')",
                    params![day,kind],
                    |r|r.get::<_,bool>(0)
                )?;
                if !refresh {
                    if day < first || budget == 0 || !missing(c, &day, kind)? {
                        continue;
                    }
                    budget -= 1;
                }
            }
            let result = fetch(kind, &day).and_then(|v| {
                if v["is_delay"].as_bool() == Some(true) {
                    std::thread::sleep(std::time::Duration::from_secs(5));
                    save(c, date, kind, fetch(kind, &day)?)
                } else {
                    save(c, date, kind, v)
                }
            });
            if let Err(e) = result {
                c.execute(
                    "INSERT OR REPLACE INTO failures VALUES(?,?,?)",
                    params![day, kind, e.to_string()],
                )?;
                errors.push(format!("{day} {kind} {e}"));
            } else {
                c.execute(
                    "DELETE FROM failures WHERE day=? AND kind=?",
                    params![day, kind],
                )?;
            }
        }
    }
    if budget == 0 {
        for n in days..30 {
            let d = (end - Duration::days(n)).to_string();
            if d < first {
                break;
            }
            for k in SERIES {
                if missing(c, &d, k)? && errors.is_empty() {
                    anyhow::bail!("历史缺口尚未补齐，下次同步继续 · {d} {k}");
                }
            }
        }
    }
    ensure!(
        errors.is_empty(),
        "部分统计未更新（{} 项） · {}",
        errors.len(),
        errors[0]
    );
    Ok(())
}
pub fn sync(base: &Path, account: Option<&str>, days: i64) -> Result<()> {
    ensure!((1..=30).contains(&days), "只支持 1–30 天");
    let p = dir(base)?;
    let f = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(catalog::file(&p, "sync.lock")?)?;
    f.try_lock().context("同步进行中")?;
    let mut c = db(base)?;
    let end = yesterday();
    let result = (|| -> Result<()> {
        let alias = match account {
            Some(a) => a.to_owned(),
            None => c
                .query_row("SELECT account FROM binding", [], |r| r.get(0))
                .context("请先用 --stats-account 绑定统计账号")?,
        };
        if let Some(cfg) = account::load(base, None)? {
            ensure!(cfg.account == alias, "与本库微信草稿账号不一致");
        }
        let (api, app) = Statistics::connect(&alias)?;
        bind(&mut c, base, &alias, &app)?;
        let result = collect(&c, end, days, |k, d| api.day(k, d));
        for span in [1, 7, 30] {
            report(&c, end, span, Some(&p))?;
        }
        result
    })();
    let status = match &result {
        Ok(_) => "OK".to_owned(),
        Err(e) => format!("ERROR {e}"),
    };
    daily::atomic(
        &catalog::file(&p, "status.txt")?,
        format!(
            "{} {status}",
            catalog::clock(time::OffsetDateTime::now_utc().unix_timestamp())
        )
        .as_bytes(),
    )?;
    result
}
pub(super) fn num(v: &Value) -> String {
    v.as_u64().map_or("—".into(), |n| n.to_string())
}
fn message_id(item: &Value) -> Option<String> {
    let id = &item["msgid"];
    id.as_str()
        .map(str::to_owned)
        .or_else(|| id.as_u64().map(|n| n.to_string()))
        .filter(|s| !s.is_empty())
}
fn clean(s: &str) -> String {
    let mut v = s.replace(['\r', '\n', '\t', '|'], " ");
    if v.trim_start().starts_with(['=', '+', '-', '@']) {
        v.insert(0, '\'');
    }
    v
}
fn csv(rows: &[Vec<String>]) -> String {
    rows.iter()
        .map(|r| {
            r.iter()
                .map(|s| format!("\"{}\"", clean(s).replace('"', "\"\"")))
                .collect::<Vec<_>>()
                .join(",")
        })
        .collect::<Vec<_>>()
        .join("\r\n")
}
type Rows = BTreeMap<(String, String), Vec<Value>>;
fn total(list: Option<&Vec<Value>>, k: &str) -> String {
    match list {
        None => "—".into(),
        Some(a) => a
            .iter()
            .map(|r| r[k].as_u64())
            .sum::<Option<u64>>()
            .map_or("—".into(), |n| n.to_string()),
    }
}
fn source(v: &Value) -> String {
    v["read_user_source"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s["user_count"].as_u64().unwrap_or(0) > 0)
        .map(|s| {
            format!(
                "{} {}",
                clean(s["scene_desc"].as_str().unwrap_or("其他")),
                num(&s["user_count"])
            )
        })
        .collect::<Vec<_>>()
        .join(" · ")
}
pub struct Summary {
    end: Date,
    data: Rows,
    table: Vec<Vec<String>>,
    brief_len: usize,
    pub sections: Vec<StatsRow>,
    pub text: String,
    pub bars: Vec<ReadingBar>,
}
fn report(c: &Connection, end: Date, span: i64, out: Option<&Path>) -> Result<Summary> {
    let start = end - Duration::days(span - 1);
    let mut q =
        c.prepare("SELECT day,kind,data FROM metrics WHERE day BETWEEN ? AND ? ORDER BY day DESC")?;
    let mut data = Rows::new();
    let mut rows = q.query(params![
        (end - Duration::days(89)).to_string(),
        end.to_string()
    ])?;
    while let Some(r) = rows.next()? {
        data.insert(
            (r.get(0)?, r.get(1)?),
            serde_json::from_str(&r.get::<_, String>(2)?)?,
        );
    }
    let mut text = format!(
        "微信官方统计   {start} 至 {end}   ·   北京时间   ·   缺采记为 —，跨日人数不相加\n"
    );
    let mut table = vec![
        vec![
            "日期",
            "阅读人数",
            "分享",
            "点赞",
            "在看",
            "收藏",
            "留言",
            "新增关注",
            "取消关注",
            "累计关注",
            "阅读来源",
            "净增关注",
        ]
        .into_iter()
        .map(String::from)
        .collect(),
    ];
    for n in 0..span {
        table.push(insights::account(&data, end - Duration::days(n)));
    }
    let bars = insights::chart(
        table
            .iter()
            .skip(1)
            .rev()
            .map(|r| (r[0][5..].to_owned(), r[1].clone()))
            .collect(),
    );
    let mut articles = vec![
        vec![
            "文章",
            "发表日期",
            "统计截至",
            "阅读人数",
            "完读率",
            "分享",
            "点赞",
            "在看",
            "收藏",
            "留言",
            "阅读后关注",
            "阅读来源",
        ]
        .into_iter()
        .map(String::from)
        .collect(),
    ];
    for ((day, k), list) in data.iter().rev() {
        if k != "getarticletotaldetail" {
            continue;
        }
        for r in list {
            if let Some(v) = r["detail_list"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|v| {
                    v["stat_date"].as_str().is_some_and(|d| {
                        d >= start.to_string().as_str() && d <= end.to_string().as_str()
                    })
                })
                .max_by_key(|v| v["stat_date"].as_str())
            {
                let mut line = vec![
                    clean(r["title"].as_str().unwrap_or("")),
                    day.clone(),
                    v["stat_date"].as_str().unwrap_or_default().into(),
                    num(&v["read_user"]),
                    v["read_finish_rate"]
                        .as_f64()
                        .map_or("—".into(), |f| format!("{:.1}%", 100. * f)),
                ];
                for key in [
                    "share_user",
                    "like_user",
                    "zaikan_user",
                    "collection_user",
                    "comment_count",
                    "read_subscribe_user",
                ] {
                    line.push(num(&v[key]));
                }
                line.push(source(v));
                articles.push(line);
            }
        }
    }
    let mut by_id = BTreeMap::new();
    for ((_, kind), list) in &data {
        if kind == "getarticletotaldetail" {
            for item in list {
                let Some(id) = message_id(item) else { continue };
                by_id.insert(id, clean(item["title"].as_str().unwrap_or("")));
            }
        }
    }
    let mut per_day = BTreeMap::new();
    for ((day, kind), list) in &data {
        if day < &start.to_string()
            || !matches!(kind.as_str(), "getarticleread" | "getarticleshare")
        {
            continue;
        }
        for item in list {
            let Some(id) = message_id(item) else { continue };
            let entry = per_day.entry((day, id.clone())).or_insert_with(|| {
                vec![
                    day.clone(),
                    by_id.get(&id).cloned().unwrap_or(id),
                    "—".into(),
                    "—".into(),
                ]
            });
            if kind == "getarticleread" {
                entry[2] = num(&item["detail"]["read_user"]);
            } else {
                entry[3] = num(&item["detail"]["share_user"]);
            }
        }
    }
    let mut daily = vec![vec![
        "日期".into(),
        "文章".into(),
        "阅读人数".into(),
        "分享人数".into(),
    ]];
    daily.extend(per_day.into_values().rev());
    let failures = if c.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='failures' AND type='table')",
        [],
        |r| r.get::<_, bool>(0),
    )? {
        c.query_row(
            "SELECT count(*) FROM failures WHERE day BETWEEN ? AND ?",
            params![start.to_string(), end.to_string()],
            |r| r.get(0),
        )?
    } else {
        0
    };
    let prev = insights::account(&data, start - Duration::DAY);
    let mut sections = insights::brief(&table, &prev, failures);
    let brief_len = sections.len();
    let report_type = match span {
        1 => "日报",
        7 => "滚动周报",
        _ => "滚动月报",
    };
    text = format!("# {report_type} · {end}\n\n{text}\n");
    for r in &sections[1..] {
        text.push_str(&format!("- **{}**  {}\n", r.title, r.detail));
    }
    text.push_str("\n阅读波动提醒采用日差至少 5 人且变化至少 50% 的规则，前日为零时只看人数。净增关注为负也会提醒。\n");

    for (name, lines) in [
        ("文章累计数据（区间内最后一条）", &articles),
        ("账号每日数据", &table),
        ("单篇每日数据", &daily),
    ] {
        text.push_str(&format!("\n## {name}\n\n"));
        sections.push(StatsRow {
            title: name.into(),
            header: true,
            ..Default::default()
        });
        for (i, line) in lines.iter().enumerate() {
            text.push_str(&format!("| {} |\n", line.join(" | ")));
            if i == 0 {
                text.push_str(&format!("|{}\n", " --- |".repeat(line.len())));
                continue;
            }
            let fields = lines[0]
                .iter()
                .zip(line)
                .skip(1)
                .filter(|(_, v)| !v.is_empty())
                .map(|(k, v)| format!("{k} {v}"))
                .collect::<Vec<_>>();
            sections.push(StatsRow {
                title: line[0].as_str().into(),
                detail: fields.join("   ·   ").into(),
                header: false,
            });
        }
        if lines.len() == 1 {
            sections.push(StatsRow {
                title: "暂无数据".into(),
                ..Default::default()
            });
            text.push_str("暂无数据\n");
        }
    }
    if let Some(p) = out {
        let stem = format!("{end}-{span}d");
        for (suffix, content) in [
            ("md", text.clone()),
            ("account.csv", csv(&table)),
            ("articles.csv", csv(&articles)),
            ("daily.csv", csv(&daily)),
        ] {
            daily::atomic(
                &catalog::file(p, &format!("{stem}.{suffix}"))?,
                content.as_bytes(),
            )?;
        }
    }
    Ok(Summary {
        end,
        data,
        table,
        brief_len,
        text,
        bars,
        sections,
    })
}
pub(super) fn view(ui: &Desktop, base: &Path) {
    show(ui, base, false);
}
fn show(ui: &Desktop, base: &Path, export: bool) {
    let get = || -> Result<()> {
        let p = catalog::file(base, "analytics/official/stats.sqlite3")?;
        ensure!(p.is_file(), "首次同步请填写钥匙串账号别名");
        let c = Connection::open_with_flags(p, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let tx = c.unchecked_transaction()?;
        insights::center::show(ui, base, &tx, export)
    };
    match get() {
        Ok(()) => (),
        Err(e) => {
            ui.set_figures(ModelRc::default());
            ui.set_article_list(ModelRc::default());
            ui.set_section_list(ModelRc::default());
            ui.set_stat_rows(ModelRc::default());
            ui.set_official_bars(ModelRc::default());
            ui.set_official_text(e.to_string().into());
        }
    }
}
pub fn connect(ui: &Desktop, base: PathBuf) {
    let weak = ui.as_weak();
    ui.on_official(move |days| {
        let ui = weak.unwrap();
        if days == -1 && ui.get_insight() == 3 {
            ui.set_export_note("".into());
            show(&ui, &base, true);
            return;
        }
        if days > 0 {
            ui.set_official_days(days);
            view(&ui, &base);
            return;
        }
        if ui.get_isolated() {
            ui.set_sync_note("测试空间禁止在线统计".into());
            return;
        }
        if ui.get_sync_busy() || ui.get_working() {
            return;
        }
        let account = ui.get_stats_alias().to_string();
        let path = base.clone();
        let weak = ui.as_weak();
        ui.set_sync_busy(true);
        ui.set_sync_note("同步中…".into());
        let days = i64::from(ui.get_official_days());
        std::thread::spawn(move || {
            let result = sync(
                &path,
                (!account.is_empty()).then_some(account.as_str()),
                days,
            );
            let _ = weak.upgrade_in_event_loop(move |ui| {
                ui.set_sync_busy(false);
                if let Ok(Some(alias)) = binding(&path) {
                    ui.set_bound_alias(alias.as_str().into());
                    if ui.get_account_alias().is_empty() {
                        ui.set_account_alias(alias.into());
                    }
                }
                ui.set_sync_note(match result {
                    Ok(_) => "已导出至副本目录 analytics/official".into(),
                    Err(e) => e.to_string().into(),
                });
                view(&ui, &path);
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use time::macros::date;

    #[test]
    fn bounded_repair_continues_next_run() -> Result<()> {
        let t = tempfile::tempdir()?;
        let c = db(t.path())?;
        let d = yesterday();
        save(&c, d - Duration::days(5), SERIES[0], json!({"list":[]}))?;
        let mut calls = 0;
        let r = collect(&c, d, 1, |_, _| {
            calls += 1;
            Ok(json!({"list":[]}))
        });
        assert!(r.unwrap_err().to_string().contains("下次同步"));
        assert_eq!(calls, 24);
        collect(&c, d, 1, |_, _| Ok(json!({"list":[]})))?;
        assert_eq!(
            c.query_row("SELECT count(*) FROM metrics", [], |r| r.get::<_, i64>(0))?,
            36
        );
        Ok(())
    }
    #[test]
    fn gap_repair_and_failure_recovery() -> Result<()> {
        let t = tempfile::tempdir()?;
        let c = db(t.path())?;
        let end = yesterday();
        let empty = || json!({"list":[]});
        collect(&c, end, 5, |_, _| Ok(empty()))?;
        let day = (end - Duration::days(4)).to_string();
        c.execute(
            "DELETE FROM metrics WHERE day=? AND kind='getarticleshare'",
            [&day],
        )?;
        let mut calls = 0;
        assert!(
            collect(&c, end, 1, |_, d| {
                calls += 1;
                if d == day {
                    anyhow::bail!("offline")
                }
                Ok(empty())
            })
            .is_err()
        );
        assert_eq!(calls, 7);
        assert!(inspect(t.path(), false)?.contains("offline"));
        collect(&c, end, 1, |_, _| Ok(empty()))?;
        assert!(!missing(&c, &day, "getarticleshare")?);
        assert!(!inspect(t.path(), true)?.contains("offline"));
        Ok(())
    }
    #[test]
    fn migration_binding_and_exclusive_writer() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let base = temp.path();
        let mut c = db(base)?;
        let old = base.join("analytics/history.json");
        let bytes = br#"{"example":{"samples":{"12":{"reading":7}}}}"#;
        fs::write(&old, bytes)?;
        bind(&mut c, base, "test", "first")?;
        bind(&mut c, base, "test", "first")?;
        assert!(bind(&mut c, base, "test", "second").is_err());
        assert_eq!(
            c.query_row("SELECT count(*) FROM legacy", [], |r| r.get::<_, i64>(0))?,
            1
        );
        assert_eq!(fs::read(&old)?, bytes);
        let guard = fs::File::create(dir(base)?.join("sync.lock"))?;
        guard.try_lock()?;
        assert!(
            sync(base, None, 1)
                .unwrap_err()
                .to_string()
                .contains("进行中")
        );
        Ok(())
    }
    #[test]
    fn retries_and_distinct_metrics() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let base = tmp.path();
        let c = db(base)?;
        let d = date!(2026 - 01 - 01);
        let row = json!({"ref_date":"2026-01-01","detail":{"read_user":0}});
        let v = json!({"list":[row]});
        save(&c, d, "getbizsummary", v.clone())?;
        assert!(save(&c, d, "getbizsummary", json!({"is_delay":true,"list":[]})).is_err());
        assert!(collect(&c, d, 1, |_, _| anyhow::bail!("offline")).is_err());
        let a = report(&c, d, 7, None)?;
        assert_eq!(a.bars[6].amount, "0");
        assert_eq!(a.bars[0].amount, "—");
        for _ in 0..2 {
            collect(&c, d, 1, |k, _| {
                Ok(match k {
                    "getbizsummary" => v.clone(),
                    "getarticletotaldetail" => {
                        json!({"list":[{"msgid":"1","ref_date":"2026-01-01","title":"=test","detail_list":[{"stat_date":"2026-01-01","read_user":4,"read_finish_rate":0.25}]}]})
                    }
                    _ => json!({"list":[]}),
                })
            })?;
        }
        assert_eq!(
            c.query_row("SELECT count(*) FROM metrics", [], |r| r.get::<_, i64>(0))?,
            6
        );
        for days in [1, 7, 30] {
            let r = report(&c, d, days, Some(base))?;
            assert!(r.text.contains("25.0%"));
            assert_eq!(
                fs::read_to_string(base.join(format!("{d}-{days}d.md")))?,
                r.text
            );
            assert!(r.text.contains("变化提醒"));
            assert!(
                fs::read_to_string(base.join(format!("{d}-{days}d.account.csv")))?.contains("净增")
            );
            assert!(
                fs::read_to_string(base.join(format!("{d}-{days}d.articles.csv")))?
                    .contains("'=test")
            );
        }
        Ok(())
    }
}
