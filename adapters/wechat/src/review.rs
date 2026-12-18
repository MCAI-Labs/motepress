use super::*;
use serde_json::json;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comments {
    Off,
    All,
    Fans,
}
impl Comments {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "关闭",
            Self::All => "所有人",
            Self::Fans => "仅关注者",
        }
    }
    pub(crate) fn apply(self, article: &mut Value) {
        article["need_open_comment"] = json!(u8::from(self != Self::Off));
        article["only_fans_can_comment"] = json!(u8::from(self == Self::Fans));
    }
    pub(crate) fn read(article: &Value) -> Result<Self> {
        match (
            article["need_open_comment"].as_u64(),
            article["only_fans_can_comment"].as_u64(),
        ) {
            (Some(0), Some(0)) => Ok(Self::Off),
            (Some(1), Some(0)) => Ok(Self::All),
            (Some(1), Some(1)) => Ok(Self::Fans),
            _ => bail!("unknown or missing comment settings"),
        }
    }
}

pub fn collection(id: &str) -> Option<&'static str> {
    let (prefix, number) = id.split_once('-')?;
    if number.is_empty() || !number.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    match prefix {
        "AI" => Some("AI 编程实战"),
        "RS" => Some("Rust 从零到实战"),
        "ER" => Some("嵌入式 Rust"),
        "OS" => Some("开源项目手记"),
        _ => None,
    }
}

pub fn review(
    plan: &Plan,
    workspace: &Path,
    account: &str,
    expected: &str,
    change: Option<Comments>,
) -> Result<Comments> {
    let (api, app) = Wechat::connect(account)?;
    existing(&api, plan, workspace, &app, expected, change)
}

pub(crate) fn existing(
    api: &impl Api,
    plan: &Plan,
    workspace: &Path,
    app: &str,
    expected: &str,
    change: Option<Comments>,
) -> Result<Comments> {
    let (_lock, path, progress) = receipt(plan, workspace, app)?;
    let progress = if !path.try_exists()?
        && let Some(previous) = &plan.previous_receipt
    {
        load_progress(&path.with_file_name(previous))?
    } else {
        progress
    };
    let id = progress
        .id
        .as_deref()
        .context("no confirmed local receipt; review cannot create drafts")?;
    ensure!(
        inspect(api, expected, &plan.title)? == [id],
        "missing, ambiguous or different draft"
    );
    let payload = plan.payload(
        progress.cover.as_deref().context("missing cover")?,
        &progress.urls,
    )?;
    let before = api.get(id)?;
    check(&before, &payload)?;
    let article = &before["news_item"][0];
    let current = Comments::read(article)?;
    let Some(target) = change.filter(|mode| *mode != current) else {
        return Ok(current);
    };
    ensure!(
        article["article_type"] == "news" && article["product_info"].is_null(),
        "unsupported article type or product"
    );
    let mut update = json!({});
    for key in [
        "article_type",
        "title",
        "author",
        "digest",
        "content",
        "content_source_url",
        "thumb_media_id",
        "cover_info",
    ] {
        if let Some(v) = article.get(key) {
            update[key] = v.clone()
        }
    }
    let html = update["content"].as_str().context("missing remote HTML")?;
    ensure!(
        html.chars().count() < 20000 && html.len() < 1_000_000,
        "remote content exceeds update limits"
    );
    target.apply(&mut update);
    let mut backup = tempfile::Builder::new()
        .prefix("before-comments-")
        .suffix(".json")
        .tempfile_in(path.parent().unwrap())?;
    backup.write_all(&serde_json::to_vec(&json!({"media_id":id,"draft":before}))?)?;
    backup.as_file().sync_all()?;
    let (_, saved) = backup.keep()?;
    let stored: Value = serde_json::from_slice(&fs::read(&saved)?)?;
    ensure!(
        stored["draft"] == before && stored["media_id"] == id,
        "backup mismatch"
    );
    eprintln!("Private backup: {}", saved.display());
    // The read-only preview URL rotates between draft/get calls.
    let mut fresh = api.get(id)?;
    let mut original = before["news_item"].clone();
    original[0]
        .as_object_mut()
        .context("invalid article")?
        .remove("url");
    if let Some(obj) = fresh
        .get_mut("news_item")
        .and_then(|v| v.get_mut(0))
        .and_then(Value::as_object_mut)
    {
        obj.remove("url");
    }
    ensure!(
        fresh["news_item"] == original,
        "draft changed during review; update cancelled"
    );
    api.update(&json!({"media_id":id,"index":0,"articles":update}))
        .context("check via --review before retrying")?;
    let after = api.get(id)?;
    check(&after, &payload)?;
    let actual = &after["news_item"][0];
    for key in [
        "author",
        "digest",
        "content_source_url",
        "cover_info",
        "show_cover_pic",
    ] {
        ensure!(
            actual[key] == article[key],
            "updated draft: {key} changed, check backup"
        );
    }
    ensure!(
        Comments::read(actual)? == target,
        "comment setting did not persist"
    );
    Ok(target)
}
