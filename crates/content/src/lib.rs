//! Markdown in, portable snapshot out. The renderer never follows new file paths.
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use comrak::{Arena, Options, format_html, nodes::NodeValue, parse_document};
use motepress_core::{Article, Metadata};
use std::{
    fs,
    path::{Component, Path},
};

fn options() -> Options<'static> {
    let mut o = Options::default();
    o.extension.table = true;
    o.extension.strikethrough = true;
    o.extension.tasklist = true;
    o.extension.autolink = true;
    o
}

fn image(base: &Path, name: &str) -> Result<String> {
    let rel = Path::new(name);
    ensure!(
        rel.components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
            && !name.contains(':'),
        "use a local image under the article directory: {name}"
    );
    let file = base
        .join(rel)
        .canonicalize()
        .with_context(|| format!("missing image {name}"))?;
    ensure!(
        file.starts_with(base) && file.is_file(),
        "image outside article directory: {name}"
    );
    ensure!(
        file.metadata()?.len() <= 10 * 1024 * 1024,
        "image exceeds 10 MiB: {name}"
    );
    let bytes = fs::read(file)?;
    let mime = match bytes.as_slice() {
        [0xff, 0xd8, 0xff, ..] => "jpeg",
        [137, 80, 78, 71, 13, 10, 26, 10, ..] => "png",
        [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => "gif",
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => "webp",
        _ => bail!("expected JPEG, PNG, GIF or WebP: {name}"),
    };
    Ok(format!(
        "data:image/{mime};base64,{}",
        STANDARD.encode(bytes)
    ))
}

pub fn load(path: &Path, id: Option<String>, author: Option<String>) -> Result<Article> {
    let path = path.canonicalize().context("cannot open Markdown input")?;
    let text = fs::read_to_string(&path)?.replace("\r\n", "\n");
    let text = text.trim_start_matches('\u{feff}');
    let (mut meta, mut body) = if let Some(rest) = text.strip_prefix("---\n") {
        let (yaml, body) = rest.split_once("\n---\n").context("unclosed YAML header")?;
        (
            serde_yaml_ng::from_str::<Metadata>(yaml).context("invalid article metadata")?,
            body.trim(),
        )
    } else {
        (Metadata::default(), text.trim())
    };
    if let Some(head) = body.lines().next().and_then(|l| l.strip_prefix("# ")) {
        if meta.title.is_empty() {
            meta.title = head.trim().to_owned();
        }
        if meta.title == head.trim() {
            body = body.split_once('\n').map_or("", |(_, b)| b.trim());
        }
    }
    if let Some(value) = id {
        meta.id = value;
    }
    if meta.id.is_empty() {
        meta.id = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
    }
    if let Some(value) = author {
        meta.author = value;
    }
    let mut article = Article {
        schema: 1,
        meta,
        markdown: body.into(),
        assets: Default::default(),
    };
    article.check()?;
    let base = path.parent().context("no article folder")?;
    let mut add = |name: &str| -> Result<()> {
        if !article.assets.contains_key(name) {
            article.assets.insert(name.into(), image(base, name)?);
        }
        Ok(())
    };
    if let Some(name) = &article.meta.cover {
        add(name)?;
    }
    let arena = Arena::new();
    for node in parse_document(&arena, body, &options()).descendants() {
        if let NodeValue::Image(img) = &node.data.borrow().value {
            add(&img.url)?;
        }
    }
    Ok(article)
}

pub fn body_html(article: &Article) -> Result<String> {
    article.check()?;
    let arena = Arena::new();
    let options = options();
    let root = parse_document(&arena, &article.markdown, &options);
    for node in root.descendants() {
        match &mut node.data.borrow_mut().value {
            NodeValue::Image(img) => {
                img.url = article
                    .assets
                    .get(&img.url)
                    .context("missing embedded image")?
                    .clone()
            }
            NodeValue::Link(link) => {
                ensure!(
                    ["https://", "http://", "mailto:", "#"]
                        .iter()
                        .any(|prefix| link.url.starts_with(prefix)),
                    "expected an absolute web link, email or anchor: {}",
                    link.url
                );
            }
            NodeValue::HtmlBlock(_) | NodeValue::HtmlInline(_) => {
                bail!("raw HTML is not supported, use Markdown")
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    format_html(root, &options, &mut out)?;
    Ok(String::from_utf8(out)?)
}
