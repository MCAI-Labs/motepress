use super::*;
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
fn notify(command: i32) -> i32 {
    unsafe extern "C" {
        fn mp_notification(command: i32) -> i32;
    }
    // SAFETY: linked macOS bridge accepts and returns plain integers, with no borrowed data.
    unsafe { mp_notification(command) }
}
#[cfg(not(target_os = "macos"))]
fn notify(_: i32) -> i32 {
    -1
}

#[derive(Default)]
struct Monitor {
    previous: Vec<String>,
}
impl Monitor {
    fn changed(&mut self, mut errors: Vec<String>) -> bool {
        errors.sort();
        let send = !errors.is_empty() && errors != self.previous;
        self.previous = errors;
        send
    }
}
fn issues(ui: &Desktop) -> Vec<String> {
    let mut list = Vec::new();
    if ui.get_stale() {
        list.push("工作区刷新失败".into())
    }
    if ui.get_save_failed() {
        list.push("副本保存失败".into())
    }
    if ui.get_collection_failed() {
        list.push("后台采集失败或读数过期，请检查服务与备份".into());
    }
    if ui.get_report_error() {
        list.push("日报读取异常".into())
    }
    for s in ui.get_stories().iter() {
        if s.review || s.check == "已到检查时间" {
            list.push(format!("{} · {}", s.id, s.check))
        }
    }
    list
}

pub fn watch(ui: &Desktop, interactive: bool) -> slint::Timer {
    let timer = slint::Timer::default();
    ui.on_request_notifications(move || {
        if interactive {
            notify(1);
        }
    });
    if interactive && ui.get_native_alerts() {
        notify(2);
    }
    let weak = ui.as_weak();
    let mut monitor = Monitor::default();
    let mut last = None::<Instant>;
    let mut previous = None;
    let mut pending = false;
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_secs(1),
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let native = interactive && ui.get_native_alerts();
            let state = if native { notify(0) } else { 0 };
            let settings = (
                ui.get_alerts(),
                native,
                state,
                ui.get_report_error(),
                ui.get_save_failed(),
                ui.get_collection_failed(),
            );
            if previous != Some(settings)
                || last.is_none_or(|t| t.elapsed() >= Duration::from_secs(30))
            {
                if previous.is_some_and(|(_, was, _, _, _, _)| !was && native) {
                    monitor.previous.clear();
                }
                previous = Some(settings);
                last = Some(Instant::now());
                let list = if ui.get_alerts() { issues(&ui) } else { vec![] };
                let label = match list.first() {
                    Some(first) => format!("需复核 {} 项 · {first}", list.len()),
                    None if state < 0 => "系统通知不可用，工作台仍显示异常".into(),
                    None => String::new(),
                };
                ui.set_warning(label.into());
                if monitor.changed(list) {
                    pending = native;
                }
                if monitor.previous.is_empty() || !native {
                    pending = false;
                }
            }
            if pending && state == 1 {
                notify(3);
                pending = false;
            }
        },
    );
    timer
}

#[test]
fn alerts_rearm_after_recovery() {
    let mut m = Monitor::default();
    assert!(m.changed(vec!["b".into(), "a".into()]));
    assert!(!m.changed(vec!["a".into(), "b".into()]));
    assert!(!m.changed(vec![]));
    assert!(m.changed(vec!["a".into()]));
}

pub fn background_failure() {
    // The bridge never requests permission from a background process.
    notify(4);
}
