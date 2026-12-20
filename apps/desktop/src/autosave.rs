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
                return false;
            }
            doc.conflict = false;
            let failed = doc.persist(drafts, id).is_err();
            rescued |= doc.conflict;
            failed && !doc.conflict
        });
        let ok = self.ids.borrow().is_empty();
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
        q.ids.borrow_mut().insert(id);
        let delay = ui.get_save_delay();
        if delay == 0 {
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
        if weak.upgrade().is_none_or(|ui| ui.invoke_flush()) {
            CloseRequestResponse::HideWindow
        } else {
            CloseRequestResponse::KeepWindowShown
        }
    });
}
