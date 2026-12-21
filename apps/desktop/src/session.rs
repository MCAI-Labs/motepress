//! Only navigation state lives here. Manuscripts use the separate autosave journal.
use super::*;
use serde::{Deserialize, Serialize};
use slint::SharedString;
#[derive(Default, Serialize, Deserialize, PartialEq, Debug)]
pub(super) struct Session {
    pub open: Vec<String>,
    pub active: String,
    pub pinned: usize,
    pub positions: BTreeMap<String, (f32, i32, i32)>,
}
impl Session {
    pub fn read(path: &Path, valid: impl Fn(&str) -> bool) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let mut s: Self = serde_json::from_slice(&fs::read(path)?)?;
        let mut seen = std::collections::BTreeSet::new();
        let mut pinned = 0;
        s.open = std::mem::take(&mut s.open)
            .into_iter()
            .enumerate()
            .filter_map(|(i, id)| {
                if valid(&id) && seen.insert(id.clone()) {
                    pinned += usize::from(i < s.pinned);
                    Some(id)
                } else {
                    None
                }
            })
            .collect();
        s.pinned = pinned;
        if !seen.contains(&s.active) {
            s.active = s.open.first().cloned().unwrap_or_default()
        }
        s.positions.retain(|k, _| seen.contains(k));
        Ok(s)
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        let dir = path.parent().context("session path")?;
        fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut tmp, self)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        Ok(())
    }
    pub fn ids(&self) -> Vec<SharedString> {
        self.open.iter().map(|v| v.as_str().into()).collect()
    }
}
#[test]
fn reopen_after_exit() -> Result<()> {
    let d = tempfile::tempdir()?;
    let path = d.path().join("state");
    let mut s = Session {
        open: vec!["missing".into(), "甲".into(), "乙".into(), "甲".into()],
        active: "乙".into(),
        pinned: 2,
        ..Default::default()
    };
    s.positions.insert("乙".into(), (0.3, 7, 3));
    s.save(&path)?;
    let restored = Session::read(&path, |id| id != "missing")?;
    assert_eq!(restored.open, ["甲", "乙"]);
    assert_eq!(restored.pinned, 1);
    assert_eq!(restored.positions[&restored.active], (0.3, 7, 3));
    fs::write(&path, "{")?;
    assert!(Session::read(&path, |_| true).is_err());
    Ok(())
}
