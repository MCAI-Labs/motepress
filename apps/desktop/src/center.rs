//! Local history, comparable date windows and diagnostics for official statistics.
use super::*;

fn period(ui: &Desktop) -> Result<(Date, i64)> {
    let end = yesterday();
    let days = i64::from(ui.get_official_days());
    match ui.get_insight() {
        3 if !ui.get_history_day().is_empty() => Ok((parse_day(&ui.get_history_day(), end)?, days)),
        4 => range(&ui.get_range_from(), &ui.get_range_to(), end),
        _ => Ok((end, days)),
    }
}
pub(in crate::official) fn parse_day(s: &str, last: Date) -> Result<Date> {
    calendar::parse(s.trim())
        .filter(|d| d.year() >= 2000 && *d <= last)
        .context("日期格式为 YYYY-MM-DD，最晚可选北京时间昨日")
}
fn range(a: &str, b: &str, last: Date) -> Result<(Date, i64)> {
    let end = parse_day(b, last)?;
    let days = (end - parse_day(a, last)?).whole_days() + 1;
    ensure!(
        (1..=30).contains(&days),
        "起止日期须按先后排列，区间限 1 至 30 天"
    );
    Ok((end, days))
}

fn archive(base: &Path, end: Date, days: i64) -> Result<PathBuf> {
    catalog::file(base, &format!("analytics/official/{end}-{days}d.md"))
}
pub(in crate::official) fn export(
    c: &Connection,
    base: &Path,
    end: Date,
    days: i64,
    saved: bool,
) -> Result<PathBuf> {
    let guard = fs::File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(catalog::file(base, "analytics/official/sync.lock")?)?;
    guard.try_lock().context("同步中，请稍后导出")?;
    if !saved {
        ensure!(
            c.query_row(
                "SELECT EXISTS(SELECT 1 FROM metrics WHERE day BETWEEN ? AND ?)",
                params![
                    (end - Duration::days(days - 1)).to_string(),
                    end.to_string()
                ],
                |r| r.get::<_, bool>(0)
            )?,
            "区间内无数据，未导出"
        );
    }
    let parent = catalog::file(base, "analytics/official/exports")?;
    fs::create_dir_all(&parent)?;
    let name = if saved { "saved" } else { "rebuilt" };
    let tmp = tempfile::Builder::new()
        .prefix(&format!("{end}-{days}d-{name}-"))
        .tempdir_in(parent)?;
    if saved {
        for ext in ["md", "account.csv", "articles.csv", "daily.csv"] {
            let file = format!("{end}-{days}d.{ext}");
            let bytes = catalog::bytes(base, &format!("analytics/official/{file}"))?;
            fs::write(tmp.path().join(file), bytes)?;
        }
    } else {
        report(c, end, days, Some(tmp.path()))?;
    }
    Ok(tmp.keep())
}
pub(in crate::official) fn show(
    ui: &Desktop,
    base: &Path,
    c: &Connection,
    save: bool,
) -> Result<()> {
    let tab = ui.get_insight();
    if tab == 3 {
        let mut dates = vec![slint::SharedString::from("最新 · 昨日")];
        let mut q = c.prepare("SELECT DISTINCT day FROM metrics WHERE day<=? ORDER BY day DESC")?;
        for day in q.query_map([yesterday().to_string()], |r| r.get::<_, String>(0))? {
            dates.push(day?.into());
        }
        // Keep the active cutoff first even when the native picker resets on model replacement.
        let selected = ui.get_history_day();
        if !selected.is_empty() {
            dates.retain(|d| *d != selected);
            dates.insert(0, selected);
        }
        ui.set_history_dates(model(dates));
    }
    if tab == 4 && ui.get_range_from().is_empty() && ui.get_range_to().is_empty() {
        ui.set_range_from((yesterday() - Duration::days(6)).to_string().into());
        ui.set_range_to(yesterday().to_string().into());
    }
    let (end, days) = period(ui)?;
    let mut s = report(c, end, days, None)?;
    let mut info = None;
    let mut cards = vec![];
    match tab {
        3 => {
            let orig = archive(base, end, days)?.is_file();
            let saved = orig && ui.get_show_saved();
            if saved {
                let text = String::from_utf8(catalog::bytes(
                    base,
                    &format!("analytics/official/{end}-{days}d.md"),
                )?)?;
                s.sections = text
                    .lines()
                    .filter(|l| !l.is_empty() && !l.contains("| --- |"))
                    .map(|l| {
                        if l.starts_with('#') {
                            heading(l.trim_start_matches('#').trim())
                        } else if let Some((a, b)) = l.trim_start_matches("- **").split_once("**") {
                            row(a, b.trim())
                        } else if let Some((a, b)) =
                            l.strip_prefix('|').and_then(|v| v.split_once('|'))
                        {
                            row(a.trim(), b.trim_end_matches('|').trim())
                        } else {
                            row("说明", l)
                        }
                    })
                    .collect();
            }
            let mode = if saved {
                "原报 · 保留生成时内容"
            } else if orig {
                "按本地统计重算 · 已有原报"
            } else {
                "暂无原报 · 按本地统计重算"
            };
            info = Some(format!(
                "{} 至 {end}    ·    {mode}    ·    导出另存至 analytics/official/exports",
                end - Duration::days(days - 1)
            ));
            if save {
                let path = export(c, base, end, days, saved)?;
                ui.set_export_note(
                    format!(
                        "已另存    {}",
                        path.file_name().unwrap_or_default().to_string_lossy()
                    )
                    .into(),
                );
            }
        }
        4 => {
            let start = end - Duration::days(days - 1);
            // Do not compare preserved values from a failed refresh with fresh ones.
            let mut failures =
                c.prepare("SELECT day,kind FROM failures WHERE day BETWEEN ? AND ?")?;
            let mut stale = 0;
            for key in failures.query_map(
                params![(start - Duration::days(days)).to_string(), end.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )? {
                s.data.remove(&key?);
                stale += 1;
            }
            (cards, s.sections) = analysis(&s.data, end, days);
            if stale > 0 {
                s.sections.insert(
                    0,
                    row(
                        "已排除失败数据",
                        format!("{stale} 项接口待补采，未使用旧值"),
                    ),
                );
            }
            info = Some(format!(
                "{start} 至 {end}    ·    对照 {} 至 {}    ·    北京时间，缺日不做环比",
                start - Duration::days(days),
                start - Duration::DAY
            ));
        }
        5 => {
            (cards, s.sections) = quality(c, &s.data, end, days)?;
            info = Some(format!(
                "{} 至 {end}    ·    6 项接口 / 天    ·    补采会重新请求所选近 {days} 天，同步将更新昨日的三份报告",
                end - Duration::days(days - 1)
            ));
        }
        _ => {}
    }
    render(ui, s);
    if let Some(label) = info {
        ui.set_official_text(label.into());
        ui.set_figures(model(cards));
    }
    Ok(())
}

fn rate(n: u64, d: u64) -> String {
    if d == 0 {
        NA.into()
    } else {
        format!("{:.1}%", 100. * n as f64 / d as f64)
    }
}
fn analysis(data: &Rows, end: Date, days: i64) -> (Vec<Figure>, Vec<StatsRow>) {
    let window = |last: Date| {
        (0..days)
            .map(|n| account(data, last - Duration::days(n)))
            .collect::<Vec<_>>()
    };
    let now = window(end);
    let prior = window(end - Duration::days(days));
    let sum = |v: &[Vec<String>], i: usize| {
        v.iter()
            .map(|r| r[i].parse::<u64>().ok())
            .sum::<Option<u64>>()
    };
    let mut rows = vec![heading(
        "与前一等长区间比较    /    阅读按日均，其余按日累计",
    )];
    let mut cards = vec![];
    for (idx, title) in [
        (1, "日均阅读"),
        (7, "新增关注"),
        (8, "取消关注"),
        (2, "分享人次"),
        (3, "点赞人次"),
        (5, "收藏人次"),
    ] {
        let a = sum(&now, idx);
        let b = sum(&prior, idx);
        let display = |v: Option<u64>| {
            v.map_or(NA.into(), |n| {
                if idx == 1 {
                    format!("{:.1}", n as f64 / days as f64)
                } else {
                    n.to_string()
                }
            })
        };
        let change = match (a, b) {
            (Some(n), Some(p)) if p > 0 => {
                format!("{:+.1}%", (n as f64 - p as f64) * 100. / p as f64)
            }
            (Some(_), Some(0)) => "基期为零".into(),
            _ => "数据不全".into(),
        };
        cards.push(card(title, &display(a), &change));
        rows.push(row(
            title,
            format!(
                "本期 {}    上期 {}    环比 {change}",
                display(a),
                display(b)
            ),
        ));
    }
    let mut sources = BTreeMap::<String, u64>::new();
    let mut covered = 0;
    for r in &now {
        if let Some(list) = data
            .get(&(r[0].clone(), "getbizsummary".into()))
            .and_then(|v| v.first())
            .and_then(|v| v["detail"]["read_user_source"].as_array())
        {
            if list.is_empty() {
                continue;
            }
            covered += 1;
            for s in list {
                let label = s["scene_desc"].as_str().unwrap_or("其他");
                if label != "全部"
                    && let Some(n) = s["user_count"].as_u64()
                    && n > 0
                {
                    *sources.entry(clean(label)).or_default() += n;
                }
            }
        }
    }
    let total = sources.values().sum();
    let mut ordered = sources.into_iter().collect::<Vec<_>>();
    ordered.sort_by_key(|v| std::cmp::Reverse(v.1));
    let mut extra = vec![heading("阅读来源    /    各渠道日人数之和，不含「全部」")];
    if total == 0 {
        extra.push(row("来源", "暂无可计算的来源占比"));
    }
    for (label, n) in ordered {
        extra.push(row(
            label,
            format!(
                "{n} 人次    占比 {}    来源覆盖 {covered}/{days} 天",
                rate(n, total)
            ),
        ));
    }
    extra.push(heading(
        "单篇转化    /    区间内发表，截至区间末的最新累计快照",
    ));
    let mut count = 0;
    for a in articles(data, end, &[])
        .into_iter()
        .filter(|a| a.date > end - Duration::days(days))
    {
        let Some((d, v)) = a.points.last_key_value() else {
            continue;
        };
        let ratio = |key: &str| {
            v[key]
                .as_u64()
                .zip(v["read_user"].as_u64())
                .map_or(NA.into(), |(n, t)| rate(n, t))
        };
        extra.push(row(
            a.name,
            format!(
                "截至 {d}    阅读后关注率 {}    分享率 {}    点赞率 {}    收藏率 {}",
                ratio("read_subscribe_user"),
                ratio("share_user"),
                ratio("like_user"),
                ratio("collection_user")
            ),
        ));
        count += 1;
    }
    if count == 0 {
        extra.push(row("暂无快照", "所选区间没有可分析的发表记录"));
    }
    extra.push(row(
        "计算口径",
        "分别以阅读后关注、分享、点赞、收藏人数除以单篇阅读人数。互动可能重叠，不相加。",
    ));
    extra.append(&mut rows);
    (cards, extra)
}

fn quality(
    c: &Connection,
    data: &Rows,
    end: Date,
    days: i64,
) -> Result<(Vec<Figure>, Vec<StatsRow>)> {
    let mut gaps = 0;
    let mut failed = 0;
    let mut warnings = 0;
    let mut rows = vec![];
    let mut good = 0;
    let mut counts = BTreeMap::new();
    let mut failures = c.prepare("SELECT EXISTS(SELECT 1 FROM failures WHERE day=? AND kind=?)")?;
    for n in 0..days {
        let d = (end - Duration::days(n)).to_string();
        let mut issues = vec![];
        for k in SERIES {
            let stored = data.get(&(d.clone(), k.to_string()));
            let stale = failures.query_row(params![d, k], |r| r.get::<_, bool>(0))?;
            let entry = counts.entry(k).or_insert(0);
            if stale {
                failed += 1;
                issues.push(format!(
                    "{k} 失败{}",
                    if stored.is_some() {
                        "（保留旧值）"
                    } else {
                        "（无数据）"
                    }
                ));
            } else if stored.is_none() {
                gaps += 1;
                issues.push(format!("{k} 未采"));
            } else {
                *entry += 1;
            }
            if let Some(list) = stored {
                let bad = list.iter().any(|v| v["ref_date"] != d);
                let missing_value = match k {
                    "getbizsummary" => list
                        .first()
                        .and_then(|r| r["detail"]["read_user"].as_u64())
                        .is_none(),
                    "getusercumulate" => list
                        .first()
                        .and_then(|r| r["cumulate_user"].as_u64())
                        .is_none(),
                    "getarticletotaldetail" => list.iter().any(|a| {
                        message_id(a).is_none()
                            || a["detail_list"].as_array().is_none_or(|points| {
                                points.iter().any(|v| {
                                    let day = v["stat_date"].as_str().and_then(calendar::parse);
                                    day.is_none_or(|p| p > end || p.to_string() < d)
                                        || v["read_finish_rate"]
                                            .as_f64()
                                            .is_some_and(|p| !(0.0..=1.0).contains(&p))
                                })
                            })
                    }),
                    _ => false,
                };
                if bad || missing_value {
                    warnings += 1;
                    issues.push(format!("{k} 日期或指标异常"));
                }
            }
        }
        let current = account(data, end - Duration::days(n));
        let previous = account(data, end - Duration::days(n + 1));
        if let (Ok(now), Ok(prior), Ok(net)) = (
            current[9].parse::<i64>(),
            previous[9].parse::<i64>(),
            current[11].parse::<i64>(),
        ) && now - prior != net
        {
            warnings += 1;
            issues.push("累计关注变化与净增不一致，请复核".into());
        }
        if issues.is_empty() {
            good += 1;
        } else {
            rows.push(row(d, issues.join(" · ")));
        }
    }
    let expected = days * SERIES.len() as i64;
    let cards = vec![
        card(
            "接口覆盖",
            &format!("{}/{expected}", expected - gaps - failed),
            "不含失败和旧值",
        ),
        card("正常天数", &format!("{good}/{days}"), "无缺项或提示"),
        card("未采", &gaps.to_string(), "接口 × 日期"),
        card("失败", &failed.to_string(), "待重试"),
        card("需复核", &warnings.to_string(), "日期和指标"),
    ];
    if rows.is_empty() {
        rows.push(row(
            "检查通过",
            "未发现缺采、失败或指标冲突。无发表日允许文章列表为空。",
        ));
    }
    rows.push(heading("接口明细    /    成功返回天数"));
    for (k, n) in counts {
        let label = match k {
            "getbizsummary" => "账号阅读",
            "getarticletotaldetail" => "文章累计",
            "getarticleread" => "文章阅读",
            "getarticleshare" => "文章分享",
            "getusersummary" => "关注变化",
            _ => "累计关注",
        };
        rows.push(row(label, format!("{n}/{days} 天    {k}")));
    }
    Ok((cards, rows))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use time::macros::date;
    #[test]
    fn ranges_and_denominators() {
        let last = date!(2026 - 02 - 01);
        assert_eq!(range("2026-01-03", "2026-02-01", last).unwrap(), (last, 30));
        for (a, b) in [
            ("2026-01-02", "2026-02-01"),
            ("2026-02-01", "2026-01-31"),
            ("2026-02-01", "2026-02-02"),
            ("2026-02-31", "2026-02-01"),
        ] {
            assert!(range(a, b, last).is_err());
        }
        let mut data = Rows::new();
        for (n, count) in [(0, 6), (1, 4)] {
            data.insert(((last-Duration::days(n)).to_string(),"getbizsummary".into()),vec![json!({"detail":{"read_user":count,"share_user":0,"read_user_source":[{"scene_desc":"全部","user_count":6},{"scene_desc":"A","user_count":3},{"scene_desc":"B","user_count":3}]}})]);
        }
        data.insert((last.to_string(),"getarticletotaldetail".into()),vec![json!({"title":"example","msgid":9,"detail_list":[{"stat_date":"2026-02-01","read_user":4,"read_subscribe_user":1,"share_user":2}]})]);
        let (cards, rows) = analysis(&data, last, 1);
        assert_eq!(cards[0].delta, "+50.0%");
        assert_eq!(cards[3].delta, "基期为零");
        assert_eq!(analysis(&data, last, 2).0[0].delta, "数据不全");
        assert!(
            rows.iter()
                .any(|r| r.title == "A" && r.detail.contains("50.0%"))
        );
        assert!(rows.iter().any(|r| r.title == "example"
            && r.detail.contains("25.0%")
            && r.detail.contains("分享率 50.0%")));
        assert_eq!(rate(1, 0), NA);
    }
    #[test]
    fn history_is_immutable_and_partial_exports_are_removed() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let base = temp.path();
        let c = db(base)?;
        let d = date!(2026 - 01 - 01);
        let folder = dir(base)?;
        assert!(export(&c, base, d, 1, false).is_err());
        save(
            &c,
            d,
            "getbizsummary",
            json!({"list":[{"ref_date":d.to_string(),"detail":{"read_user":8}}]}),
        )?;
        report(&c, d, 1, Some(&folder))?;
        let original = fs::read(archive(base, d, 1)?)?;
        save(
            &c,
            d,
            "getbizsummary",
            json!({"list":[{"ref_date":d.to_string(),"detail":{"read_user":9}}]}),
        )?;
        let a = export(&c, base, d, 1, true)?;
        let b = export(&c, base, d, 1, false)?;
        assert_eq!(fs::read(a.join("2026-01-01-1d.md"))?, original);
        assert_ne!(fs::read(b.join("2026-01-01-1d.md"))?, original);
        assert_eq!(fs::read(archive(base, d, 1)?)?, original);
        fs::remove_file(folder.join("2026-01-01-1d.daily.csv"))?;
        assert!(export(&c, base, d, 1, true).is_err());
        assert_eq!(fs::read_dir(folder.join("exports"))?.count(), 2);
        Ok(())
    }
    #[test]
    fn separates_stale_missing_and_inconsistent() -> Result<()> {
        let t = tempfile::tempdir()?;
        let c = db(t.path())?;
        let d = date!(2026 - 01 - 02);
        let mut data = Rows::new();
        for k in SERIES {
            data.insert((d.to_string(), k.into()), vec![]);
        }
        data.insert(
            (d.to_string(), "getbizsummary".into()),
            vec![json!({"ref_date":"2026-01-02","detail":{"read_user":0}})],
        );
        for (day, n) in [(d, 5), (d - Duration::DAY, 3)] {
            data.insert(
                (day.to_string(), "getusercumulate".into()),
                vec![json!({"ref_date":day.to_string(),"cumulate_user":n})],
            );
        }
        data.remove(&(d.to_string(), "getarticleshare".into()));
        c.execute(
            "INSERT INTO failures VALUES('2026-01-02','getarticleread','offline')",
            [],
        )?;
        let (cards, rows) = quality(&c, &data, d, 1)?;
        assert_eq!(cards[0].amount, "4/6");
        for i in [2, 3, 4] {
            assert_eq!(cards[i].amount, "1");
        }
        assert!(rows[0].detail.contains("保留旧值"));
        Ok(())
    }
}
