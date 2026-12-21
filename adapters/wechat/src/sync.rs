//! Two-step updates to a single receipted draft, keeping its existing media.
use super::*;
use serde_json::json;

pub fn sync(
    plan: &Plan,
    workspace: &Path,
    account: &str,
    witness: &str,
    revision: Option<&str>,
) -> Result<String> {
    let (api, app) = Wechat::connect(account)?;
    reconcile(&api, plan, workspace, &app, witness, revision)
}

fn article(mut response: Value) -> Result<Value> {
    let items = response["news_item"]
        .as_array_mut()
        .context("invalid draft")?;
    ensure!(items.len() == 1, "only single-article drafts are supported");
    let mut item = items.pop().unwrap();
    ensure!(
        item["article_type"] == "news" && item["product_info"].is_null(),
        "unsupported draft"
    );
    item.as_object_mut().unwrap().remove("url");
    Ok(item)
}

fn confirmed(folder: &Path, id: &str, before: &Value, plan: &Plan, strict: bool) -> Result<Value> {
    let fingerprint = media_hash(plan);
    for file in fs::read_dir(folder)? {
        let file = file?;
        let name = file.file_name();
        let Some(hash) = name.to_str().and_then(|s| s.strip_suffix(".json")) else {
            continue;
        };
        if hash.len() != 64
            || !hash.bytes().all(|b| b.is_ascii_hexdigit())
            || !file.file_type()?.is_file()
        {
            continue;
        }
        let p = load_progress(&file.path())?;
        if strict && p.media_fingerprint.is_none() {
            continue;
        }
        if p.media_fingerprint
            .as_ref()
            .is_some_and(|v| v != &fingerprint)
        {
            continue;
        }
        if p.pending || p.id.as_deref() != Some(id) || p.urls.len() != plan.images.len() {
            continue;
        }
        let Some(cover) = p
            .cover
            .filter(|v| !v.is_empty() && before["thumb_media_id"] == *v)
        else {
            continue;
        };
        let mut target = plan.payload(&cover, &p.urls)?["articles"][0].take();
        let old = before["content"].as_str().context("missing content")?;
        if summarize(old).1 != summarize(target["content"].as_str().unwrap()).1 {
            continue;
        }
        for field in ["digest", "content_source_url"] {
            if target[field] == "" {
                target[field] = before[field].clone();
            }
        }
        if let Some(info) = before.get("cover_info") {
            target["cover_info"] = info.clone();
        }
        plan.comments
            .unwrap_or(Comments::read(before)?)
            .apply(&mut target);
        return Ok(target);
    }
    bail!("no confirmed receipt matching the draft, cover and image sequence")
}

pub(super) fn reconcile(
    api: &impl Api,
    plan: &Plan,
    workspace: &Path,
    app: &str,
    witness: &str,
    revision: Option<&str>,
) -> Result<String> {
    Ok(run(api, plan, workspace, app, witness, revision, false)?.summary)
}

#[derive(Serialize, Debug)]
pub struct SyncReport {
    pub status: &'static str,
    pub text_matches: bool,
    links: links::Links,
    pub images: usize,
    pub comments: &'static str,
    pub changed_before: Vec<String>,
    pub revision: Option<String>,
    #[serde(skip)]
    summary: String,
    #[serde(skip)]
    pub excerpt: String,
}

pub(super) fn run(
    api: &impl Api,
    plan: &Plan,
    workspace: &Path,
    app: &str,
    witness: &str,
    revision: Option<&str>,
    batch: bool,
) -> Result<SyncReport> {
    run_mode(api, plan, workspace, app, witness, revision, (batch, false))
}
pub(super) fn run_mode(
    api: &impl Api,
    plan: &Plan,
    workspace: &Path,
    app: &str,
    witness: &str,
    revision: Option<&str>,
    (batch, strict): (bool, bool),
) -> Result<SyncReport> {
    let (_lock, path, _) = receipt(plan, workspace, app)?;
    let folder = path.parent().unwrap();
    let ids = inspect(api, witness, &plan.title)?;
    ensure!(
        ids.len() == 1 && !ids[0].is_empty(),
        "missing or ambiguous draft"
    );
    let id = &ids[0];
    let before = article(api.get(id)?)?;
    ensure!(before["title"] == plan.title, "title changed");
    let mut target = confirmed(folder, id, &before, plan, strict)?;
    // Preserve editor markup and links when only the portrait name is redundant.
    let old_html = before["content"].as_str().unwrap();
    let wanted = target["content"]
        .as_str()
        .context("missing target body")?
        .to_owned();
    let links = links::compare(&wanted, old_html);
    let anchors_match = links.expected == links.clickable && links.unexpected == 0;
    let prefix = format!("{}｜", plan.author);
    let old = summarize(old_html).0;
    let new = summarize(target["content"].as_str().unwrap()).0;
    let same_text = old == new;
    let byline_only = old.strip_prefix(&prefix) == Some(&new);
    if target["author"] == plan.author && byline_only && anchors_match {
        let minimal = old_html.replacen(&prefix, "", 1);
        if summarize(&minimal) == summarize(target["content"].as_str().unwrap()) {
            ensure!(
                minimal.chars().count() < 20000 && minimal.len() < 1_000_000,
                "edited body exceeds WeChat limits"
            );
            target["content"] = json!(minimal);
        }
    }
    if batch
        && anchors_match
        && same_text
        && target
            .as_object()
            .unwrap()
            .iter()
            .any(|(k, v)| k != "content" && before[k] != *v)
    {
        target["content"] = before["content"].clone();
    }
    let digest = Sha256::digest(serde_json::to_vec(&(app, id, &before, &target))?);
    let stamp = format!("{digest:x}");
    let changed: Vec<_> = target
        .as_object()
        .unwrap()
        .keys()
        .filter(|k| before[*k] != target[*k])
        .map(String::as_str)
        .collect();
    let report = path.with_extension("diff.json");
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(&serde_json::to_vec_pretty(
        &json!({"old":old,"new":new,"changed":changed,"old_html":before["content"],"new_html":target["content"]}),
    )?)?;
    file.persist(&report)?;
    eprintln!("Private comparison: {}", report.display());
    let summary = format!(
        "{} · {} images · comments {} · text matches {} · byline only {byline_only} · changed [{}]",
        plan.title,
        plan.images.len(),
        Comments::read(&before)?.label(),
        same_text,
        changed.join(", ")
    );
    let summary = format!("{summary} · links {links:?}");
    let current = Comments::read(&before)?;
    let outcome = |status, summary, revision| SyncReport {
        status,
        links: links.clone(),
        excerpt: excerpt(&old, &new),
        summary,
        revision,
        images: plan.images.len(),
        text_matches: same_text || status == "updated",
        comments: if status == "updated" {
            plan.comments.unwrap_or(current)
        } else {
            current
        }
        .label(),
        changed_before: changed.iter().map(|s| s.to_string()).collect(),
    };
    if changed.is_empty() {
        return Ok(outcome(
            "current",
            format!("{summary} · already current"),
            None,
        ));
    }
    if same_text
        && changed == ["content"]
        && links.copy_only > 0
        && links.missing == 0
        && links.unexpected == 0
    {
        return Ok(outcome(
            "copy_only",
            format!("{summary} · visible URLs only, no rewrite"),
            None,
        ));
    }
    if batch && anchors_match && same_text && changed == ["content"] {
        return Ok(outcome("markup_or_spacing", summary, None));
    }
    let Some(token) = revision else {
        return Ok(outcome(
            "review",
            format!("{summary} · read only · --apply-revision {stamp}"),
            Some(stamp),
        ));
    };
    ensure!(token == stamp, "revision changed; repeat read-only check");
    let mut backup = tempfile::Builder::new()
        .prefix("before-sync-")
        .suffix(".json")
        .tempfile_in(folder)?;
    let record = json!({"media_id":id,"news_item":[before]});
    backup.write_all(&serde_json::to_vec(&record)?)?;
    backup.as_file().sync_all()?;
    let (_, saved) = backup.keep()?;
    ensure!(
        serde_json::from_slice::<Value>(&fs::read(&saved)?)? == record,
        "backup mismatch"
    );
    eprintln!("Private backup: {}", saved.display());
    ensure!(
        article(api.get(id)?)? == before,
        "draft changed before write"
    );
    let result = api.update(&json!({"media_id":id,"index":0,"articles":target}));
    if let Err(err) = result
        && (!batch || !err.is::<api::Transient>())
    {
        return Err(err).context("uncertain update, read back before retrying");
    }
    let after = api.get(id).context("check remote state before retrying")?;
    check(&after, &json!({"articles":[target]}))
        .context("update sent; readback mismatch, inspect backup")?;
    for field in ["cover_info", "show_cover_pic"] {
        ensure!(
            after["news_item"][0][field] == before[field],
            "cover settings changed; inspect backup"
        );
    }
    let mut verified = outcome("updated", format!("{summary} · updated and verified"), None);
    verified.links = links::compare(&wanted, after["news_item"][0]["content"].as_str().unwrap());
    verified.summary = format!("updated and verified · links {:?}", verified.links);
    Ok(verified)
}

fn excerpt(old: &str, new: &str) -> String {
    if old == new {
        return "可见文字一致".into();
    }
    let count = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .count();
    let clip = |v: &str| {
        v.chars()
            .skip(count.saturating_sub(12))
            .take(90)
            .collect::<String>()
    };
    format!(
        "忽略空白，第 {} 字起不同\n微信  {}\n本地  {}",
        count + 1,
        clip(old),
        clip(new)
    )
}
#[test]
fn diff_excerpt() {
    assert!(excerpt("这是甲", "这是乙").contains("第 3 字"));
    assert_eq!(excerpt("你好", "你好"), "可见文字一致");
}
