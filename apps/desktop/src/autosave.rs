//! Keep live previews immediate. Only disk writes wait for a pause in typing.
use super::*;
use slint::CloseRequestResponse;
use std::collections::BTreeSet;

#[derive(Default)]
struct Pending {
    ids: RefCell<BTreeSet<String>>,
    timer: slint::Timer,
}

impl Pending {
    fn flush(&self, ui: &Desktop, data: &RefCell<State>) -> bool {
        self.timer.stop();
        if self.ids.borrow().is_empty() {
            return true;
        }
        let mut data = data.borrow_mut();
        let State { drafts, docs, .. } = &mut *data;
        let mut rescued = false;
        self.ids.borrow_mut().retain(|id| {
            let Some(doc) = docs.get_mut(id) else {
                return true;
            };
            if doc.draft == doc.baseline {
                return clear(drafts, id).is_err();
            }
            doc.conflict = false;
            let failed = doc.persist(drafts, id).is_err();
            rescued |= doc.conflict;
            failed && !doc.conflict
        });
        let ok = self.ids.borrow().is_empty();
        ui.set_dirty(!ok || rescued);
        ui.set_save_failed(!ok || rescued);
        ui.set_status(
            if ok && !rescued {
                "副本已保存   ·   排期与原稿未修改"
            } else {
                "保存失败或外部冲突，请检查副本目录的恢复文件"
            }
            .into(),
        );
        ok
    }
}
pub fn connect(ui: &Desktop, state: Rc<RefCell<State>>) {
    let queue = Rc::new(Pending::default());
    let weak = ui.as_weak();
    let q = queue.clone();
    let data = state.clone();
    ui.on_flush(move || q.flush(&weak.unwrap(), &data));
    let weak = ui.as_weak();
    let q = queue.clone();
    ui.on_edit(move || {
        let ui = weak.unwrap();
        let Ok(id) = state.borrow_mut().stage(&ui) else {
            ui.set_save_failed(true);
            ui.set_status("无法读取当前稿件".into());
            return;
        };
        q.ids.borrow_mut().insert(id.clone());
        ui.set_dirty(true);
        let delay = ui.get_save_delay();
        if delay == 0 || {
            let s = state.borrow();
            journal(&s.drafts, &id, &s.docs[&id].draft).is_err()
        } {
            ui.invoke_flush();
            return;
        }
        ui.set_status(format!("编辑中 · 停止输入 {delay} 秒后自动保存").into());
        let weak = ui.as_weak();
        q.timer.start(
            slint::TimerMode::SingleShot,
            std::time::Duration::from_secs(delay as u64),
            move || {
                if let Some(ui) = weak.upgrade() {
                    ui.invoke_flush();
                }
            },
        );
    });
    let weak = ui.as_weak();
    ui.window().on_close_requested(move || {
        if weak
            .upgrade()
            .is_none_or(|ui| !ui.get_maintenance_busy() && ui.invoke_flush())
        {
            CloseRequestResponse::HideWindow
        } else {
            CloseRequestResponse::KeepWindowShown
        }
    });
}

// Preserve edits during the delay. Only the history UI can restore interrupted writes.
fn journal(dir: &Path, id: &str, draft: &desk::Draft) -> Result<()> {
    let path = catalog::file(dir, &format!("pending/{id}.edit"))?;
    let parent = path.parent().context("journal")?;
    fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer(&mut tmp, draft)?;
    tmp.persist(path)?;
    Ok(())
}
pub fn clear(dir: &Path, id: &str) -> Result<()> {
    let p = catalog::file(dir, &format!("pending/{id}.edit"))?;
    if p.try_exists()? {
        fs::remove_file(p)?
    }
    Ok(())
}
pub fn recover(dir: &Path) -> Result<usize> {
    let parent = catalog::file(dir, "pending")?;
    if !parent.is_dir() {
        return Ok(0);
    }
    let mut count = 0;
    for f in fs::read_dir(parent)? {
        let name = f?.file_name();
        let Some(id) = name.to_str().and_then(|s| s.strip_suffix(".edit")) else {
            continue;
        };
        motepress_core::check_id(id)?;
        let bytes = catalog::bytes(dir, &format!("pending/{id}.edit"))?;
        let draft: desk::Draft = serde_json::from_slice(&bytes)?;
        let saved = desk::disk(dir, id)?
            .map(|s| serde_json::from_slice::<desk::Draft>(&s))
            .transpose()?;
        if saved.as_ref() != Some(&draft) {
            history::record(dir, id, &draft, "中断恢复")?;
            count += 1;
        }
        clear(dir, id)?;
    }
    Ok(count)
}
#[test]
fn interrupted_write_never_replaces_saved_text() -> Result<()> {
    let t = tempfile::tempdir()?;
    let dir = t.path();
    let mut a = desk::Draft::default();
    fs::write(dir.join("TEST.json"), serde_json::to_vec(&a)?)?;
    a.markdown = "unsaved".into();
    journal(dir, "TEST", &a)?;
    assert_eq!(recover(dir)?, 1);
    assert_eq!(recover(dir)?, 0);
    assert_eq!(fs::read_dir(dir.join("history/TEST"))?.count(), 1);
    assert_eq!(
        serde_json::from_slice::<desk::Draft>(&desk::disk(dir, "TEST")?.unwrap())?.markdown,
        ""
    );
    Ok(())
}
