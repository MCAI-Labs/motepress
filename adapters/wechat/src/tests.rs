use super::*;
use serde_json::json;
use std::cell::{Cell, RefCell};

pub(super) fn plan() -> Plan {
    use image::{ImageFormat, RgbImage};
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test.md");
    fs::write(&file,"---\ncover: sample.png\nauthor: 示例作者\n---\n# 试稿\n\n## 练习\n\n> 中文\n\n![图片](sample.png)").unwrap();
    RgbImage::new(5, 5)
        .save_with_format(dir.path().join("sample.png"), ImageFormat::Png)
        .unwrap();
    let article = motepress_content::load(&file, None, None).unwrap();
    Plan::new(
        &article,
        "paper-letter",
        "摘要",
        "https://example.com/",
        None,
    )
    .unwrap()
}

#[derive(Default)]
struct Mock {
    uploads: Cell<u32>,
    saves: Cell<u32>,
    remote: RefCell<Value>,
    fail_cover: Cell<bool>,
    lost_response: Cell<bool>,
    wrong_author: Cell<bool>,
}
impl Api for Mock {
    fn list(&self, offset: u64) -> Result<Value> {
        let exists = !self.remote.borrow().is_null();
        let name = if offset == 0 {
            "已知草稿"
        } else {
            "试稿"
        };
        Ok(
            json!({"total_count":if exists{2}else{1},"item":[{"media_id":"draft","content":{"news_item":[{"title":name}]}}]}),
        )
    }
    fn upload(&self, _: &Picture, cover: bool) -> Result<String> {
        self.uploads.set(self.uploads.get() + 1);
        if cover && self.fail_cover.replace(false) {
            bail!("offline")
        }
        Ok(if cover {
            "material"
        } else {
            "https://mmbiz.qpic.cn/test?x=1&y=2"
        }
        .into())
    }
    fn add(&self, p: &Value) -> Result<String> {
        self.saves.set(self.saves.get() + 1);
        self.remote.replace(json!({"news_item":p["articles"]}));
        if self.lost_response.replace(false) {
            bail!("timeout")
        }
        Ok("draft".into())
    }
    fn get(&self, id: &str) -> Result<Value> {
        assert_eq!(id, "draft");
        let mut r = self.remote.borrow().clone();
        if self.wrong_author.get() {
            r["news_item"][0]["author"] = json!("other");
        }
        Ok(r)
    }
}
#[test]
fn verify_repeat_and_wrong_account() {
    let p = plan();
    let d = tempfile::tempdir().unwrap();
    let m = Mock::default();
    assert!(execute(&m, &p, d.path(), "app", "错误账号").is_err());
    assert_eq!(m.uploads.get(), 0);
    let run = || execute(&m, &p, d.path(), "app", "已知草稿");
    run().unwrap();
    run().unwrap();
    assert_eq!((m.uploads.get(), m.saves.get()), (2, 1));
    m.wrong_author.set(true);
    assert!(run().is_err());
    assert_eq!(m.saves.get(), 1);
    assert!(execute(&m, &p, d.path(), "another", "已知草稿").is_err());
    assert_eq!(m.uploads.get(), 2);
}
#[test]
fn resume_after_cover_failure_and_uncertain_add() {
    let p = plan();
    let d = tempfile::tempdir().unwrap();
    let m = Mock::default();
    let run = || execute(&m, &p, d.path(), "app", "已知草稿");
    m.fail_cover.set(true);
    assert!(run().is_err());
    m.lost_response.set(true);
    assert!(run().is_err());
    run().unwrap();
    assert_eq!((m.uploads.get(), m.saves.get()), (3, 1));
}
#[test]
fn unresolved_write_never_reposts() {
    let p = plan();
    let d = tempfile::tempdir().unwrap();
    let m = Mock::default();
    let run = || execute(&m, &p, d.path(), "app", "已知草稿");
    m.lost_response.set(true);
    assert!(run().is_err());
    m.remote.replace(Value::Null);
    assert!(run().is_err());
    assert_eq!(m.saves.get(), 1);
}
#[test]
fn inline_layout_and_limits() {
    let p = plan();
    let out = p.preview();
    assert!(out.contains("—　一　—") && out.contains("Songti SC"));
    assert_eq!(out.matches("data:image/png").count(), 2);
    let body = p
        .payload("cover", &["https://mmbiz.qpic.cn/test".into()])
        .unwrap();
    let html = body["articles"][0]["content"].as_str().unwrap();
    assert!(!html.contains("data:image") && !html.contains("mp-image-slot"));
    assert!(p.payload("cover", &[]).is_err());
}

#[test]
fn wechat_resizes_images_but_preserves_identity_and_order() {
    let original = summarize(
        r#"<img src="http://mmbiz.qpic.cn/a/0?from=appmsg"><img src="https://mmbiz.qpic.cn/b/0?from=appmsg">"#,
    );
    let remote = r#"<img data-src="https://mmbiz.qpic.cn/a/640?from=appmsg"><img data-src="https://mmbiz.qpic.cn/b/640?from=appmsg">"#;
    assert_eq!(original, summarize(remote));
    assert_ne!(original, summarize(&remote.replace("/a/", "/c/")));
    assert_ne!(
        original,
        summarize(
            &remote
                .replace("/a/", "/c/")
                .replace("/b/", "/a/")
                .replace("/c/", "/b/")
        )
    );
    assert_ne!(
        original,
        summarize(&remote.replace("from=appmsg", "from=other"))
    );
    assert_ne!(
        image_key("https://example.org/a/0?from=appmsg"),
        image_key("https://example.org/a/640?from=appmsg")
    );
}
