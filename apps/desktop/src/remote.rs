use super::*;
use motepress_wechat::{Byline, Plan, desktop};
#[derive(serde::Deserialize, serde::Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub(super) account: String,
    pub(super) witness: String,
    pub(super) receipts: PathBuf,
}
pub fn allowed(state: &State, id: &str, d: &desk::Draft) -> Result<()> {
    let data = tasks::load(&state.workspace, &state.library, &state.drafts)?;
    ensure!(
        data.invalid == 0
            && !data.rows.iter().any(|r| !r.at.is_empty()
                && (id == r.id || d.source == r.id || d.title.trim() == r.title.trim())),
        "已排期或排期状态异常，仅可离线演练"
    );
    Ok(())
}
fn plan(state: &State, id: &str) -> Result<Plan> {
    let doc = state.docs.get(id).context("请选择本地文章")?;
    let d = &doc.draft;
    ensure!(
        !doc.conflict && !desk::stats(&d.markdown).contains("异常"),
        "请先解决冲突和链接异常"
    );
    let mut a = assets::article(&state.library, &state.drafts, d)?;
    a.meta.id = id.into();
    a.check()?;
    Plan::with_byline(
        &a,
        "paper-letter",
        &d.digest,
        &d.url,
        state.avatar.as_deref().filter(|_| d.preset.portrait),
        "",
        Byline::Native,
    )?
    .typeset(d.preset.size, d.preset.gap, d.preset.sans, d.preset.palette)
}
struct Ticket {
    id: String,
    hash: String,
    revision: Option<String>,
}
type Response = (String, Option<Ticket>);
fn prepare(
    state: &State,
    id: String,
    op: i32,
    ticket: Option<Ticket>,
) -> Result<Box<dyn FnOnce() -> Result<Response> + Send>> {
    let cfg = state
        .remote
        .clone()
        .context("未配置在线账号，请先使用离线演练")?;
    ensure!(
        !cfg.account.trim().is_empty() && !cfg.witness.trim().is_empty(),
        "缺少账号或核验标题"
    );
    account::validate(&cfg, &state.drafts, &state.workspace, &state.library)?;
    if op == 1 {
        return Ok(Box::new(move || {
            Ok((
                desktop::titles(&cfg.account, &cfg.witness)?.join("\n"),
                None,
            ))
        }));
    }

    let doc = state.docs.get(&id).context("文章已关闭")?;
    if op == 6 {
        let title = doc.draft.title.clone();
        return Ok(Box::new(move || {
            Ok((
                desktop::recovery(&cfg.receipts, &cfg.account, &title)?,
                None,
            ))
        }));
    }
    allowed(state, &id, &doc.draft)?;
    ensure!(
        desk::disk(&state.drafts, &id)? == doc.stamp && doc.baseline == doc.draft,
        "本地副本已变化或尚未保存"
    );
    let candidate = plan(state, &id)?;
    ensure!(doc.draft.theme == 1, "同步前请切换至纸上来信");
    ensure!(cfg.receipts.is_absolute(), "回执目录需要绝对路径");
    let root = cfg.receipts.canonicalize()?;
    check_output(&root, &state.workspace, &state.library)?;
    ensure!(
        !root.starts_with(&state.drafts) && !state.drafts.starts_with(&root),
        "请使用独立回执目录"
    );
    let hash = desktop::identity(&candidate)?;
    let title = format!(
        "{}  ·  {}\n{}  ·  {} 张正文图片\n{}",
        cfg.account,
        candidate.title,
        candidate.author,
        candidate.images.len(),
        candidate.source
    );
    let revision = if op == 4 {
        let t = ticket.context("请重新核对")?;
        ensure!(id == t.id && t.hash == hash, "内容变化，请重新核对");
        t.revision
    } else {
        None
    };
    Ok(Box::new(move || {
        if op == 2 {
            let titles = desktop::titles(&cfg.account, &cfg.witness)?;
            ensure!(!titles.contains(&candidate.title), "已有同名草稿");
            return Ok((
                format!("将新建草稿\n{title}"),
                Some(Ticket {
                    id,
                    hash,
                    revision: None,
                }),
            ));
        }
        if op == 4 && revision.is_none() {
            motepress_wechat::save(&candidate, &root, &cfg.account, &cfg.witness)?;
            return Ok((format!("新建回读完成\n{title}"), None));
        }
        let r = desktop::compare(
            &candidate,
            &root,
            &cfg.account,
            &cfg.witness,
            revision.as_deref(),
        )?;
        let confirm = if op == 3 && r.revision.is_some() {
            Some(Ticket {
                id,
                hash,
                revision: r.revision,
            })
        } else {
            None
        };
        Ok((
            format!(
                "{title}\n{}   {}\n{}\n{}",
                r.status,
                r.changed_before.join(" · "),
                r.excerpt,
                if confirm.is_some() {
                    "确认后备份并更新原草稿"
                } else {
                    "已回读"
                }
            ),
            confirm,
        ))
    }))
}
fn editorial(d: &desk::Draft) -> String {
    let mut lines = vec![desk::stats(&d.markdown)];
    for (pattern, hint) in [
        ("沐辰AI", "沐宸AI"),
        ("Github", "GitHub"),
        ("AGENT.md", "AGENTS.md"),
        ("Rust语言语言", "Rust 语言"),
    ] {
        if d.title.contains(pattern) || d.markdown.contains(pattern) {
            lines.push(format!("请核对 {pattern} → {hint}"));
        }
    }
    if d.url.is_empty() {
        lines.push("缺少原文链接".into());
    }
    if d.markdown.matches("[[signature]]").count() > 1
        || (!d.author.is_empty() && d.markdown.contains(&format!("—— {}", d.author)))
    {
        lines.push("请检查重复署名".into());
    }
    if d.theme != 1 {
        lines.push("微信同步需要切换至纸上来信".into());
    }
    lines.push("原创声明、创作来源和合集需在微信后台核对，当前状态未知。链接仅检查格式。".into());
    lines.join("\n")
}
#[test]
fn local_check() {
    let d = desk::Draft {
        title: "沐辰AI".into(),
        markdown: "[[signature]] [[signature]]".into(),
        ..Default::default()
    };
    let message = editorial(&d);
    assert!(message.contains("沐宸AI") && message.contains("重复署名") && message.contains("未知"));
}
pub fn connect(ui: &Desktop, state: Rc<RefCell<State>>) {
    let ticket = std::sync::Arc::new(std::sync::Mutex::new(None::<Ticket>));
    let weak = ui.as_weak();
    ui.set_online(state.borrow().remote.is_some());
    ui.on_wechat(move |op| {
        let ui = weak.unwrap();
        if ui.get_working() {
            return;
        }
        let old = ticket.lock().unwrap().take();
        let ready = ui.get_wx_ready();
        ui.set_wx_ready(false);
        let start = || -> Result<()> {
            let id = panels::current(&ui)?;
            let data = state.borrow();
            if op == 5 {
                let summary = editorial(&data.docs.get(&id).context("请选择文章")?.draft);
                let result = match plan(&data, &id) {
                    Ok(p) => format!("封面与排版检查通过 · {} 张内文图片", p.images.len()),
                    Err(e) => format!("排版检查未通过 · {e}"),
                };
                ui.set_wx_detail(format!("{summary}\n{result}").into());
                return Ok(());
            }
            if op == 0 {
                desktop::rehearse(plan(&data, &id)?)?;
                ui.set_wx_detail(
                    concat!(
                        "离线演练通过\n\n",
                        "新建与回读  ✓     重复提交拦截  ✓\n",
                        "差异比较  ✓     过期确认拦截  ✓\n",
                        "更新与再次回读  ✓\n\n未连接微信，未写入线上草稿。"
                    )
                    .into(),
                );
                return Ok(());
            }
            ensure!(op != 4 || ready, "请重新核对");
            let job = prepare(&data, id.clone(), op, old)?;
            ui.set_working(true);
            ui.set_wx_detail("正在核对微信草稿…".into());
            let weak = ui.as_weak();
            let ticket = ticket.clone();
            std::thread::spawn(move || {
                let (message, approval) = job().unwrap_or_else(|_| {
                    let hint = "操作未确认，请检查账号、回执和素材，先回读再重试。";
                    (hint.into(), None)
                });
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    ui.set_working(false);
                    if ui.get_page() == 11 && panels::current(&ui).ok() == Some(id) {
                        ui.set_wx_detail(message.into());
                        ui.set_wx_ready(approval.is_some());
                        *ticket.lock().unwrap() = approval;
                    }
                });
            });
            Ok(())
        };
        if let Err(e) = start() {
            ui.set_wx_detail(e.to_string().into());
        }
    });
}
