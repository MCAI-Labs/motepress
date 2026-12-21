//! Remote review is explicit and specific to one local channel generation.
use super::*;
use std::process::Command;

fn helper(root: &Path, args: [&str; 6]) -> Result<(String, String)> {
    let python = if cfg!(windows) {
        "python"
    } else {
        "/usr/bin/python3"
    };
    let mut cmd = Command::new(python);
    #[cfg(target_os = "macos")]
    cmd.env("PATH", "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin");
    let out = cmd
        .args(["-I", "-B", "-c", include_str!("../delivery.py")])
        .arg(root)
        .args(args)
        .output()
        .context("需要 Python 3")?;
    let (text, token): (String, String) =
        serde_json::from_slice(&out.stdout).context("工具退出异常，请先核对远端")?;
    ensure!(out.status.success(), "{text}");
    Ok((text, token))
}

pub fn connect(ui: &Desktop, state: Rc<RefCell<State>>) {
    let weak = ui.as_weak();
    let approval = std::sync::Arc::new(std::sync::Mutex::new(None::<(String, String)>));
    ui.on_delivery(move |op| {
        let ui = weak.unwrap();
        if ui.get_delivery_busy() {
            return;
        }
        let ticket = approval.lock().unwrap().take();
        ui.set_can_submit(false);
        let Ok(id) = panels::current(&ui) else {
            return;
        };
        let slug = ui.get_slug().to_string();
        let channel = if ui.get_page() == 13 {
            "github"
        } else {
            "zola"
        };
        let target = ui.get_delivery_repo().to_string();
        let rev = ui.get_delivery_commit().to_string();
        let key = format!("{id}|{slug}|{channel}|{target}");
        let mut token = String::new();
        let action = match op {
            0 => "build",
            4 => "report",
            1 if !ui.get_isolated() => "review",
            2 if !ui.get_isolated() => {
                let Some((who, t)) = ticket.filter(|(who, _)| who == &key) else {
                    ui.set_report("请重新比较".into());
                    return;
                };
                debug_assert_eq!(who, key);
                token = t;
                "submit"
            }
            3 if !ui.get_isolated() => {
                token = rev;
                "status"
            }
            _ => {
                ui.set_report("隔离窗口不连接远端".into());
                return;
            }
        };
        let root = state.borrow().drafts.clone();
        let wx = ui
            .get_stories()
            .row_data(ui.get_current() as usize)
            .map(|r| format!("微信 · {} · {}\n", r.state, r.check))
            .unwrap_or_default();
        let weak = ui.as_weak();
        let slot = approval.clone();
        ui.set_delivery_busy(true);
        ui.set_report("正在校验渠道版本…".into());
        std::thread::spawn(move || {
            let result = helper(&root, [&id, &slug, channel, &target, action, &token]);
            let _ = weak.upgrade_in_event_loop(move |ui| {
                ui.set_delivery_busy(false);
                let current = panels::current(&ui).unwrap_or_default();
                let current_channel = if ui.get_page() == 13 {
                    "github"
                } else if ui.get_page() == 14 {
                    "zola"
                } else {
                    ""
                };
                if current != id
                    || ui.get_slug() != slug.as_str()
                    || ui.get_delivery_repo() != target.as_str()
                    || channel != current_channel
                {
                    ui.set_status("渠道已切换，请核对原任务结果".into());
                    return;
                }
                match result {
                    Ok((msg, t)) => {
                        if op == 2
                            && let Some(hash) = msg.lines().nth(1)
                        {
                            ui.set_delivery_commit(hash.into());
                        }
                        if !t.is_empty() {
                            slot.lock().unwrap().replace((key, t));
                            ui.set_can_submit(true);
                        }
                        ui.set_report(if op == 4 {
                            format!("{wx}{msg}").into()
                        } else {
                            msg.into()
                        });
                    }
                    Err(e) => ui.set_report(e.to_string().into()),
                }
            });
        });
    });
}
