mod batch;
mod channels;
mod home;
mod preferences;
mod profile;
mod schedule;
mod verify;
use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use motepress_core::{Article, check_id};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Parser)]
#[command(version, about = "Turn local Markdown into portable, offline articles")]
struct Cli {
    /// Directory holding local snapshots and previews
    #[arg(long, default_value = ".motepress", global = true)]
    workspace: PathBuf,
    #[command(subcommand)]
    action: Action,
}

#[derive(clap::Args)]
struct DraftArgs {
    input: String,
    #[arg(long,default_value="wechat",value_parser=["wechat"])]
    platform: String,
    #[arg(long, default_value = "paper-letter")]
    theme: String,
    #[arg(long)]
    author: Option<String>,
    #[arg(long, default_value = "")]
    digest: String,
    #[arg(long, default_value = "")]
    source: String,
    /// Paper Letter: keep the native WeChat author and omit the name from the portrait header.
    #[arg(long)]
    native_author: bool,
    /// Also write a switchable mobile HTML preview
    #[arg(long)]
    mobile: bool,
    /// Optional local JPEG or PNG byline portrait
    #[arg(long)]
    avatar: Option<PathBuf>,
    /// Account preferences JSON. Never grants write access.
    #[arg(long)]
    preferences: Option<PathBuf>,
    /// Generate a local task for the Chrome helper
    #[arg(long)]
    handoff: bool,
    /// Include an originality and quick-reprint review in this task
    #[arg(long, requires = "handoff")]
    original: bool,
    #[arg(long, requires = "original")]
    allow_reprint: bool,
    /// Check an existing draft with its original media (no uploads)
    #[arg(long,group="remote",requires_all=["account","expect_draft"])]
    sync_check: bool,
    /// Apply exactly the update reviewed by --sync-check
    #[arg(long, requires = "sync_check")]
    apply_revision: Option<String>,
    /// Local Keychain alias for live operations
    #[arg(long, requires = "remote")]
    account: Option<String>,
    /// Exact title of a different, known draft in the target account
    #[arg(long, requires = "remote")]
    expect_draft: Option<String>,
    /// Check a receipted draft without creating or uploading anything
    #[arg(long,group="remote",requires_all=["account","expect_draft"])]
    review: bool,
    /// Change only comment settings on the reviewed draft
    #[arg(long,requires_all=["review","comments"])]
    apply_comments: bool,
    #[arg(long,value_parser=["all","fans","off"])]
    comments: Option<String>,
    /// Local checklist override, select manually in WeChat
    #[arg(long)]
    collection: Option<String>,
    /// Local declaration reminder, never a platform attestation
    #[arg(long,value_parser=["ai","human","unknown"],default_value="unknown")]
    creation_source: String,
    /// Upload media, save a single draft and verify by reading it back
    #[arg(long,group="remote",requires_all=["account","expect_draft"])]
    save: bool,
}

#[derive(Subcommand)]
enum Action {
    /// Render immutable local exports without changing the active release.
    Build {
        #[command(flatten)]
        input: channels::Input,
        /// Render all three channels (the default).
        #[arg(long)]
        all: bool,
    },
    /// Compare generated assets against the active local release.
    Diff {
        #[command(flatten)]
        input: channels::Input,
        /// Compare with a local export mirror (github/, wechat/, zola/).
        #[arg(long)]
        against: Option<PathBuf>,
    },
    /// Preview, or promote an explicitly reviewed local release.
    Sync {
        #[command(flatten)]
        input: channels::Input,
        #[command(flatten)]
        review: channels::Review,
    },
    /// Check active channel revisions and local file integrity.
    Status { id: String },
    /// Restore the preceding set of channel revisions, locally only.
    Rollback {
        id: String,
        #[command(flatten)]
        review: channels::Review,
    },
    /// Read-only post-publication checks. Scheduling alone never connects.
    #[command(subcommand)]
    Verify(verify::Command),
    /// Local WeChat scheduling plans. Never sends or cancels a remote post.
    #[command(subcommand)]
    Schedule(schedule::Command),
    /// Prepare a batch offline, or check and sync receipted drafts
    Batch(batch::Args),
    /// Prepare an inline WeChat draft. Offline unless --save, --sync-check or --review is specified.
    Draft(Box<DraftArgs>),
    /// List bundled themes
    Themes,
    /// Save a private snapshot of Markdown and local images
    Import {
        file: PathBuf,
        #[arg(long)]
        id: Option<String>,
        #[arg(long)]
        author: Option<String>,
        /// Replace only the snapshot with this ID
        #[arg(long)]
        replace: bool,
    },
    /// Check Markdown, image references and theme without writing files
    Validate {
        /// Path ending in .md/.markdown, or an imported ID
        input: String,
        #[arg(long, default_value = "blue-lab")]
        theme: String,
    },
    /// Write a self-contained HTML file without starting a web server
    Preview {
        /// Path ending in .md/.markdown, or an imported ID
        input: String,
        #[arg(long, default_value = "blue-lab")]
        theme: String,
        /// Custom HTML destination, must not exist
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
}

fn save(path: &Path, bytes: &[u8], replace: bool) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    if replace {
        file.persist(path)?;
    } else {
        file.persist_noclobber(path)
            .with_context(|| format!("cannot create {} without overwriting", path.display()))?;
    }
    println!("{}", path.display());
    Ok(())
}

fn read(workspace: &Path, input: &str) -> Result<Article> {
    if input.to_ascii_lowercase().ends_with(".md")
        || input.to_ascii_lowercase().ends_with(".markdown")
    {
        return motepress_content::load(Path::new(input), None, None);
    }
    check_id(input)?;
    let path = workspace.join("articles").join(format!("{input}.json"));
    let article: Article =
        serde_json::from_slice(&fs::read(path).context("cannot open imported ID")?)?;
    ensure!(article.meta.id == input, "snapshot ID mismatch");
    Ok(article)
}

fn main() -> Result<()> {
    let Cli { workspace, action } = Cli::parse();
    match action {
        Action::Build { input, .. } => {
            channels::generate(&workspace, input, channels::Mode::Build)?
        }
        Action::Diff { input, against } => {
            channels::generate(&workspace, input, channels::Mode::Diff(against))?
        }
        Action::Sync { input, review } => {
            channels::generate(&workspace, input, channels::Mode::Sync(review))?
        }
        Action::Status { id } => channels::inspect(&workspace, &id, None)?,
        Action::Rollback { id, review } => channels::inspect(&workspace, &id, Some(review))?,
        Action::Verify(command) => verify::run(&workspace, command)?,
        Action::Schedule(command) => schedule::run(&workspace, command)?,
        Action::Batch(args) => batch::run(&workspace, args)?,
        Action::Draft(mut args) => {
            let mut article = read(&workspace, &args.input)?;
            preferences::load(&mut args, &article)?;
            let DraftArgs {
                mobile,
                sync_check,
                apply_revision,
                handoff,
                original,
                allow_reprint,
                theme,
                author,
                digest,
                source,
                avatar,
                native_author,
                account,
                expect_draft,
                save: live,
                review,
                apply_comments,
                comments,
                collection,
                creation_source,
                ..
            } = *args;

            if let Some(author) = author {
                article.meta.author = author;
            }
            let (portrait, bio) = profile::resolve(&article, &theme, avatar.as_deref())?;
            use motepress_wechat::{Byline, Plan};
            let build = |byline| {
                Plan::with_byline(
                    &article,
                    &theme,
                    &digest,
                    &source,
                    portrait.as_deref(),
                    &bio,
                    byline,
                )
            };
            let mut plan = build(if native_author {
                Byline::Native
            } else {
                Byline::Automatic
            })?;
            if review && theme == "paper-letter" {
                plan.review_previous_layout(&build(Byline::Legacy)?)?;
            }
            let path = workspace
                .join("previews")
                .join(format!("{}-{theme}-wechat.html", article.meta.id));
            if mobile {
                save(
                    &path.with_extension("mobile.html"),
                    plan.mobile_preview().as_bytes(),
                    true,
                )?;
            }
            save(&path, plan.preview().as_bytes(), true)?;
            println!(
                "{} · {} · cover {} B · body images {:?} B",
                plan.title,
                plan.author,
                plan.cover.data.len(),
                plan.images.iter().map(|p| p.data.len()).collect::<Vec<_>>()
            );
            use motepress_wechat::Comments;
            let mode = comments.as_deref().map(|c| match c {
                "all" => Comments::All,
                "fans" => Comments::Fans,
                _ => Comments::Off,
            });
            let series = collection
                .as_deref()
                .or_else(|| motepress_wechat::collection(&article.meta.id))
                .unwrap_or("待选择");
            ensure!(
                !series.trim().is_empty() && !series.contains(char::is_control),
                "invalid collection name"
            );
            let source_note = match creation_source.as_str() {
                "ai" => "含 AI 生成内容，请按实际情况在后台声明",
                "human" => "人工创作，请核实文字及配图来源",
                _ => "待作者确认文字、封面及插图的创作方式",
            };
            if handoff {
                ensure!(
                    !article.meta.brand.trim().is_empty() && series != "待选择",
                    "handoff requires brand and collection"
                );
                let task = serde_json::json!({"schema":1,"id":article.meta.id,"brand":article.meta.brand,"title":plan.title,"author":plan.author,"collection":series,"creation_source":creation_source,"original":original,"allow_reprint":allow_reprint});
                save(
                    &path.with_extension("task.json"),
                    &serde_json::to_vec_pretty(&task)?,
                    true,
                )?;
            }
            let checklist = path.with_extension("checklist.md");
            let report = |result: &str| {
                format!(
                    "# 发表前检查 · {} · {}\n\n{}\n\n- 留言目标 · {}\n- [ ] 合集 · {}（后台手动选择）\n- [ ] 创作来源 · {}\n- [ ] 原创声明 · 作者亲自核对贡献、引用和授权后决定，程序未声明\n- [ ] 核对署名、摘要、原文链接、封面裁切及手机正文预览\n- [ ] 核对赞赏及平台推荐设置。此清单不会触发发表或群发。\n",
                    article.meta.id,
                    plan.title,
                    result,
                    mode.map(Comments::label).unwrap_or("未指定"),
                    series,
                    source_note
                )
            };
            save(
                &checklist,
                report(if live || review || sync_check {
                    "远端核验尚未完成"
                } else {
                    "离线预览，未查询微信"
                })
                .as_bytes(),
                true,
            )?;
            if live || review || sync_check {
                let alias = account.context("missing account")?;
                let witness = expect_draft.context("missing witness")?;
                let status = if sync_check {
                    plan.comments = mode;
                    motepress_wechat::sync(
                        &plan,
                        &workspace,
                        &alias,
                        &witness,
                        apply_revision.as_deref(),
                    )?
                } else if review {
                    let actual = motepress_wechat::review(
                        &plan,
                        &workspace,
                        &alias,
                        &witness,
                        if apply_comments { mode } else { None },
                    )?;
                    format!(
                        "已回读原草稿，实际留言权限 · {}{}",
                        actual.label(),
                        if mode.is_some_and(|m| m != actual) {
                            "（与目标不同）"
                        } else {
                            ""
                        }
                    )
                } else {
                    plan.comments = mode;
                    motepress_wechat::save(&plan, &workspace, &alias, &witness)?;
                    format!(
                        "已回读草稿，留言 · {}",
                        mode.map(Comments::label).unwrap_or("未指定，未核验")
                    )
                };
                save(&checklist, report(&status).as_bytes(), true)?;
                println!("{status}。未发布，未群发。");
            } else {
                println!("Offline preview only. No uploads or API calls.");
            }
        }
        Action::Themes => {
            for (id, _) in motepress_theme::THEMES {
                println!("{id:18} {}", motepress_theme::find(id)?.name);
            }
        }
        Action::Import {
            file,
            id,
            author,
            replace,
        } => {
            let a = motepress_content::load(&file, id, author)?;
            motepress_content::body_html(&a)?;
            let path = workspace
                .join("articles")
                .join(format!("{}.json", a.meta.id));
            save(&path, &serde_json::to_vec_pretty(&a)?, replace)?;
        }
        Action::Validate { input, theme } => {
            let a = read(&workspace, &input)?;
            let html = profile::local(&a, &theme)?;
            println!(
                "OK · {} · {} assets · {} bytes",
                a.meta.id,
                a.assets.len(),
                html.len()
            );
        }
        Action::Preview {
            input,
            theme,
            output,
        } => {
            let a = read(&workspace, &input)?;
            let html = profile::local(&a, &theme)?;
            let generated = output.is_none();
            let path = output.unwrap_or_else(|| {
                workspace
                    .join("previews")
                    .join(format!("{}-{theme}.html", a.meta.id))
            });
            ensure!(
                path.extension().is_some_and(|s| s == "html"),
                "output must end in .html"
            );
            save(&path, html.as_bytes(), generated)?;
        }
    }
    Ok(())
}
