//! One reader at a time. The UI thread owns all Slint images and editor state.
use super::*;
use std::sync::mpsc::{self, TryRecvError};
use std::time::{Duration, Instant};

const PERIOD: Duration = Duration::from_secs(5);

fn snapshot(workspace: &Path, library: &Path, drafts: &Path) -> Result<catalog::Catalog> {
    let data = tasks::load(workspace, library, drafts)?;
    ensure!(data.invalid == 0, "incomplete snapshot");
    Ok(data)
}

pub fn watch(ui: &Desktop, state: Rc<RefCell<State>>) -> slint::Timer {
    let weak = ui.as_weak();
    let timer = slint::Timer::default();
    let mut last = Instant::now();
    let mut pending = None;
    let (tx, rx) = mpsc::sync_channel(1);
    ui.on_refresh(move || {
        let _ = tx.try_send(());
    });
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(150),
        move || {
            let Some(ui) = weak.upgrade() else { return };
            {
                let mut data = state.borrow_mut();
                let State {
                    feed,
                    workspace,
                    drafts,
                    ..
                } = &mut *data;
                feed.tick(&ui, workspace, drafts);
            }
            let requested = rx.try_recv().is_ok();
            let interval = if ui.get_slow() {
                Duration::from_secs(30)
            } else {
                PERIOD
            };
            if pending.is_none() && (requested || last.elapsed() >= interval) {
                let data = state.borrow();
                let root = data.workspace.clone();
                let drafts = data.drafts.clone();
                let library = data.library.clone();
                let (send, recv) = mpsc::channel();
                pending = Some(recv);
                last = Instant::now();
                ui.set_busy(true);
                std::thread::spawn(move || {
                    let _ = send.send(snapshot(&root, &library, &drafts));
                });
            }
            let Some(ref recv) = pending else { return };
            let result = match recv.try_recv() {
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Err(anyhow::anyhow!("reader stopped")),
                Ok(result) => result,
            };
            pending = None;
            ui.set_busy(false);
            let updated = result.and_then(|data| state.borrow_mut().apply(&ui, data));
            ui.set_stale(updated.is_err());
            if updated.is_ok() {
                ui.set_revision(ui.get_revision().saturating_add(1));
            }
        },
    );
    timer
}

#[test]
fn invalid_record_and_recovery() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::create_dir(root.join("schedules"))?;
    let path = root.join("schedules/DEMO.schedule.json");
    fs::write(&path, "{")?;
    assert!(snapshot(root, root, root).is_err());
    fs::write(
        &path,
        r#"{"schema":2,"id":"DEMO","brand":"Example","title":"Demo","author":"Writer","at":"2099-12-01 20:00","audience":"all","source":""}"#,
    )?;
    assert_eq!(snapshot(root, root, root)?.rows[0].at, "2099-12-01 20:00");
    Ok(())
}
