//! Keep live homepage counters separate from immutable verification evidence.
use super::*;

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
#[derive(Default)]
pub struct Feed {
    refreshed: Option<(std::time::SystemTime, String)>,
    values: BTreeMap<String, (String, String)>,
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
        let status = catalog::file(drafts, "analytics/official/status.txt")?;
        if status.is_file() {
            let text = fs::read_to_string(status)?;
            ui.set_collection_failed(text.contains("ERROR"));
            if !ui.get_sync_busy() && ui.get_sync_note() != text.as_str() {
                ui.set_sync_note(text.into());
                if ui.get_page() == 17 {
                    official::view(ui, drafts);
                }
            }
        }
        let file = catalog::file(drafts, "analytics/history.json")?;
        if !file.try_exists()? {
            self.refreshed = None;
            ui.set_feed_status("暂无旧版快照".into());
            return Ok(());
        }
        let stamp = (file.metadata()?.modified()?, today.to_owned());
        if self.refreshed.as_ref() != Some(&stamp) {
            let mut values = BTreeMap::new();
            daily::read(ui, drafts, today, |key, t, p| {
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

            self.refreshed = Some(stamp);
        }
        ui.set_feed_status("旧版历史 · 只读".into());
        Ok(())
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
