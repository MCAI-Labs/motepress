//! Disposable navigation and draft copies. Never inherit channel bindings or agents.
use super::*;

pub fn snapshot(source: &Path) -> Result<tempfile::TempDir> {
    let target = tempfile::Builder::new()
        .prefix("motepress-scratch-")
        .tempdir()?;
    if !source.try_exists()? {
        return Ok(target);
    }
    ensure!(source.is_dir() && !source.is_symlink(), "副本目录异常");
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !(name.ends_with(".json") || name.ends_with(".md")) {
            continue;
        }
        let path = catalog::file(source, &name)?;
        ensure!(
            entry.file_type()?.is_file() && entry.metadata()?.len() < 16 * 1024 * 1024,
            "副本文件异常"
        );
        let content = fs::read(&path)?;
        if name.ends_with(".json") {
            let draft: desk::Draft = serde_json::from_slice(&content)?;
            for key in draft
                .media
                .iter()
                .chain([&draft.cover])
                .filter(|k| k.starts_with("img-"))
            {
                let _ = assets::uri(source, key)?;
                let dir = target.path().join("assets");
                fs::create_dir_all(&dir)?;
                fs::copy(
                    catalog::file(source, &format!("assets/{key}"))?,
                    catalog::file(&dir, key)?,
                )?;
            }
        }
        fs::write(target.path().join(name), content)?;
    }
    Ok(target)
}

pub fn reader(ui: &Desktop, state: State) -> Result<()> {
    // No editor, mutation callbacks, history recovery, or external actions.
    let reader = Reader::new()?;
    let mut items = vec![];
    for story in ui.get_stories().iter() {
        if let Some(doc) = state.docs.get(story.id.as_str()) {
            items.push(Reading {
                name: format!("{}  {}", story.id, doc.draft.title).into(),
                body: doc.draft.markdown.as_str().into(),
                info: format!("{}   {}   {}", story.at, story.check, story.details).into(),
            });
        }
    }
    reader.set_items(model(items));
    reader.run()?;
    Ok(())
}

pub fn launch(state: &State, read_only: bool) -> Result<()> {
    let mut child = std::process::Command::new(std::env::current_exe()?)
        .arg(if read_only {
            "--read-only"
        } else {
            "--sandbox"
        })
        .arg("--workspace")
        .arg(&state.workspace)
        .arg("--library")
        .arg(&state.library)
        .arg("--drafts")
        .arg(&state.drafts)
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[test]
fn scratch_never_inherits_credentials_or_lock() -> Result<()> {
    let home = tempfile::tempdir()?;
    let dir = home.path();
    fs::create_dir(dir.join("settings"))?;
    fs::write(dir.join("settings/account.json"), b"dummy")?;
    fs::write(dir.join("NOTE.md"), "原文")?;
    let _guard = desk::lock(dir)?;
    let temp = snapshot(dir)?;
    let path = temp.path().to_owned();
    assert!(!path.join("settings").exists() && !path.join("desktop.lock").exists());
    assert_eq!(fs::read_to_string(path.join("NOTE.md"))?, "原文");
    fs::write(path.join("NOTE.md"), "临时")?;
    drop(temp);
    assert!(!path.exists());
    assert_eq!(fs::read_to_string(dir.join("NOTE.md"))?, "原文");
    Ok(())
}

#[test]
fn isolated_invocations_cannot_start_a_collector() {
    for mode in ["--sandbox", "--read-only"] {
        assert!(
            Args::try_parse_from([
                "tool",
                mode,
                "--collect-daily",
                "--workspace",
                "a",
                "--drafts",
                "b"
            ])
            .is_err()
        );
        assert!(Args::try_parse_from(["tool", mode, "--verify-ui", "a"]).is_err());
    }
}
