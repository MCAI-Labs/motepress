//! Generate a standalone, script-free HTML document.
use anyhow::{Context, Result};
use motepress_core::Article;
use motepress_theme::Theme;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn render(article: &Article, theme: &Theme) -> Result<String> {
    render_with_portrait(article, theme, None)
}
pub fn render_with_portrait(
    article: &Article,
    theme: &Theme,
    portrait: Option<(&str, &str)>,
) -> Result<String> {
    let body = motepress_content::body_html(article)?;
    let m = &article.meta;
    let title = esc(&m.title);
    let lang = if m.language.is_empty() {
        "zh-CN".to_owned()
    } else {
        esc(&m.language)
    };
    let cover = if let Some(key) = &m.cover {
        let uri = article.assets.get(key).context("missing cover")?;
        format!(r#"<img alt="{title}" src="{}">"#, esc(uri))
    } else {
        String::new()
    };
    let Theme {
        name,
        label,
        ink,
        paper,
        accent,
        wash,
        code,
        style,
        portrait_header,
        ..
    } = theme;
    let css = include_str!("base.css");
    let author = if let (true, Some((uri, bio))) = (*portrait_header, portrait) {
        motepress_theme::byline(&m.author, &m.brand, bio, uri, "inherit", None)
    } else {
        format!("<div>{}</div>", esc(&m.author))
    };
    let id = esc(&m.id);
    let tags = esc(&m.tags.join("　·　"));
    Ok(format!(
        r#"<!doctype html>
<html lang="{lang}"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'">
<title>{title}</title>
<style>:root{{--ink:{ink};--paper:{paper};--accent:{accent};--wash:{wash};--code:{code}}}
{css}
{style}</style></head>
<body><article>
<header><small>{label}　/　{id}</small><h1>{title}</h1>{author}</header>
{cover}{body}
<footer><small>{tags}</small><div>MotePress　/　{name}</div></footer>
</article></body></html>"#
    ))
}
