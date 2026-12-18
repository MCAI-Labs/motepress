//! Trusted themes are bundled into the executable. No downloaded styles.
use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    #[serde(default)]
    pub portrait_header: bool,
    #[serde(default)]
    pub tutorial_footer: Option<String>,
    pub name: String,
    pub label: String,
    pub ink: String,
    pub paper: String,
    pub accent: String,
    pub wash: String,
    pub code: String,
    pub style: String,
    /// Only for the standalone WeChat preview, never sent in a draft.
    #[serde(default)]
    pub preview_css: String,
}

macro_rules! themes {
    ($($id:literal),+) => {
        pub const THEMES:&[(&str,&str)] = &[$(($id,include_str!(concat!("../../../themes/",$id,"/theme.toml")))),+];
    };
}
themes!(
    "blue-lab",
    "paper-letter",
    "terminal-night",
    "jade-minimal",
    "comic-story"
);

pub fn find(id: &str) -> Result<Theme> {
    let (_, source) = THEMES
        .iter()
        .find(|(key, _)| *key == id)
        .context("unknown theme, run motepress themes")?;
    Ok(toml::from_str(source)?)
}

/// Shared inline signature for local editions and the WeChat editor.
pub fn byline(
    author: &str,
    brand: &str,
    bio: &str,
    src: &str,
    accent: &str,
    issue: Option<&str>,
) -> String {
    fn esc(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    }
    let name = esc(author);
    let heading = if name.is_empty() {
        esc(brand)
    } else if brand.trim().is_empty() {
        name.clone()
    } else {
        format!("{name}｜{}", esc(brand))
    };
    let (muted, secondary) = if accent == "inherit" {
        ("inherit", "inherit")
    } else {
        ("#896549", "#765840")
    };
    let number=issue.map(|id|format!(r#"<span style="display:inline-block;font-size:12px;color:{muted};font-weight:normal;margin-left:10px">{}</span>"#,esc(id))).unwrap_or_default();
    let detail = if bio.trim().is_empty() {
        String::new()
    } else {
        format!(
            r#"<section style="font-size:13px;line-height:1.65;color:{secondary};margin-top:3px">{}</section>"#,
            esc(bio)
        )
    };
    format!(
        r#"<section style="display:flex;align-items:center;text-align:left;border-top:1px solid #b89977;border-bottom:1px solid #ddcbb5;padding:16px 0;margin:0 0 22px"><section style="width:48px;flex:0 0 48px;margin-right:13px"><img src="{}" alt="{name}" style="display:block;width:48px;height:48px;border-radius:50%;object-fit:cover;margin:0"></section><section style="flex:1;min-width:0;overflow-wrap:anywhere"><section style="font-size:17px;line-height:1.5;font-weight:bold;color:{accent}">{heading}{number}</section>{detail}</section></section>"#,
        esc(src)
    )
}
