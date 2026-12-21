use super::*;
use std::time::Duration;
pub fn editions(state: &State, out: &Path) -> Result<()> {
    let bytes = include_bytes!("../../../examples/diamond.png");
    let key = assets::store(&state.drafts, bytes, true)?;
    ensure!(
        assets::store(&state.drafts, bytes, true)? == key,
        "duplicate file"
    );
    ensure!(state.remote.is_none(), "online verification prohibited");
    let catalog = catalog::load(&state.workspace, &state.library)?;
    for (id, doc) in &state.docs {
        let mut d = doc.draft.clone();
        if catalog.rows.iter().any(|r| r.id == *id && !r.at.is_empty()) {
            ensure!(
                remote::allowed(state, id, &d).is_err(),
                "scheduled write allowed"
            );
        }
        for (i, (key, _)) in motepress_theme::THEMES.iter().enumerate() {
            d.theme = i as i32;
            let html = edition::generate(
                (&state.library, &state.drafts),
                id,
                &d,
                state.avatar.as_deref(),
                [360, 390, 430][i % 3],
                i % 2 == 1,
                false,
            )?;
            fs::write(out.join(format!("{id}-{key}.html")), html)?;
        }
        if doc.cover.size().width > 0 && !d.author.is_empty() {
            let html = edition::generate(
                (&state.library, &state.drafts),
                id,
                &d,
                state.avatar.as_deref(),
                390,
                false,
                true,
            )?;
            fs::write(out.join(format!("{id}-wechat.html")), html)?;
        }
    }
    Ok(())
}
fn capture(ui: &Desktop, root: &Path, tag: &str) -> Result<()> {
    let pixels = ui.window().take_snapshot()?;
    image::save_buffer(
        root.join(format!("{tag}.png")),
        pixels.as_bytes(),
        pixels.width(),
        pixels.height(),
        image::ColorType::Rgba8,
    )?;
    Ok(())
}
fn type_key(ui: &Desktop, key: impl Into<slint::SharedString>) {
    use slint::platform::WindowEvent;
    let text = key.into();
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text });
}

fn shortcut(ui: &Desktop, key: &str) {
    use slint::platform::{Key, WindowEvent};
    for text in [Key::Control.into(), slint::SharedString::from(key)] {
        ui.window().dispatch_event(WindowEvent::KeyPressed { text });
    }
    for text in [slint::SharedString::from(key), Key::Control.into()] {
        ui.window()
            .dispatch_event(WindowEvent::KeyReleased { text });
    }
}

fn step(ui: &Desktop, out: &Path, n: usize) -> Result<bool> {
    let stories = ui.get_stories();
    if ui.get_headline() == "测试新稿"
        && stories
            .row_data(ui.get_current() as usize)
            .is_some_and(|r| r.id == "AI-002-TEST")
    {
        ensure!(n < 120, "delayed write or warning timeout");
        if !ui.get_alerts() {
            if n == 6 + 9 * (stories.row_count() - 2) {
                ensure!(
                    Document::open(out, &out.join("drafts"), "AI-002-TEST", "", false)?
                        .draft
                        .markdown
                        .is_empty(),
                    "autosave fired before delay"
                );
            }
            if Document::open(out, &out.join("drafts"), "AI-002-TEST", "", false)?
                .draft
                .markdown
                .is_empty()
            {
                return Ok(false);
            }
            ui.set_alerts(true);
        }
        if !ui.get_warning().contains("日报读取异常") {
            return Ok(false);
        }
        ensure!(ui.get_report_error(), "missing read failure");
        fs::remove_file(out.join("drafts/analytics/history.json"))?;
        ui.invoke_refresh();
        let reopened = Document::open(out, &out.join("drafts"), "AI-002-TEST", "", false)?;
        ensure!(
            reopened.draft.theme == 3
                && reopened.draft.digest == "演示"
                && reopened.draft.url == "https://example.org/"
                && reopened.draft.title == "测试新稿"
                && reopened.draft.markdown == "## 本地新稿",
            "reopen failed"
        );
        ui.set_save_delay(0);
        ui.set_markdown("立即保存".into());
        ui.invoke_edit();
        ensure!(
            Document::open(out, &out.join("drafts"), "AI-002-TEST", "", false)?
                .draft
                .markdown
                == "立即保存",
            "immediate save"
        );
        println!("delayed and immediate saves, warning and preference checks OK");
        return Ok(true);
    }
    match n {
        0 => {
            capture(ui, out, "overview")?;
            ui.set_dark(true);
        }
        1 => {
            capture(ui, out, "overview-dark")?;
            ui.set_page(0);
            capture(ui, out, "calendar")?;
            ui.invoke_shift(1);
            ui.invoke_shift(-1);
            ui.set_page(2);
            ui.set_dark(true);
        }
        2 => {
            capture(ui, out, "checks")?;
            ui.set_page(5);
            ui.set_query(stories.row_data(0).unwrap().id);
            ui.invoke_filter_rows();
            ensure!(ui.get_matches().row_count() > 0, "search failed");
            ui.set_query("".into());
            ui.set_category(stories.row_data(0).unwrap().section);
            ui.set_order("编号".into());
            ui.invoke_filter_rows();
            ensure!(
                ui.get_matches()
                    .iter()
                    .all(|i| stories.row_data(i as usize).unwrap().section == ui.get_category()),
                "category mismatch"
            );
            ui.set_category("全部栏目".into());
            ui.set_order("排期优先".into());
            ui.invoke_filter_rows();
        }
        _ => {
            if n == 3 {
                capture(ui, out, "library")?;
                ui.set_page(8);
                return Ok(false);
            }
            if n == 4 {
                capture(ui, out, "templates")?;
                ui.set_size_choice(3);
                ui.invoke_customize(2);
                ensure!(
                    ui.get_preset_json().contains("\"size\":18"),
                    "style export failed"
                );
                ui.set_size_choice(2);
                ui.invoke_customize(1);
                ensure!(ui.get_size_choice() == 3, "style import failed");
                ui.invoke_customize(0);
                ensure!(ui.get_size_choice() == 2, "style reset failed");
                ui.set_page(7);
                return Ok(false);
            }
            if n == 5 {
                ui.set_phone_width(430);
                ui.set_slow(true);
                ui.set_save_delay(3);
                ui.set_alerts(false);
                ui.invoke_operate(7);
                ensure!(
                    ui.get_report().contains("检查通过"),
                    "workspace check failed: {}",
                    ui.get_report()
                );
                ui.set_phone_width(360);
                ui.set_slow(false);
                ui.set_save_delay(0);
                ui.set_alerts(true);
                operations::preferences(&out.join("drafts"), ui)?;
                ensure!(
                    ui.get_save_delay() == 3 && !ui.get_alerts(),
                    "missing preferences"
                );
                ensure!(ui.get_phone_width() == 430 && ui.get_slow(), "preferences");
                capture(ui, out, "workspace")?;
                ui.set_slow(false);
                ui.set_phone_width(390);
                ui.set_save_delay(1);
                ui.set_alerts(true);
                ui.invoke_operate(7);
            }
            let i = (n - 5) / 16;
            let Some(s) = stories.row_data(i) else {
                ensure!(n < 120, "automatic refresh timed out");
                if ui.get_revision() == 0 {
                    return Ok(false);
                }
                ensure!(!ui.get_stale(), "refresh failed");
                ensure!(
                    ui.get_markdown().starts_with("# 中文编辑验证"),
                    "refresh reset editor"
                );
                println!(
                    "automatic refresh {} at {}",
                    ui.get_revision(),
                    ui.get_now()
                );
                for row in stories.iter() {
                    println!("refreshed {} | {} | {}", row.id, row.check, row.details);
                }
                ui.invoke_operate(6);
                ensure!(
                    ui.get_report().contains("检查通过"),
                    "final workspace check {}",
                    ui.get_report()
                );
                capture(ui, out, "refreshed")?;
                let count = stories.row_count();
                let text = ui.get_markdown();
                ensure!(ui.get_tabs().row_count() == count, "missing tabs");
                ui.invoke_create("COPY-TEST".into(), true);
                ensure!(
                    ui.get_stories().row_count() == count + 1 && ui.get_markdown() == text,
                    "copy failed"
                );
                ui.invoke_create("AI-002-TEST".into(), false);
                ensure!(
                    ui.get_stories().row_count() == count + 2 && ui.get_markdown().is_empty(),
                    "new failed"
                );
                ui.set_headline("测试新稿".into());
                ui.set_author("示例作者".into());
                ui.set_digest("演示".into());
                ui.set_theme(3);
                ui.set_source_url("https://example.org/".into());
                ui.set_markdown("## 本地新稿".into());
                ui.invoke_edit();
                ensure!(
                    Document::open(out, &out.join("drafts"), "AI-002-TEST", "", false)?
                        .draft
                        .markdown
                        .is_empty(),
                    "delay ignored"
                );
                ui.set_alerts(false);
                // Exercise the actual reader. A transient UI flag can be cleared by live refresh.
                let history = out.join("drafts/analytics");
                fs::create_dir_all(&history)?;
                fs::File::create_new(history.join("history.json"))?.write_all(b"{")?;
                ui.invoke_refresh();
                return Ok(false);
            };
            let phase = (n - 5) % 16;
            match phase {
                1 => {
                    shortcut(ui, "b");
                    return Ok(false);
                }
                2 => {
                    ensure!(
                        ui.get_markdown().starts_with("**文字**"),
                        "format shortcut failed"
                    );
                    shortcut(ui, "z");
                    ensure!(!ui.get_markdown().starts_with("**文字**"), "undo failed");
                    ui.set_scroll_ratio(0.55);
                    return Ok(false);
                }
                3 => {
                    capture(ui, out, &format!("scroll-{i}"))?;
                    if i > 0 {
                        let window = ui.window();
                        let size = window.size().to_logical(window.scale_factor());
                        window.dispatch_event(slint::platform::WindowEvent::PointerScrolled {
                            position: slint::LogicalPosition::new(
                                size.width - 180.,
                                size.height - 155.,
                            ),
                            delta_x: 0.,
                            delta_y: 110.,
                        });
                    }
                    return Ok(false);
                }
                4 => {
                    if i > 0 {
                        ensure!(
                            ui.get_scroll_ratio() < 0.55,
                            "reverse preview scroll failed"
                        );
                        ui.set_scroll_ratio(0.42);
                        ui.invoke_tab_action(s.id.clone(), true);
                        ensure!(
                            ui.get_tabs().row_count() == i && ui.get_can_reopen(),
                            "close tab"
                        );
                    }
                    return Ok(false);
                }
                5 => {
                    if i > 0 {
                        ensure!(ui.get_current() != i as i32, "tab did not switch");
                        ui.invoke_tab_action("".into(), false);
                    }
                    return Ok(false);
                }
                6 => {
                    if i > 0 {
                        ensure!(
                            ui.get_current() == i as i32
                                && ui.get_tabs().row_count() == i + 1
                                && (ui.get_scroll_ratio() - 0.42).abs() < 0.01,
                            "restore tab position: {}",
                            ui.get_scroll_ratio()
                        );
                        capture(ui, out, &format!("restored-{i}"))?;
                        ui.set_wheel_start(ui.get_preview_progress());
                        // A single wheel event must move both panes without a second tick.
                        let window = ui.window();
                        let size = window.size().to_logical(window.scale_factor());
                        window.dispatch_event(slint::platform::WindowEvent::PointerScrolled {
                            position: slint::LogicalPosition::new(420., size.height - 155.),
                            delta_x: 0.,
                            delta_y: -180.,
                        });
                    }
                    return Ok(false);
                }
                7 => {
                    if i > 0 {
                        ensure!(ui.get_scroll_ratio() > 0.42, "source wheel event lost");
                        capture(ui, out, &format!("wheel-{i}"))?;
                        ensure!(
                            ui.get_preview_progress() > ui.get_wheel_start(),
                            "phone pane did not follow: {} -> {}",
                            ui.get_wheel_start(),
                            ui.get_preview_progress()
                        );
                    }
                    ui.set_scroll_ratio(0.);
                    ensure!(ui.get_current() == i as i32, "wrong article");
                    return Ok(false);
                }
                _ => {}
            }
            match phase.saturating_sub(7) {
                0 => {
                    ensure!(s.local, "verification requires a local manuscript");
                    if !s.at.is_empty() {
                        ui.invoke_pick(s.at[..10].into());
                        ensure!(
                            ui.get_agenda().contains(s.title.as_str()),
                            "missing agenda entry"
                        );
                    }
                    ui.set_dark(i % 2 == 1);
                    ui.invoke_choose(i as i32);
                    ui.set_fields(i == 1);
                    ui.set_phone_dark(i == 1);
                }
                1 => {
                    ensure!(
                        ui.get_blocks().row_count() > 0 && ui.get_current() == i as i32,
                        "empty preview"
                    );
                    capture(ui, out, &format!("article-{i}"))?;
                    let text = format!("# 中文编辑验证\n\n{}", ui.get_markdown());
                    let input = slint::SharedString::from("# 中文编辑验证\n\n");
                    ui.window()
                        .dispatch_event(slint::platform::WindowEvent::KeyPressed {
                            text: input.clone(),
                        });
                    ui.window()
                        .dispatch_event(slint::platform::WindowEvent::KeyReleased { text: input });
                    ensure!(ui.get_markdown() == text, "input did not reach editor");
                    ensure!(ui.invoke_flush(), "manual flush failed");
                    ensure!(
                        serde_json::from_slice::<desk::Draft>(&fs::read(
                            out.join("drafts").join(format!("{}.json", s.id))
                        )?)?
                        .markdown
                            == text,
                        "copy mismatch"
                    );
                }
                2 => {
                    ensure!(
                        ui.get_blocks().row_data(0).context("empty")?.body == "中文编辑验证",
                        "preview mismatch"
                    );
                    println!(
                        "{} | {} | {} | {} | images {} | cover {}",
                        s.id,
                        s.at,
                        s.check,
                        s.details,
                        ui.get_blocks().iter().filter(|b| b.kind == 3).count(),
                        s.cover.size().width
                    );
                    ui.set_page(9);
                }
                3 => {
                    let media = ui.get_media();
                    let pos = media
                        .iter()
                        .position(|m| m.usage.starts_with("共享素材"))
                        .context("missing shared image")?;
                    ui.set_asset_index(pos as i32);
                    ui.invoke_history_action(0, "".into());
                    ui.invoke_media_action(1);
                    ensure!(
                        ui.get_media()
                            .row_data(pos)
                            .unwrap()
                            .usage
                            .starts_with("当前封面"),
                        "cover not selected"
                    );
                    ui.invoke_media_action(2);
                    ensure!(
                        ui.get_markdown()
                            .contains(media.row_data(pos).unwrap().key.as_str()),
                        "image not inserted"
                    );
                    capture(ui, out, &format!("media-{i}"))?;
                    ui.set_page(10);
                }
                4 => {
                    let key = ui
                        .get_versions()
                        .iter()
                        .find(|v| v.label.contains("手动"))
                        .context("snapshot missing")?
                        .key;
                    ui.invoke_history_action(1, key.clone());
                    ensure!(
                        ui.get_diff().contains("封面") && ui.get_diff().contains("正文"),
                        "diff missing"
                    );
                    capture(ui, out, &format!("history-{i}"))?;
                    ui.invoke_history_action(2, key.clone());
                    ensure!(ui.get_restore_ready(), "no confirmation");
                    ui.invoke_history_action(2, key);
                    ui.invoke_history_action(4, "".into());
                    ensure!(ui.get_history_key().contains("-恢复前-"), "missing redo");
                    ensure!(
                        !ui.get_restore_ready()
                            && !ui.get_markdown().contains("![](img-")
                            && ui.get_markdown().starts_with("# 中文编辑验证"),
                        "restore failed"
                    );
                    ui.set_page(11);
                }
                5 => {
                    ui.invoke_wechat(5);
                    ensure!(ui.get_wx_detail().contains("合集"), "preflight missing");
                    ui.invoke_wechat(0);
                    ensure!(
                        ui.get_wx_detail().contains("离线演练通过"),
                        "rehearsal failed: {}",
                        ui.get_wx_detail()
                    );
                    capture(ui, out, &format!("wechat-{i}"))?;
                    println!("{} assets, history, draft rehearsal OK", s.id);
                    ui.set_page(12);
                }
                6 => {
                    ui.set_planned("2099-02-03 20:00".into());
                    ui.invoke_operate(0);
                    if !s.at.is_empty() {
                        ensure!(
                            ui.get_report().contains("冲突") && ui.get_confirm_op() == -1,
                            "conflict missed"
                        );
                    }
                    capture(ui, out, &format!("handoff-{i}"))?;
                    ui.set_page(13);
                }
                7 => {
                    ui.set_slug(format!("DEMO-{i}").into());
                    ui.set_owner("example".into());
                    ui.set_repo("notes".into());
                    ui.set_lesson("lessons/demo".into());
                    ui.set_site("https://example.org/".into());
                    ui.set_summary("本地测试".into());
                    ui.set_english("Local rehearsal".into());
                    ui.set_commit_id("0123456789abcdef0123456789abcdef01234567".into());
                    ui.invoke_operate(1);
                    ensure!(
                        ui.get_confirm_op() == 1,
                        "compare failed {}",
                        ui.get_report()
                    );
                    capture(ui, out, &format!("channels-{i}"))?;
                    ui.invoke_operate(4);
                    ensure!(
                        ui.get_report().contains("generation 1"),
                        "apply failed {}",
                        ui.get_report()
                    );
                    ui.invoke_operate(3);
                    ensure!(
                        ui.get_report().contains("/README.md"),
                        "README readback failed {}",
                        ui.get_report()
                    );
                    ui.set_page(14);
                }
                _ => {
                    ui.set_summary("第二版".into());
                    ui.invoke_operate(1);
                    ui.set_summary("过期版本".into());
                    ui.invoke_operate(4);
                    ensure!(ui.get_report().contains("已停止"), "stale review accepted");
                    ui.invoke_operate(1);
                    ui.invoke_operate(4);
                    ensure!(
                        ui.get_report().contains("generation 2"),
                        "second sync failed {}",
                        ui.get_report()
                    );
                    ui.invoke_operate(2);
                    ensure!(
                        ui.get_confirm_op() == 2,
                        "rollback unavailable {}",
                        ui.get_report()
                    );
                    capture(ui, out, &format!("rollback-{i}"))?;
                    ui.invoke_operate(4);
                    ensure!(
                        ui.get_report().contains("generation 3"),
                        "rollback failed {}",
                        ui.get_report()
                    );
                    ui.invoke_operate(3);
                    ensure!(
                        ui.get_report().contains("content/notes/")
                            && ui.get_report().contains("本地测试")
                            && !ui.get_report().contains("过期版本"),
                        "rollback readback failed {}",
                        ui.get_report()
                    );
                    ensure!(
                        ui.get_report().contains("github")
                            && ui.get_report().contains("zola")
                            && ui.get_report().contains("wechat"),
                        "status failed"
                    );
                    println!(
                        "{} channels, stale review, rollback and schedule guard OK",
                        s.id
                    );
                }
            }
        }
    }
    Ok(false)
}
pub fn exercise(ui: &Desktop, output: PathBuf) -> Result<()> {
    ensure!(ui.get_stories().row_count() > 0, "empty catalog");
    ensure!(
        ui.get_isolated() && !ui.get_online(),
        "unsafe verification window"
    );
    ui.invoke_maintain(1);
    ensure!(
        !ui.get_maintenance_busy()
            && ui.get_maintenance_ticket().is_empty()
            && ui.get_result_text().contains("不能操作"),
        "background mutation gate"
    );
    ui.invoke_official(0);
    ensure!(
        !ui.get_sync_busy() && ui.get_sync_note().contains("禁止"),
        "account gate"
    );
    let weak = ui.as_weak();
    let timer = slint::Timer::default();
    let result = Rc::new(RefCell::new(Err(anyhow::anyhow!(
        "verification interrupted"
    ))));
    let status = result.clone();
    let mut n = 0;
    let mut extra = 0;
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(450),
        move || {
            let ui = weak.unwrap();
            let r = if extra == 0 {
                step(&ui, &output, n).map(|done| {
                    if done {
                        extra = 1;
                    }
                    false
                })
            } else {
                enhanced(&ui, &output, &mut extra, n)
            };
            n += 1;
            if !matches!(r, Ok(false)) {
                *status.borrow_mut() = r.map(|_| ());
                let _ = slint::quit_event_loop();
            }
        },
    );
    ui.run()?;
    result.replace(Ok(()))
}

pub fn snapshot(ui: &Desktop, out: PathBuf) -> Result<()> {
    ui.set_page(2);
    let weak = ui.as_weak();
    let target = out.clone();
    slint::Timer::single_shot(Duration::from_millis(700), move || {
        if let Some(ui) = weak.upgrade() {
            let _ = capture(&ui, &target, "checks");
            if !ui.get_official_text().is_empty() {
                ui.set_page(17);
                let _ = capture(&ui, &target, "official");
                for (i, name) in [
                    (1, "article"),
                    (2, "comparison"),
                    (3, "reports"),
                    (4, "analysis"),
                    (5, "quality"),
                    (0, "dashboard"),
                ] {
                    ui.set_insight(i);
                    ui.invoke_official(7);
                    let _ = capture(&ui, &target, name);
                    if i == 1 && ui.get_article_list().row_count() > 1 {
                        ui.set_article_pos(1);
                        ui.invoke_official(7);
                        let _ = capture(&ui, &target, "article-2");
                        ui.set_article_pos(0);
                    } else if i == 2 {
                        ui.set_compare_day(3);
                        ui.invoke_official(7);
                        let _ = capture(&ui, &target, "comparison-3");
                        ui.set_compare_day(1);
                    } else if i == 3 {
                        ui.invoke_official(30);
                        let _ = capture(&ui, &target, "report-month");
                        ui.set_history_day(
                            (official::yesterday() - time::Duration::DAY)
                                .to_string()
                                .into(),
                        );
                        ui.invoke_official(1);
                        let _ = capture(&ui, &target, "history-day");
                        ui.set_history_day("".into());
                    } else if i == 4 {
                        ui.set_range_from(
                            (official::yesterday() - time::Duration::days(2))
                                .to_string()
                                .into(),
                        );
                        ui.invoke_official(7);
                        let _ = capture(&ui, &target, "analysis-3");
                    } else if i == 5 {
                        ui.invoke_official(30);
                        let _ = capture(&ui, &target, "quality-30");
                    }
                }
                ui.set_page(4);
                let _ = capture(&ui, &target, "overview");
                ui.set_page(18);
                let _ = capture(&ui, &target, "account");
            }
        }
        let _ = slint::quit_event_loop();
    });
    ui.run()?;
    if !ui.get_official_text().is_empty() {
        for tag in [
            "dashboard",
            "article",
            "comparison",
            "comparison-3",
            "reports",
            "report-month",
            "analysis",
            "analysis-3",
            "quality",
            "quality-30",
            "history-day",
        ] {
            ensure!(
                out.join(format!("{tag}.png")).metadata()?.len() > 0,
                "missing {tag}"
            );
        }
    }
    ensure!(out.join("checks.png").is_file(), "snapshot failed");
    Ok(())
}

// Only runs in --verify-ui under its newly created temporary copies.
fn enhanced(ui: &Desktop, out: &Path, phase: &mut i32, n: usize) -> Result<bool> {
    ensure!(n < 170, "maintenance timeout");
    if ui.get_maintenance_busy() {
        return Ok(false);
    }
    let dir = out.join("drafts");
    match *phase {
        1 => {
            if ui.get_report_error() {
                return Ok(false);
            }
            ui.set_markdown("## 示例标题\n\n> 示例引用\n\n```rust\nlet speed = 1; // 示例\n```\n\n| 名称 | 数量 |\n|---|---|\n| 示例 | 2 |".into());
            ui.invoke_edit();
            ensure!(ui.invoke_flush(), "editor save");
            ui.set_navigator(true);
            ui.set_tools(true);
            ui.set_needle("示例".into());
            let found = ui.invoke_revise("下一处".into(), 0, 0);
            ensure!(found.start == 3 && found.end == 9, "UTF-8 search offsets");
            ui.set_regex_mode(true);
            ui.set_needle("示[例]".into());
            ui.set_replacement("样例".into());
            let edit = ui.invoke_revise("替换".into(), found.start, found.end);
            ensure!(edit.body == "样例", "single regex replace");
            ui.set_syntax(true);
            ui.set_fields(false);
            ensure!(
                ui.invoke_outline("## 测试".into()).row_count() == 2,
                "outline"
            );
            ensure!(
                ui.invoke_find_text("你好ABC".into(), "ABC".into(), 0) == 6,
                "UTF8 offsets"
            );
            ensure!(
                ui.invoke_replace_text("蓝 蓝".into(), "蓝".into(), "橙".into()) == "橙 橙",
                "replace"
            );
        }
        2 => {
            capture(ui, out, "writing-tools")?;
            ensure!(
                ui.get_blocks().iter().any(|b| b.kind == 6),
                "no table header"
            );
            // Software snapshot encoding can overrun the poll interval on debug
            // builds. Dispatch from a fresh tick and let queued input run first.
            *phase = 18;
            return Ok(false);
        }
        18 => {
            type_key(ui, "(");
            *phase = 19;
            return Ok(false);
        }
        19..=23 => {
            if !ui.get_markdown().contains("()") {
                ensure!(*phase < 23, "pair was not completed after queued input");
                *phase += 1;
                return Ok(false);
            }
            type_key(ui, "文");
            ensure!(ui.get_markdown().contains("(文)"), "caret outside pair");
            *phase = 24;
            return Ok(false);
        }
        30 => {
            let first = ui
                .get_stories()
                .row_data(0)
                .context("missing first article")?
                .id;
            ui.invoke_arrange(first.clone(), 0);
            ui.invoke_tab_action(first, true);
            ensure!(ui.get_pinned() == 1 && ui.get_current() == 0, "pin guard");
            ui.set_mark(8);
            ui.set_point(2);
            ui.set_select_tick(1);
        }
        31 => {
            // The native selection scrolls to the caret. Scroll away on the next frame.
            ui.set_scroll_ratio(0.31);
        }
        32 => {
            ensure!(
                (ui.get_scroll_ratio() - 0.31).abs() < 0.01,
                "pre-checkpoint position {}",
                ui.get_scroll_ratio()
            );
            ui.invoke_checkpoint();
            ui.set_page(5);
            ui.set_mark(0);
            ui.set_point(0);
            ui.set_scroll_ratio(0.);
            studio::connect(ui, &dir)?;
        }
        33 => {
            ensure!(
                ui.get_page() == 1
                    && ui.get_pinned() == 1
                    && ui.get_mark() == 8
                    && ui.get_point() == 2,
                "restored selection {} {}",
                ui.get_mark(),
                ui.get_point()
            );
            ensure!(
                (ui.get_scroll_ratio() - 0.31).abs() < 0.01,
                "restored scroll {}",
                ui.get_scroll_ratio()
            );
            capture(ui, out, "session-reloaded")?;
            ui.set_navigator(true);
            ui.set_phone_width(430);
        }
        34 => {
            ensure!(
                (ui.get_source_progress() - 0.31).abs() < 0.01,
                "source position after reflow {}",
                ui.get_source_progress()
            );
            capture(ui, out, "session-reflow")?;
            println!("session reload, pin protection, selection and search OK");
            ui.set_tools(true);
            ui.set_nav_width(245.0);
            ui.set_dark(false);
            ui.set_preview_tab(false);
            ui.window().set_size(slint::LogicalSize::new(1180., 720.));
        }
        35 => {
            ensure!(
                (ui.get_viewport_width() - 1180.).abs() < 2.
                    && (ui.get_viewport_height() - 720.).abs() < 2.,
                "unexpected minimum window size {} × {}",
                ui.get_viewport_width(),
                ui.get_viewport_height()
            );
            ensure!(
                ui.get_compact_editor() && ui.get_editor_visible(),
                "compact source view"
            );
            capture(ui, out, "minimum-editor-light")?;
            ui.set_dark(true);
        }
        36 => {
            capture(ui, out, "minimum-editor-dark")?;
            ui.set_preview_tab(true);
            ensure!(!ui.get_editor_visible(), "compact preview tab");
        }
        37 => {
            capture(ui, out, "minimum-preview-dark")?;
            ui.set_preview_tab(false);
            ensure!(ui.get_editor_visible(), "source tab did not return");
            ui.set_page(0);
            let ids: Vec<_> = ui.get_stories().iter().take(2).map(|r| r.id).collect();
            ensure!(ids.len() == 2, "two publication fixtures required");
            checks::begin(ui, &ids[0], "官方发表查询", "正在查询", "");
            checks::end(
                ui,
                &ids[0],
                "官方发表查询",
                "本次官方接口未返回任何发表记录",
                "",
            );
            checks::begin(ui, &ids[1], "官方发表查询", "正在查询", "");
            checks::end(ui, &ids[1], "官方发表查询", "匹配到官方发表记录", "");
            checks::begin(ui, &ids[0], "预约核对", "正在查询", "");
            checks::end(ui, &ids[0], "预约核对", "本地排期待核实", "");
            let replies: Vec<_> = ui.get_inspections().iter().collect();
            ensure!(
                replies.len() == 3
                    && replies[0].id == ids[0]
                    && replies[0].note.contains("未返回")
                    && replies[1].id == ids[1]
                    && replies[1].note.contains("匹配到")
                    && replies[2].action == "预约核对"
                    && !ui.get_review_busy(),
                "inspection results must stay with their article and operation"
            );
        }
        38 => {
            capture(ui, out, "minimum-calendar-dark")?;
            ui.set_page(2);
            ui.set_dark(false);
        }
        39 => {
            let stories = ui.get_stories();
            if stories.iter().any(|s| catalog::is_pending_check(&s.check)) {
                let first = ui.get_task_order().row_data(0).context("task list empty")?;
                let task = stories.row_data(first as usize).context("missing task")?;
                ensure!(
                    catalog::is_pending_check(&task.check),
                    "pending task must be first"
                );
            }
            capture(ui, out, "minimum-checks-light")?;

            use slint::platform::{PointerEventButton, WindowEvent};
            // The first group header sits directly below the title bar and rail padding.
            let position = slint::LogicalPosition::new(80.0, 90.0);
            ui.window()
                .dispatch_event(WindowEvent::PointerMoved { position });
            ui.window().dispatch_event(WindowEvent::PointerPressed {
                position,
                button: PointerEventButton::Left,
            });
            ui.window().dispatch_event(WindowEvent::PointerReleased {
                position,
                button: PointerEventButton::Left,
            });
            ensure!(
                !ui.get_workbench_expanded()
                    && ui.get_content_expanded()
                    && ui.get_publishing_expanded()
                    && ui.get_page() == 2,
                "collapsing the workbench must preserve the active page and other groups"
            );
            ui.set_dark(true);
        }
        40 => {
            capture(ui, out, "sidebar-collapsed-dark")?;
            type_key(ui, slint::platform::Key::Return);
            ensure!(
                ui.get_workbench_expanded(),
                "Enter did not expand navigation"
            );
            type_key(ui, " ");
            ensure!(
                !ui.get_workbench_expanded(),
                "Space did not collapse navigation"
            );
        }
        41 => {
            type_key(ui, slint::platform::Key::Tab);
            type_key(ui, slint::platform::Key::Return);
            ensure!(
                !ui.get_content_expanded() && ui.get_page() == 2,
                "Tab must skip hidden links and reach the next group"
            );
            println!("1180×720 light/dark editor, preview, calendar, task center and sidebar OK");
            return Ok(true);
        }
        24 => {
            *phase = 2;
            ui.set_page(5);
            for op in [3, 1, 2, 0, 5, 7] {
                ui.set_batch_ids("COPY-TEST AI-002-TEST".into());
                ui.set_mark_text("Rust".into());
                ui.invoke_organize(op);
                ensure!(
                    ui.get_library_note().starts_with("已保存"),
                    "classification failed"
                );
            }
            ui.set_batch_ids("COPY-TEST".into());
            ui.set_mark_text("AI-002-TEST".into());
            ui.invoke_organize(4);
            let index: serde_json::Value =
                serde_json::from_slice(&catalog::bytes(&dir, "library/labels.json")?)?;
            ensure!(
                index["COPY-TEST"]["favorite"] == true
                    && index["AI-002-TEST"]["shelf"] == "Rust"
                    && index["COPY-TEST"]["related"] == "AI-002-TEST"
                    && index["AI-002-TEST"]["tags"] == "Rust"
                    && index["COPY-TEST"]["group"] == "",
                "metadata"
            );
            let folder = dir.join("analytics");
            fs::create_dir_all(&folder)?;
            fs::write(
                folder.join("history.json"),
                r#"{"sample":{"title":"示例文章","samples":{"0":{"reading":1,"all":false},"172800":{"reading":3,"all":false}}}}"#,
            )?;
            let now = ui.get_now();
            daily::read(ui, &dir, &now[..10], |_, _, _| Ok(()))?;
            let fixture = ui
                .get_reports()
                .iter()
                .position(|r| r.day == "1970-01-03")
                .context("fixture date missing")?;
            ui.set_day_index(fixture as i32);
            ui.set_page(15);
            ui.invoke_period("1970-01-03".into(), 7);
        }
        3 => {
            ensure!(
                ui.get_range_report()
                    .rows
                    .row_data(0)
                    .context("missing trend")?
                    .growth
                    == "+2",
                "growth"
            );
            capture(ui, out, "seven-days")?;
            ui.set_page(16);
            ui.invoke_maintain(4);
            ensure!(!ui.get_maintenance_busy(), "confirmation");
            ui.invoke_maintain(4);
            ensure!(ui.get_maintenance_busy(), "backup did not start");
            let path = dir.join("settings/studio-session.json");
            let before = fs::read(&path)?;
            let point = ui.get_point();
            ui.set_point(point + 1);
            ui.invoke_checkpoint();
            ui.set_point(point);
            ensure!(fs::read(path)? == before, "session changed during backup");
        }
        4 => {
            ensure!(
                !ui.get_snapshot_name().is_empty(),
                "backup failed {}",
                ui.get_result_text()
            );
            capture(ui, out, "backup")?;
            ui.invoke_maintain(5);
        }
        5 => {
            ensure!(
                ui.get_result_text().contains("校验通过"),
                "verify failed {}",
                ui.get_result_text()
            );
            ui.invoke_maintain(6);
            ui.invoke_maintain(6);
        }
        _ => {
            ensure!(
                ui.get_result_text().contains("已恢复至独立目录"),
                "restore failed {}",
                ui.get_result_text()
            );
            println!(
                "editor, batch labels, archive, recovery, seven-day chart, backup and restore OK"
            );
            ui.set_fields(false);
            ui.set_tools(false);
            ui.set_navigator(false);
            ui.invoke_choose(0);
            *phase = 30;
            return Ok(false);
        }
    }
    *phase += 1;
    Ok(false)
}
