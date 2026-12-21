//! Explicit, per-library draft opt-in. No credentials or token material on disk.
use super::*;
use motepress_wechat::{SERIES, Statistics, desktop};
use remote::Config;

const FILE: &str = "settings/wechat.json";
pub fn load(base: &Path, profile: Option<Config>) -> Result<Option<Config>> {
    if catalog::file(base, FILE)?.exists() {
        return Ok(serde_json::from_slice(&catalog::bytes(base, FILE)?)?);
    }
    Ok(profile)
}
fn store(base: &Path, value: Option<&Config>) -> Result<()> {
    fs::create_dir_all(catalog::file(base, "settings")?)?;
    daily::atomic(
        &catalog::file(base, FILE)?,
        &serde_json::to_vec_pretty(&value)?,
    )
}
pub(super) fn validate(cfg: &Config, base: &Path, work: &Path, library: &Path) -> Result<()> {
    motepress_core::check_id(&cfg.account)?;
    ensure!(
        !cfg.witness.trim().is_empty(),
        "请填写同账号另一篇已知草稿的完整标题"
    );
    ensure!(
        cfg.receipts.is_absolute() && cfg.receipts.is_dir() && !cfg.receipts.is_symlink(),
        "请选择已有独立回执目录的绝对路径"
    );
    let path = cfg.receipts.canonicalize()?;
    for root in [base, work, library] {
        let root = root.canonicalize()?;
        ensure!(
            !path.starts_with(&root) && !root.starts_with(&path),
            "回执目录必须与三个工作目录分开"
        );
    }
    if let Some(alias) = official::binding(base)? {
        ensure!(alias == cfg.account, "与本库统计账号不一致，请切换工作区");
    }
    Ok(())
}
pub(super) fn probe(alias: &str) -> Result<String> {
    let (api, _) = Statistics::connect(alias)?;
    let date = official::yesterday().to_string();
    let mut out = format!("统计接口只读检测 · {date} · 不写入数据库");
    for k in SERIES {
        let info = match api.day(k, &date) {
            Ok(v) if v["is_delay"] == true => "数据延迟".into(),
            Ok(v) => v["list"].as_array().map_or("格式异常".into(), |a| {
                format!("可调用 · {} 条", a.len())
            }),
            Err(e) => e.to_string(),
        };
        out.push_str(&format!("\n{k}    {info}"));
    }
    Ok(out)
}
fn reset(ui: &Desktop, state: &State) {
    ui.set_wx_ready(false);
    ui.set_online(state.remote.is_some());
    ui.set_wx_detail("账号设置已改变，请重新核对草稿".into());
    ui.set_active_alias(
        state
            .remote
            .as_ref()
            .map_or("", |c| c.account.as_str())
            .into(),
    );
}
pub fn connect(ui: &Desktop, state: Rc<RefCell<State>>) {
    {
        let s = state.borrow();
        let bound = official::binding(&s.drafts)
            .ok()
            .flatten()
            .unwrap_or_default();
        ui.set_bound_alias(bound.as_str().into());
        ui.set_account_alias(bound.into());
        if let Some(c) = &s.remote {
            ui.set_account_alias(c.account.as_str().into());
            ui.set_witness(c.witness.as_str().into());
            ui.set_receipt_dir(c.receipts.to_string_lossy().as_ref().into());
        }
        reset(ui, &s);
    }
    let weak = ui.as_weak();
    ui.on_account_task(move |op| {
        let ui = weak.unwrap();
        if ui.get_working() || ui.get_sync_busy() || ui.get_maintenance_busy() {
            return;
        }
        let mut s = state.borrow_mut();
        let base = s.drafts.clone();
        if op == 2 {
            match store(&base, None) {
                Ok(()) => {
                    s.remote = None;
                    reset(&ui, &s);
                    ui.set_account_note("已停用本库在线草稿，保留回执和官方统计".into());
                }
                Err(e) => ui.set_account_note(e.to_string().into()),
            }
            return;
        }
        let cfg = Config {
            account: ui.get_account_alias().trim().into(),
            witness: ui.get_witness().trim().into(),
            receipts: PathBuf::from(ui.get_receipt_dir().trim()),
        };
        if op == 1
            && let Err(e) = validate(&cfg, &base, &s.workspace, &s.library)
        {
            ui.set_account_note(e.to_string().into());
            return;
        }
        ui.set_working(true);
        ui.set_account_note("正在检查…".into());
        let weak = ui.as_weak();
        let state = state.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let run = || -> Result<String> {
                match op {
                    0 => probe(&cfg.account),
                    1 => {
                        let titles = desktop::titles(&cfg.account, &cfg.witness)?;
                        ensure!(
                            titles.iter().filter(|v| v.trim() == cfg.witness).count() == 1,
                            "核验标题必须唯一"
                        );
                        store(&base, Some(&cfg))?;
                        Ok(format!("{} 已启用 · 核验草稿匹配，未写入微信", cfg.account))
                    }
                    3 | 4 => official::inspect(&base, op == 4),
                    _ => anyhow::bail!("未知操作"),
                }
            };
            let result = run();
            let _ = tx.send((result, cfg));
        });

        finish(weak, state, rx, op);
    });
}
fn finish(
    weak: slint::Weak<Desktop>,
    state: Rc<RefCell<State>>,
    rx: std::sync::mpsc::Receiver<(Result<String>, Config)>,
    op: i32,
) {
    slint::Timer::single_shot(std::time::Duration::from_millis(120), move || {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let result = match rx.try_recv() {
            Ok((result, cfg)) => {
                if op == 1 && result.is_ok() {
                    let mut s = state.borrow_mut();
                    s.remote = Some(cfg);
                    reset(&ui, &s);
                }
                result
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => return finish(weak, state, rx, op),
            Err(_) => Err(anyhow::anyhow!("检测中断")),
        };

        ui.set_working(false);
        ui.set_account_note(
            result
                .unwrap_or_else(|e| format!("操作未完成 · {e}"))
                .into(),
        );
    });
}
#[test]
fn isolated_override_and_revoke() -> Result<()> {
    let t = tempfile::tempdir()?;
    let p = t.path();
    for d in ["drafts", "work", "lib", "receipts"] {
        fs::create_dir(p.join(d))?;
    }
    let base = p.join("drafts");
    let mut cfg = Config {
        account: "test".into(),
        witness: "Example".into(),
        receipts: p.join("receipts"),
    };
    validate(&cfg, &base, &p.join("work"), &p.join("lib"))?;
    store(&base, Some(&cfg))?;
    assert_eq!(load(&base, None)?.unwrap().witness, "Example");
    cfg.receipts = base.clone();
    assert!(validate(&cfg, &base, &p.join("work"), &p.join("lib")).is_err());
    store(&base, None)?;
    assert!(load(&base, Some(cfg))?.is_none());
    Ok(())
}
