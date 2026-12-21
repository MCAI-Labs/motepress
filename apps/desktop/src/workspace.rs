use super::*;

fn settings() -> Option<PathBuf> {
    if cfg!(windows) {
        return std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("MotePress/Desktop"));
    }
    let home = PathBuf::from(std::env::var_os("HOME")?);
    if cfg!(target_os = "macos") {
        return Some(home.join("Library/Application Support/MotePress/Desktop"));
    }
    Some(
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".config"))
            .join("motepress/Desktop"),
    )
}

pub fn configure(ui: &Desktop, state: &State, profile: Option<&Path>, verify: bool) -> Result<()> {
    ui.set_locations(model(
        [&state.workspace, &state.library, &state.drafts]
            .map(|p| p.display().to_string().into())
            .to_vec(),
    ));
    let Some(dir) = settings() else {
        return Ok(());
    };

    let file = dir.join("recent.json");
    let mut paths: Vec<PathBuf> = if verify {
        vec![]
    } else {
        fs::read(&file)
            .ok()
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_default()
    };
    paths.retain(|p| p.is_file());
    if !verify && let Some(p) = profile {
        let p = p.canonicalize()?;
        paths.retain(|path| path != &p);
        paths.insert(0, p);
        paths.truncate(5);
        fs::create_dir_all(&dir)?;
        let mut temp = tempfile::NamedTempFile::new_in(&dir)?;
        temp.write_all(&serde_json::to_vec(&paths)?)?;
        temp.persist(file)?;
    }
    ui.set_recent(model(
        paths
            .iter()
            .map(|p| p.display().to_string().into())
            .collect(),
    ));
    let weak = ui.as_weak();
    ui.on_open_profile(move |index| {
        let ui = weak.unwrap();
        let result = if verify {
            Err(anyhow::anyhow!("验证时不切换工作区"))
        } else {
            open_profile(&paths, index, ui.get_profile_path().trim())
        };
        ui.set_status(match result {
            Ok(_) => "正在新窗口打开工作区".into(),
            Err(e) => format!("未切换 · {e}").into(),
        });
    });
    Ok(())
}

fn open_profile(paths: &[PathBuf], index: i32, manual: &str) -> Result<()> {
    let path = if index < 0 && !manual.is_empty() {
        let path = PathBuf::from(manual);
        ensure!(path.is_absolute(), "请填写工作区配置的绝对路径");
        path
    } else if index < 0 {
        ensure!(cfg!(target_os = "macos"), "请填写 JSON 配置的绝对路径");
        let script = r#"POSIX path of (choose file with prompt "选择 MotePress 工作区 JSON" of type {"public.json"})"#;
        let out = std::process::Command::new("/usr/bin/osascript")
            .args(["-e", script])
            .output()?;
        ensure!(out.status.success(), "取消选择");
        PathBuf::from(String::from_utf8(out.stdout)?.trim())
    } else {
        paths.get(index as usize).context("无此工作区")?.clone()
    };
    let p = Profile::read(&path)?;
    ensure!(p.library.is_dir() && p.workspace.is_dir(), "工作区目录无效");
    check_output(
        &p.drafts,
        &p.workspace.canonicalize()?,
        &p.library.canonicalize()?,
    )?;
    if p.drafts.is_dir() {
        let _guard = desk::lock(&p.drafts)?;
    }
    let mut child = std::process::Command::new(std::env::current_exe()?)
        .arg("--profile")
        .arg(path)
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
