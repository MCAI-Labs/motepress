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
mod account;
const CLI_NAME: &str = if cfg!(windows) {
    "motepress.exe"
} else {
    "motepress"
};
const PYTHON: &str = if cfg!(windows) {
    "python"
} else {
    "/usr/bin/python3"
};
mod alerts;
mod assets;
mod assist;
mod autosave;
mod calendar;
mod checks;
mod collector;
mod daily;
mod delivery;
mod designer;
mod desk;
mod edition;
mod history;
mod isolation;
mod live;
mod maintenance;
mod metrics;
mod official;
mod operations;
mod organize;
mod panels;
mod preview;
mod remote;
mod restart;
mod revise;
mod session;
mod studio;
mod tasks;
mod verify;
mod workspace;
mod writing;
slint::include_modules!();

#[derive(Parser)]
#[command(version)]
struct Args {
    /// Copy a saved report or rebuild from local statistics (no network).
    #[arg(long,num_args=3,value_names=["END","DAYS","MODE"],requires="drafts",conflicts_with_all=["probe_stats","task_status","collect_daily","verify_ui","snapshot_checks","profile","library","workspace"])]
    export_report: Option<Vec<String>>,
    /// Check yesterday's six official APIs for this directory's bound account.
    #[arg(long,requires="drafts",conflicts_with_all=["collect_daily","verify_ui","snapshot_checks","profile","library","workspace"])]
    probe_stats: bool,
    /// Read launch services and migration readiness without opening any editor.
    #[arg(long, requires_all=["workspace","drafts"],conflicts_with_all=["collect_daily","verify_ui","snapshot_checks","profile","library","probe_stats"])]
    task_status: bool,
    /// One read-only metrics pass without creating a desktop window.
    #[arg(long, requires_all=["workspace","drafts"], conflicts_with_all=["profile","library","verify_ui","snapshot_checks"])]
    collect_daily: bool,
    /// LaunchAgent only: recover missed daily runs and suppress repeats.
    #[arg(long,requires="collect_daily",conflicts_with_all=["stats_account","stats_days"])]
    if_due: bool,
    /// Bind a macOS Keychain account on the first official sync
    #[arg(long, requires = "collect_daily")]
    stats_account: Option<String>,
    /// Number of days ending yesterday (Beijing time)
    #[arg(long, requires = "collect_daily", default_value_t = 3)]
    stats_days: i64,
    /// Edit disposable local copies without account access or online actions.
    #[arg(long,conflicts_with_all=["read_only","verify_ui","snapshot_checks","probe_stats","export_report","task_status","collect_daily"])]
    sandbox: bool,
    /// Browse a disposable snapshot with no editor or write callbacks.
    #[arg(long,conflicts_with_all=["verify_ui","snapshot_checks","probe_stats","export_report","task_status","collect_daily"])]
    read_only: bool,
    /// Local JSON profile with absolute workspace, library and drafts paths
    #[arg(long, conflicts_with_all=["workspace","library","drafts"])]
    profile: Option<PathBuf>,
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
    /// Restore a synthetic session (-) or a prior probe checkpoint and switch ten times.
    #[arg(long,requires_all=["verify_ui","workspace"],conflicts_with="profile")]
    verify_restart: Option<PathBuf>,
    /// Capture the verification dashboard in a new local directory, without running checks.
    #[arg(long, conflicts_with = "verify_ui")]
    snapshot_checks: Option<PathBuf>,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    #[serde(rename = "sync_published")]
    _legacy_sync: Option<bool>,
    #[serde(rename = "background_daily")]
    _legacy_background: Option<bool>,
    wechat: Option<remote::Config>,
    #[serde(default)]
    avatar: Option<PathBuf>,
    workspace: PathBuf,
    library: PathBuf,
    drafts: PathBuf,
}
impl Profile {
    fn read(path: &Path) -> Result<Self> {
        let config: Self = serde_json::from_slice(&fs::read(path)?)?;
        ensure!(
            config.workspace.is_absolute()
                && config.library.is_absolute()
                && config.drafts.is_absolute(),
            "profile paths must be absolute"
        );
        Ok(config)
    }
}

struct Document {
    baseline: desk::Draft,
    last_snapshot: Option<std::time::Instant>,
    draft: desk::Draft,
    stamp: Option<Vec<u8>>,
    conflict: bool,
    pictures: preview::Pictures,
    cover: Image,
}
struct State {
    feed: metrics::Feed,
    remote: Option<remote::Config>,
    avatar: Option<Vec<u8>>,
    workspace: PathBuf,
    library: PathBuf,
    drafts: PathBuf,
    docs: BTreeMap<String, Document>,
}
fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}
impl State {
    fn apply(&mut self, ui: &Desktop, data: catalog::Catalog) -> Result<()> {
        let initial = ui.get_now().is_empty();
        {
            ui.set_report_error(
                self.feed
                    .read_background(ui, &self.drafts, &data.now[..10])
                    .is_err(),
            );
        }
        let search: BTreeMap<String, _> = ui
            .get_stories()
            .iter()
            .filter(|s| s.local)
            .map(|s| (s.id.to_string(), s.fulltext))
            .collect();
        let mut stories = vec![];
        let old = ui.get_stories().row_data(ui.get_current() as usize);
        for mut row in data.rows {
            let base = tasks::base(&self.workspace, &self.drafts, &row.id)?;
            if catalog::overlay(&base, &self.drafts, &mut row).is_err() {
                row.review = true;
                row.check = "复验记录异常".into();
            }
            let can_recheck = row.attempts > 0 && row.next.is_empty() && !row.checked.is_empty();
            if row.local && !self.docs.contains_key(&row.id) {
                let doc = Document::open(&self.library, &self.drafts, &row.id, &row.source, true)?;
                self.docs.insert(row.id.clone(), doc);
            }
            let doc = self.docs.get(&row.id);
            let section = doc
                .map(|d| d.draft.section.clone())
                .unwrap_or_else(|| desk::section(&row.id).into());
            let key = if row.state == "已核对公开页" {
                catalog::published_key(&base, &self.drafts, &row).unwrap_or_default()
            } else {
                String::new()
            };
            let title = if row.at.is_empty() {
                doc.map(|d| d.draft.title.clone()).unwrap_or(row.title)
            } else {
                row.title
            };
            let origin = if base != self.workspace {
                "独立交接"
            } else if row.at.is_empty() {
                "未交接"
            } else {
                "共享任务"
            };
            let counters = self.feed.label(&title, &row.at);
            let scheduled_local = row.state == "已排期";
            let details = if row.at.is_empty() {
                String::new()
            } else if row.checked.is_empty() {
                format!("{origin} · 已尝试 {} 次", row.attempts)
            } else {
                format!(
                    "{origin} · 最近核验 {} · 已尝试 {} 次",
                    row.checked, row.attempts
                )
            };
            let evidence = if row.checked.is_empty() && row.delivery == "暂无送达数据" {
                Default::default()
            } else {
                row.delivery.into()
            };
            stories.push(Story {
                favorite: false,
                shelf: Default::default(),
                fulltext: Default::default(),
                group: Default::default(),
                labels: Default::default(),
                counters: counters.into(),
                checked: row.checked.into(),
                link_key: key.into(),
                can_recheck,
                cover: self
                    .docs
                    .get(&row.id)
                    .map(|d| d.cover.clone())
                    .unwrap_or_default(),
                id: row.id.into(),
                title: title.as_str().into(),
                section: section.into(),
                channels: if row.channels.starts_with("本地版本") {
                    format!("微信 · GitHub · Zola   /   {}", row.channels).into()
                } else if !row.at.is_empty() {
                    format!("微信排期   /   {}", row.channels).into()
                } else {
                    row.channels.into()
                },
                draft_title: doc.map(|d| d.draft.title.as_str()).unwrap_or(&title).into(),
                next: row.next.into(),
                at: row.at.into(),
                state: row.state.into(),
                check: row.check.into(),
                local: row.local || doc.is_some(),
                review: row.review,
                details: details.into(),
                scheduled_local,
                evidence,
            });
        }
        for (id, d) in &self.docs {
            if !stories.iter().any(|s| s.id == id.as_str()) && d.stamp.is_some() {
                stories.push(Story {
                    id: id.as_str().into(),
                    title: d.draft.title.as_str().into(),
                    draft_title: d.draft.title.as_str().into(),
                    section: d.draft.section.as_str().into(),
                    cover: d.cover.clone(),
                    state: "未排期".into(),
                    check: "未配置".into(),
                    local: true,
                    ..Default::default()
                });
            }
        }
        for row in &mut stories {
            if let Some(d) = self.docs.get(row.id.as_str()) {
                row.fulltext = search
                    .get(row.id.as_str())
                    .cloned()
                    .unwrap_or_else(|| d.draft.markdown.to_lowercase().into());
            }
            if let Ok(Some(generation)) = operations::generation(&self.drafts, &row.id) {
                row.channels = format!("微信 · GitHub · Zola   /   本地版本 {generation}").into();
            }
        }
        organize::decorate(&self.drafts, &mut stories)?;
        let today = &data.now[..10];
        ui.set_published(model(
            stories
                .iter()
                .enumerate()
                .rev()
                .filter(|(_, s)| s.state == "已核对公开页")
                .map(|(i, _)| i as i32)
                .collect(),
        ));
        ui.set_upcoming(model(
            stories
                .iter()
                .enumerate()
                .filter(|(_, s)| s.state == "已排期")
                .take(5)
                .map(|(i, _)| i as i32)
                .collect(),
        ));
        ui.set_today(model(
            stories
                .iter()
                .enumerate()
                .filter(|(_, s)| s.next.starts_with(today))
                .map(|(i, _)| i as i32)
                .collect(),
        ));
        ui.set_scheduled(stories.iter().filter(|s| s.state == "已排期").count() as i32);
        ui.set_warnings(
            stories
                .iter()
                .filter(|s| s.review || s.state == "待核实")
                .count() as i32,
        );
        let idx = stories
            .iter()
            .position(|s| old.as_ref().is_some_and(|o| o.id == s.id))
            .or_else(|| stories.iter().position(|s| s.local))
            .unwrap_or_default();
        if matches!(ui.get_page(), 1 | 9..=11)
            && let Some(active) = old.as_ref().filter(|s| s.local)
        {
            ensure!(
                stories
                    .get(idx)
                    .is_some_and(|s| s.local && s.id == active.id),
                "editor source unavailable"
            );
        }
        let now = time::OffsetDateTime::now_utc().to_offset(time::macros::offset!(+8));
        let greeting = match now.hour() {
            0..=5 => "夜深了",
            6..=11 => "早上好",
            12..=17 => "下午好",
            _ => "晚上好",
        };
        let name = stories
            .get(idx)
            .and_then(|r| self.docs.get(r.id.as_str()))
            .map(|d| d.draft.author.trim())
            .unwrap_or_default();
        ui.set_greeting(if name.is_empty() {
            greeting.into()
        } else {
            format!("{greeting}，{name}").into()
        });
        ui.set_pending(
            stories
                .iter()
                .filter(|s| catalog::is_pending_check(&s.check))
                .count() as i32,
        );
        ui.set_local_count(
            stories
                .iter()
                .filter(|s| s.channels.contains("本地版本"))
                .count() as i32,
        );
        ui.set_now(format!("{}:{:02}", data.now, now.second()).into());
        let mut task_order: Vec<_> = (0..stories.len()).collect();
        task_order.sort_by_key(|&i| {
            let story = &stories[i];
            if catalog::is_pending_check(&story.check) {
                0
            } else if story.review {
                1
            } else if !story.at.is_empty() {
                2
            } else {
                3
            }
        });
        ui.set_task_order(model(task_order.into_iter().map(|i| i as i32).collect()));
        ui.set_calendar_order(model((0..stories.len() as i32).collect()));
        ui.set_stories(model(stories));
        desk::filter(ui);
        let date = calendar::parse(&ui.get_selected())
            .or_else(|| calendar::parse(&data.now[..10]))
            .context("invalid clock")?;
        calendar::select(ui, date, 0);
        if initial
            || old.as_ref().map(|s| (&s.id, s.local))
                != ui
                    .get_stories()
                    .row_data(idx)
                    .as_ref()
                    .map(|s| (&s.id, s.local))
        {
            self.show(ui, idx);
        } else if ui.get_current() != idx as i32 {
            ui.set_current(idx as i32);
        }
        if initial {
            ui.set_stale(data.invalid > 0);
            ui.set_status(
                "排期与验收仅读取本地记录    ·    编辑自动保存至独立副本    ·    不同步至微信"
                    .into(),
            );
        }
        Ok(())
    }
    fn show(&self, ui: &Desktop, i: usize) {
        if ui.get_page() == 1
            && let Some(story) = ui.get_stories().row_data(i)
            && story.local
        {
            ui.invoke_activate_tab(story.id);
        }
        ui.set_current(i as i32);
        if let Some(doc) = ui
            .get_stories()
            .row_data(i)
            .and_then(|s| self.docs.get(s.id.as_str()))
        {
            let d = &doc.draft;
            ui.set_insert_images(model(
                std::iter::once("在光标处插入图片".into())
                    .chain(doc.pictures.keys().map(|k| k.as_str().into()))
                    .collect(),
            ));
            ui.set_headline(d.title.as_str().into());
            ui.set_author(d.author.as_str().into());
            ui.set_brand(d.brand.as_str().into());
            ui.set_digest(d.digest.as_str().into());
            ui.set_section(d.section.as_str().into());
            ui.set_source_url(d.url.as_str().into());
            ui.set_theme(d.theme);
            d.preset.show(ui);
            ui.set_markdown(d.markdown.as_str().into());
            ui.set_stats(desk::stats(&d.markdown).into());
            ui.set_blocks(model(preview::render(&d.markdown, &doc.pictures)));
            ui.set_status(
                if doc.conflict {
                    "副本冲突，未覆盖磁盘文件"
                } else {
                    "本地副本   ·   编辑不修改原文、排期或线上草稿"
                }
                .into(),
            );
        } else {
            ui.set_markdown("".into());
            ui.set_blocks(ModelRc::default());
        }
    }
}
fn connect(ui: &Desktop, state: State) -> slint::Timer {
    official::connect(ui, state.drafts.clone());
    daily::connect(ui, state.drafts.clone());
    let state = Rc::new(RefCell::new(state));
    if !ui.get_isolated() {
        account::connect(ui, state.clone());
        let data = state.clone();
        let weak = ui.as_weak();
        ui.on_open_copy(move |reader| {
            let ui = weak.unwrap();
            if ui.invoke_flush() && !ui.get_save_failed() {
                ui.set_status(match isolation::launch(&data.borrow(), reader) {
                    Ok(()) => "正在打开独立窗口".into(),
                    Err(e) => format!("打开失败 · {e}").into(),
                });
            }
        });
    }
    maintenance::connect(ui, state.clone());
    organize::connect(ui, state.clone());
    writing::connect(ui);
    revise::connect(ui);

    assist::connect(ui);
    designer::connect(ui);
    delivery::connect(ui, state.clone());
    panels::connect(ui, state.clone());
    operations::connect(ui, state.clone());
    if !ui.get_isolated() {
        checks::connect(ui, state.clone());
    }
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
        if !ui.invoke_flush() {
            return;
        }
        ui.set_page(1);
        data.borrow().show(&ui, i as usize);
    });
    autosave::connect(ui, state.clone());
    let weak = ui.as_weak();
    ui.on_filter_rows(move || desk::filter(&weak.unwrap()));
    let weak = ui.as_weak();
    let data = state.clone();
    ui.on_create(move |id, copy| {
        let ui = weak.unwrap();
        if !ui.invoke_flush() {
            return;
        }
        if data.borrow_mut().create(&ui, id.as_str(), copy).is_err() {
            ui.set_status("创建失败，请检查编号是否有效、重复或目录不可写".into());
        } else {
            ui.set_new_id("".into());
        }
    });
    let weak = ui.as_weak();
    let data = state.clone();
    ui.on_export_html(move |mode| {
        let ui = weak.unwrap();
        ui.set_status(
            match data.borrow().export(&ui, mode) {
                Ok(p) => format!(
                    "已导出至 exports / {}",
                    p.file_name().unwrap().to_string_lossy()
                ),
                Err(err) => format!("预览失败 · {err}"),
            }
            .into(),
        );
    });
    let weak = ui.as_weak();
    ui.on_insert(move |snippet| {
        let Some(current) = weak.upgrade() else {
            return;
        };
        let id = current
            .get_stories()
            .row_data(current.get_current() as usize)
            .map(|s| s.id);
        let original = current.get_markdown();
        let weak = weak.clone();
        slint::Timer::single_shot(std::time::Duration::ZERO, move || {
            if let Some(ui) = weak.upgrade()
                && ui.get_page() == 1
                && ui.get_markdown() == original
                && ui
                    .get_stories()
                    .row_data(ui.get_current() as usize)
                    .map(|s| s.id)
                    == id
            {
                let snippet = if snippet.is_empty() {
                    slint::platform::Key::Backspace.into()
                } else {
                    snippet
                };
                ui.set_synthetic(true);
                ui.window()
                    .dispatch_event(slint::platform::WindowEvent::KeyPressed {
                        text: snippet.clone(),
                    });
                ui.window()
                    .dispatch_event(slint::platform::WindowEvent::KeyReleased { text: snippet });
                ui.set_synthetic(false);
            }
        });
    });
    let data = state.clone();
    let weak = ui.as_weak();
    ui.on_recheck(move |id| {
        let ui = weak.unwrap();
        if ui.get_isolated()
            || ui.get_review_busy()
            || !ui.get_stories().iter().any(|s| s.id == id && s.can_recheck)
        {
            return;
        }
        let data = data.borrow();
        let Ok(workspace) = tasks::base(&data.workspace, &data.drafts, &id) else {
            ui.set_status("交接包冲突".into());
            return;
        };
        let Ok(output) = catalog::file(&data.drafts, "rechecks") else {
            ui.set_status("复验目录异常".into());
            return;
        };
        checks::begin(&ui, &id, "只读复验", "正在读取微信与公开页…", "");
        let weak = ui.as_weak();
        let id = id.to_string();
        std::thread::spawn(move || {
            let run = || -> Result<bool> {
                fs::create_dir_all(&output)?;
                let result =
                    std::process::Command::new(std::env::current_exe()?.with_file_name(CLI_NAME))
                        .arg("--workspace")
                        .arg(workspace)
                        .args(["verify", "recheck", &id, "--output"])
                        .arg(output)
                        .output()?;
                ensure!(result.status.success(), "recheck not available");
                Ok(result.stderr.is_empty())
            };
            let message = match run() {
                Ok(true) => "复验通过",
                Ok(false) => "需复核，请检查 Chrome 登录及公开页",
                Err(_) => "无法复验，请核对任务是否已结束并启用首页核验",
            };
            let _ = weak.upgrade_in_event_loop(move |ui| {
                checks::end(&ui, &id, "只读复验", message, "");
                ui.invoke_refresh();
            });
        });
    });
    live::watch(ui, state)
}
fn check_output(path: &Path, workspace: &Path, library: &Path) -> Result<()> {
    ensure!(!path.is_symlink(), "linked output");
    let mut tail = PathBuf::new();
    let mut parent = std::path::absolute(path)?;
    while !parent.try_exists()? {
        let name = parent.file_name().context("invalid output")?;
        tail = Path::new(name).join(tail);
        parent.pop();
    }
    let target = parent.canonicalize()?.join(tail);
    for base in [workspace, library] {
        ensure!(
            target != base
                && !["articles", "schedules", "verification"]
                    .iter()
                    .any(|d| target.starts_with(base.join(d))),
            "choose a separate output directory"
        );
    }
    Ok(())
}

#[test]
fn protected_outputs() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().canonicalize()?;
    for name in ["articles/a", "schedules/test", "verification/folder/logs"] {
        assert!(check_output(&root.join(name), &root, &root).is_err());
    }
    check_output(&root.join("copies"), &root, &root)
}

fn main() -> Result<()> {
    let args = Args::parse();
    if let Some(request) = args.export_report {
        let base = args.drafts.context("missing drafts")?.canonicalize()?;
        println!("{}", official::export_report(&base, &request)?.display());
        return Ok(());
    }
    if args.task_status {
        let root = args
            .workspace
            .context("missing workspace")?
            .canonicalize()?;
        let drafts = args.drafts.context("missing copies")?.canonicalize()?;
        println!("{}", maintenance::status(&root, &drafts)?);
        return Ok(());
    }
    if args.probe_stats {
        let drafts = args.drafts.context("missing output")?.canonicalize()?;
        let alias = official::binding(&drafts)?.context("尚未绑定统计账号")?;
        println!("{}", account::probe(&alias)?);
        return Ok(());
    }
    if args.collect_daily {
        let root = args
            .workspace
            .context("missing workspace")?
            .canonicalize()?;
        let drafts = args.drafts.context("missing output")?;
        check_output(&drafts, &root, &root)?;
        if args.if_due {
            return collector::scheduled(&drafts);
        }
        return official::sync(&drafts, args.stats_account.as_deref(), args.stats_days);
    }
    let exe = std::env::current_exe()?;
    let bundle = exe.ends_with("Contents/MacOS/motepress-desktop");
    let base = if bundle {
        exe.ancestors()
            .nth(4)
            .context("invalid bundle")?
            .to_path_buf()
    } else {
        PathBuf::from(".")
    };
    let profile = args.profile.or_else(|| {
        (bundle && args.workspace.is_none() && args.library.is_none() && args.drafts.is_none())
            .then(|| base.join("desktop.json"))
            .filter(|p| p.exists())
    });
    let scratch = args.sandbox || args.read_only;
    let isolated = scratch || args.verify_ui.is_some() || args.snapshot_checks.is_some();
    let feed = metrics::Feed::default();
    let mut remote = None;
    let mut avatar = None;
    let (workspace, library, default_drafts) = if let Some(path) = &profile {
        let p = Profile::read(path)?;
        if !isolated {
            remote = p.wechat;
        }
        if let Some(pic) = p.avatar {
            ensure!(
                pic.is_absolute() && pic.metadata()?.len() < 10_000_000,
                "invalid portrait"
            );
            let bytes = fs::read(pic)?;
            ensure!(
                image::guess_format(&bytes)? == image::ImageFormat::Jpeg,
                "use a JPEG portrait"
            );
            avatar = Some(bytes);
        }
        (
            p.workspace.canonicalize()?,
            p.library.canonicalize()?,
            p.drafts,
        )
    } else {
        let workspace = args
            .workspace
            .unwrap_or_else(|| base.join(if bundle { "library" } else { ".motepress" }))
            .canonicalize()?;
        let library = args
            .library
            .unwrap_or_else(|| workspace.clone())
            .canonicalize()?;
        let drafts = args
            .drafts
            .clone()
            .unwrap_or_else(|| library.join("desktop-drafts"));
        (workspace, library, drafts)
    };
    let temp = scratch
        .then(|| isolation::snapshot(&default_drafts))
        .transpose()?;
    let drafts = if let Some(temp) = &temp {
        temp.path().to_owned()
    } else if let Some(output) = &args.verify_ui {
        ensure!(args.drafts.is_none(), "verification uses fresh copies");
        check_output(output, &workspace, &library)?;
        fs::create_dir(output)?;
        output.join("drafts")
    } else {
        default_drafts
    };
    check_output(&drafts, &workspace, &library)?;
    fs::create_dir_all(&drafts)?;
    let drafts = drafts.canonicalize()?;
    let _lock = desk::lock(&drafts)?;
    let recovered = autosave::recover(&drafts)?;
    let mut docs = BTreeMap::new();
    for item in fs::read_dir(&drafts)? {
        let name = item?.file_name();
        if let Some(id) = name.to_str().and_then(|v| v.strip_suffix(".json")) {
            let doc = Document::open(&library, &drafts, id, "", false)?;
            docs.insert(id.to_string(), doc);
        }
    }
    if !isolated {
        remote = account::load(&drafts, remote)?;
    }
    let mut state = State {
        feed,
        remote,
        avatar,
        workspace,
        library,
        drafts,
        docs,
    };
    let ui = Desktop::new()?;
    ui.set_isolated(isolated);
    ui.set_disposable(scratch);
    ui.set_build_version(env!("CARGO_PKG_VERSION").into());
    operations::preferences(&state.drafts, &ui)?;
    workspace::configure(&ui, &state, profile.as_deref(), isolated)?;
    state.apply(
        &ui,
        tasks::load(&state.workspace, &state.library, &state.drafts)?,
    )?;
    if args.read_only {
        return isolation::reader(&ui, state);
    }
    let probe = args
        .verify_restart
        .as_deref()
        .map(|prior| restart::prepare(&state, prior))
        .transpose()?;
    if let Some(output) = &args.verify_ui
        && probe.is_none()
    {
        verify::editions(&state, output)?;
        operations::exercise(&state, &ui)?;
    }
    if let Some(dest) = args.snapshot_checks {
        check_output(&dest, &state.workspace, &state.library)?;
        fs::create_dir(&dest)?;
        if catalog::file(&state.drafts, "analytics/official/stats.sqlite3")?.is_file() {
            let drafts = state.drafts.clone();
            let weak = ui.as_weak();
            ui.on_official(move |days| {
                if days > 0
                    && let Some(ui) = weak.upgrade()
                {
                    ui.set_official_days(days);
                    official::view(&ui, &drafts);
                }
            });
            official::view(&ui, &state.drafts);
            ui.set_bound_alias(official::binding(&state.drafts)?.unwrap_or_default().into());
            ui.set_account_note(official::inspect(&state.drafts, false)?.into());
        }
        ui.set_task_status(
            maintenance::status(&state.workspace, &state.drafts)
                .unwrap_or_else(|e| e.to_string())
                .into(),
        );
        return verify::snapshot(&ui, dest);
    }
    if recovered > 0 {
        ui.set_status(format!("{recovered} 份中断编辑已保留，请在版本历史中比较恢复").into());
    }
    let _alerts = alerts::watch(&ui, !isolated);
    let copies = state.drafts.clone();
    let _refresh = connect(&ui, state);
    if !isolated {
        ui.invoke_maintain(13);
    }
    studio::connect(&ui, &copies)?;
    if let Some(seed) = probe {
        restart::run(&ui, seed)
    } else if let Some(output) = args.verify_ui {
        verify::exercise(&ui, output)
    } else {
        ui.run()?;
        ui.invoke_checkpoint();
        Ok(())
    }
}
