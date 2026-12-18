use super::*;
use std::time::Duration;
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
            capture(ui, out, "calendar")?;
            ui.invoke_shift(1);
        }
        1 => {
            ui.invoke_shift(-1);
            ui.set_page(2);
            ui.set_dark(true);
        }
        2 => {
            capture(ui, out, "checks")?;
        }
        _ => {
            let i = (n - 3) / 3;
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
                return Ok(true);
            };
            match n % 3 {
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
                        fs::read_to_string(out.join("drafts").join(format!("{}.md", s.id)))?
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
