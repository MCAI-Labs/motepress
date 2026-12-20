//! Read shared and per-article schedules without moving jobs or registering agents.
use super::*;
pub fn base(root: &Path, drafts: &Path, id: &str) -> Result<PathBuf> {
    motepress_core::check_id(id)?;
    let local = catalog::file(drafts, &format!("handoffs/{id}"))?;
    if !local.try_exists()? {
        return Ok(root.into());
    }
    let plan = format!("schedules/{id}.schedule.json");
    ensure!(
        catalog::file(&local, &plan)?.is_file(),
        "交接包缺少排期 {id}"
    );
    if catalog::file(root, &plan)?.try_exists()? {
        ensure!(
            catalog::bytes(root, &plan)? == catalog::bytes(&local, &plan)?,
            "同编号排期冲突 {id}"
        );
        let job = format!("verification/{id}/job.json");
        if catalog::file(root, &job)?.try_exists()? {
            ensure!(
                catalog::bytes(root, &job)? == catalog::bytes(&local, &job)?,
                "验收任务冲突 {id}"
            );
            return Ok(root.into());
        }
    }
    Ok(local)
}
pub fn load(root: &Path, library: &Path, drafts: &Path) -> Result<catalog::Catalog> {
    let mut data = catalog::load(root, library)?;
    let dir = catalog::file(drafts, "handoffs")?;
    if !dir.try_exists()? {
        return Ok(data);
    }
    for item in fs::read_dir(dir)? {
        let item = item?;
        let id = item
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("交接目录异常"))?;
        if id == ".DS_Store" {
            continue;
        }
        ensure!(item.file_type()?.is_dir(), "无效交接目录");
        let path = base(root, drafts, &id)?;
        if path == root {
            continue;
        }
        let mut row = catalog::entry(&path, library, id.clone(), &data.now)?;
        row.channels = format!("独立交接 · {}", row.channels);
        data.rows.retain(|r| r.id != id);
        data.rows.push(row);
    }
    data.rows
        .sort_by_key(|r| (r.at.is_empty(), r.at.clone(), r.id.clone()));
    Ok(data)
}
#[test]
fn merge_and_block_conflicts() -> Result<()> {
    let t = tempfile::tempdir()?;
    let root = t.path();
    let d = root.join("copies");
    let p = d.join("handoffs/AI-001/schedules");
    fs::create_dir_all(&p)?;
    fs::create_dir(root.join("schedules"))?;
    let rel = "AI-001.schedule.json";
    let s = root.join("schedules").join(rel);
    fs::write(
        p.join(rel),
        r#"{"schema":2,"id":"AI-001","brand":"Test","title":"Example","author":"Writer","at":"2099-01-01 20:00","audience":"all","source":""}"#,
    )?;
    assert_eq!(load(root, root, &d)?.rows.len(), 1);
    fs::copy(p.join(rel), &s)?;
    assert_eq!(load(root, root, &d)?.rows.len(), 1);
    fs::write(&s, "{}")?;
    assert!(load(root, root, &d).is_err());
    Ok(())
}
