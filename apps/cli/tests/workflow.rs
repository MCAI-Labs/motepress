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
