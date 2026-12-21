//! Official account days and per-article cumulative snapshots have different denominators.
use super::*;
#[path = "center.rs"]
pub(super) mod center;
const NA: &str = "—";

fn row(title: impl AsRef<str>, detail: impl AsRef<str>) -> StatsRow {
    StatsRow {
        title: title.as_ref().into(),
        detail: detail.as_ref().into(),
        header: false,
    }
}
fn heading(title: &str) -> StatsRow {
    StatsRow {
        header: true,
        ..row(title, "")
    }
}
fn card(title: &str, val: &str, hint: &str) -> Figure {
    Figure {
        title: title.into(),
        amount: val.into(),
        delta: hint.into(),
    }
}
fn delta(a: &str, b: &str) -> String {
    match (a.parse::<i64>(), b.parse::<i64>()) {
        (Ok(x), Ok(y)) => format!("较前日 {:+}", x - y),
        _ => "暂无对照".into(),
    }
}
fn percent(v: &Value) -> String {
    v["read_finish_rate"]
        .as_f64()
        .filter(|n| (0.0..=1.0).contains(n))
        .map_or(NA.into(), |n| format!("{:.1}%", n * 100.))
}
pub(super) fn chart(points: Vec<(String, String)>) -> Vec<ReadingBar> {
    let max = points
        .iter()
        .filter_map(|(_, s)| s.trim_end_matches('%').parse::<f32>().ok())
        .fold(1f32, f32::max);
    points
        .into_iter()
        .map(|(stamp, value)| ReadingBar {
            stamp: stamp.into(),
            ratio: value
                .trim_end_matches('%')
                .parse::<f32>()
                .unwrap_or_default()
                / max,
            amount: value.into(),
            source: "官方".into(),
        })
        .collect()
}

pub(super) fn account(data: &Rows, date: Date) -> Vec<String> {
    let d = date.to_string();
    let get = |k: &str| data.get(&(d.clone(), k.into()));
    let b = &get("getbizsummary")
        .and_then(|v| v.first())
        .unwrap_or(&Value::Null)["detail"];
    let users = get("getusersummary");
    let mut line = vec![d.clone()];
    for k in [
        "read_user",
        "share_user",
        "like_user",
        "zaikan_user",
        "collection_user",
        "comment_count",
    ] {
        line.push(num(&b[k]));
    }
    let new = total(users, "new_user");
    let lost = total(users, "cancel_user");
    let net = match (new.parse::<i64>(), lost.parse::<i64>()) {
        (Ok(a), Ok(b)) => (a - b).to_string(),
        _ => NA.into(),
    };
    line.extend([
        new,
        lost,
        total(
            get("getusercumulate").filter(|v| !v.is_empty()),
            "cumulate_user",
        ),
        source(b),
        net,
    ]);
    line
}

pub(super) fn brief(table: &[Vec<String>], prev: &[String], failures: usize) -> Vec<StatsRow> {
    let today = &table[1];
    let days = &table[1..];
    let valid = days.iter().filter(|r| r[1] != NA).count();
    let mut out = vec![
        heading("运营摘要"),
        row(
            "最新统计日",
            format!(
                "{}    阅读 {} 人    {}    新增 {}    取消 {}    净增 {}    累计关注 {}",
                today[0],
                today[1],
                delta(&today[1], &table.get(2).map_or(prev, Vec::as_slice)[1]),
                today[7],
                today[8],
                today[11],
                today[9]
            ),
        ),
    ];
    let mut alerts = Vec::new();
    if failures > 0 {
        alerts.push(format!("{failures} 组接口待重试，部分指标可能沿用旧值"));
    }
    if valid < days.len() {
        alerts.push(format!(
            "缺少 {} 天账号阅读数据，未按零计算",
            days.len() - valid
        ));
    }
    if let Some((peak, d)) = days
        .iter()
        .filter_map(|r| Some((r[1].parse::<u64>().ok()?, &r[0])))
        .max()
    {
        let sum = days
            .iter()
            .filter_map(|r| r[1].parse::<f64>().ok())
            .sum::<f64>();
        let net = days
            .iter()
            .map(|r| r[11].parse::<i64>().ok())
            .sum::<Option<i64>>()
            .map_or(NA.into(), |v| v.to_string());
        out.push(row("区间表现",format!("覆盖 {valid}/{} 天    日均阅读 {:.1} 人    峰值 {peak} 人（{d}）    净增关注 {net}",days.len(),sum/valid as f64)));
    }
    for (i, r) in days.iter().enumerate() {
        let prior = days.get(i + 1).map_or(prev, Vec::as_slice);
        if let (Ok(n), Ok(p)) = (r[1].parse::<i64>(), prior[1].parse::<i64>())
            && (n - p).abs() >= 5
            && (p == 0 || (n - p).abs() as f64 >= p as f64 * 0.5)
        {
            alerts.push(format!("{} 阅读人数 {p} → {n}", r[0]));
        }
        if r[11].parse::<i64>().is_ok_and(|x| x < 0) {
            alerts.push(format!("{} 净关注 {}", r[0], r[11]));
        }
    }
    if alerts.is_empty() {
        alerts.push("未触发阅读波动或净掉粉提醒".into());
    }
    for a in alerts {
        out.push(row("变化提醒", a));
    }
    out
}

struct Article<'a> {
    name: String,
    section: String,
    date: Date,
    id: String,
    points: BTreeMap<Date, &'a Value>,
}
fn articles<'a>(data: &'a Rows, end: Date, stories: &[Story]) -> Vec<Article<'a>> {
    let mut items = vec![];
    for ((d, k), list) in data.iter().rev() {
        if k != "getarticletotaldetail" {
            continue;
        }
        let Some(date) = calendar::parse(d) else {
            continue;
        };
        for a in list {
            let Some(title) = a["title"].as_str() else {
                continue;
            };
            let Some(id) = message_id(a) else {
                continue;
            };
            let mut matches = stories
                .iter()
                .filter(|s| s.title.trim() == title.trim() && s.at.get(..10) == Some(d.as_str()));
            let section = match (matches.next(), matches.next()) {
                (Some(s), None) if !s.section.is_empty() => s.section.to_string(),
                _ => "未分类".into(),
            };
            let points = a["detail_list"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| {
                    let day = calendar::parse(v["stat_date"].as_str()?)?;
                    (date <= day && day <= end).then_some((day, v))
                })
                .collect();
            items.push(Article {
                name: clean(title),
                date,
                id,
                section,
                points,
            });
        }
    }
    items
}
fn daily_value(data: &Rows, d: Date, kind: &str, id: &str, key: &str) -> String {
    data.get(&(d.to_string(), kind.into()))
        .and_then(|rows| {
            rows.iter().find(|r| {
                r["msgid"].as_str() == Some(id)
                    || r["msgid"].as_u64().is_some_and(|v| v.to_string() == id)
            })
        })
        .map_or(NA.into(), |r| num(&r["detail"][key]))
}
fn detail(
    a: &Article,
    data: &Rows,
    end: Date,
    pos: usize,
) -> (Vec<Figure>, Vec<StatsRow>, Vec<ReadingBar>) {
    let mut rows = vec![];
    let mut cards = vec![];
    if let Some((date, v)) = a.points.last_key_value() {
        cards = vec![
            card("累计阅读", &num(&v["read_user"]), "人数"),
            card("完读率", &percent(v), "官方统计"),
            card("分享", &num(&v["share_user"]), "人数"),
            card("点赞", &num(&v["like_user"]), "人数"),
            card("收藏", &num(&v["collection_user"]), "人数"),
            card("阅读后关注", &num(&v["read_subscribe_user"]), "人数"),
        ];
        rows.push(row(
            format!("截至 {date}"),
            format!(
                "在看 {}    留言 {}    阅读来源    {}",
                num(&v["zaikan_user"]),
                num(&v["comment_count"]),
                source(v)
            ),
        ));
    }
    rows.push(heading("逐日明细    /    每日人数与累计人数分开统计"));
    let mut points = vec![];
    for n in 0..=(end - a.date).whole_days().min(29) {
        let d = a.date + Duration::days(n);
        let daily = daily_value(data, d, "getarticleread", &a.id, "read_user");
        let shares = daily_value(data, d, "getarticleshare", &a.id, "share_user");
        let v = a.points.get(&d).copied().unwrap_or(&Value::Null);
        let cumulative = num(&v["read_user"]);
        let rate = percent(v);
        rows.push(row(
            format!("第 {} 天   {d}", n + 1),
            format!(
                "当日阅读 {daily}    当日分享 {shares}    累计阅读 {cumulative}    完读率 {rate}"
            ),
        ));
        let value = [daily, cumulative, rate, shares]
            .into_iter()
            .nth(pos)
            .unwrap_or_default();
        points.push((format!("D{}", n + 1), value));
    }
    (cards, rows, chart(points))
}

fn comparison(
    items: &[Article],
    end: Date,
    age: i32,
    filter: &str,
) -> (Vec<Figure>, Vec<StatsRow>) {
    let mut grouped: BTreeMap<&str, Vec<u64>> = BTreeMap::new();
    let mut lines = vec![];
    let mut valid = 0;
    for a in items
        .iter()
        .filter(|a| filter == "全部栏目" || a.section == filter)
    {
        let day = a.date + Duration::days(i64::from(age) - 1);
        let v = a.points.get(&day).copied().unwrap_or(&Value::Null);
        let info = if day > end {
            "未到期".to_string()
        } else if let Some(n) = v["read_user"].as_u64() {
            grouped.entry(&a.section).or_default().push(n);
            valid += 1;
            format!(
                "累计阅读 {n} 人    完读率 {}    分享 {}    点赞 {}    收藏 {}    阅读后关注 {}",
                percent(v),
                num(&v["share_user"]),
                num(&v["like_user"]),
                num(&v["collection_user"]),
                num(&v["read_subscribe_user"])
            )
        } else {
            "缺数据".to_string()
        };
        lines.push(row(
            &a.name,
            format!("{}    {} 发表    {info}", a.section, a.date),
        ));
    }
    let values: Vec<_> = grouped.values().flatten().copied().collect();
    let mean = |v: &[u64]| {
        if v.is_empty() {
            NA.into()
        } else {
            format!(
                "{:.1}",
                v.iter().map(|x| *x as f64).sum::<f64>() / v.len() as f64
            )
        }
    };
    let cards = vec![
        card("候选文章", &lines.len().to_string(), "近 90 天发表"),
        card("可比文章", &valid.to_string(), "具备当日快照"),
        card("篇均阅读", &mean(&values), "仅计可比文章"),
        card("可比栏目", &grouped.len().to_string(), "按本地栏目归类"),
    ];
    let mut rows = vec![heading("文章表现    /    同一发表日龄")];
    rows.extend(lines);
    rows.push(heading("栏目表现    /    按单篇阅读人数计算均值"));
    for (k, v) in grouped {
        rows.push(row(
            k,
            format!("{} 篇    篇均阅读 {} 人", v.len(), mean(&v)),
        ))
    }
    if valid < 2 {
        rows.push(row(
            "样本不足",
            "可比文章少于两篇，请缩短对比天数或切换栏目。",
        ));
    }
    (cards, rows)
}

pub(super) fn render(ui: &Desktop, s: Summary) {
    let mut info = s.text.lines().nth(2).unwrap_or_default().to_string();
    let mut bars = s.bars;
    let mut rows = s.sections;
    let mut cards = vec![];
    let mut plot = String::new();
    match ui.get_insight() {
        0 => {
            let day = &s.table[1];
            let prev = account(&s.data, s.end - Duration::DAY);
            for i in [1, 7, 11, 9, 2, 3, 5] {
                cards.push(card(&s.table[0][i], &day[i], &delta(&day[i], &prev[i])));
            }
            let index = [1, 7, 8, 9, 2, 3, 5][ui.get_trend_pos() as usize];
            plot = format!("{}    /    每日趋势", s.table[0][index]);
            if index != 1 {
                bars = chart(
                    s.table
                        .iter()
                        .skip(1)
                        .rev()
                        .map(|r| (r[0][5..].to_string(), r[index].clone()))
                        .collect(),
                );
            }
            info = format!(
                "指标截至 {}    ·    北京时间    ·    下方趋势展示最近 {} 天    ·    — 表示缺少数据",
                s.end,
                ui.get_official_days()
            );
            rows.truncate(s.brief_len);
            rows.push(row("当日阅读来源", &day[10]));
            rows.push(row(
                "当日互动",
                format!("在看 {}    留言 {}    取消关注 {}", day[4], day[6], day[8]),
            ));
        }
        1 | 2 => {
            let stories = ui.get_stories().iter().collect::<Vec<_>>();
            let list = articles(&s.data, s.end, &stories);
            let mut names = Vec::<slint::SharedString>::new();
            for a in &list {
                let mut name = format!("{}    {}", a.date, a.name);
                if list
                    .iter()
                    .filter(|b| b.name == a.name && b.date == a.date)
                    .count()
                    > 1
                {
                    name.push_str(&format!(" · {}", a.id));
                }
                names.push(name.into());
            }
            let pos = ui.get_article_pos().max(0) as usize;
            let previous = ui.get_article_list().row_data(pos);
            let pos = previous
                .and_then(|v| names.iter().position(|n| *n == v))
                .unwrap_or_default();
            ui.set_article_list(model(names));
            ui.set_article_pos(pos as i32);
            let mut groups: Vec<slint::SharedString> = vec!["全部栏目".into()];
            for a in &list {
                if !groups.iter().any(|v| v.as_str() == a.section) {
                    groups.push(a.section.as_str().into());
                }
            }
            let filter = ui
                .get_section_list()
                .row_data(ui.get_section_pos().max(0) as usize);
            let idx = filter
                .and_then(|v| groups.iter().position(|g| *g == v))
                .unwrap_or_default();
            let group = groups[idx].clone();
            ui.set_section_list(model(groups));
            ui.set_section_pos(idx as i32);
            rows.clear();
            bars.clear();
            if list.is_empty() {
                info = "近 90 天没有可用的已发表文章明细".into();
            } else if ui.get_insight() == 1 {
                let a = &list[pos];
                let i = ui.get_detail_pos() as usize;
                (cards, rows, bars) = detail(a, &s.data, s.end, i);
                plot = format!(
                    "{}    /    发表后前 30 天",
                    ["每日阅读人数", "累计阅读人数", "完读率", "每日分享人数"][i]
                );
                info = format!(
                    "{}    ·    {} 发表    ·    截至 {}    ·    卡片显示最近一次累计快照",
                    a.section, a.date, s.end
                );
            } else {
                (cards, rows) = comparison(&list, s.end, ui.get_compare_day(), group.as_str());
                info = format!(
                    "发表当天为第 1 天    ·    按北京时间自然日对齐    ·    比较第 {} 天累计数据    ·    未到期和缺数据不计入均值",
                    ui.get_compare_day()
                );
            }
        }
        _ => {}
    }
    ui.set_plot_title(plot.into());
    ui.set_official_text(info.into());
    ui.set_figures(model(cards));
    ui.set_stat_rows(model(rows));
    ui.set_official_bars(model(bars));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use time::macros::date;

    #[test]
    fn exact_age_and_distinct_daily_counts() {
        let end = date!(2026 - 01 - 03);
        let mut data = Rows::new();
        for (date, id, n) in [("2026-01-01", 1, 0), ("2026-01-03", 2, 4)] {
            data.insert(
                (date.into(), "getarticletotaldetail".into()),
                vec![json!({
                    "msgid":id,"title":"same","detail_list":[
                    {"stat_date":date,"read_user":n,"read_finish_rate":0.0},
                    {"stat_date":"2026-01-04","read_user":90}]
                })],
            );
        }
        data.insert(
            (end.to_string(), "getarticleread".into()),
            vec![json!({"msgid":"1","detail":{"read_user":3}})],
        );
        let mut list = articles(&data, end, &[]);
        list[0].section = "X".into();
        let (cards, _, bars) = detail(&list[1], &data, end, 0);
        assert_eq!(cards[0].amount, "0");
        assert_eq!(cards[1].amount, "0.0%");
        assert_eq!(bars[0].amount, NA);
        assert_eq!(bars[2].amount, "3");
        let (cards, _) = comparison(&list, end, 1, "全部栏目");
        assert_eq!(cards[1].amount, "2");
        assert_eq!(cards[2].amount, "2.0");
        assert_eq!(comparison(&list, end, 1, "X").0[2].amount, "4.0");
        let (cards, rows) = comparison(&list, end, 3, "全部栏目");
        assert_eq!(cards[1].amount, "0");
        assert!(rows[1].detail.contains("未到期"));
        assert!(rows[2].detail.contains("缺数据"));
    }

    #[test]
    fn comparison_baseline_gaps_and_thresholds() {
        let d = date!(2026 - 01 - 03);
        let mut data = Rows::new();
        data.insert((d.to_string(), "getusercumulate".into()), vec![]);
        data.insert(
            (d.to_string(), "getusersummary".into()),
            vec![json!({"new_user":1,"cancel_user":2})],
        );
        let mut today = account(&data, d);
        assert_eq!(today[9], NA);
        assert_eq!(today[11], "-1");
        let mut prev = account(&data, d - Duration::DAY);
        prev[1] = "10".into();
        today[1] = "5".into();
        let missing = account(&data, d - Duration::days(2));
        let mut rows = vec![vec![], today, prev, missing.clone()];
        let summary = brief(&rows, &missing, 1);
        for needle in ["较前日 -5", "2/3", "7.5", "净关注 -1", "10 → 5", "待重试"] {
            assert!(
                summary.iter().any(|r| r.detail.contains(needle)),
                "{needle}"
            );
        }
        rows[1][1] = "6".into();
        assert!(
            !brief(&rows, &missing, 0)
                .iter()
                .any(|r| r.detail.contains('→'))
        );
    }
}
