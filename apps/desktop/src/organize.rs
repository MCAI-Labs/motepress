//! Private library metadata never travels in channel exports.
use super::*;
#[derive(Default, serde::Serialize, serde::Deserialize, Clone)]
struct Mark {
    #[serde(default)]
    favorite: bool,
    #[serde(default)]
    shelf: String,
    group: String,
    tags: String,
    related: String,
}
type Index = BTreeMap<String, Mark>;
fn index(dir: &Path) -> Result<Index> {
    let path = catalog::file(dir, "library/labels.json")?;
    if !path.try_exists()? {
        return Ok(Index::new());
    }
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}
pub fn decorate(dir: &Path, rows: &mut [Story]) -> Result<()> {
    let marks = index(dir)?;
    for s in rows {
        if let Some(m) = marks.get(s.id.as_str()) {
            s.favorite = m.favorite;
            s.shelf = m.shelf.as_str().into();
            s.group = m.group.as_str().into();
            s.labels = format!(
                "{}{}  {}  {}",
                if m.favorite { "★ " } else { "" },
                m.shelf,
                m.tags,
                if m.related.is_empty() {
                    String::new()
                } else {
                    format!("关联 {}", m.related)
                }
            )
            .into();
        }
    }
    Ok(())
}
fn update(ui: &Desktop, state: &State, op: i32) -> Result<()> {
    let mut marks = index(&state.drafts)?;
    let rows = ui.get_stories();
    let ids = ui.get_batch_ids().to_string();
    let selected: Vec<_> = ids.split_whitespace().collect();
    ensure!(!selected.is_empty(), "请填写文章编号，多个用空格隔开");
    for id in selected {
        let row = rows
            .iter()
            .find(|s| s.local && s.id == id)
            .context("编号不是本地文章")?;
        let m = marks.entry(id.into()).or_default();
        match op {
            0 => m.group.clear(),
            1 | 2 => {
                ensure!(
                    row.at.is_empty() || row.can_recheck,
                    "待发布或待验收的文章不能隐藏"
                );
                m.group = if op == 1 { "归档" } else { "回收站" }.into()
            }
            3 => m.tags = ui.get_mark_text().trim().into(),
            4 => {
                let other = ui.get_mark_text();
                ensure!(
                    other.is_empty() || rows.iter().any(|r| r.id == other && r.id != id),
                    "请填写另一篇文章的编号"
                );
                m.related = other.to_string()
            }
            5 | 6 => m.favorite = op == 5,
            7 => {
                let field = ui.get_mark_text();
                let name = field.trim();
                ensure!(
                    name.chars().count() <= 32 && !name.contains(['/', '\\', '\n']),
                    "文件夹名称无效"
                );
                m.shelf = name.into();
            }
            _ => anyhow::bail!("未知操作"),
        }
    }
    let folder = catalog::file(&state.drafts, "library")?;
    fs::create_dir_all(&folder)?;
    let mut tmp = tempfile::NamedTempFile::new_in(folder)?;
    serde_json::to_writer(&mut tmp, &marks)?;
    tmp.as_file().sync_all()?;
    tmp.persist(catalog::file(&state.drafts, "library/labels.json")?)?;
    Ok(())
}
pub fn connect(ui: &Desktop, state: Rc<RefCell<State>>) {
    let weak = ui.as_weak();
    ui.on_organize(move |op| {
        let ui = weak.unwrap();
        let msg = match update(&ui, &state.borrow(), op) {
            Ok(()) => {
                ui.invoke_refresh();
                ui.set_batch_ids("".into());
                "已保存 · 只影响文章库分类".into()
            }
            Err(e) => e.to_string(),
        };
        ui.set_library_note(msg.into());
    });
    ui.on_highlighted(|text| {
        let mut fence = false;
        model(
            text.split('\n')
                .map(|body| {
                    let t = body.trim_start();
                    let kind = if t.starts_with("```") || t.starts_with("~~~") {
                        fence = !fence;
                        2
                    } else if fence || t.starts_with('|') {
                        2
                    } else if t.starts_with('#') || t.starts_with("![") {
                        1
                    } else if t.starts_with('>')
                        || t.starts_with("- ")
                        || t.starts_with("* ")
                        || t.split_once(". ")
                            .is_some_and(|(n, _)| n.parse::<usize>().is_ok())
                    {
                        3
                    } else {
                        0
                    };
                    Block {
                        body: body.into(),
                        tokens: if fence
                            && body.len() < 160
                            && !t.starts_with("```")
                            && !t.starts_with("~~~")
                        {
                            assist::tokens(body)
                        } else {
                            Default::default()
                        },
                        kind,
                        ..Default::default()
                    }
                })
                .collect(),
        )
    });
    ui.on_outline(|text| {
        model(
            std::iter::once("文章大纲".into())
                .chain(outline(&text).into_iter().map(|(_, s)| s.into()))
                .collect(),
        )
    });
    ui.on_locate(|text, i| {
        outline(&text)
            .get(i as usize)
            .map_or(0, |(off, _)| *off as i32)
    });
    ui.on_find_text(|text, needle, start| {
        if needle.is_empty() {
            return -1;
        }
        text.get(start as usize..)
            .and_then(|s| s.find(needle.as_str()))
            .map(|i| i + start as usize)
            .or_else(|| text.find(needle.as_str()))
            .map_or(-1, |i| i as i32)
    });
    ui.on_bytes_len(|t| t.len() as i32);
    ui.on_replace_text(|text, a, b| {
        if a.is_empty() {
            text
        } else {
            text.replace(a.as_str(), &b).into()
        }
    });
}
fn outline(text: &str) -> Vec<(usize, String)> {
    let arena = comrak::Arena::new();
    let tree = comrak::parse_document(&arena, text, &Default::default());
    let mut starts = vec![0];
    starts.extend(text.match_indices('\n').map(|(n, _)| n + 1));
    tree.descendants()
        .filter_map(|node| {
            let data = node.data.borrow();
            if let comrak::nodes::NodeValue::Heading(_) = data.value {
                let pos = *starts.get(data.sourcepos.start.line - 1)?;
                Some((pos, text[pos..].lines().next()?.trim().into()))
            } else {
                None
            }
        })
        .collect()
}
#[test]
fn outline_ignores_code() {
    let md = "# 文\n```\n# 假\n```\n## 真";
    let a = outline(md);
    assert_eq!(a.len(), 2);
    assert_eq!(&md[a[1].0..], "## 真");
}
