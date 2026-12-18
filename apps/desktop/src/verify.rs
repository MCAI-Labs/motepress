use super::*;
use std::time::Duration;
pub fn editions(state: &State, out: &Path) -> Result<()> {
    for (id, doc) in &state.docs {
        let mut d = doc.draft.clone();
        for (i, (key, _)) in motepress_theme::THEMES.iter().enumerate() {
            d.theme = i as i32;
            let html = edition::generate(
                &state.library,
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
                &state.library,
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
fn step(ui: &Desktop, out: &Path, n: usize) -> Result<bool> {
    let stories = ui.get_stories();
    match n {
        0 => {
            capture(ui, out, "overview")?;
            ui.set_page(0);
        }
        1 => {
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
                ui.set_page(7);
                return Ok(false);
            }
            if n == 5 {
                capture(ui, out, "workspace")?;
            }
            let i = (n - 5) / 3;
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
                capture(ui, out, "refreshed")?;
                let count = stories.row_count();
                let text = ui.get_markdown();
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
                let reopened = Document::open(out, &out.join("drafts"), "AI-002-TEST", "", false)?;
                ensure!(
                    reopened.draft.theme == 3
                        && reopened.draft.digest == "演示"
                        && reopened.draft.url == "https://example.org/"
                        && reopened.draft.title == "测试新稿"
                        && reopened.draft.markdown == "## 本地新稿",
                    "reopen failed"
                );
                return Ok(true);
            };
            match (n - 5) % 3 {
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
                    ensure!(
                        serde_json::from_slice::<desk::Draft>(&fs::read(
                            out.join("drafts").join(format!("{}.json", s.id))
                        )?)?
                        .markdown
                            == text,
                        "copy mismatch"
                    );
                }
                _ => {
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
                }
            }
        }
    }
    Ok(false)
}
pub fn exercise(ui: &Desktop, output: PathBuf) -> Result<()> {
    ensure!(ui.get_stories().row_count() > 0, "empty catalog");
    let weak = ui.as_weak();
    let timer = slint::Timer::default();
    let result = Rc::new(RefCell::new(Err(anyhow::anyhow!(
        "verification interrupted"
    ))));
    let status = result.clone();
    let mut n = 0;
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(450),
        move || {
            let r = step(&weak.unwrap(), &output, n);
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
