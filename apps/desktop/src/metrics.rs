//! Official counts for published articles. Legacy observations only belong in history.
use super::*;
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

#[derive(Default)]
pub struct Feed {
    refreshed: Option<(std::time::SystemTime, String)>,
    values: BTreeMap<(String, String), String>,
}
impl Feed {
    pub fn label(&self, title: &str, at: &str) -> String {
        self.values
            .get(&(
                at.get(..10).unwrap_or_default().to_owned(),
                title.trim().to_owned(),
            ))
            .cloned()
            .unwrap_or_else(|| "暂无匹配的官方统计".into())
    }
    fn load(&mut self, c: &Connection, today: &str) -> Result<String> {
        let mut q=c.prepare("SELECT day,data FROM metrics WHERE kind='getarticletotaldetail' AND day<? ORDER BY day DESC")?;
        let mut rows = q.query([today])?;
        while let Some(r) = rows.next()? {
            let day: String = r.get(0)?;
            let articles: Vec<Value> = serde_json::from_str(&r.get::<_, String>(1)?)?;
            for a in articles {
                let Some(title) = a["title"].as_str() else {
                    continue;
                };
                let key = (day.clone(), title.trim().to_owned());
                let latest = a["detail_list"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|v| {
                        v["stat_date"]
                            .as_str()
                            .is_some_and(|s| s >= day.as_str() && s < today)
                    })
                    .max_by_key(|v| v["stat_date"].as_str());
                let label = if let Some(v) = latest {
                    let finish = v["read_finish_rate"]
                        .as_f64()
                        .filter(|n| (0.0..=1.0).contains(n))
                        .map_or("—".into(), |x| format!("{:.1}%", 100. * x));
                    format!(
                        "官方累计阅读人数 {}   ·   完读率 {finish}   ·   截至 {}",
                        official::num(&v["read_user"]),
                        v["stat_date"].as_str().unwrap_or_default()
                    )
                } else {
                    "暂无有效统计日".into()
                };
                self.values
                    .entry(key)
                    .and_modify(|s| *s = "同日同名文章，需核对".into())
                    .or_insert(label);
            }
        }
        let mut q = c.prepare(
            "SELECT day,data FROM metrics WHERE kind='getusercumulate' AND day<? ORDER BY day DESC",
        )?;
        let mut rows = q.query([today])?;
        while let Some(row) = rows.next()? {
            let r: Value = serde_json::from_str(&row.get::<_, String>(1)?)?;
            if let Some(n) = r[0]["cumulate_user"].as_u64() {
                return Ok(format!(
                    "微信官方统计   ·   累计关注 {n}   ·   截至 {}",
                    row.get::<_, String>(0)?
                ));
            }
        }
        Ok("微信官方统计   ·   暂无关注数据".into())
    }
    pub fn read_background(&mut self, ui: &Desktop, drafts: &Path, today: &str) -> Result<()> {
        self.values.clear();
        ui.set_home_stats("微信官方统计 · 尚未同步".into());
        let db = catalog::file(drafts, "analytics/official/stats.sqlite3")?;
        if db.is_file() {
            let c = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            ui.set_home_stats(self.load(&c, today)?.into());
        }
        let status = catalog::file(drafts, "analytics/official/status.txt")?;
        if status.is_file() {
            let text = fs::read_to_string(&status)?;
            let expired = status
                .metadata()?
                .modified()?
                .elapsed()
                .is_ok_and(|v| v.as_secs() > 36 * 3600);
            ui.set_collection_failed(text.contains("ERROR") || expired);
            if !ui.get_sync_busy() && ui.get_sync_note() != text.as_str() {
                ui.set_sync_note(text.into());
                if ui.get_page() == 17 {
                    official::view(ui, drafts);
                }
            }
        }
        let file = catalog::file(drafts, "analytics/history.json")?;
        if file.try_exists()? {
            let stamp = (file.metadata()?.modified()?, today.to_owned());
            if self.refreshed.as_ref() != Some(&stamp) {
                daily::read(ui, drafts, today, |_, _, _| Ok(()))?;
                self.refreshed = Some(stamp);
            }
            ui.set_feed_status("旧版历史 · 只读".into());
        } else {
            self.refreshed = None;
            ui.set_feed_status("暂无旧版快照".into());
        }
        Ok(())
    }
}
#[test]
fn unique_publication_and_latest_day() -> Result<()> {
    let c = Connection::open_in_memory()?;
    c.execute_batch("CREATE TABLE metrics(day TEXT,kind TEXT,data TEXT)")?;
    let a = serde_json::json!({"title":"Demo","detail_list":[{"stat_date":"2026-01-03","read_user":0,"read_finish_rate":0.25},{"stat_date":"2026-01-02","read_user":3}]});
    c.execute(
        "INSERT INTO metrics VALUES('2026-01-02','getarticletotaldetail',?)",
        [serde_json::json!([a]).to_string()],
    )?;
    let mut f = Feed::default();
    f.load(&c, "2026-01-04")?;
    assert!(
        f.label("Demo", "2026-01-02 20:00")
            .contains("人数 0   ·   完读率 25.0%")
    );
    assert!(f.label("Demo", "2026-01-01").contains("暂无"));
    c.execute(
        "INSERT INTO metrics VALUES('2026-01-01','getarticletotaldetail',?)",
        [serde_json::json!([a, a]).to_string()],
    )?;
    let mut f = Feed::default();
    f.load(&c, "2026-01-04")?;
    assert!(f.label("Demo", "2026-01-01").contains("同名"));
    Ok(())
}
