//! Manifests contain local inputs only. Writes require a separately reviewed report.
use super::*;
use motepress_wechat::{BatchSession, Byline, Comments, Plan};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

#[derive(clap::Args)]
pub(super) struct Args {
    manifest: PathBuf,
    /// Use the official API for a read-only comparison
    #[arg(long, requires = "account")]
    check: bool,
    #[arg(long, requires = "check")]
    account: Option<String>,
    /// Apply only review rows in this earlier check report
    #[arg(long, requires = "check", conflicts_with = "retry_failed")]
    apply: Option<PathBuf>,
    /// Select failed rows from a previous report for a fresh check
    #[arg(long)]
    retry_failed: Option<PathBuf>,
    /// Maximum retries per transient list/get failure
    #[arg(long,default_value="2",value_parser=clap::value_parser!(u8).range(0..=3))]
    retries: u8,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    account: String,
    brand: String,
    author: String,
    #[serde(default)]
    native_author: bool,
    comments: Option<String>,
    items: Vec<Item>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    id: String,
    input: PathBuf,
    workspace: PathBuf,
    witness: String,
    #[serde(default)]
    digest: String,
    #[serde(default)]
    source: String,
}

fn prepare(base: &Path, item: &Item, m: &Manifest, mode: Option<Comments>) -> Result<Plan> {
    let article = motepress_content::load(&base.join(&item.input), None, None)?;
    ensure!(
        article.meta.id == item.id
            && article.meta.author == m.author
            && article.meta.brand == m.brand,
        "article identity mismatch"
    );
    let theme = "paper-letter";
    let (avatar, bio) = profile::resolve(&article, theme, None)?;
    let mut plan = Plan::with_byline(
        &article,
        theme,
        &item.digest,
        &item.source,
        avatar.as_deref(),
        &bio,
        if m.native_author {
            Byline::Native
        } else {
            Byline::Automatic
        },
    )?;
    plan.comments = mode;
    Ok(plan)
}

fn select(args: &Args, m: &Manifest) -> Result<BTreeMap<String, Option<String>>> {
    let mut selected = BTreeMap::new();
    let Some(path) = args.apply.as_ref().or(args.retry_failed.as_ref()) else {
        return Ok(m.items.iter().map(|i| (i.id.clone(), None)).collect());
    };
    let report: Value = serde_json::from_slice(&fs::read(path)?)?;
    ensure!(
        report["schema"] == 1 && report["account"] == m.account,
        "report account or schema mismatch"
    );
    let apply = args.apply.is_some();
    if apply {
        ensure!(
            report["mode"] == "check" && report["complete"] == true,
            "expected complete check report"
        );
    }
    let status = if apply { "review" } else { "failed" };
    for row in report["items"].as_array().context("missing report items")? {
        if row["status"] != status {
            continue;
        }
        let id = row["id"].as_str().context("missing id")?;
        ensure!(m.items.iter().any(|i| i.id == id), "unknown report ID");
        let revision = if apply {
            let r = row["revision"].as_str().context("missing revision")?;
            ensure!(
                r.len() == 64 && r.bytes().all(|b| b.is_ascii_hexdigit()),
                "bad revision"
            );
            Some(r.to_owned())
        } else {
            None
        };
        ensure!(
            selected.insert(id.to_string(), revision).is_none(),
            "duplicate report id"
        );
    }
    ensure!(!selected.is_empty(), "no eligible rows");
    Ok(selected)
}

fn markdown(report: &Value) -> String {
    let mut out = format!(
        "# MotePress · 草稿核验\n\n模式 `{}` · 失败 {} 篇 · 未发布，未群发\n\n",
        report["mode"].as_str().unwrap(),
        report["failed"]
    );
    out.push_str("| 稿件 | 结果 | 正文图片（含头像） | 留言 | 读取重试 | 差异字段 / 失败阶段 |\n|---|---|---:|---|---:|---|\n");
    for row in report["items"].as_array().unwrap() {
        let label = match row["status"].as_str().unwrap() {
            "offline" => "离线预览",
            "copy_only" => "外链仅可复制，未写入",
            "current" => "已一致",
            "markup_or_spacing" => "文字与图片匹配，排版待核对",
            "review" => "待审核，未写入",
            "updated" => "已更新并回读",
            _ => "失败",
        };
        let mut details = row["changed_before"]
            .as_array()
            .map(|keys| {
                keys.iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_else(|| row["stage"].as_str().unwrap_or("—").to_owned());
        if let Some(v) = row.get("links") {
            details.push_str(&format!(
                " · 锚点 {}，仅可复制 {}，缺失 {}，额外 {}",
                v["clickable"], v["copy_only"], v["missing"], v["unexpected"]
            ));
        }
        out.push_str(&format!(
            "| {} | {label} | {} | {} | {} | {details} |\n",
            row["id"].as_str().unwrap(),
            row["images"]
                .as_u64()
                .map(|n| n.to_string())
                .unwrap_or("—".into()),
            row["comments"].as_str().unwrap_or("—"),
            row["retries"]
        ));
    }
    out.push_str("\n远端比对按去空白的正文、原封面回执、图片地址及顺序、署名、摘要、原文链接和留言设置核验。离线行未访问微信。请在微信中另行检查排版、原创、来源和合集。\n");
    out
}

pub(super) fn run(workspace: &Path, args: Args) -> Result<()> {
    let m: Manifest = serde_json::from_slice(&fs::read(&args.manifest)?)?;
    check_id(&m.account)?;
    ensure!(
        !m.items.is_empty() && !m.brand.trim().is_empty() && !m.author.trim().is_empty(),
        "empty batch identity"
    );
    ensure!(
        args.account.as_ref().is_none_or(|a| a == &m.account),
        "account mismatch"
    );
    let mode = match m.comments.as_deref() {
        None => None,
        Some("all") => Some(Comments::All),
        Some("fans") => Some(Comments::Fans),
        Some("off") => Some(Comments::Off),
        _ => anyhow::bail!("invalid comments"),
    };
    let mut ids = HashSet::new();
    for item in &m.items {
        check_id(&item.id)?;
        ensure!(ids.insert(item.id.to_lowercase()), "duplicate article ID");
    }
    let selected = select(&args, &m)?;
    let base = args.manifest.parent().unwrap_or(Path::new("."));
    let dir = workspace.join("reports");
    fs::create_dir_all(&dir)?;
    let (_, path) = tempfile::Builder::new()
        .prefix("batch-")
        .suffix(".json")
        .tempfile_in(dir)?
        .keep()?;
    let operation = if args.apply.is_some() {
        "apply"
    } else if args.check {
        "check"
    } else {
        "offline"
    };
    let mut report =
        json!({"schema":1,"account":m.account,"mode":operation,"complete":false,"items":[]});
    report["started_unix"] = json!(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs()
    );
    report["version"] = json!(env!("CARGO_PKG_VERSION"));
    report["total"] = json!(selected.len());
    save(&path, &serde_json::to_vec_pretty(&report)?, true)?;
    let mut session = None;
    let mut titles = HashSet::new();
    let mut failures = 0;
    let mut connection_failed = false;
    for item in &m.items {
        let Some(revision) = selected.get(&item.id) else {
            continue;
        };
        let mut stage = "input";
        let mut retries = 0;
        let result = (|| -> Result<Value> {
            let plan = prepare(base, item, &m, mode)?;
            ensure!(
                titles.insert(plan.title.trim().to_string()),
                "duplicate title"
            );
            stage = "preview";
            let preview = workspace
                .join("previews")
                .join(format!("{}-paper-letter-wechat.mobile.html", item.id));
            save(&preview, plan.mobile_preview().as_bytes(), true)?;
            if !args.check {
                return Ok(json!({"status":"offline","images":plan.images.len()}));
            }
            stage = "authentication";
            ensure!(!connection_failed, "account unavailable");
            if session.is_none() {
                connection_failed = true;
                session = Some(BatchSession::connect(&m.account, args.retries)?);
                connection_failed = false;
            }
            let live = session.as_ref().unwrap();
            stage = if revision.is_some() {
                "sync_or_readback"
            } else {
                "check"
            };
            let before = live.retries();
            let outcome = live.sync(
                &plan,
                &base.join(&item.workspace),
                &item.witness,
                revision.as_deref(),
            );
            retries = live.retries() - before;
            Ok(serde_json::to_value(outcome?)?)
        })();
        let mut row = result.unwrap_or_else(|e| {
            failures += 1;
            eprintln!("{} · {stage}: {e}", item.id);
            json!({"status":"failed","stage":stage})
        });
        row["id"] = json!(item.id);
        row["retries"] = json!(retries);
        println!("{} · {} · retries {retries}", item.id, row["status"]);
        report["items"].as_array_mut().unwrap().push(row);
        report["failed"] = json!(failures);
        report["complete"] = json!(report["items"].as_array().unwrap().len() == selected.len());
        save(&path, &serde_json::to_vec_pretty(&report)?, true)?;
    }
    save(
        &path.with_extension("md"),
        markdown(&report).as_bytes(),
        false,
    )?;
    ensure!(failures == 0, "{failures} failed item(s), see batch report");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn apply_selects_only_complete_reviews_for_this_account() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("check.json");
        let m: Manifest =
            serde_json::from_str(include_str!("../../../examples/wechat-batch.json")).unwrap();
        let args = Args {
            manifest: "manifest.json".into(),
            account: Some("demo".into()),
            check: true,
            retries: 1,
            apply: Some(path.clone()),
            retry_failed: None,
        };
        let mut report = json!({"schema":1,"account":"demo","mode":"check","complete":true,
            "items":[{"status":"review","id":"WX-001","revision":"a".repeat(64)},{"status":"markup_or_spacing","id":"WX-DEMO"}]});
        let selected = |r: &Value| {
            fs::write(&path, r.to_string()).unwrap();
            select(&args, &m)
        };
        assert_eq!(
            selected(&report).unwrap().keys().collect::<Vec<_>>(),
            ["WX-001"]
        );
        report["complete"] = json!(false);
        assert!(selected(&report).is_err());
        report["complete"] = json!(true);
        report["account"] = json!("other");
        assert!(selected(&report).is_err());
    }
}
