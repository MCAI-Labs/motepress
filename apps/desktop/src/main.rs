use anyhow::{Context, Result, ensure};
use clap::Parser;
use motepress_catalog as catalog;
use slint::{ComponentHandle, Image, Model, ModelRc, VecModel};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    rc::Rc,
};
mod calendar;
mod preview;
mod verify;
slint::include_modules!();

#[derive(Parser)]
#[command(version)]
struct Args {
    /// Read-only schedule and verification root
    #[arg(long)]
    workspace: Option<PathBuf>,
    /// Read-only root containing articles/
    #[arg(long)]
    library: Option<PathBuf>,
    /// Dedicated directory for local Markdown copies
    #[arg(long)]
    drafts: Option<PathBuf>,
    /// Run an isolated window exercise and write snapshots into a new directory
    #[arg(long)]
    verify_ui: Option<PathBuf>,
}
struct Document {
    markdown: String,
    pictures: preview::Pictures,
    cover: Image,
}
struct State {
    workspace: PathBuf,
    library: PathBuf,
    drafts: PathBuf,
    docs: BTreeMap<String, Document>,
}
fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}
fn save(root: &Path, id: &str, text: &str) -> Result<()> {
    let target = catalog::file(root, &format!("{id}.md"))?;
    let mut tmp = tempfile::NamedTempFile::new_in(root)?;
    tmp.write_all(text.as_bytes())?;
    tmp.persist(target)?;
    Ok(())
}
impl State {
    fn load(&mut self, ui: &Desktop) -> Result<()> {
        let data = catalog::load(&self.workspace, &self.library)?;
        let mut stories = vec![];
        let old = ui.get_stories().row_data(ui.get_current() as usize);
        for row in data.rows {
            if row.local && !self.docs.contains_key(&row.id) {
                let a = catalog::article(&self.library, &row.id)?;
                let pictures = a
                    .assets
                    .iter()
                    .map(|(key, value)| Ok((key.clone(), preview::decode(value)?)))
                    .collect::<Result<preview::Pictures>>()?;
                let cover = a
                    .meta
                    .cover
                    .as_ref()
                    .and_then(|k| pictures.get(k))
                    .cloned()
                    .unwrap_or_default();
                let path = catalog::file(&self.drafts, &format!("{}.md", row.id))?;
                let markdown = if path.try_exists()? {
                    fs::read_to_string(path)?
                } else {
                    a.markdown
                };
                self.docs.insert(
                    row.id.clone(),
                    Document {
                        markdown,
                        pictures,
                        cover,
                    },
                );
            }
            let details = format!(
                "{}   ·   {} 次   ·   {}",
                if row.next.is_empty() {
                    row.checked
                } else {
                    row.next
                },
                row.attempts,
                row.delivery
            );
            stories.push(Story {
                cover: self
                    .docs
                    .get(&row.id)
                    .map(|d| d.cover.clone())
                    .unwrap_or_default(),
                id: row.id.into(),
                title: row.title.into(),
                at: row.at.into(),
                state: row.state.into(),
                check: row.check.into(),
                local: row.local,
                review: row.review,
                details: details.into(),
            });
        }
        let idx = stories
            .iter()
            .position(|s| old.as_ref().is_some_and(|o| o.id == s.id))
            .or_else(|| stories.iter().position(|s| s.local))
            .unwrap_or_default();
        ui.set_now(data.now.clone().into());
        ui.set_stories(model(stories));
        let date = calendar::parse(&ui.get_selected())
            .or_else(|| calendar::parse(&data.now[..10]))
            .context("invalid clock")?;
        calendar::select(ui, date, 0);
        self.show(ui, idx);
        ui.set_status(if data.invalid > 0 {
            format!("有 {} 条异常记录未显示，请核对工作区", data.invalid).into()
        } else {
            "排期与验收仅读取本地记录    ·    编辑自动保存至独立副本    ·    不同步至微信".into()
        });
        Ok(())
    }
    fn show(&self, ui: &Desktop, i: usize) {
        ui.set_current(i as i32);
        if let Some(doc) = ui
            .get_stories()
            .row_data(i)
            .and_then(|s| self.docs.get(s.id.as_str()))
        {
            ui.set_markdown(doc.markdown.as_str().into());
            ui.set_blocks(model(preview::render(&doc.markdown, &doc.pictures)));
        } else {
            ui.set_markdown("".into());
            ui.set_blocks(ModelRc::default());
        }
    }
    fn edit(&mut self, ui: &Desktop, text: String) -> Result<()> {
        let story = ui
            .get_stories()
            .row_data(ui.get_current() as usize)
            .context("no selection")?;
        let doc = self
            .docs
            .get_mut(story.id.as_str())
            .context("missing document")?;
        doc.markdown = text;
        ui.set_blocks(model(preview::render(&doc.markdown, &doc.pictures)));
        save(&self.drafts, &story.id, &doc.markdown)
    }
}
fn connect(ui: &Desktop, state: State) {
    let state = Rc::new(RefCell::new(state));
    let weak = ui.as_weak();
    ui.on_pick(move |iso| {
        if let Some(d) = calendar::parse(&iso) {
            calendar::select(&weak.unwrap(), d, 0)
        }
    });
    let weak = ui.as_weak();
    ui.on_shift(move |delta| {
        let ui = weak.unwrap();
        if let Some(d) = calendar::parse(&ui.get_selected()) {
            calendar::select(&ui, d, delta)
        }
    });
    let weak = ui.as_weak();
    let data = state.clone();
    ui.on_choose(move |i| {
        let ui = weak.unwrap();
        ui.set_page(1);
        data.borrow().show(&ui, i as usize);
    });
    let weak = ui.as_weak();
    let data = state.clone();
    ui.on_edit(move |value| {
        let ui = weak.unwrap();
        ui.set_status(
            if data.borrow_mut().edit(&ui, value.to_string()).is_ok() {
                "已保存本地副本    ·    原稿未修改"
            } else {
                "保存失败，请复制正文后再退出"
            }
            .into(),
        );
    });
    let weak = ui.as_weak();
    ui.on_refresh(move || {
        let ui = weak.unwrap();
        if state.borrow_mut().load(&ui).is_err() {
            ui.set_status("刷新失败，保留上次记录".into());
        }
    });
}
fn main() -> Result<()> {
    let args = Args::parse();
    let exe = std::env::current_exe()?;
    let base = if exe.ends_with("Contents/MacOS/motepress-desktop") {
        exe.ancestors()
            .nth(4)
            .context("invalid bundle")?
            .join("library")
    } else {
        PathBuf::from(".motepress")
    };
    let workspace = args.workspace.unwrap_or(base).canonicalize()?;
    let library = args
        .library
        .unwrap_or_else(|| workspace.clone())
        .canonicalize()?;
    let drafts = if let Some(output) = &args.verify_ui {
        ensure!(args.drafts.is_none(), "verification uses fresh copies");
        fs::create_dir(output)?;
        output.join("drafts")
    } else {
        args.drafts
            .unwrap_or_else(|| library.join("desktop-drafts"))
    };
    ensure!(!drafts.is_symlink(), "linked drafts");
    fs::create_dir_all(&drafts)?;
    let drafts = drafts.canonicalize()?;
    for base in [&workspace, &library] {
        ensure!(
            drafts != *base
                && !["articles", "schedules", "verification"]
                    .iter()
                    .any(|dir| drafts.starts_with(base.join(dir))),
            "choose a separate draft directory"
        );
    }
    let mut state = State {
        workspace,
        library,
        drafts,
        docs: BTreeMap::new(),
    };
    let ui = Desktop::new()?;
    state.load(&ui)?;
    connect(&ui, state);
    if let Some(output) = args.verify_ui {
        verify::exercise(&ui, output)
    } else {
        ui.run().map_err(Into::into)
    }
}

#[test]
fn copy_round_trip() -> Result<()> {
    let root = tempfile::tempdir()?;
    save(root.path(), "DEMO", "旧稿")?;
    save(root.path(), "DEMO", "新稿")?;
    assert_eq!(fs::read_to_string(root.path().join("DEMO.md"))?, "新稿");
    assert!(save(root.path(), "../escape", "bad").is_err());
    Ok(())
}
