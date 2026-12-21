use super::*;
use desk::Draft;
use sha2::{Digest, Sha256};
use time::{OffsetDateTime, macros::offset};

fn folder(dir: &Path, id: &str) -> Result<PathBuf> {
    motepress_core::check_id(id)?;
    let p = catalog::file(dir, &format!("history/{id}"))?;
    fs::create_dir_all(&p)?;
    Ok(p)
}
pub fn record(dir: &Path, id: &str, d: &Draft, reason: &str) -> Result<()> {
    let p = folder(dir, id)?;
    let bytes = serde_json::to_vec_pretty(d)?;
    let now = OffsetDateTime::now_utc().to_offset(offset!(+8));
    let filename = format!(
        "{}-{reason}-{:x}.json",
        now.unix_timestamp_nanos(),
        Sha256::digest(&bytes)
    );
    let mut tmp = tempfile::NamedTempFile::new_in(&p)?;
    tmp.write_all(&bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(p.join(filename))?;
    Ok(())
}
fn names(dir: &Path, id: &str) -> Result<Vec<String>> {
    let mut list = vec![];
    for item in fs::read_dir(folder(dir, id)?)? {
        let item = item?;
        let name = item.file_name().to_string_lossy().into_owned();
        if item.file_type()?.is_file() && name.ends_with(".json") {
            list.push(name);
        }
    }
    list.sort_unstable_by(|a, b| b.cmp(a));
    Ok(list)
}
fn load(dir: &Path, id: &str, key: &str) -> Result<Draft> {
    let data = catalog::bytes(&folder(dir, id)?, key)?;
    ensure!(
        key.ends_with(&format!("-{:x}.json", Sha256::digest(&data))),
        "版本内容已改变"
    );
    Ok(serde_json::from_slice(&data)?)
}
fn difference(a: &Draft, b: &Draft) -> String {
    let mut lines = vec![];
    for (label, x, y) in [
        ("标题", &a.title, &b.title),
        ("作者", &a.author, &b.author),
        ("摘要", &a.digest, &b.digest),
        ("原文", &a.url, &b.url),
        ("品牌", &a.brand, &b.brand),
        ("栏目", &a.section, &b.section),
    ] {
        if x != y {
            lines.push(format!("{label}   {x}  →  {y}"));
        }
    }
    if a.cover != b.cover {
        lines.push(format!("封面   {}  →  {}", a.cover, b.cover));
    }
    if a.media != b.media {
        lines.push(format!(
            "新增素材数   {}  →  {}",
            a.media.len(),
            b.media.len()
        ));
    }
    if a.theme != b.theme || a.preset != b.preset {
        lines.push("模板已变化".into());
    }
    if a.markdown != b.markdown {
        let old: Vec<_> = a.markdown.lines().collect();
        let new: Vec<_> = b.markdown.lines().collect();
        let first = old.iter().zip(&new).take_while(|(x, y)| x == y).count();
        let tail = old[first..]
            .iter()
            .rev()
            .zip(new[first..].iter().rev())
            .take_while(|(x, y)| x == y)
            .count();
        lines.push(format!("正文从第 {} 行开始变化", first + 1));
        for (prefix, rows) in [
            ("−", &old[first..old.len() - tail]),
            ("+", &new[first..new.len() - tail]),
        ] {
            for row in rows {
                lines.push(format!("{prefix} {row}"));
            }
        }
    }
    if lines.is_empty() {
        "与当前副本一致".into()
    } else {
        lines.join("\n")
    }
}
pub fn list(state: &State, ui: &Desktop, id: &str) -> Result<()> {
    let keys = names(&state.drafts, id)?;
    let mut labels = vec![];
    for key in keys {
        let mut parts = key.split('-');
        let stamp = parts.next().context("时间异常")?.parse::<i128>()?;
        let t = OffsetDateTime::from_unix_timestamp_nanos(stamp)?.to_offset(offset!(+8));
        let label = format!(
            "{} {:02}:{:02}:{:02}   {}",
            t.date(),
            t.hour(),
            t.minute(),
            t.second(),
            parts.next().unwrap_or("")
        );
        labels.push(Revision {
            key: key.into(),
            label: label.into(),
        });
    }
    ui.set_versions(model(labels));
    ui.set_history_key("".into());
    ui.set_diff("选择一个历史版本，比较当前副本与所选版本。".into());
    ui.set_restore_ready(false);
    Ok(())
}
pub fn action(state: &mut State, ui: &Desktop, id: &str, op: i32, key: &str) -> Result<()> {
    let doc = state.docs.get_mut(id).context("无本地文章")?;
    match op {
        0 => record(&state.drafts, id, &doc.draft, "手动")?,
        1 => {
            let selected = load(&state.drafts, id, key)?;
            ui.set_diff(difference(&doc.draft, &selected).into());
            ui.set_history_key(key.into());
            ui.set_restore_ready(false);
            return Ok(());
        }
        3 | 4 => {
            for candidate in names(&state.drafts, id)? {
                if op == 4 && !candidate.contains("-恢复前-") {
                    continue;
                }
                let d = load(&state.drafts, id, &candidate)?;
                if d.source == doc.draft.source && d != doc.draft {
                    ui.set_diff(difference(&doc.draft, &d).into());
                    ui.set_history_key(candidate.into());
                    ui.set_restore_ready(false);
                    return Ok(());
                }
            }
            ui.set_history_key("".into());
            ui.set_restore_ready(false);
            ui.set_diff("没有其他可恢复的版本".into());
            return Ok(());
        }
        2 => {
            ensure!(
                key == ui.get_history_key().as_str() && !key.is_empty(),
                "请先比较版本"
            );
            if !ui.get_restore_ready() {
                ui.set_restore_ready(true);
                return Ok(());
            }
            let selected = load(&state.drafts, id, key)?;
            ensure!(selected.source == doc.draft.source, "来源不符");
            let (pictures, cover) = assets::pictures(&state.library, &state.drafts, &selected)?;
            record(&state.drafts, id, &doc.draft, "恢复前")?;
            let old = std::mem::replace(&mut doc.draft, selected);
            if let Err(e) = doc.persist(&state.drafts, id) {
                doc.draft = old;
                return Err(e);
            }
            doc.pictures = pictures;
            doc.cover = cover;
            record(&state.drafts, id, &doc.draft, "恢复")?;
            state.show(ui, ui.get_current() as usize);
            state.update(ui)?;
        }
        _ => (),
    }
    list(state, ui, id)
}
#[test]
fn immutable_history() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let p = dir.path();
    let mut d = Draft {
        title: "一".into(),
        markdown: "A\nB\nC".into(),
        ..Default::default()
    };
    record(p, "TEST", &d, "手动")?;
    let key = names(p, "TEST")?.pop().unwrap();
    let original = load(p, "TEST", &key)?;
    d.title = "二".into();
    d.markdown = "A\n改动\nC".into();
    let diff = difference(&original, &d);
    assert!(diff.contains("− B") && diff.contains("+ 改动") && diff.contains("一  →  二"));
    fs::write(folder(p, "TEST")?.join(&key), b"{}")?;
    assert!(load(p, "TEST", &key).is_err());
    Ok(())
}
