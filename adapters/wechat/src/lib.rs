//! Readback and draft WeChat adapter. Network activity is explicit.
mod api;
mod batch;
pub mod desktop;
pub use batch::BatchSession;
pub use sync::SyncReport;
mod layout;
mod links;
mod review;
mod sync;
use anyhow::{Context, Result, bail, ensure};
use api::{Api, Wechat};
pub use layout::{Byline, Picture, Plan};
pub use review::{Comments, collection, review};
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::Write,
    path::Path,
};
pub use sync::sync;

#[derive(Serialize, Deserialize, Default)]
struct Progress {
    #[serde(default)]
    media_fingerprint: Option<String>,
    urls: Vec<String>,
    cover: Option<String>,
    pending: bool,
    id: Option<String>,
}
impl Progress {
    fn store(&self, path: &Path) -> Result<()> {
        let mut f = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
        f.write_all(&serde_json::to_vec(self)?)?;
        f.as_file().sync_all()?;
        f.persist(path)?;
        Ok(())
    }
}

fn inspect(api: &impl Api, expected: &str, title: &str) -> Result<Vec<String>> {
    ensure!(
        !expected.trim().is_empty() && expected != title,
        "choose a distinct existing account draft as witness"
    );
    let (mut offset, mut known, mut matches) = (0, false, Vec::new());
    loop {
        let page = api.list(offset)?;
        let total = page["total_count"]
            .as_u64()
            .context("missing draft count")?;
        let items = page["item"].as_array().context("missing draft list")?;
        for item in items {
            for news in item["content"]["news_item"]
                .as_array()
                .context("invalid draft summary")?
            {
                let name = news["title"].as_str().context("missing draft title")?;
                known |= name.trim() == expected.trim();
                if name.trim() == title.trim() {
                    matches.push(
                        item["media_id"]
                            .as_str()
                            .context("missing draft id")?
                            .to_owned(),
                    );
                }
            }
        }
        offset += items.len() as u64;
        if offset >= total {
            break;
        }
        ensure!(!items.is_empty(), "incomplete draft page");
    }
    ensure!(known, "account witness not found, no writes performed");
    Ok(matches)
}

// WeChat rewrites uploaded originals to the 640px variant on draft/get.
// Preserve the asset path, query and order, including on non-WeChat hosts.
fn image_key(src: &str) -> String {
    let src = src
        .strip_prefix("https:")
        .or_else(|| src.strip_prefix("http:"))
        .unwrap_or(src);
    if let Some(path) = src
        .strip_prefix("//mmbiz.qpic.cn/")
        .and_then(|s| s.strip_suffix("/640?from=appmsg"))
        && !path.is_empty()
        && !path.contains(['?', '#'])
    {
        return format!("//mmbiz.qpic.cn/{path}/0?from=appmsg");
    }
    src.to_owned()
}

fn summarize(html: &str) -> (String, Vec<String>) {
    let doc = Html::parse_fragment(html);
    let text = doc
        .root_element()
        .text()
        .flat_map(str::split_whitespace)
        .collect();
    let urls = doc
        .select(&Selector::parse("img").unwrap())
        .map(|img| {
            image_key(
                img.value()
                    .attr("data-src")
                    .or_else(|| img.value().attr("src"))
                    .unwrap_or(""),
            )
        })
        .collect();
    (text, urls)
}

fn verify(api: &impl Api, id: &str, payload: &Value) -> Result<()> {
    check(&api.get(id)?, payload)
}
fn check(remote: &Value, payload: &Value) -> Result<()> {
    let items = remote["news_item"].as_array().context("missing readback")?;
    ensure!(items.len() == 1, "expected single article draft");
    let actual = &items[0];
    let want = &payload["articles"][0];
    for key in [
        "title",
        "author",
        "thumb_media_id",
        "digest",
        "content_source_url",
    ] {
        if key == "author" && want[key] == "" {
            ensure!(
                actual[key].is_null() || actual[key] == "",
                "duplicate native author"
            );
        } else if want[key] != "" {
            ensure!(actual[key] == want[key], "draft present, {key} differs");
        }
    }
    if want.get("need_open_comment").is_some() {
        ensure!(
            Comments::read(actual)? == Comments::read(want)?,
            "comment mode differs"
        );
    }
    let html = actual["content"].as_str().context("missing article body")?;
    let links = links::compare(
        want["content"].as_str().context("missing expected HTML")?,
        html,
    );
    ensure!(
        links.unexpected == 0 && links.missing == 0,
        "draft link destinations differ or missing: {links:?}"
    );
    if links.copy_only > 0 {
        eprintln!(
            "WeChat readback: {} clickable, {} copy-only link positions",
            links.clickable, links.copy_only
        );
    }
    ensure!(
        summarize(html) == summarize(want["content"].as_str().unwrap()),
        "draft present, text or image sequence differs"
    );
    Ok(())
}

pub fn save(plan: &Plan, workspace: &Path, account: &str, expected: &str) -> Result<()> {
    let (api, app) = Wechat::connect(account)?;
    execute(&api, plan, workspace, &app, expected)
}

fn execute(api: &impl Api, plan: &Plan, workspace: &Path, app: &str, expected: &str) -> Result<()> {
    let (_lock, path, mut progress) = receipt(plan, workspace, app)?;
    progress.media_fingerprint = Some(media_hash(plan));
    let found = inspect(api, expected, &plan.title)?;
    if let Some(id) = &progress.id {
        let payload = plan.payload(
            progress.cover.as_deref().context("missing cover receipt")?,
            &progress.urls,
        )?;
        return verify(api, id, &payload);
    }
    if progress.pending {
        ensure!(
            found.len() == 1,
            "unresolved draft/add, reconcile in WeChat before retrying"
        );
        let payload = plan.payload(
            progress.cover.as_deref().context("missing cover receipt")?,
            &progress.urls,
        )?;
        verify(api, &found[0], &payload)?;
        progress.id = Some(found[0].clone());
        progress.pending = false;
        return progress.store(&path);
    }
    if !found.is_empty() {
        bail!("same title already exists, refused duplicate or overwrite");
    }
    for photo in plan.images.iter().skip(progress.urls.len()) {
        progress.urls.push(api.upload(photo, false)?);
        progress.store(&path)?;
    }
    if progress.cover.is_none() {
        progress.cover = Some(api.upload(&plan.cover, true)?);
        progress.store(&path)?;
    }
    let payload = plan.payload(progress.cover.as_deref().unwrap(), &progress.urls)?;
    ensure!(
        inspect(api, expected, &plan.title)?.is_empty(),
        "same title appeared during upload"
    );
    progress.pending = true;
    progress.store(&path)?;
    let id = api.add(&payload)?;
    progress.id = Some(id.clone());
    progress.pending = false;
    progress.store(&path)?;
    verify(api, &id, &payload)
}

#[cfg(test)]
mod tests;

fn receipt(
    plan: &Plan,
    workspace: &Path,
    app: &str,
) -> Result<(File, std::path::PathBuf, Progress)> {
    let folder = workspace
        .join("wechat")
        .join(format!("{:x}", Sha256::digest(app)));
    fs::create_dir_all(&folder)?;
    let lock = File::create(folder.join("draft.lock"))?;
    lock.try_lock()
        .context("another draft operation is in progress")?;
    let path = folder.join(receipt_name(plan)?);
    let progress = load_progress(&path)?;
    Ok((lock, path, progress))
}

fn load_progress(path: &Path) -> Result<Progress> {
    if path.try_exists()? {
        Ok(serde_json::from_slice(&fs::read(path)?)?)
    } else {
        Ok(Progress::default())
    }
}

fn media_hash(plan: &Plan) -> String {
    let mut h = Sha256::new();
    h.update(Sha256::digest(&plan.cover.data));
    for photo in &plan.images {
        h.update(Sha256::digest(&photo.data));
    }
    format!("{:x}", h.finalize())
}

fn receipt_name(plan: &Plan) -> Result<String> {
    let mut hash = Sha256::new();
    let mut fingerprints = Vec::new();
    for p in &plan.images {
        fingerprints.push(format!("{:x}", Sha256::digest(&p.data)));
    }
    hash.update(Sha256::digest(&plan.cover.data));
    // Comment preferences are mutable, never part of the v0.2 receipt identity.
    let mut identity = plan.payload("cover", &fingerprints)?;
    let fields = identity["articles"][0].as_object_mut().unwrap();
    fields.remove("need_open_comment");
    fields.remove("only_fans_can_comment");
    hash.update(serde_json::to_vec(&identity)?);
    Ok(format!("{:x}.json", hash.finalize()))
}
pub mod publication;
pub use api::{SERIES, Statistics};
