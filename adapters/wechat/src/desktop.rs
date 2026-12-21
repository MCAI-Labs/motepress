//! Explicit draft operations for the native workspace. No publication endpoints.
use super::*;
use serde_json::json;
use std::cell::RefCell;

pub fn titles(account: &str, witness: &str) -> Result<Vec<String>> {
    let (api, _) = Wechat::connect(account)?;
    let mut result = Vec::new();
    let mut offset = 0;
    loop {
        let page = api.list(offset)?;
        let items = page["item"].as_array().context("missing items")?;
        for item in items {
            for article in item["content"]["news_item"]
                .as_array()
                .context("invalid draft")?
            {
                result.push(
                    article["title"]
                        .as_str()
                        .context("missing title")?
                        .to_owned(),
                );
            }
        }
        offset += items.len() as u64;
        if offset >= page["total_count"].as_u64().context("draft count")? {
            break;
        }
        ensure!(!items.is_empty(), "incomplete list");
    }
    ensure!(
        !witness.trim().is_empty() && result.iter().any(|s| s.trim() == witness.trim()),
        "missing witness"
    );
    Ok(result)
}

pub fn compare(
    plan: &Plan,
    workspace: &Path,
    account: &str,
    witness: &str,
    revision: Option<&str>,
) -> Result<SyncReport> {
    let (api, app) = Wechat::connect(account)?;
    sync::run_mode(
        &api,
        plan,
        workspace,
        &app,
        witness,
        revision,
        (false, true),
    )
}

// In-memory counterpart of draft/add, draft/get and draft/update, only used for
// an explicit offline rehearsal. Neither credentials nor the real receipt root
// are accepted by this interface.
#[derive(Default)]
struct Local(RefCell<Value>);
impl Api for Local {
    fn list(&self, _: u64) -> Result<Value> {
        let mut entries = vec![
            json!({"media_id":"w","content":{"news_item":[{"title":"MotePress offline witness"}]}}),
        ];
        if !self.0.borrow().is_null() {
            entries.push(json!({"media_id":"one","content":*self.0.borrow()}));
        }
        Ok(json!({"total_count":entries.len(),"item":entries}))
    }
    fn upload(&self, p: &Picture, cover: bool) -> Result<String> {
        let hash = format!("{:x}", Sha256::digest(&p.data));
        Ok(if cover {
            hash
        } else {
            format!("https://example.invalid/{hash}")
        })
    }
    fn add(&self, v: &Value) -> Result<String> {
        ensure!(self.0.borrow().is_null(), "duplicate");
        let mut item = v["articles"][0].clone();
        item["need_open_comment"] = json!(0);
        item["only_fans_can_comment"] = json!(0);
        self.0.replace(json!({"news_item":[item]}));
        Ok("one".into())
    }
    fn update(&self, v: &Value) -> Result<()> {
        ensure!(
            v["media_id"] == "one" && v["index"] == 0,
            "unexpected target"
        );
        self.0.borrow_mut()["news_item"][0] = v["articles"].clone();
        Ok(())
    }
    fn get(&self, id: &str) -> Result<Value> {
        ensure!(id == "one", "wrong ID");
        Ok(self.0.borrow().clone())
    }
}
pub fn rehearse(mut candidate: Plan) -> Result<()> {
    let root = tempfile::tempdir()?;
    let api = Local::default();
    let witness = "MotePress offline witness";
    execute(&api, &candidate, root.path(), "offline", witness)?;
    execute(&api, &candidate, root.path(), "offline", witness)?;
    api.0.borrow_mut()["news_item"][0]["digest"] = json!("模拟旧摘要");

    candidate.digest = "模拟新摘要".into();
    let run = |revision: Option<&str>| {
        sync::run_mode(
            &api,
            &candidate,
            root.path(),
            "offline",
            witness,
            revision,
            (false, true),
        )
    };
    let review = run(None)?;
    let revision = review.revision.context("no comparison")?;
    ensure!(run(Some("invalid")).is_err(), "stale approval accepted");
    ensure!(run(Some(&revision))?.status == "updated", "update failed");
    let saved = recover_text(root.path(), "offline", &candidate.title)?;
    ensure!(saved.contains("模拟旧摘要"), "previous backup missing");
    ensure!(run(None)?.revision.is_none(), "not stable after readback");
    Ok(())
}
pub fn identity(plan: &Plan) -> Result<String> {
    receipt_name(plan)
}

#[test]
fn changed_media_requires_new_receipts() -> Result<()> {
    let root = tempfile::tempdir()?;
    let api = Local::default();
    let witness = "MotePress offline witness";
    let mut plan = super::tests::plan();
    execute(&api, &plan, root.path(), "offline", witness)?;
    let check = |p: &Plan| {
        sync::run_mode(
            &api,
            p,
            root.path(),
            "offline",
            witness,
            None,
            (false, true),
        )
    };
    check(&plan)?;
    plan.cover.data.push(0);
    assert!(check(&plan).is_err());
    plan.cover.data.pop();
    plan.images[0].data.push(0);
    assert!(check(&plan).is_err());
    Ok(())
}

/// Return plain text only. Never inject saved HTML into the editor or post it.
pub fn recovery(workspace: &Path, account: &str, title: &str) -> Result<String> {
    motepress_core::check_id(account)?;
    let app = api::credential(account, "appid")?;
    recover_text(workspace, &app, title)
}
fn recover_text(root: &Path, app: &str, title: &str) -> Result<String> {
    let folder = root
        .join("wechat")
        .join(format!("{:x}", Sha256::digest(app)));
    ensure!(
        folder.canonicalize()?
            == root
                .canonicalize()?
                .join("wechat")
                .join(format!("{:x}", Sha256::digest(app))),
        "invalid backup root"
    );
    let mut files = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("before-sync-")
            && name.ends_with(".json")
            && entry.file_type()?.is_file()
            && entry.metadata()?.len() < 8_000_000
        {
            files.push((entry.metadata()?.modified()?, entry.path()));
        }
    }
    files.sort();
    for (_, path) in files.into_iter().rev() {
        let record: Value = serde_json::from_slice(&fs::read(path)?)?;
        let old = &record["news_item"][0];
        if old["title"] != title {
            continue;
        }
        let html = old["content"].as_str().context("backup body")?;
        let text = Html::parse_fragment(html)
            .root_element()
            .text()
            .collect::<Vec<_>>()
            .join("\n");
        return Ok(format!(
            "最近同标题备份 · 仅供复制核对，未修改草稿\n{title}\n{}\n{text}",
            old["digest"].as_str().unwrap_or("")
        ));
    }
    anyhow::bail!("没有同标题备份")
}
