//! Explicit inspections and per-handoff agents. Never manage the shared scheduler.
use super::*;
use std::process::Command;

fn inspect(exe: &Path, base: &Path, op: &str, id: &str) -> Result<String> {
    let output = Command::new(exe)
        .arg("--workspace")
        .arg(base)
        .args(["verify", op, id])
        .output()?;
    let line = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        let error = reason.lines().next().unwrap_or("请检查 Chrome 权限");
        anyhow::bail!("{}", if line.is_empty() { error } else { &line });
    }
    Ok(line)
}
fn record(ui: &Desktop, id: &str, action: &str, note: &str, account: &str) {
    let mut items: Vec<Inspection> = ui.get_inspections().iter().collect();
    let updated = Inspection {
        id: id.into(),
        action: action.into(),
        note: note.into(),
        account: account.into(),
    };
    if let Some(previous) = items
        .iter_mut()
        .find(|item| item.id == id && item.action == action)
    {
        *previous = updated;
    } else {
        items.push(updated);
    }
    ui.set_inspections(model(items));
}

pub fn begin(ui: &Desktop, id: &str, action: &str, note: &str, account: &str) {
    ui.set_review_busy(true);
    ui.set_inspection_busy_label(format!("{id} · 正在{action}").into());
    record(ui, id, action, note, account);
}

pub fn end(ui: &Desktop, id: &str, action: &str, note: &str, account: &str) {
    let checked = catalog::clock(time::OffsetDateTime::now_utc().unix_timestamp());
    record(ui, id, action, &format!("{checked} · {note}"), account);
    ui.set_review_busy(false);
    ui.set_inspection_busy_label("".into());
}

pub fn connect(ui: &Desktop, state: Rc<RefCell<State>>) {
    let weak = ui.as_weak();
    let data = state.clone();
    let result_ui = ui.as_weak();
    ui.on_lookup_publication(move |id| {
        let Some(ui) = result_ui.upgrade() else {
            return;
        };
        if ui.get_isolated() || ui.get_review_busy() {
            return;
        }
        let state = data.borrow();
        let base = tasks::base(&state.workspace, &state.drafts, &id);
        let alias = official::binding(&state.drafts);
        let Ok(base) = base else {
            end(&ui, &id, "官方发表查询", "本地排期或交接包冲突", "");
            return;
        };
        let Ok(Some(alias)) = alias else {
            end(&ui, &id, "官方发表查询", "请先绑定官方统计账号", "");
            return;
        };
        begin(&ui, &id, "官方发表查询", "正在读取微信官方接口…", &alias);
        let weak = ui.as_weak();
        let id = id.to_string();
        std::thread::spawn(move || {
            let lookup = || -> Result<String> {
                let exe = std::env::current_exe()?.with_file_name(CLI_NAME);
                let output = Command::new(exe)
                    .arg("--workspace")
                    .arg(base)
                    .args(["verify", "publication", &id, "--account", &alias])
                    .output()?;
                let report: serde_json::Value = serde_json::from_slice(&output.stdout)?;
                ensure!(report["id"] == id, "发表记录与稿件不匹配");
                let status = report["status"].as_str().context("缺少发表核对状态")?;
                Ok(status.to_owned())
            };
            let note =
                lookup().unwrap_or_else(|_| "无法读取官方记录，请核对排期时间和接口权限".into());
            let _ = weak.upgrade_in_event_loop(move |ui| {
                end(&ui, &id, "官方发表查询", &note, &alias);
            });
        });
    });
    ui.on_inspect(move |key, action| {
        let ui = weak.unwrap();
        if ui.get_isolated() || ui.get_review_busy() {
            return;
        }
        let data = state.borrow();
        let handoff = key.is_empty();
        let id = if handoff {
            let Ok(id) = panels::current(&ui) else { return };
            id
        } else {
            key.to_string()
        };
        if motepress_core::check_id(&id).is_err() {
            return;
        }
        let base = if handoff {
            data.drafts.join("handoffs").join(&id)
        } else {
            let Ok(path) = tasks::base(&data.workspace, &data.drafts, &id) else {
                ui.set_status("交接包冲突".into());
                return;
            };
            path
        };
        if !base.join(format!("schedules/{id}.schedule.json")).is_file() {
            ui.set_report("请先导出本地交接包".into());
            return;
        }
        if action >= 2 && !handoff {
            return;
        }
        let mut ticket = format!("{action}:{id}");
        let mut summary = String::new();
        if action >= 3 {
            use sha2::{Digest, Sha256};
            let Ok(bytes) = catalog::bytes(&base, &format!("schedules/{id}.schedule.json")) else {
                return;
            };
            let Ok(plan) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
                return;
            };
            ticket.push_str(&format!("{:x}", Sha256::digest(&bytes)));
            summary = format!(
                "{} · {} · {}\n原文 {}\n",
                plan["brand"], plan["title"], plan["at"], plan["source"]
            );
        }
        if action >= 3 && ui.get_agent_ticket() != ticket.as_str() {
            ui.set_agent_ticket(ticket.into());
            ui.set_report(
                format!(
                    "{summary}{id} · 再点一次确认{}。仅影响该交接包的本机验收，不改变微信预约。",
                    if action == 3 { "注册" } else { "移除" }
                )
                .into(),
            );
            return;
        }
        ui.set_agent_ticket("".into());
        let operation = match action {
            0 => "环境预检",
            1 => "预约核对",
            2 => "任务状态",
            3 => "注册本机验收",
            4 => "移除本机验收",
            _ => return,
        };
        begin(&ui, &id, operation, "正在读取…", "");
        if handoff {
            ui.set_report("正在检查交接包…".into());
        }
        let weak = ui.as_weak();
        std::thread::spawn(move || {
            let run = || -> Result<String> {
                ensure!(cfg!(target_os = "macos"), "需要 macOS");
                let exe = std::env::current_exe()?.with_file_name(CLI_NAME);
                if action < 2 {
                    return inspect(
                        &exe,
                        &base,
                        if action == 0 { "doctor" } else { "calendar" },
                        &id,
                    );
                }
                let op = match action {
                    2 => "status",
                    3 => "install",
                    4 => "remove",
                    _ => anyhow::bail!("无效操作"),
                };
                if action == 3 {
                    inspect(&exe, &base, "doctor", &id)?;
                    inspect(&exe, &base, "calendar", &id)?;
                }
                let out = Command::new(PYTHON)
                    .args([
                        "-I",
                        "-c",
                        include_str!("../../../tools/verify/desktop_agent.py"),
                    ])
                    .arg(&base)
                    .arg(&id)
                    .arg(&exe)
                    .arg(op)
                    .output()?;
                let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
                ensure!(!msg.is_empty(), "请检查 macOS Python 3 环境");
                Ok(msg)
            };
            let msg = run().unwrap_or_else(|e| e.to_string());
            let _ = weak.upgrade_in_event_loop(move |ui| {
                let now = catalog::clock(time::OffsetDateTime::now_utc().unix_timestamp());
                let result = format!("{} · {msg}", &now[11..]);
                end(&ui, &id, operation, &msg, "");
                if handoff && panels::current(&ui).as_deref().ok() == Some(&id) {
                    ui.set_report(format!("{id} · {result}").into());
                }
            });
        });
    });
}
