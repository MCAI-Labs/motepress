//! The packaged Python helper has a fixed operation list. Never invoke a shell.
use super::*;

const HELPER: &str = concat!(
    "__name__ = 'analytics_agent'\n",
    include_str!("../../../tools/verify/analytics_agent.py"),
    "\n__name__ = '__main__'\n",
    include_str!("../macos/maintenance.py")
);
pub fn connect(ui: &Desktop, state: Rc<RefCell<State>>) {
    let weak = ui.as_weak();
    ui.on_maintain(move |action| {
        let ui = weak.unwrap();
        if ui.get_isolated() && (ui.get_disposable() || !matches!(action, 4..=7)) {
            ui.set_result_text("测试空间不能操作后台服务".into());
            ui.set_task_status("测试空间未连接后台服务".into());
            return;
        }
        if ui.get_maintenance_busy() {
            return;
        }
        let Some(&op) = [
            "status", "install", "start", "stop", "backup", "verify", "restore", "list", "upgrade",
            "retire", "status",
        ]
        .get(action as usize) else {
            return;
        };
        let choice = ui.get_snapshot_name();
        let ticket = format!("{op}:{choice}");
        if matches!(action, 1..=4 | 6 | 8 | 9) && ui.get_maintenance_ticket() != ticket.as_str() {
            ui.set_maintenance_ticket(ticket.into());
            let prompt = [
                "",
                "安装官方统计服务，请先绑定账号",
                "启动每日官方统计服务",
                "暂停采集至下次登录",
                "备份稿件、素材、任务、回执及打包程序（含私人数据）",
                "",
                "恢复到新目录，不覆盖当前工作区",
                "",
                "将旧版官方统计改为登录及每半小时检查到期状态，保留每日 09:00",
                "备份并停用旧 Chrome 采集，不改验收任务",
            ][action as usize];
            ui.set_result_text(format!("{prompt} · 再点一次确认").into());
            return;
        }
        if action != 10 {
            ui.set_maintenance_ticket("".into());
        }
        if op != "status" && (!ui.invoke_flush() || ui.get_save_failed()) {
            ui.set_result_text("请先解决保存冲突".into());
            return;
        }
        if op == "backup" {
            ui.invoke_checkpoint();
        }
        let s = state.borrow();
        if matches!(action, 1 | 2)
            && !catalog::file(&s.drafts, "analytics/official/stats.sqlite3")
                .is_ok_and(|p| p.is_file())
        {
            ui.set_result_text("请先在运营分析绑定账号并同步".into());
            return;
        }
        let args = [s.workspace.clone(), s.library.clone(), s.drafts.clone()];
        let receipts = s
            .remote
            .as_ref()
            .map(|c| c.receipts.clone())
            .unwrap_or_default();
        let choice = choice.to_string();
        ui.set_maintenance_busy(true);
        if action != 10 {
            ui.set_result_text("正在检查…".into());
        }
        let weak = ui.as_weak();
        std::thread::spawn(move || {
            let result = execute(op, args, &choice, receipts);
            let _ = weak.upgrade_in_event_loop(move |ui| {
                ui.set_maintenance_busy(false);
                if action == 10 {
                    ui.set_task_status(
                        result
                            .map(|(text, _)| text)
                            .unwrap_or_else(|e| e.to_string())
                            .into(),
                    );
                    return;
                }
                match result {
                    Ok((message, names)) => {
                        if op == "backup"
                            || !names.iter().any(|v| v == ui.get_snapshot_name().as_str())
                        {
                            ui.set_snapshot_name(names.first().cloned().unwrap_or_default().into());
                        }
                        ui.set_snapshots(model(names.into_iter().map(Into::into).collect()));
                        ui.set_result_text(message.into());
                    }
                    Err(e) => ui.set_result_text(e.to_string().into()),
                }
            });
        });
    });
}

fn execute(
    op: &str,
    args: [PathBuf; 3],
    choice: &str,
    receipts: PathBuf,
) -> Result<(String, Vec<String>)> {
    let out = std::process::Command::new("/usr/bin/python3")
        .args(["-I", "-B", "-c", HELPER, op])
        .arg(std::env::current_exe()?)
        .args(args)
        .args([env!("CARGO_PKG_VERSION"), choice])
        .arg(receipts)
        .output()?;
    ensure!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
            .lines()
            .last()
            .unwrap_or("维护操作失败")
    );
    Ok(serde_json::from_slice(&out.stdout)?)
}
pub fn status(workspace: &Path, drafts: &Path) -> Result<String> {
    execute(
        "status",
        [workspace.into(), workspace.into(), drafts.into()],
        "",
        PathBuf::new(),
    )
    .map(|r| r.0)
}
