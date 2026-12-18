use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use desk::Draft;
use motepress_core::{Article, Metadata};
use motepress_theme::{THEMES, find};
use motepress_wechat::{Byline, Plan};

fn mobile(html: String, width: i32, dark: bool) -> String {
    let css = format!(
        r#"<style>article{{width:{width}px;max-width:100%;padding:20px}}img{{max-width:100%}}{}</style>"#,
        if dark {
            "body,article{background:#17202c!important;color:#f0f3fa!important;--ink:#f0f3fa;--wash:#28384d;--accent:#ffb781;--paper:#17202c;color-scheme:dark}article :is(header,footer,h1,h2,blockquote){background:#202d3c!important;color:#fff!important}"
        } else {
            ""
        }
    );
    html.replace("</head>", &(css + "</head>"))
}

pub fn generate(
    lib: &Path,
    id: &str,
    d: &Draft,
    avatar: Option<&[u8]>,
    width: i32,
    dark: bool,
    wechat: bool,
) -> Result<String> {
    ensure!([360, 390, 430].contains(&width), "invalid width");
    let mut a = if d.source.is_empty() {
        Article {
            schema: 1,
            meta: Metadata::default(),
            assets: BTreeMap::new(),
            markdown: String::new(),
        }
    } else {
        catalog::article(lib, &d.source)?
    };
    a.meta.id = id.into();
    a.meta.title = d.title.clone();
    a.meta.brand = d.brand.clone();
    a.meta.author = d.author.clone();
    a.markdown = d.markdown.clone();
    a.check()?;
    ensure!(!desk::stats(&d.markdown).contains("异常"), "请检查正文链接");
    if !d.url.is_empty() {
        ensure!(
            url::Url::parse(&d.url).is_ok_and(|u| u.scheme() == "https"
                && u.username().is_empty()
                && u.password().is_none()),
            "原文链接需要 HTTPS"
        );
    }
    if wechat {
        ensure!(
            a.meta.cover.is_some(),
            "微信模拟需要封面，请先用手机预览查看无封面稿件"
        );
        let mut html = Plan::with_byline(
            &a,
            "paper-letter",
            &d.digest,
            &d.url,
            avatar,
            "",
            Byline::Native,
        )?
        .mobile_preview();
        if width != 390 {
            let which = if width == 360 { "small" } else { "large" };
            html = html
                .replace("name=\"size\" checked", "name=\"size\"")
                .replace(
                    &format!("id=\"{which}\""),
                    &format!("id=\"{which}\" checked"),
                );
        }
        if dark {
            html = html
                .replace("name=\"mode\" checked", "name=\"mode\"")
                .replace("id=\"night\"", "id=\"night\" checked");
        }
        return Ok(html);
    }
    let theme = find(THEMES.get(d.theme as usize).context("invalid theme")?.0)?;
    let portrait = avatar.map(|bytes| format!("data:image/jpeg;base64,{}", STANDARD.encode(bytes)));
    a.markdown = a.markdown.replace("[[signature]]", "").replace(
        "[[tutorial]]",
        if d.url.is_empty() {
            ""
        } else {
            "配套教程见原文链接。"
        },
    );
    if !d.url.is_empty() {
        a.markdown
            .push_str(&format!("\n\n[阅读原文](<{}>)", url::Url::parse(&d.url)?));
    }
    let html =
        motepress_render::render_with_portrait(&a, &theme, portrait.as_deref().map(|s| (s, "")))?;
    Ok(mobile(html, width, dark))
}
impl State {
    pub fn export(&self, ui: &Desktop, mode: i32) -> Result<PathBuf> {
        let s = ui
            .get_stories()
            .row_data(ui.get_current() as usize)
            .context("请选择文章")?;
        let doc = self.docs.get(s.id.as_str()).context("无正文")?;
        let html = generate(
            &self.library,
            &s.id,
            &doc.draft,
            self.avatar.as_deref(),
            ui.get_phone_width(),
            ui.get_phone_dark(),
            mode == 2,
        )?;
        let folder = catalog::file(&self.drafts, "exports")?;
        fs::create_dir_all(&folder)?;
        let mut tmp = tempfile::Builder::new()
            .prefix(&format!(
                "{}-{}-",
                s.id,
                if mode == 2 {
                    "wechat"
                } else {
                    THEMES[doc.draft.theme as usize].0
                }
            ))
            .suffix(".html")
            .tempfile_in(folder)?;
        tmp.write_all(html.as_bytes())?;
        let (_, path) = tmp.keep()?;
        if mode != 0 {
            let helper = std::env::current_exe()?.with_file_name("MotePressPreview");
            ensure!(helper.is_file(), "已导出，手机窗口请使用 macOS 应用包");
            let mut child = std::process::Command::new(helper).arg(&path).spawn()?;
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Ok(path)
    }
}
#[test]
fn all_sizes() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let mut d = Draft {
        title: "测试".into(),
        author: "示例".into(),
        markdown: "## 中文\n\n[a](https://example.com)".into(),
        ..Default::default()
    };
    for i in 0..5 {
        d.theme = i;
        for w in [360, 390, 430] {
            for dark in [true, false] {
                let html = generate(temp.path(), "DEMO", &d, None, w, dark, false)?;
                assert!(
                    html.contains(&format!("width:{w}px"))
                        && html.contains("https://example.com")
                        && html.contains("中文")
                );
            }
        }
    }
    d.markdown = "[a](javascript:bad)".into();
    assert!(generate(temp.path(), "DEMO", &d, None, 390, false, false).is_err());
    Ok(())
}
