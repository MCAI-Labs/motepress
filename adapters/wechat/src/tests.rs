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
    updates: Cell<u32>,
    reads: Cell<u32>,
    edit: Cell<bool>,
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
    fn update(&self, request: &Value) -> Result<()> {
        assert_eq!(request["media_id"], "draft");
        assert_eq!(request["index"], 0);
        self.updates.set(self.updates.get() + 1);
        self.remote.borrow_mut()["news_item"][0] = request["articles"].clone();
        if self.lost_response.get() {
            bail!(api::Transient)
        }
        Ok(())
    }
    fn get(&self, id: &str) -> Result<Value> {
        assert_eq!(id, "draft");
        self.reads.set(self.reads.get() + 1);
        let mut r = self.remote.borrow().clone();
        r["news_item"][0]["url"] = json!(format!("https://example.org/{}", self.reads.get()));
        if self.edit.get() && self.reads.get() > 1 {
            r["news_item"][0]["digest"] = json!("changed");
        }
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

#[test]
fn series_match_only_known_numbered_lessons() {
    for (prefix, series) in [
        ("AI", "AI 编程实战"),
        ("RS", "Rust 从零到实战"),
        ("ER", "嵌入式 Rust"),
        ("OS", "开源项目手记"),
    ] {
        assert_eq!(collection(&format!("{prefix}-123")), Some(series));
    }
    for id in ["AI-", "RS-DEMO", "NEW-001", "ER-1x"] {
        assert_eq!(collection(id), None)
    }
}
#[test]
fn review_preserves_remote_markup_and_does_not_repost() {
    let mut p = plan();
    let d = tempfile::tempdir().unwrap();
    let m = Mock::default();
    assert!(review::existing(&m, &p, d.path(), "app", "已知草稿", Some(Comments::All)).is_err());
    assert_eq!((m.saves.get(), m.uploads.get()), (0, 0));
    execute(&m, &p, d.path(), "app", "已知草稿").unwrap();
    p.comments = None;
    let html = {
        let mut remote = m.remote.borrow_mut();
        let article = &mut remote["news_item"][0];
        Comments::Off.apply(article);
        article["cover_info"] = json!({"crop_percent_list":[]});
        article["content"] = json!(format!(
            "<section>{}</section>",
            article["content"].as_str().unwrap()
        ));
        article["content"].clone()
    };
    let run = |change| review::existing(&m, &p, d.path(), "app", "已知草稿", change);
    assert_eq!(run(None).unwrap(), Comments::Off);
    assert_eq!(m.updates.get(), 0);
    m.reads.set(0);
    m.edit.set(true);
    assert!(run(Some(Comments::All)).is_err());
    assert_eq!(m.updates.get(), 0);
    m.edit.set(false);
    m.lost_response.set(true);
    assert!(run(Some(Comments::All)).is_err());
    m.lost_response.set(false);
    assert_eq!(run(Some(Comments::All)).unwrap(), Comments::All);
    assert_eq!(m.updates.get(), 1);
    assert_eq!(run(Some(Comments::Fans)).unwrap(), Comments::Fans);
    assert_eq!(run(Some(Comments::Off)).unwrap(), Comments::Off);
    assert_eq!(m.remote.borrow()["news_item"][0]["content"], html);
    assert_eq!((m.saves.get(), m.uploads.get(), m.updates.get()), (1, 2, 3));
}
#[test]
fn new_draft_comment_flags_are_verified_and_do_not_fork_receipts() {
    let mut p = plan();
    let d = tempfile::tempdir().unwrap();
    let m = Mock::default();
    p.comments = Some(Comments::Fans);
    execute(&m, &p, d.path(), "app", "已知草稿").unwrap();
    assert_eq!(
        m.remote.borrow()["news_item"][0]["only_fans_can_comment"],
        1
    );
    p.comments = Some(Comments::Off);
    assert!(execute(&m, &p, d.path(), "app", "已知草稿").is_err());
    assert_eq!(m.saves.get(), 1);
    p.comments = None;
    assert_eq!(
        review::existing(&m, &p, d.path(), "app", "已知草稿", None).unwrap(),
        Comments::Fans
    );
}

#[test]
fn portrait_replaces_only_the_native_author_line() {
    let p = plan();
    let payload = p
        .payload("cover", &["https://mmbiz.qpic.cn/demo".into()])
        .unwrap();
    assert_eq!(payload["articles"][0]["author"], "示例作者");
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("demo.md");
    fs::write(&file, include_str!("../../../examples/wechat.md")).unwrap();
    let pic = include_bytes!("../../../examples/diamond.png");
    fs::write(dir.path().join("diamond.png"), pic).unwrap();
    let a = motepress_content::load(&file, None, None).unwrap();
    let p = Plan::new(&a, "paper-letter", "", "", Some(pic)).unwrap();
    let payload = p
        .payload(
            "cover",
            &[
                "https://mmbiz.qpic.cn/main".into(),
                "https://mmbiz.qpic.cn/avatar".into(),
            ],
        )
        .unwrap();
    assert_eq!(payload["articles"][0]["author"], "");
    let h = payload["articles"][0]["content"].as_str().unwrap();
    assert!(h.contains("示例作者｜示例编辑部"));
    assert!(h.find("/avatar").unwrap() < h.find("/main").unwrap());
    let mut remote = json!({"news_item":payload["articles"]});
    check(&remote, &payload).unwrap();
    remote["news_item"][0]["author"] = json!("示例作者");
    assert!(check(&remote, &payload).is_err());
}

#[test]
fn native_author_keeps_brand_and_signoff_and_verifies_old_receipt() {
    let d = tempfile::tempdir().unwrap();
    let md = d.path().join("test.md");
    fs::write(&md,"---\nauthor: 作者甲\nbrand: 品牌乙\ncover: img.png\n---\n# 试稿\n\n**强调**\n\n[[signature]]\n\n—— 作者甲").unwrap();
    let pic = include_bytes!("../../../examples/diamond.png");
    fs::write(d.path().join("img.png"), pic).unwrap();
    let article = motepress_content::load(&md, None, None).unwrap();
    let make = |mode| {
        Plan::with_byline(&article, "paper-letter", "", "", Some(pic), "简介", mode).unwrap()
    };
    let old = make(Byline::Legacy);
    let mut new = make(Byline::Native);
    let preview = new.preview();
    assert!(preview.contains("prefers-color-scheme:dark"));
    assert!(preview.contains("</h1><p>作者甲</p>"));
    assert!(preview.contains("品牌乙") && preview.contains("简介"));
    assert!(preview.contains("—— 作者甲") && !preview.contains("作者甲｜"));
    assert!(preview.contains("color:inherit;font-weight:700"));
    assert!(!preview.contains("color:#a04b32"));
    assert_eq!(preview.matches("作者甲").count(), 2);
    let mock = Mock::default();
    execute(&mock, &old, d.path(), "account", "已知草稿").unwrap();
    let original = mock.remote.borrow()["news_item"][0].clone();
    new.review_previous_layout(&old).unwrap();
    let read = || review::existing(&mock, &new, d.path(), "account", "已知草稿", None);
    assert!(read().is_err());
    let mut migrated = new
        .payload("material", &["https://mmbiz.qpic.cn/test?x=1&y=2".into()])
        .unwrap()["articles"][0]
        .clone();
    assert!(!migrated["content"].as_str().unwrap().contains("<style>"));
    Comments::All.apply(&mut migrated);
    assert_ne!(original["content"], migrated["content"]);
    mock.remote.borrow_mut()["news_item"][0] = migrated;
    assert_eq!(read().unwrap(), Comments::All);
    mock.wrong_author.set(true);
    assert!(read().is_err());
    assert_eq!(
        (mock.saves.get(), mock.updates.get(), mock.uploads.get()),
        (1, 0, 2)
    );
}

#[test]
fn sync_is_bound_to_receipt_and_both_revisions() {
    let mut p = plan();
    p.comments = Some(Comments::All);
    let m = Mock::default();
    let d = tempfile::tempdir().unwrap();
    execute(&m, &p, d.path(), "app", "已知草稿").unwrap();
    let check = |plan: &Plan, stamp: Option<&str>| {
        sync::reconcile(&m, plan, d.path(), "app", "已知草稿", stamp)
    };
    assert!(check(&p, None).unwrap().contains("already current"));
    m.remote.borrow_mut()["news_item"][0]["content"] = json!(format!(
        "old{}",
        m.remote.borrow()["news_item"][0]["content"]
            .as_str()
            .unwrap()
    ));
    let report = check(&p, None).unwrap();
    let stamp = report.split_whitespace().last().unwrap();
    assert_eq!(m.updates.get(), 0);
    assert!(sync::reconcile(&m, &p, d.path(), "other", "已知草稿", Some(stamp)).is_err());
    p.source = "https://example.com/new".into();
    assert!(check(&p, Some(stamp)).is_err());
    p.source = "https://example.com/".into();
    m.edit.set(true);
    assert!(check(&p, Some(stamp)).is_err());
    m.edit.set(false);
    assert_eq!(m.updates.get(), 0);
    check(&p, Some(stamp)).unwrap();
    assert!(check(&p, None).unwrap().contains("already current"));
    assert_eq!((m.updates.get(), m.saves.get(), m.uploads.get()), (1, 1, 2));
    m.remote.borrow_mut()["news_item"][0]["thumb_media_id"] = json!("other");
    assert!(check(&p, None).is_err());
}

#[test]
fn sync_readback_recovers_lost_response_without_repeat_write() {
    let mut p = plan();
    p.comments = Some(Comments::Fans);
    let m = Mock::default();
    let d = tempfile::tempdir().unwrap();
    execute(&m, &p, d.path(), "app", "已知草稿").unwrap();
    p.digest = "新的摘要".into();
    let check = |stamp: Option<&str>| sync::reconcile(&m, &p, d.path(), "app", "已知草稿", stamp);
    let report = check(None).unwrap();
    m.lost_response.set(true);
    assert!(check(report.split_whitespace().last()).is_err());
    assert!(check(None).unwrap().contains("already current"));
    assert_eq!(m.updates.get(), 1);
}

#[test]
fn sync_preserves_editor_markup_when_deduplicating_author() {
    let mut p = plan();
    p.comments = Some(Comments::All);
    let m = Mock::default();
    let dir = tempfile::tempdir().unwrap();
    execute(&m, &p, dir.path(), "app", "已知草稿").unwrap();
    let html = format!(
        "<section class='editor'>{}</section>",
        m.remote.borrow()["news_item"][0]["content"]
            .as_str()
            .unwrap()
    );
    m.remote.borrow_mut()["news_item"][0]["content"] = json!(format!("{}｜{html}", p.author));
    let run =
        |revision: Option<&str>| sync::reconcile(&m, &p, dir.path(), "app", "已知草稿", revision);
    let report = run(None).unwrap();
    assert!(report.contains("byline only true"));
    run(report.split_whitespace().last()).unwrap();
    assert_eq!(m.remote.borrow()["news_item"][0]["content"], html);
    assert_eq!(m.updates.get(), 1);
}

#[test]
fn batch_keeps_editor_markup_and_reconciles_uncertain_writes() {
    let mut p = plan();
    p.comments = Some(Comments::All);
    let m = Mock::default();
    let d = tempfile::tempdir().unwrap();
    execute(&m, &p, d.path(), "app", "已知草稿").unwrap();
    let html = format!(
        "<section>{}</section>",
        m.remote.borrow()["news_item"][0]["content"]
            .as_str()
            .unwrap()
    );
    m.remote.borrow_mut()["news_item"][0]["content"] = json!(html);
    let run =
        |plan: &Plan, r: Option<&str>| sync::run(&m, plan, d.path(), "app", "已知草稿", r, true);
    let unchanged = run(&p, None).unwrap();
    assert_eq!(unchanged.status, "markup_or_spacing");
    assert!(unchanged.revision.is_none());
    p.digest = "新摘要".into();
    let report = run(&p, None).unwrap();
    assert_eq!(report.status, "review");
    assert_eq!(report.changed_before, ["digest"]);
    assert!(run(&p, Some("stale")).is_err());
    assert_eq!(m.updates.get(), 0);
    m.lost_response.set(true);
    assert_eq!(
        run(&p, report.revision.as_deref()).unwrap().status,
        "updated"
    );
    assert_eq!(m.remote.borrow()["news_item"][0]["content"], html);
    assert_eq!(
        run(&p, report.revision.as_deref()).unwrap().status,
        "markup_or_spacing"
    );
    assert_eq!(m.updates.get(), 1);
}

#[test]
fn lost_links_are_not_markup_only_or_silently_rewritten() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("demo.md");
    fs::write(
        &file,
        "---\nauthor: 示例\ncover: img.png\n---\n# 试稿\n\n[实验](https://example.org/lab/#one)",
    )
    .unwrap();
    fs::write(
        d.path().join("img.png"),
        include_bytes!("../../../examples/diamond.png"),
    )
    .unwrap();
    let a = motepress_content::load(&file, None, None).unwrap();
    let mut p = Plan::new(&a, "paper-letter", "", "", None).unwrap();
    p.comments = Some(Comments::All);
    let m = Mock::default();
    execute(&m, &p, d.path(), "app", "已知草稿").unwrap();
    let want = p.payload("material", &[]).unwrap();
    let html = want["articles"][0]["content"].as_str().unwrap();
    let stripped = regex::Regex::new(r"</?a\b[^>]*>")
        .unwrap()
        .replace_all(html, "")
        .to_string();
    assert!(stripped.contains("https://example.org/lab/#one"));
    let run = || sync::run(&m, &p, d.path(), "app", "已知草稿", None, true);
    m.remote.borrow_mut()["news_item"][0]["content"] = json!(stripped);
    check(&m.remote.borrow(), &want).unwrap();
    let row = run().unwrap();
    assert_eq!(row.status, "copy_only");
    assert!(row.revision.is_none());
    m.remote.borrow_mut()["news_item"][0]["content"] =
        json!(html.replacen("lab/#one", "lab/#wrong", 1));
    assert!(check(&m.remote.borrow(), &want).is_err());
    assert_eq!(run().unwrap().status, "review");
    assert_eq!(m.updates.get(), 0);
}

#[test]
fn paper_tutorial_footer_is_opt_in_and_requires_a_source() {
    let dir = tempfile::tempdir().unwrap();
    let md = dir.path().join("test.md");
    fs::write(
        dir.path().join("img.png"),
        include_bytes!("../../../examples/diamond.png"),
    )
    .unwrap();
    let render = |tail: &str, source: &str| {
        fs::write(
            &md,
            format!(
                "---\nauthor: 示例\nbrand: 示例社\ncover: img.png\n---\n# 试稿\n\n正文\n\n{tail}"
            ),
        )
        .unwrap();
        let article = motepress_content::load(&md, None, None).unwrap();
        Plan::with_byline(
            &article,
            "paper-letter",
            "",
            source,
            None,
            "",
            Byline::Native,
        )
    };
    let url = "https://example.org/lesson/";
    let tail = "[[tutorial]]\n\n[[signature]]\n\n落款";
    let html = render(tail, url).unwrap().preview();
    assert_eq!(html.matches("阅读原文").count(), 1);
    assert!(html.find("配套实验").unwrap() < html.find("落款").unwrap());
    assert!(!html.contains("[[tutorial]]") && !html.contains("复制地址"));
    assert!(render(tail, "").is_err());
    assert!(render("[[tutorial]]\n\n[[tutorial]]", url).is_err());
    assert!(render("[[signature]]\n\n[[tutorial]]", url).is_err());
    assert!(!render("文末", url).unwrap().preview().contains("配套实验"));
}
#[test]
fn desktop_rehearsal() {
    super::desktop::rehearse(plan()).unwrap();
}
