use anyhow::{Context, Result, ensure};
use motepress_core::Article;
use std::{
    fs,
    path::{Path, PathBuf},
};

fn image(path: &Path) -> Result<Vec<u8>> {
    let info = fs::metadata(path)?;
    ensure!(
        info.is_file() && info.len() <= 10 * 1024 * 1024,
        "invalid portrait or over 10 MiB"
    );
    Ok(fs::read(path)?)
}

pub fn resolve(
    article: &Article,
    theme: &str,
    explicit: Option<&Path>,
) -> Result<(Option<Vec<u8>>, String)> {
    let fallback = || Ok((explicit.map(image).transpose()?, String::new()));
    if theme != "paper-letter" {
        return fallback();
    }
    let Some(root) = std::env::var_os("HOME").filter(|v| !v.is_empty()) else {
        return fallback();
    };
    let dir = PathBuf::from(root).join(".config/motepress");
    let file = dir.join("paper-letter.json");
    if !file.try_exists()? {
        return fallback();
    }
    let config: serde_json::Value =
        serde_json::from_slice(&fs::read(file)?).context("invalid paper-letter.json")?;
    let m = &article.meta;
    if m.author.trim().is_empty()
        || m.brand.trim().is_empty()
        || config["author"] != m.author
        || config["brand"] != m.brand
    {
        return fallback();
    }
    let bio = config["bio"].as_str().context("expected bio string")?;
    ensure!(
        bio.chars().count() <= 80 && !bio.contains(char::is_control),
        "invalid bio"
    );
    Ok((
        Some(image(explicit.unwrap_or(&dir.join("avatar.jpg")))?),
        bio.to_owned(),
    ))
}

pub fn local(article: &Article, theme: &str) -> Result<String> {
    let (photo, bio) = resolve(article, theme, None)?;
    let uri = photo
        .as_deref()
        .map(motepress_wechat::Picture::portrait)
        .transpose()?
        .map(|p| p.uri());
    motepress_render::render_with_portrait(
        article,
        &motepress_theme::find(theme)?,
        uri.as_deref().map(|s| (s, bio.as_str())),
    )
}
