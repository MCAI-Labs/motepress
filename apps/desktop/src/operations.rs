//! Local-only handoffs. The companion CLI never receives a live workspace.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::process::{Command, Stdio};

fn run(home: &Path, out: &Path, args: &[&str]) -> Result<String> {
    let exe = std::env::current_exe()?.with_file_name("motepress");
    let result = Command::new(exe)
        .env_clear()
        .env("HOME", home)
        .current_dir(home)
        .stdin(Stdio::null())
        .arg("--workspace")
        .arg(out)
        .args(args)
        .output()
        .context("缺少配套 motepress CLI")?;
    ensure!(
        result.status.success(),
        "本地校验未通过，请检查时间、稿件、封面、摘要、提交号及版本差异"
    );
    Ok(String::from_utf8(result.stdout)?)
}
fn isolated(s: &State, id: &str, alias: &str) -> Result<tempfile::TempDir> {
    let doc = s.docs.get(id).context("未选择文章")?;
    ensure!(
        !doc.conflict && doc.baseline == doc.draft && desk::disk(&s.drafts, id)? == doc.stamp,
        "本地副本有冲突，请重新打开"
    );
    let mut a = assets::article(&s.library, &s.drafts, &doc.draft)?;
    a.meta.id = alias.into();
    a.check()?;
    let t = tempfile::tempdir_in(&s.drafts)?;
    let p = t.path();
    if let Some(image) = &s.avatar {
        let conf = p.join(".config/motepress");
        fs::create_dir_all(&conf)?;
        fs::write(conf.join("avatar.jpg"), image)?;
        fs::write(
            conf.join("paper-letter.json"),
            serde_json::to_vec(&json!({"author":a.meta.author,"brand":a.meta.brand,"bio":""}))?,
        )?;
    }
    let dir = p.join("input");
    fs::create_dir(&dir)?;
    for (k, v) in &a.assets {
        ensure!(
            Path::new(k).file_name().and_then(|x| x.to_str()) == Some(k) && k != "article.md",
            "素材路径无效"
        );
        let bytes = STANDARD.decode(v.split_once(',').context("无效图片")?.1)?;
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(catalog::file(&dir, k)?)?
            .write_all(&bytes)?;
    }
    fs::write(
        dir.join("article.md"),
        format!(
            "---\n{}\n---\n{}",
            serde_json::to_string(&a.meta)?,
            a.markdown
        ),
    )?;
    Ok(t)
}
fn clash(id: &str, d: &desk::Draft, at: &str, r: &Value) -> bool {
    r["id"] == id
        || r["id"] == d.source
        || (r["brand"] == d.brand && (r["title"] == d.title || r["at"] == at))
}
fn protect(s: &State, id: &str, at: &str) -> Result<PathBuf> {
    let d = &s.docs[id].draft;
    let data = tasks::load(&s.workspace, &s.library, &s.drafts)?;
    ensure!(data.invalid == 0, "排期数据异常，停止导出");
    for r in data.rows {
        ensure!(
            r.at.is_empty()
                || !clash(
                    id,
                    d,
                    at,
                    &json!({"id":r.id,"brand":r.brand,"title":r.title,"at":r.at})
                ),
            "已有排期冲突 · {}  {}",
            r.title,
            r.at
        );
    }
    let folder = catalog::file(&s.drafts, "handoffs")?;
    fs::create_dir_all(&folder)?;
    for entry in fs::read_dir(&folder)? {
        let entry = entry?;
        ensure!(entry.file_type()?.is_dir(), "交接目录异常");
        let k = entry
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("未知交接目录"))?;
        motepress_core::check_id(&k)?;
        let v: Value = serde_json::from_slice(&catalog::bytes(
            &entry.path(),
            &format!("schedules/{k}.schedule.json"),
        )?)?;
        ensure!(!clash(id, d, at, &v), "本地已有冲突的交接包 · {k}");
    }
    catalog::file(&folder, id)
}
fn handoff(s: &State, id: &str, ui: &Desktop, approval: Option<&str>) -> Result<(String, String)> {
    let at = ui.get_planned();
    let target = protect(s, id, &at)?;
    let t = isolated(s, id, id)?;
    let p = t.path();
    let out = p.join("output");
    fs::create_dir(&out)?;
    let source = &s.docs[id].draft.url;
    let mut args = vec![
        "schedule",
        "plan",
        "input/article.md",
        "--at",
        &at,
        "--native-author",
        "--source",
        source,
    ];
    if ui.get_notify_all() {
        args.extend(["--notify", "--audience", "all"]);
    }
    run(p, &out, &args)?;
    run(p, &out, &["schedule", "check", "input/article.md"])?;
    let origin = url::Url::parse(source)
        .ok()
        .filter(|u| {
            u.scheme() == "https"
                && u.domain()
                    .is_some_and(|h| h.contains('.') && !h.ends_with(".local"))
                && u.username().is_empty()
                && u.password().is_none()
                && u.query().is_none()
                && u.fragment().is_none()
                && u.port().is_none()
        })
        .map(|u| u.origin().ascii_serialization());
    ensure!(
        source.is_empty() || origin.is_some(),
        "请使用不含凭据、参数或片段的公开 HTTPS 原文链接"
    );
    let mut verify = vec![
        "verify",
        "schedule",
        id,
        "--article",
        "input/article.md",
        "--after",
        "5m",
        "--chrome-home",
    ];
    if let Some(v) = &origin {
        verify.extend(["--source-origin", v]);
    }
    run(p, &out, &verify)?;
    let job = catalog::bytes(&out, &format!("verification/{id}/job.json"))?;
    let v: Value = serde_json::from_slice(&job)?;
    let when = catalog::clock(v["next"].as_i64().context("验收时间异常")?);
    let task = catalog::bytes(&out, &format!("schedules/{id}.schedule.json"))?;
    let key = format!("{:x}", Sha256::digest([task, job].concat()));
    let details = format!(
        "{}\n{}    {}\n北京时间  {at}    ·    {}\n验收时间  {when}\n验收将读取微信首页及原文  {source}",
        s.docs[id].draft.title,
        s.docs[id].draft.brand,
        s.docs[id].draft.author,
        if ui.get_notify_all() {
            "通知全部关注用户"
        } else {
            "不通知"
        }
    );
    if let Some(expected) = approval {
        ensure!(expected == key, "内容或排期已变化，请重新检查");
        protect(s, id, &at)?;
        ensure!(!target.exists(), "已有交接包");
        fs::rename(out, &target)?;
        return Ok((
            format!(
                "{details}\n\n已导出到 {}\n未提交预约，未注册自动任务。",
                target.display()
            ),
            String::new(),
        ));
    }
    Ok((
        format!("{details}\n\n预检通过。导出后由本人在微信扩展核对并扫码。"),
        key,
    ))
}
fn fields(ui: &Desktop) -> Value {
    json!({"slug":ui.get_slug().as_str(),"owner":ui.get_owner().as_str(),"repo":ui.get_repo().as_str(),"lesson":ui.get_lesson().as_str(),"revision":ui.get_commit_id().as_str(),"site":ui.get_site().as_str(),"summary":ui.get_summary().as_str(),"english":ui.get_english().as_str()})
}
fn channels(
    s: &State,
    id: &str,
    ui: &Desktop,
    op: i32,
    approval: Option<&str>,
) -> Result<(String, String)> {
    let mut config = fields(ui);
    let slug = config.as_object_mut().unwrap().remove("slug").unwrap();
    let alias = slug.as_str().unwrap();
    motepress_core::check_id(alias)?;
    ensure!(
        alias.is_ascii() && !alias.starts_with('-'),
        "请填写英文渠道编号"
    );
    let out = catalog::file(&s.drafts, &format!("exports/{id}"))?;
    fs::create_dir_all(&out)?;
    let t = if op == 1 {
        isolated(s, id, alias)?
    } else {
        tempfile::tempdir_in(&s.drafts)?
    };
    let p = t.path();
    config["article"] = json!("article.md");
    config["native_author"] = json!(true);
    if op == 1 {
        fs::write(p.join("input/config.json"), serde_json::to_vec(&config)?)?;
    }
    let mut args = match op {
        1 => vec!["sync", alias, "--config", "input/config.json"],
        2 => vec!["rollback", alias],
        _ => vec!["status", alias],
    };
    if op != 3 {
        if let Some(key) = approval {
            args.extend(["--apply", key]);
        } else {
            args.push("--dry-run");
        }
    }
    let result = run(p, &out, &args)?;
    if op == 3 {
        let channel = if ui.get_page() == 13 {
            "github"
        } else {
            "zola"
        };
        let head = read(&out, &format!("channels/{alias}/HEAD.json"))?;
        let index: BTreeMap<String, String> =
            serde_json::from_value(head["current"][channel].clone()).context("请先应用本地版本")?;
        let hash = format!("{:x}", Sha256::digest(serde_json::to_vec(&index)?));
        let (path, expected) = index
            .iter()
            .find(|(k, _)| {
                if channel == "github" {
                    k.ends_with("/README.md")
                } else {
                    k.starts_with("content/") && k.ends_with(".md")
                }
            })
            .context("未找到渠道正文")?;
        let bytes = catalog::bytes(&out, &format!("channels/{alias}/{channel}-{hash}/{path}"))?;
        ensure!(
            &format!("{:x}", Sha256::digest(&bytes)) == expected,
            "版本文件已变化"
        );
        return Ok((
            format!("{path}\n\n{}\n\n{result}", String::from_utf8(bytes)?),
            String::new(),
        ));
    }
    let (report, key) = result.rsplit_once(" --apply ").unwrap_or((&result, ""));
    let key = key.trim();
    ensure!(
        key.is_empty() || (key.len() == 64 && key.bytes().all(|c| c.is_ascii_hexdigit())),
        "无效版本确认"
    );
    if op == 1 {
        save(&s.drafts, &format!("channels/{id}.json"), &fields(ui))?;
    }
    Ok((
        format!(
            "{}\n\n{}",
            out.display(),
            report.trim_end_matches("sync").trim_end_matches("rollback")
        ),
        key.into(),
    ))
}
fn save(dir: &Path, name: &str, data: &Value) -> Result<()> {
    let path = catalog::file(dir, name)?;
    let parent = path.parent().unwrap();
    fs::create_dir_all(parent)?;
    let mut f = tempfile::NamedTempFile::new_in(parent)?;
    f.write_all(&serde_json::to_vec_pretty(data)?)?;
    f.as_file().sync_all()?;
    f.persist(path)?;
    Ok(())
}
fn read(dir: &Path, name: &str) -> Result<Value> {
    if !catalog::file(dir, name)?.try_exists()? {
        return Ok(Value::Null);
    }
    Ok(serde_json::from_slice(&catalog::bytes(dir, name)?)?)
}
fn load_fields(s: &State, id: &str, ui: &Desktop) -> Result<()> {
    let d = &s.docs[id].draft;
    let cfg = read(&s.drafts, &format!("channels/{id}.json"))?;
    let get =
        |k: &str, default: &str| slint::SharedString::from(cfg[k].as_str().unwrap_or(default));
    ui.set_slug(get("slug", if id.is_ascii() { id } else { "" }));
    ui.set_owner(get("owner", ""));
    ui.set_repo(get("repo", ""));
    ui.set_site(get("site", ""));
    ui.set_commit_id(get("revision", ""));
    ui.set_lesson(get("lesson", ""));
    ui.set_summary(get("summary", &d.digest));
    ui.set_english(get("english", ""));
    Ok(())
}
pub fn preferences(dir: &Path, ui: &Desktop) -> Result<()> {
    let v = read(dir, "settings/preferences.json")?;
    if v.is_null() {
        return Ok(());
    }
    let w = v["width"].as_i64().context("预览宽度无效")?;
    ensure!(matches!(w, 360 | 390 | 430), "预览宽度无效");
    ui.set_dark(v["dark"] == true);
    ui.set_phone_dark(v["phone_dark"] == true);
    ui.set_phone_width(w as i32);
    ui.set_slow(v["slow"] == true);
    let delay = v["delay"].as_i64().unwrap_or(1);
    ensure!(matches!(delay, 0 | 1 | 3 | 5), "自动保存延时无效");
    ui.set_save_delay(delay as i32);
    ui.set_alerts(v["alerts"] != false);
    ui.set_native_alerts(ui.get_alerts() && v["native"] == true);
    Ok(())
}
fn settings(s: &State, ui: &Desktop, store: bool) -> Result<String> {
    let data = tasks::load(&s.workspace, &s.library, &s.drafts)?;
    ensure!(data.invalid == 0, "检测到异常排期或验收文件");
    for (id, d) in &s.docs {
        ensure!(
            !d.conflict && desk::disk(&s.drafts, id)? == d.stamp,
            "副本冲突 · {id}"
        );
        assets::article(&s.library, &s.drafts, &d.draft)?.check()?;
        if generation(&s.drafts, id)?.is_some() {
            let cfg = read(&s.drafts, &format!("channels/{id}.json"))?;
            let slug = cfg["slug"].as_str().context("渠道编号无效")?;
            let out = catalog::file(&s.drafts, &format!("exports/{id}"))?;
            let temp = tempfile::tempdir()?;
            run(temp.path(), &out, &["status", slug])
                .with_context(|| format!("请检查渠道文件 · {id}"))?;
        }
    }
    ensure!(
        std::env::current_exe()?
            .with_file_name("motepress")
            .is_file(),
        "缺少配套 CLI"
    );
    if store {
        save(
            &s.drafts,
            "settings/preferences.json",
            &json!({"dark":ui.get_dark(),"phone_dark":ui.get_phone_dark(),"width":ui.get_phone_width(),"slow":ui.get_slow(),"delay":ui.get_save_delay(),"alerts":ui.get_alerts(),"native":ui.get_native_alerts()}),
        )?;
    }
    Ok(format!(
        "{}工作区检查通过 · {} 篇本地文章 · 只读排期 · 验收目录未写入",
        if store { "已保存偏好 · " } else { "" },
        s.docs.len()
    ))
}
pub fn connect(ui: &Desktop, state: Rc<RefCell<State>>) {
    let weak = ui.as_weak();
    let ticket = RefCell::new(None::<(String, i32, String)>);
    ui.on_operate(move |op| {
        let ui = weak.unwrap();
        let data = state.borrow();
        let s = &*data;
        ui.set_agent_ticket("".into());
        let old = ticket.take();
        ui.set_confirm_op(-1);
        let result = (|| -> Result<String> {
            if op == 6 || op == 7 {
                return settings(s, &ui, op == 7);
            }
            let id = panels::current(&ui)?;
            if op == 5 {
                load_fields(s, &id, &ui)?;
                return Ok("选择本地版本进行比较。应用和回退仅切换本地文件。".into());
            }
            let (action, token) = if op == 4 {
                let (who, action, key) = old.context("请先预检")?;
                ensure!(who == id, "稿件已切换");
                (action, Some(key))
            } else {
                (op, None)
            };
            let (msg, key) = if action == 0 {
                handoff(s, &id, &ui, token.as_deref())?
            } else {
                channels(s, &id, &ui, action, token.as_deref())?
            };
            if !key.is_empty() {
                ui.set_confirm_op(action);
                ticket.replace(Some((id, action, key)));
            }
            Ok(msg)
        })();
        ui.set_report(result.unwrap_or_else(|e| format!("已停止 · {e}")).into());
    });
}
pub fn generation(dir: &Path, id: &str) -> Result<Option<u64>> {
    let cfg = read(dir, &format!("channels/{id}.json"))?;
    let Some(alias) = cfg["slug"].as_str() else {
        return Ok(None);
    };
    motepress_core::check_id(alias)?;
    let v = read(dir, &format!("exports/{id}/channels/{alias}/HEAD.json"))?;
    Ok(v["generation"].as_u64())
}

// Exercise task generation against a separate empty calendar without bypassing
// the conflict guard used by the real desktop.
pub fn exercise(s: &State, ui: &Desktop) -> Result<()> {
    let temp = tempfile::tempdir()?;
    let mut sandbox = State {
        feed: Default::default(),
        remote: None,
        workspace: temp.path().into(),
        library: s.library.clone(),
        drafts: temp.path().join("copies"),
        avatar: s.avatar.clone(),
        docs: BTreeMap::new(),
    };
    fs::create_dir(&sandbox.drafts)?;
    for (n, (id, doc)) in s.docs.iter().enumerate() {
        let mut local = Document::open(&s.library, &sandbox.drafts, id, &doc.draft.url, true)?;
        local.draft = doc.draft.clone();
        local.persist(&sandbox.drafts, id)?;
        sandbox.docs.insert(id.clone(), local);
        ui.set_planned(format!("2099-01-06 {:02}:00", n % 24).into());
        ui.set_notify_all(n % 2 == 0);
        let (_, key) = handoff(&sandbox, id, ui, None)?;
        ensure!(
            handoff(&sandbox, id, ui, Some("stale")).is_err(),
            "stale approval"
        );
        handoff(&sandbox, id, ui, Some(&key))?;
        ensure!(
            handoff(&sandbox, id, ui, None).is_err(),
            "duplicate handoff"
        );
        let merged = tasks::load(&sandbox.workspace, &sandbox.library, &sandbox.drafts)?;
        ensure!(
            merged
                .rows
                .iter()
                .any(|r| r.id == *id && !r.next.is_empty()),
            "missing handoff"
        );
        ensure!(
            remote::allowed(&sandbox, id, &sandbox.docs[id].draft).is_err(),
            "handoff not protected"
        );
        let v = read(
            &sandbox.drafts,
            &format!("handoffs/{id}/verification/{id}/job.json"),
        )?;
        ensure!(
            v["chrome_home"] == true
                && v["attempts"] == 0
                && v["done"] == false
                && v["task"]["audience"] == if n % 2 == 0 { "all" } else { "none" }
                && catalog::clock(v["next"].as_i64().context("no time")?).ends_with(":05"),
            "invalid verification handoff"
        );
        println!("{id} isolated handoff +5m, stale and duplicate guards OK");
    }
    ui.set_planned("".into());
    ui.set_notify_all(false);
    Ok(())
}

#[test]
fn collisions_include_time_title_and_source() {
    let d = desk::Draft {
        brand: "a".into(),
        title: "story".into(),
        source: "SOURCE".into(),
        ..Default::default()
    };
    let mut row = json!({"id":"X","at":"2099-01-01 20:00","title":"other","brand":"a"});
    assert!(clash("ID", &d, "2099-01-01 20:00", &row));
    assert!(!clash("ID", &d, "2099-01-02 20:00", &row));
    row["title"] = json!("story");
    assert!(clash("ID", &d, "2099-01-02 20:00", &row));
    row["brand"] = json!("b");
    assert!(!clash("ID", &d, "2099-01-01 20:00", &row));
    row["id"] = json!("SOURCE");
    assert!(clash("ID", &d, "2099-01-02 20:00", &row));
}

#[test]
fn preferences_stay_in_copy_root() -> Result<()> {
    let t = tempfile::tempdir()?;
    let p = t.path();
    assert!(save(p, "../bad", &json!(true)).is_err());
    save(p, "settings/preferences.json", &json!({"slow":true}))?;
    assert_eq!(read(p, "settings/preferences.json")?["slow"], true);
    assert!(read(p, "settings/absent.json")?.is_null());
    Ok(())
}
