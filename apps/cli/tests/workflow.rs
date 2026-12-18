use std::{fs, path::Path, process::Command};

fn run(dir: &Path, args: &[&str], ok: bool) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_motepress"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        out.status.success(),
        ok,
        "{args:?} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(if ok { out.stdout } else { out.stderr }).unwrap()
}

#[test]
fn five_offline_previews_survive_source_removal() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    fs::write(d.join("稿件.md"),"---\nid: demo\nauthor: A & B\ncover: p.gif\ntags: [Rust, 中文]\n---\n# 测试\n\n## 图\n\n![图](p.gif)\n\n> 引用\n\n```rust\nlet x=1;\n```\n\n|A|B|\n|-|-|\n|1|2|").unwrap();
    fs::write(d.join("p.gif"),b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;").unwrap();
    run(d, &["import", "稿件.md"], true);
    fs::remove_file(d.join("稿件.md")).unwrap();
    fs::remove_file(d.join("p.gif")).unwrap();
    assert!(run(d, &["validate", "demo"], true).contains("1 assets"));
    let names = run(d, &["themes"], true);
    assert_eq!(names.lines().count(), 5);
    for theme in names.lines().map(|l| l.split_whitespace().next().unwrap()) {
        let p = run(d, &["preview", "demo", "--theme", theme], true);
        let html = fs::read_to_string(d.join(p.trim())).unwrap();
        for s in [
            "A &amp; B",
            "<blockquote>",
            "<table>",
            "language-rust",
            "Rust　·　中文",
            "default-src 'none'",
        ] {
            assert!(html.contains(s), "{s}");
        }
        assert_eq!(html.matches("data:image/gif;base64,").count(), 2);
        assert_eq!(html.matches("<h1>").count(), 1);
    }
}

#[test]
fn validate_is_read_only_and_can_render_directly() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    fs::write(d.join("demo.md"), "\u{feff}# Hello\r\n\r\nHi **Rust**.").unwrap();
    run(d, &["validate", "demo.md"], true);
    assert!(!d.join(".motepress").exists());
    run(d, &["preview", "demo.md", "-o", "my.html"], true);
    assert!(
        fs::read_to_string(d.join("my.html"))
            .unwrap()
            .contains("<strong>Rust</strong>")
    );
    run(d, &["preview", "demo.md", "-o", "my.html"], false);
    run(d, &["preview", "demo.md", "-o", "demo.md"], false);
    run(d, &["preview", "demo.md", "--theme", "../bad"], false);
}

#[test]
fn import_is_scoped_and_replacement_explicit() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    fs::write(d.join("x.md"), "# Hello\n\nv1").unwrap();
    run(
        d,
        &["--workspace", "one", "import", "x.md", "--id", "A"],
        true,
    );
    fs::write(d.join("x.md"), "# Hello\n\nv2").unwrap();
    run(d, &["--workspace", "two", "validate", "A"], false);
    run(
        d,
        &["--workspace", "one", "import", "x.md", "--id", "A"],
        false,
    );
    let read = || fs::read_to_string(d.join("one/articles/A.json")).unwrap();
    assert!(read().contains("v1"));
    run(
        d,
        &[
            "--workspace",
            "one",
            "import",
            "x.md",
            "--id",
            "A",
            "--replace",
            "--author",
            "皮哥",
        ],
        true,
    );
    assert!(read().contains("皮哥") && read().contains("v2"));
}

#[test]
fn invalid_inputs_leave_no_snapshot() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    for bad in [
        "# Title",
        "no heading",
        "---\nid: ../bad\n---\n# Title\n\na",
        "---\ninvalid",
        "# X\n\n![](missing.png)",
        "# X\n\n![](https://example.org/a.jpg)",
        "# X\n\n![](../outside.jpg)",
        "# X\n\n<script>alert(1)</script>",
        "# X\n\n[bad](javascript:alert)",
    ] {
        fs::write(d.join("x.md"), bad).unwrap();
        run(d, &["import", "x.md"], false);
    }
    assert!(!d.join(".motepress").exists());
}

#[cfg(unix)]
#[test]
fn symlink_outside_article_is_rejected() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    fs::create_dir(d.join("sub")).unwrap();
    fs::write(d.join("private"), b"GIF89a").unwrap();
    std::os::unix::fs::symlink(d.join("private"), d.join("sub/f.gif")).unwrap();
    fs::write(d.join("sub/x.md"), "# X\n\n![](f.gif)").unwrap();
    assert!(run(d, &["validate", "sub/x.md"], false).contains("outside"));
}

#[test]
fn offline_editorial_checklist_and_remote_guards() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    fs::write(
        d.join("demo.md"),
        include_str!("../../../examples/wechat.md").replace("WX-DEMO", "AI-123"),
    )
    .unwrap();
    fs::write(
        d.join("diamond.png"),
        include_bytes!("../../../examples/diamond.png"),
    )
    .unwrap();
    run(
        d,
        &[
            "draft",
            "demo.md",
            "--creation-source",
            "ai",
            "--comments",
            "fans",
        ],
        true,
    );
    let path = d.join(".motepress/previews/AI-123-paper-letter-wechat.checklist.md");
    let text = fs::read_to_string(&path).unwrap();
    for expected in [
        "离线预览",
        "含 AI 生成内容",
        "原创声明",
        "AI 编程实战",
        "仅关注者",
        "后台手动选择",
    ] {
        assert!(text.contains(expected));
    }
    run(
        d,
        &[
            "draft",
            "demo.md",
            "--collection",
            "自定义",
            "--creation-source",
            "human",
        ],
        true,
    );
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("自定义") && text.contains("人工创作"));
    for flags in [
        vec!["--apply-comments", "--comments", "all"],
        vec!["--review"],
        vec!["--save", "--review"],
        vec!["--comments", "bad"],
        vec!["--creation-source", "bad"],
    ] {
        let mut args = vec!["draft", "demo.md"];
        args.extend(flags);
        run(d, &args, false);
    }
    assert!(!d.join(".motepress/wechat").exists());
}

#[test]
fn portrait_is_local_scoped_and_precedes_the_body() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let config = root.join(".config/motepress");
    fs::create_dir_all(&config).unwrap();
    let pic = include_bytes!("../../../examples/diamond.png");
    fs::write(config.join("avatar.jpg"), pic).unwrap();
    fs::write(root.join("diamond.png"), pic).unwrap();
    fs::write(
        config.join("paper-letter.json"),
        r#"{"brand":"示例编辑部","author":"示例作者","bio":"A & B <check>"}"#,
    )
    .unwrap();
    let md = include_str!("../../../examples/wechat.md");
    let render = |command: &str, theme: &str, article: &str| {
        fs::write(root.join("demo.md"), article).unwrap();
        let status = Command::new(env!("CARGO_BIN_EXE_motepress"))
            .current_dir(root)
            .env("HOME", root)
            .args([command, "demo.md", "--theme", theme])
            .output()
            .unwrap();
        assert!(status.status.success());
        let suffix = if command == "draft" { "-wechat" } else { "" };
        fs::read_to_string(root.join(format!(".motepress/previews/WX-DEMO-{theme}{suffix}.html")))
            .unwrap()
    };
    for cmd in ["draft", "preview"] {
        let h = render(cmd, "paper-letter", md);
        assert_eq!(h.matches("border-radius:50%").count(), 1);
        assert!(!h.contains("</h1><p>示例作者</p>"));
        assert!(h.contains("A &amp; B &lt;check&gt;"));
        assert!(h.find("示例作者｜示例编辑部").unwrap() < h.find("见字如面").unwrap());
        for other in [
            md.replace("示例作者", "同事"),
            md.replace("示例编辑部", "其他品牌"),
        ] {
            assert!(!render(cmd, "paper-letter", &other).contains("A &amp; B"));
        }
        assert!(!render(cmd, "blue-lab", md).contains("A &amp; B"));
    }
}

#[test]
fn native_author_is_a_paper_letter_layout_option_only() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("demo.md"),
        include_str!("../../../examples/wechat.md"),
    )
    .unwrap();
    fs::write(
        root.join("diamond.png"),
        include_bytes!("../../../examples/diamond.png"),
    )
    .unwrap();
    let args = ["draft", "demo.md", "--native-author"];
    run(root, &args, true);
    let h = fs::read_to_string(root.join(".motepress/previews/WX-DEMO-paper-letter-wechat.html"))
        .unwrap();
    assert_eq!(h.matches("示例作者").count(), 1);
    assert!(h.contains("示例编辑部"));
    run(
        root,
        &["draft", "demo.md", "--native-author", "--theme", "blue-lab"],
        false,
    );
    assert!(!root.join(".motepress/wechat").exists());
}

#[test]
fn chrome_handoff_is_minimal_and_bound_to_profile() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    fs::write(
        d.join("demo.md"),
        include_str!("../../../examples/wechat.md"),
    )
    .unwrap();
    fs::write(
        d.join("diamond.png"),
        include_bytes!("../../../examples/diamond.png"),
    )
    .unwrap();
    let config = d.join("prefs.json");
    fs::write(&config,r#"{"account":"demo","brand":"示例编辑部","author":"示例作者","collections":{"WX":"默认","WX-DEMO":"专栏"}}"#).unwrap();
    let args = [
        "draft",
        "demo.md",
        "--preferences",
        "prefs.json",
        "--handoff",
        "--original",
        "--allow-reprint",
        "--creation-source",
        "ai",
    ];
    assert!(run(d, &args, true).contains("Offline"));
    let task: serde_json::Value = serde_json::from_slice(
        &fs::read(d.join(".motepress/previews/WX-DEMO-paper-letter-wechat.task.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(task["collection"], "专栏");
    assert_eq!(task["allow_reprint"], true);
    assert_eq!(task["creation_source"], "ai");
    assert_eq!(task.as_object().unwrap().len(), 9);
    assert!(task.get("account").is_none());
    fs::write(
        config,
        r#"{"account":"demo","brand":"其他","author":"示例作者"}"#,
    )
    .unwrap();
    run(d, &args, false);
    run(d, &["draft", "demo.md", "--apply-revision", "wrong"], false);
    run(
        d,
        &[
            "draft",
            "demo.md",
            "--sync-check",
            "--save",
            "--account",
            "a",
            "--expect-draft",
            "b",
        ],
        false,
    );
}

#[test]
fn mobile_controls_stay_offline_and_out_of_drafts() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    fs::write(
        d.join("demo.md"),
        include_str!("../../../examples/wechat.md"),
    )
    .unwrap();
    fs::write(
        d.join("diamond.png"),
        include_bytes!("../../../examples/diamond.png"),
    )
    .unwrap();
    assert!(run(d, &["draft", "demo.md", "--mobile"], true).contains("Offline"));
    let base = d.join(".motepress/previews/WX-DEMO-paper-letter-wechat.html");
    let mobile = fs::read_to_string(base.with_extension("mobile.html")).unwrap();
    for label in [
        "360",
        "390",
        "430",
        "浅色",
        "深色",
        "data:image/",
        "default-src 'none'",
        "给读者的第一封信",
    ] {
        assert!(mobile.contains(label));
    }
    assert!(!mobile.contains("<script"));
    assert!(!fs::read_to_string(base).unwrap().contains("<fieldset"));
}

#[test]
fn batch_isolates_failures_and_retries_only_selected_rows() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    let path = d.join("batch.json");
    let manifest = include_str!("../../../examples/wechat-batch.json");
    fs::write(&path, manifest).unwrap();
    fs::write(
        d.join("paper-letter.md"),
        include_str!("../../../examples/paper-letter.md"),
    )
    .unwrap();
    fs::write(
        d.join("diamond.png"),
        include_bytes!("../../../examples/diamond.png"),
    )
    .unwrap();
    let args = ["batch", "batch.json"];
    assert!(run(d, &args, false).contains("1 failed"));
    let report = fs::read_dir(d.join(".motepress/reports"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().unwrap() == "json")
        .unwrap();
    let bytes = fs::read(&report).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(value["complete"], true);
    assert_eq!(value["items"][0]["status"], "failed");
    assert_eq!(value["items"][1]["status"], "offline");
    assert!(!value.to_string().contains("一封写给周末"));
    fs::write(
        d.join("wechat.md"),
        include_str!("../../../examples/wechat.md"),
    )
    .unwrap();
    let retry = run(
        d,
        &[
            "batch",
            "batch.json",
            "--retry-failed",
            report.to_str().unwrap(),
        ],
        true,
    );
    assert!(retry.contains("WX-DEMO") && !retry.contains("WX-001"));
    assert_eq!(fs::read(&report).unwrap(), bytes);
    assert!(!d.join(".motepress/wechat").exists());
    run(
        d,
        &["batch", "batch.json", "--check", "--account", "other"],
        false,
    );
    run(
        d,
        &[
            "batch",
            "batch.json",
            "--check",
            "--account",
            "demo",
            "--apply",
            report.to_str().unwrap(),
        ],
        false,
    );
    run(d, &["batch", "batch.json", "--retries", "4"], false);
    fs::write(path, manifest.replace("WX-001", "WX-DEMO")).unwrap();
    assert!(run(d, &args, false).contains("duplicate article ID"));
}

#[test]
fn local_schedule_guards_and_archive() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    let md = include_str!("../../../examples/wechat.md");
    fs::write(d.join("story.md"), md).unwrap();
    fs::write(
        d.join("diamond.png"),
        include_bytes!("../../../examples/diamond.png"),
    )
    .unwrap();
    let plan = [
        "schedule",
        "plan",
        "story.md",
        "--at",
        "2099-12-01 20:00",
        "--notify",
        "--audience",
        "all",
    ];
    for date in ["2000-12-01 20:00", "2099-02-29 20:00", "2099-12-01 24:00"] {
        let mut bad = plan;
        bad[4] = date;
        run(d, &bad, false);
    }
    run(d, &plan[..6], false);
    run(d, &plan, true);
    run(d, &plan, false);
    run(d, &["schedule", "check", "story.md"], true);
    let path = d.join(".motepress/schedules/WX-DEMO.schedule.json");
    let task = fs::read_to_string(&path).unwrap();
    assert!(!task.contains("data:image") && !task.contains("见字如面"));
    assert!(run(d, &["schedule", "list"], true).contains("local only"));
    fs::write(d.join("story.md"), format!("{md}\n修改正文")).unwrap();
    run(d, &["schedule", "check", "story.md"], false);
    run(d, &["schedule", "cancel", "WX-DEMO"], false);
    assert!(path.exists());
    run(d, &["schedule", "cancel", "WX-DEMO", "--local-only"], true);
    assert!(!path.exists());
    let mut group = plan;
    group[7] = "group:示例用户";
    run(d, &group, true);
}
