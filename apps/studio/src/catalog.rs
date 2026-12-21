pub use motepress_catalog::*;

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Result;
    use serde_json::json;
    use std::fs;

    #[test]
    fn evidence_is_distinct_from_schedule_and_delivery() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        let plan = json!({"schema":2,"id":"WX-001","title":"<script>probe()</script>",
            "brand":"Demo","author":"Writer","audience":"all",
            "source":"https://example.org/?private=omit","at":"2020-01-01 08:00"});
        fs::create_dir(root.join("schedules"))?;
        fs::write(
            root.join("schedules/WX-001.schedule.json"),
            plan.to_string(),
        )?;
        let dir = root.join("verification/WX-001");
        fs::create_dir_all(&dir)?;
        let mut job = json!({"task":plan,"done":true,"attempts":1,"account":"private-alias"});
        fs::write(dir.join("job.json"), job.to_string())?;
        let catalog = load(root, root)?;
        assert_eq!(catalog.rows[0].state, "待核实");
        assert!(catalog.rows[0].review);
        let html = crate::ui::page(catalog, false);
        for s in ["private-alias", "private=omit", "<script>probe()"] {
            assert!(!html.contains(s));
        }
        let report = dir.join("check-1577837100");
        fs::create_dir(&report)?;
        let mut evidence = json!({
            "checked_at":1577837100,"id":"WX-001","page":{"identity":true,"ok":true},
            "passed":false,"delivery":{"delivered":12,"failed":1}
        });
        let path = report.join("report.json");
        fs::write(&path, evidence.to_string())?;
        assert_eq!(load(root, root)?.rows[0].state, "待核实");
        evidence["plan"] = plan;
        fs::write(path, evidence.to_string())?;
        let c = load(root, root)?;
        assert_eq!(c.rows[0].state, "已核对公开页");
        assert!(c.rows[0].review && c.rows[0].delivery.contains("失败 1"));
        job["task"]["title"] = json!("Different");
        fs::write(dir.join("job.json"), job.to_string())?;
        assert_eq!(load(root, root)?.rows[0].check, "排期不一致");
        Ok(())
    }

    #[test]
    fn invalid_records_and_paths_are_isolated() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        assert!(file(root, "articles/../x").is_err());
        fs::create_dir(root.join("articles"))?;
        fs::write(root.join("articles/invalid.json"), "{")?;
        assert_eq!(load(root, root)?.invalid, 1);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("articles"), root.join("previews"))?;
            assert!(bytes(root, "previews/invalid.json").is_err());
        }
        Ok(())
    }
}
