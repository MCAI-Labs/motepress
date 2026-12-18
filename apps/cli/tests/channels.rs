use std::{fs, path::Path, process::Command};

fn run(d: &Path, args: &[&str], ok: bool) -> String {
    let r = Command::new(env!("CARGO_BIN_EXE_motepress"))
        .current_dir(d)
        .env("HOME", d)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        ok,
        r.status.success(),
        "{args:?} {}",
        String::from_utf8_lossy(&r.stderr)
    );
    String::from_utf8(if ok { r.stdout } else { r.stderr }).unwrap()
}
fn fixture() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    for file in ["paper-letter.md", "WX-001.channels.json", "diamond.png"] {
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../examples")
                .join(file),
            d.path().join(file),
        )
        .unwrap();
    }
    d
}
fn apply(d: &Path, cmd: &str) {
    let review = run(d, &[cmd, "WX-001", "--dry-run"], true);
    let token = review.split_whitespace().last().unwrap();
    run(d, &[cmd, "WX-001", "--apply", token], true);
}
fn path(output: &str, ch: &str) -> String {
    output
        .lines()
        .find_map(|s| s.strip_prefix(&format!("{ch} ")))
        .unwrap()
        .into()
}
fn config(d: &Path, k: &str, v: serde_json::Value) {
    let p = d.join("WX-001.channels.json");
    let mut cfg: serde_json::Value = serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
    cfg[k] = v;
    fs::write(p, serde_json::to_vec(&cfg).unwrap()).unwrap();
}

#[test]
fn local_three_channel_lifecycle() {
    let temp = fixture();
    let d = temp.path();
    fs::write(
        d.join("tutorial.md"),
        "## FAQ\n\n[code](example.rs)\n\n```md\n[keep](demo)\n```",
    )
    .unwrap();
    fs::write(d.join("example.rs"), "fn main() {}").unwrap();
    config(d, "tutorial", "tutorial.md".into());
    config(d, "files", serde_json::json!(["example.rs"]));
    let preview = run(d, &["sync", "WX-001", "--dry-run"], true);
    assert!(!d.join(".motepress").exists());
    let built = run(d, &["build", "WX-001", "--all"], true);
    let github = d
        .join(path(&built, "github"))
        .join("notes/lessons/wx-001-demo");
    let readme = fs::read_to_string(github.join("README.md")).unwrap();
    assert!(readme.contains("images/1.png") && github.join("images/1.png").is_file());
    assert!(readme.contains("https://example.org/notes/wx-001/") && readme.contains("## FAQ"));
    assert!(!readme.contains("[[signature]]"));
    assert!(github.join("example.rs").exists());
    let web =
        fs::read_to_string(d.join(path(&built, "zola")).join("content/notes/wx-001.md")).unwrap();
    let meta: toml::Value = toml::from_str(web.split("+++").nth(1).unwrap()).unwrap();
    assert_eq!(meta["extra"]["code"].as_str(), Some("WX-001"));
    assert!(
        web.contains(
            "blob/0123456789abcdef0123456789abcdef01234567/lessons/wx-001-demo/example.rs"
        )
    );
    assert!(web.contains("[keep](demo)"));
    let wx = fs::read_to_string(d.join(path(&built, "wechat")).join("article.json")).unwrap();
    assert!(wx.contains("https://example.org/notes/wx-001/"));
    assert!(!d.join(".motepress/channels/WX-001/HEAD.json").exists());
    let mirror = d.join("mirror");
    fs::create_dir_all(mirror.join("github")).unwrap();
    fs::write(mirror.join("github/obsolete.md"), "stale").unwrap();
    let report = run(d, &["diff", "WX-001", "--against", "mirror"], true);
    assert!(report.contains("- github/obsolete.md") && report.contains("+ wechat/article.json"));
    apply(d, "sync");
    assert!(run(d, &["sync", "WX-001"], true).contains("No changes"));
    let before = run(d, &["status", "WX-001"], true);
    config(d, "wechat_url", "https://mp.weixin.qq.com/s/mock".into());
    let diff = run(d, &["diff", "WX-001"], true);
    assert!(
        diff.contains("= wechat unchanged")
            && diff.contains("~ github/")
            && diff.contains("~ zola/")
    );
    assert!(
        run(
            d,
            &[
                "sync",
                "WX-001",
                "--apply",
                preview.split_whitespace().last().unwrap()
            ],
            false
        )
        .contains("stale")
    );
    apply(d, "sync");
    let after = run(d, &["status", "WX-001"], true);
    assert_eq!(path(&before, "wechat"), path(&after, "wechat"));
    assert_ne!(path(&before, "github"), path(&after, "github"));
    apply(d, "rollback");
    assert_eq!(
        path(&before, "github"),
        path(&run(d, &["status", "WX-001"], true), "github")
    );
    fs::write(github.join("README.md"), "manual change").unwrap();
    assert!(run(d, &["sync", "WX-001", "--dry-run"], false).contains("conflict"));
    assert_eq!(
        fs::read_to_string(github.join("README.md")).unwrap(),
        "manual change"
    );
}

#[test]
fn invalid_inputs_never_promote() {
    for (k, v) in [
        ("lesson", "../escape"),
        ("site", "https://user:pass@example.org/"),
        ("article", "../outside"),
        ("wechat_url", "https://mp.weixin.qq.com/cgi-bin/home"),
    ] {
        let temp = fixture();
        let d = temp.path();
        config(d, k, v.into());
        run(d, &["sync", "WX-001"], false);
        assert!(!d.join(".motepress").exists());
    }
    let temp = fixture();
    let d = temp.path();
    config(
        d,
        "public_lines",
        serde_json::json!({"no longer matches":"new"}),
    );
    assert!(run(d, &["diff", "WX-001"], false).contains("stale"));
    run(d, &["rollback", "WX-001"], false);
}
