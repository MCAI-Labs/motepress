//! Offline planning only. A local plan is never proof of publication.
use super::*;
use motepress_wechat::{Byline, Plan};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use time::{
    OffsetDateTime, PrimitiveDateTime,
    macros::{format_description, offset},
};

#[derive(Subcommand)]
pub enum Command {
    /// Prepare an extension task. Time is Beijing time (YYYY-MM-DD HH:MM).
    Plan {
        input: String,
        #[arg(long)]
        at: String,
        #[arg(long,default_value="wechat",value_parser=["wechat"])]
        platform: String,
        #[arg(long)]
        notify: bool,
        /// all or group:NAME. Required for notifications.
        #[arg(long, requires = "notify", required_if_eq("notify", "true"))]
        audience: Option<String>,
        #[arg(long, default_value = "")]
        source: String,
        #[arg(long)]
        native_author: bool,
    },
    List,
    /// Rebuild from the current manuscript and compare with the saved plan.
    Check {
        input: String,
    },
    /// Archive a LOCAL plan only. Does not cancel any WeChat booking.
    Cancel {
        id: String,
        #[arg(long, required = true)]
        local_only: bool,
    },
}

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Task {
    pub(super) schema: u8,
    pub(super) id: String,
    pub(super) brand: String,
    pub(super) title: String,
    pub(super) author: String,
    pub(super) at: String,
    pub(super) audience: String,
    pub(super) source: String,
    pub(super) native_author: bool,
    pub(super) revision: String,
    pub(super) text_hash: String,
    pub(super) images: usize,
}

pub(super) fn stamp(at: &str) -> Result<i64> {
    let fmt = format_description!("[year]-[month]-[day] [hour]:[minute]");
    ensure!(at.len() == 16, "expected YYYY-MM-DD HH:MM (UTC+8)");
    Ok(PrimitiveDateTime::parse(at, fmt)?
        .assume_offset(offset!(+8))
        .unix_timestamp())
}

fn make(
    article: &Article,
    at: String,
    audience: String,
    source: String,
    native_author: bool,
) -> Result<Task> {
    article.check()?;
    let m = &article.meta;
    let valid = |s: &str| {
        !s.trim().is_empty() && s.trim() == s && !s.chars().any(char::is_control) && s.len() <= 256
    };
    ensure!(
        [&m.brand, &m.title, &m.author].iter().all(|s| valid(s)),
        "check brand, title and author"
    );
    ensure!(
        matches!(audience.as_str(), "all" | "none")
            || audience.strip_prefix("group:").is_some_and(valid),
        "expected all or group:NAME"
    );
    ensure!(
        stamp(&at)? > OffsetDateTime::now_utc().unix_timestamp(),
        "time has passed"
    );
    let (avatar, bio) = profile::resolve(article, "paper-letter", None)?;
    let mode = if native_author {
        Byline::Native
    } else {
        Byline::Automatic
    };
    let plan = Plan::with_byline(
        article,
        "paper-letter",
        "",
        &source,
        avatar.as_deref(),
        &bio,
        mode,
    )?;
    let revision = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&(
            article,
            &avatar,
            &bio,
            &source,
            native_author
        ))?)
    );
    Ok(Task {
        schema: 2,
        id: m.id.clone(),
        brand: m.brand.clone(),
        title: m.title.clone(),
        author: m.author.clone(),
        at,
        audience,
        source,
        native_author,
        revision,
        text_hash: plan.text_digest(),
        images: plan.images.len(),
    })
}

pub fn run(workspace: &Path, command: Command) -> Result<()> {
    let dir = workspace.join("schedules");
    fs::create_dir_all(&dir)?;
    let lock = fs::File::create(dir.join(".lock"))?;
    lock.try_lock().context("schedule is busy")?;
    let path = |id: &str| dir.join(format!("{id}.schedule.json"));
    let tasks = || -> Result<Vec<Task>> {
        let mut rows = Vec::new();
        for item in fs::read_dir(&dir)? {
            let file = item?;
            if !file
                .file_name()
                .to_string_lossy()
                .ends_with(".schedule.json")
            {
                continue;
            }
            let row: Task = serde_json::from_slice(&fs::read(file.path())?)?;
            check_id(&row.id)?;
            ensure!(
                row.schema == 2 && path(&row.id) == file.path(),
                "invalid schedule"
            );
            stamp(&row.at)?;
            rows.push(row);
        }
        rows.sort_by(|a, b| a.at.cmp(&b.at));
        Ok(rows)
    };
    match command {
        Command::Plan {
            input,
            at,
            platform: _,
            notify,
            audience,
            source,
            native_author,
        } => {
            ensure!(
                if notify {
                    audience.as_deref().is_some_and(|a| a != "none")
                } else {
                    audience.is_none()
                },
                "choose a notification audience explicitly"
            );
            let row = make(
                &read(workspace, &input)?,
                at,
                audience.unwrap_or("none".into()),
                source,
                native_author,
            )?;
            for old in tasks()? {
                ensure!(
                    old.id != row.id
                        && !(old.brand == row.brand
                            && (old.title == row.title || old.at == row.at)),
                    "duplicate plan or time conflict; check WeChat before archiving the local plan"
                );
            }
            save(&path(&row.id), &serde_json::to_vec_pretty(&row)?, false)?;
            println!(
                "Local only · {} UTC+8 · {} · not submitted",
                row.at, row.audience
            );
        }
        Command::Check { input } => {
            let a = read(workspace, &input)?;
            a.check()?;
            let row = tasks()?
                .into_iter()
                .find(|r| r.id == a.meta.id)
                .context("no local plan")?;
            let current = make(
                &a,
                row.at.clone(),
                row.audience.clone(),
                row.source.clone(),
                row.native_author,
            )?;
            ensure!(
                current == row,
                "manuscript or rendering changed; recheck WeChat"
            );
            println!(
                "Local preflight OK · {} · {} UTC+8 · {}",
                row.title, row.at, row.audience
            );
        }
        Command::List => {
            for row in tasks()? {
                let state = if stamp(&row.at)? <= OffsetDateTime::now_utc().unix_timestamp() {
                    "past; verify WeChat"
                } else {
                    "local only"
                };
                println!(
                    "{} UTC+8 · {} · {} · {} · {} · {state}",
                    row.at, row.brand, row.id, row.title, row.audience
                );
            }
        }
        Command::Cancel {
            id,
            local_only: true,
        } => {
            check_id(&id)?;
            let old = path(&id);
            let archive = dir.join(format!(
                "{}.{}.archive",
                id,
                OffsetDateTime::now_utc().unix_timestamp_nanos()
            ));
            fs::rename(old, archive)?;
            println!(
                "Local plan archived. WeChat unchanged. Cancel any booking in the official console."
            );
        }
        Command::Cancel { .. } => anyhow::bail!("use --local-only"),
    }
    Ok(())
}
