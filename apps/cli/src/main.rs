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

#[derive(Subcommand)]
enum Action {
    /// Prepare an inline WeChat draft. Only --save contacts WeChat.
    Draft {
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
        /// Optional local JPEG or PNG byline portrait
        #[arg(long)]
        avatar: Option<PathBuf>,
        /// Local Keychain alias, required with --save
        #[arg(long, requires = "save")]
        account: Option<String>,
        /// Exact title of a different, known draft in the target account
        #[arg(long, requires = "save")]
        expect_draft: Option<String>,
        /// Upload media, save a single draft and verify by reading it back
        #[arg(long,requires_all=["account","expect_draft"])]
        save: bool,
    },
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
        Action::Draft {
            input,
            theme,
            author,
            digest,
            source,
            avatar,
            account,
            expect_draft,
            save: live,
            ..
        } => {
            let mut article = read(&workspace, &input)?;
            if let Some(author) = author {
                article.meta.author = author;
            }
            let portrait = avatar
                .map(|path| -> Result<_> {
                    let info = fs::metadata(&path)?;
                    ensure!(
                        info.is_file() && info.len() <= 10 * 1024 * 1024,
                        "invalid portrait or over 10 MiB"
                    );
                    Ok(fs::read(path)?)
                })
                .transpose()?;
            let plan = motepress_wechat::Plan::new(
                &article,
                &theme,
                &digest,
                &source,
                portrait.as_deref(),
            )?;
            let path = workspace
                .join("previews")
                .join(format!("{}-{theme}-wechat.html", article.meta.id));
            save(&path, plan.preview().as_bytes(), true)?;
            println!(
                "{} · {} · cover {} B · body images {:?} B",
                plan.title,
                plan.author,
                plan.cover.data.len(),
                plan.images.iter().map(|p| p.data.len()).collect::<Vec<_>>()
            );
            if live {
                motepress_wechat::save(
                    &plan,
                    &workspace,
                    &account.context("missing account")?,
                    &expect_draft.context("missing witness")?,
                )?;
                println!("WeChat draft verified by readback. No publication requested.");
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
            let html = motepress_render::render(&a, &motepress_theme::find(&theme)?)?;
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
            let html = motepress_render::render(&a, &motepress_theme::find(&theme)?)?;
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
