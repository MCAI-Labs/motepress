use super::*;
use motepress_core::{Article, Metadata, check_id};
use serde::{Deserialize, Serialize};
use std::fs::File;

#[derive(Default, Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Draft {
    pub source: String,
    pub title: String,
    pub author: String,
    pub brand: String,
    pub digest: String,
    pub url: String,
    pub section: String,
    pub markdown: String,
    pub theme: i32,
    #[serde(default)]
    pub preset: designer::Preset,
    #[serde(default)]
    pub media: Vec<String>,
    #[serde(default)]
    pub cover: String,
}
pub fn section(id: &str) -> &'static str {
    match id.split('-').next().unwrap_or_default() {
        "AI" => "AI",
        "RS" => "RS",
        "ER" => "ER",
        "OS" | "创刊篇" => "OS",
        "BRAND" | "品牌故事" => "BRAND",
        _ => "其他",
    }
}
pub fn lock(dir: &Path) -> Result<File> {
    let p = catalog::file(dir, "desktop.lock")?;
    let f = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(p)?;
    f.try_lock().context("此副本目录已打开，请使用现有窗口")?;
    Ok(f)
}
pub(super) fn disk(dir: &Path, id: &str) -> Result<Option<Vec<u8>>> {
    check_id(id)?;
    let path = catalog::file(dir, &format!("{id}.json"))?;
    if !path.try_exists()? {
        return Ok(None);
    }
    ensure!(path.metadata()?.len() < 16 * 1024 * 1024, "oversize copy");
    Ok(Some(fs::read(path)?))
}
impl Document {
    pub fn open(lib: &Path, dir: &Path, id: &str, source: &str, local: bool) -> Result<Self> {
        let stamp = disk(dir, id)?;
        let draft: Option<Draft> = stamp.as_deref().map(serde_json::from_slice).transpose()?;
        let original = draft
            .as_ref()
            .map(|d| d.source.as_str())
            .unwrap_or(if local { id } else { "" });
        let mut article = if original.is_empty() {
            Article {
                schema: 1,
                meta: Metadata::default(),
                markdown: String::new(),
                assets: BTreeMap::new(),
            }
        } else {
            catalog::article(lib, original)?
        };
        let mut draft = if let Some(d) = draft {
            ensure!((0..5).contains(&d.theme), "bad template");
            d
        } else {
            let legacy = catalog::file(dir, &format!("{id}.md"))?;
            let markdown = if legacy.exists() {
                fs::read_to_string(legacy)?
            } else {
                std::mem::take(&mut article.markdown)
            };
            Draft {
                preset: Default::default(),
                source: original.into(),
                media: vec![],
                cover: String::new(),
                title: article.meta.title,
                author: article.meta.author,
                brand: article.meta.brand,
                digest: String::new(),
                url: source.into(),
                section: section(id).into(),
                markdown,
                theme: 1,
            }
        };
        draft.preset.validate()?;
        if draft.cover.is_empty() {
            draft.cover = article.meta.cover.unwrap_or_default();
        }
        let (pictures, cover) = assets::pictures(lib, dir, &draft)?;
        Ok(Self {
            baseline: draft.clone(),
            last_snapshot: None,
            draft,
            stamp,
            pictures,
            cover,
            conflict: false,
        })
    }
    pub fn persist(&mut self, dir: &Path, id: &str) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(&self.draft)?;
        ensure!(bytes.len() < 16 * 1024 * 1024, "oversize");
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(&bytes)?;
        tmp.as_file().sync_all()?;
        let target = catalog::file(dir, &format!("{id}.json"))?;
        if disk(dir, id)? != self.stamp {
            let mut rescue = tempfile::Builder::new()
                .prefix("recovery-")
                .suffix(".backup")
                .tempfile_in(dir)?;
            rescue.write_all(&bytes)?;
            rescue.keep()?;
            self.conflict = true;
            anyhow::bail!("conflict");
        }
        let structural = self.baseline.media != self.draft.media
            || self.baseline.cover != self.draft.cover
            || self.baseline.theme != self.draft.theme
            || self.baseline.preset != self.draft.preset;
        let due = self
            .last_snapshot
            .is_none_or(|t| t.elapsed().as_secs() >= 30);
        if (due || structural)
            && self.baseline != self.draft
            && (!self.baseline.title.is_empty() || self.stamp.is_some())
        {
            history::record(dir, id, &self.baseline, "自动")?;
            self.last_snapshot = Some(std::time::Instant::now());
        }
        if self.stamp.is_some() {
            tmp.persist(target)?;
        } else {
            tmp.persist_noclobber(target)?;
        }
        self.stamp = Some(bytes);
        self.baseline = self.draft.clone();
        self.conflict = false;
        autosave::clear(dir, id)
    }
}
pub fn stats(text: &str) -> String {
    let count = text.chars().filter(|c| !c.is_whitespace()).count();
    let arena = comrak::Arena::new();
    let mut opts = comrak::Options::default();
    opts.extension.autolink = true;
    let doc = comrak::parse_document(&arena, text, &opts);
    let mut links = 0;
    let mut invalid = 0;
    for n in doc.descendants() {
        if let comrak::nodes::NodeValue::Link(l) = &n.data.borrow().value {
            links += 1;
            if !l.url.starts_with('#')
                && !url::Url::parse(&l.url).is_ok_and(|u| {
                    matches!(u.scheme(), "http" | "https" | "mailto")
                        && u.username().is_empty()
                        && u.password().is_none()
                })
            {
                invalid += 1;
            }
        }
    }
    format!(
        "{count} 字   ·   约 {} 分钟   ·   {links} 链接{}",
        count.div_ceil(400).max(1),
        if invalid > 0 {
            format!("  /  {invalid} 异常")
        } else {
            String::new()
        }
    )
}
pub fn filter(ui: &Desktop) {
    let q = ui.get_query().to_lowercase();
    let mut rows: Vec<_> = ui
        .get_stories()
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            let folder = ui.get_folder();
            if folder == "收藏" {
                if !s.favorite || !s.group.is_empty() {
                    return false;
                }
            } else if s.group != folder {
                return false;
            }
            let matches = s.fulltext.contains(&q)
                || s.labels.to_lowercase().contains(&q)
                || format!(
                    "{} {} {} {} {} {}",
                    s.id, s.draft_title, s.section, s.check, s.state, s.channels
                )
                .to_lowercase()
                .contains(&q);
            matches
                && (ui.get_channel() == "全部渠道"
                    || s.channels.contains(ui.get_channel().as_str()))
                && (ui.get_category() == "全部栏目" || s.section == ui.get_category())
                && match ui.get_filter().as_str() {
                    "已排期" => s.state == "已排期",
                    "未排期" => s.at.is_empty(),
                    "待核查" => s.review || s.state == "待核实",
                    "等待验收" => catalog::is_pending_check(&s.check),
                    _ => true,
                }
        })
        .collect();
    match ui.get_order().as_str() {
        "标题" => rows.sort_by_key(|(_, s)| s.draft_title.to_string()),
        "编号" => rows.sort_by_key(|(_, s)| s.id.to_string()),
        "时间倒序" => rows.reverse(),
        _ => (),
    }
    ui.set_matches(model(rows.into_iter().map(|(i, _)| i as i32).collect()));
}
impl State {
    pub fn create(&mut self, ui: &Desktop, id: &str, copy: bool) -> Result<()> {
        check_id(id)?;
        ensure!(
            !self.docs.contains_key(id)
                && !ui.get_stories().iter().any(|s| s.id == id)
                && disk(&self.drafts, id)?.is_none()
                && !catalog::file(&self.drafts, &format!("{id}.md"))?.exists(),
            "duplicate"
        );
        let mut d = Document::open(&self.library, &self.drafts, id, "", false)?;
        if copy {
            let orig = self
                .docs
                .get(
                    ui.get_stories()
                        .row_data(ui.get_current() as usize)
                        .context("no selection")?
                        .id
                        .as_str(),
                )
                .context("missing")?;
            d.draft = orig.draft.clone();
            d.pictures = orig.pictures.clone();
            d.cover = orig.cover.clone();
            d.draft.title.push_str(" · 副本");
            d.draft.url.clear();
        } else {
            d.draft = Draft {
                title: "未命名文章".into(),
                section: section(id).into(),
                theme: 1,
                ..Draft::default()
            };
        }
        d.persist(&self.drafts, id)?;
        self.docs.insert(id.into(), d);
        self.apply(
            ui,
            tasks::load(&self.workspace, &self.library, &self.drafts)?,
        )?;
        let idx = ui
            .get_stories()
            .iter()
            .position(|s| s.id == id)
            .context("missing")?;
        ui.set_page(1);
        self.show(ui, idx);
        ui.set_fields(true);
        Ok(())
    }
    pub fn update(&mut self, ui: &Desktop) -> Result<()> {
        let id = self.stage(ui)?;
        self.docs
            .get_mut(&id)
            .context("missing")?
            .persist(&self.drafts, &id)
    }
    pub fn stage(&mut self, ui: &Desktop) -> Result<String> {
        let i = ui.get_current() as usize;
        let mut s = ui.get_stories().row_data(i).context("missing")?;
        let d = self.docs.get_mut(s.id.as_str()).context("missing")?;
        let draft = &mut d.draft;
        draft.title = ui.get_headline().into();
        draft.author = ui.get_author().into();
        draft.digest = ui.get_digest().into();
        draft.section = ui.get_section().into();
        draft.url = ui.get_source_url().into();
        draft.theme = ui.get_theme();
        draft.preset = designer::Preset::from_ui(ui)?;
        draft.brand = ui.get_brand().into();
        if draft.markdown != ui.get_markdown().as_str() {
            draft.markdown = ui.get_markdown().into();

            ui.set_blocks(model(preview::render(&draft.markdown, &d.pictures)));
            ui.set_stats(stats(&draft.markdown).into());
        }
        s.fulltext = draft.markdown.to_lowercase().into();
        if s.at.is_empty() {
            s.title = draft.title.as_str().into();
        }
        s.draft_title = draft.title.as_str().into();
        s.section = draft.section.as_str().into();
        s.cover = d.cover.clone();
        ui.get_stories().set_row_data(i, s.clone());
        filter(ui);
        Ok(s.id.into())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conflict_and_reopen() -> Result<()> {
        let t = tempfile::tempdir()?;
        let p = t.path();
        let _guard = lock(p)?;
        assert!(lock(p).is_err());
        let mut d = Document::open(p, p, "AI-002", "", false)?;
        d.draft = Draft {
            markdown: "测试".into(),
            ..Draft::default()
        };
        d.persist(p, "AI-002")?;
        let mut second = Document::open(p, p, "AI-002", "", false)?;
        assert_eq!(d.draft, second.draft);
        d.draft.markdown = "second".into();
        d.persist(p, "AI-002")?;
        assert!(second.persist(p, "AI-002").is_err());
        assert_eq!(Document::open(p, p, "AI-002", "", false)?.draft, d.draft);
        assert!(disk(p, "../x").is_err());
        Ok(())
    }
    #[test]
    fn links() {
        assert!(stats("[a](https://example.org) [b](file:///tmp)").contains("1 异常"));
    }
}
