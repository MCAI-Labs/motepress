use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use desk::Draft;
use image::{ImageFormat, ImageReader, codecs::jpeg::JpegEncoder};
use motepress_core::{Article, Metadata};
use sha2::{Digest, Sha256};
use std::io::Cursor;

const LIMIT: usize = 10 * 1024 * 1024;
fn name(bytes: &[u8]) -> Result<String> {
    let ext = match image::guess_format(bytes)? {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpg",
        ImageFormat::WebP => "webp",
        _ => anyhow::bail!("仅支持 JPEG、PNG 和 WebP"),
    };
    Ok(format!("img-{:x}.{ext}", Sha256::digest(bytes)))
}
pub fn store(root: &Path, bytes: &[u8], compress: bool) -> Result<String> {
    ensure!(bytes.len() <= LIMIT, "图片超过 10 MiB");
    name(bytes)?;
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let (w, h) = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()?
        .into_dimensions()?;
    ensure!(
        w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 32_000_000,
        "图片像素过多"
    );
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(192 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode()?;
    let mut out = vec![];
    if compress {
        let resized = if w.max(h) > 1920 {
            image.thumbnail(1920, 1920)
        } else {
            image
        };
        let mut rgb = image::RgbImage::new(resized.width(), resized.height());
        for (dst, px) in rgb.pixels_mut().zip(resized.to_rgba8().pixels()) {
            let a = px[3] as u16;
            for k in 0..3 {
                dst[k] = ((px[k] as u16 * a + 255 * (255 - a)) / 255) as u8;
            }
        }
        JpegEncoder::new_with_quality(&mut out, 86).encode_image(&rgb)?;
    } else {
        out.extend_from_slice(bytes);
    }
    ensure!(out.len() <= LIMIT, "压缩结果超过上限");
    let key = name(&out)?;
    let dir = catalog::file(root, "assets")?;
    fs::create_dir_all(&dir)?;
    let p = catalog::file(&dir, &key)?;
    if !p.try_exists()? {
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(&out)?;
        tmp.as_file().sync_all()?;
        tmp.persist_noclobber(p)?;
    } else {
        ensure!(fs::read(p)? == out, "素材校验失败");
    }
    Ok(key)
}
pub fn uri(root: &Path, key: &str) -> Result<String> {
    let bytes = catalog::bytes(root, &format!("assets/{key}"))?;
    ensure!(
        bytes.len() <= LIMIT && name(&bytes)? == key,
        "素材缺失或损坏"
    );
    let mime = if key.ends_with(".jpg") {
        "jpeg"
    } else if key.ends_with(".png") {
        "png"
    } else {
        "webp"
    };
    Ok(format!(
        "data:image/{mime};base64,{}",
        STANDARD.encode(bytes)
    ))
}
pub fn article(lib: &Path, dir: &Path, d: &Draft) -> Result<Article> {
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
    for key in &d.media {
        a.assets.insert(key.clone(), uri(dir, key)?);
    }
    if !d.cover.is_empty() {
        ensure!(a.assets.contains_key(&d.cover), "封面缺失");
        a.meta.cover = Some(d.cover.clone());
    }
    a.markdown = d.markdown.clone();
    a.meta.title = d.title.clone();
    a.meta.author = d.author.clone();
    a.meta.brand = d.brand.clone();
    Ok(a)
}
pub fn pictures(lib: &Path, dir: &Path, d: &Draft) -> Result<(preview::Pictures, Image)> {
    let a = article(lib, dir, d)?;
    let pictures = a
        .assets
        .iter()
        .map(|(k, v)| Ok((k.clone(), preview::decode(v)?)))
        .collect::<Result<preview::Pictures>>()?;
    let cover = a
        .meta
        .cover
        .as_ref()
        .and_then(|k| pictures.get(k))
        .cloned()
        .unwrap_or_default();
    Ok((pictures, cover))
}
fn used(markdown: &str) -> std::collections::BTreeSet<String> {
    let arena = comrak::Arena::new();
    let doc = comrak::parse_document(&arena, markdown, &comrak::Options::default());
    doc.descendants()
        .filter_map(|n| match &n.data.borrow().value {
            comrak::nodes::NodeValue::Image(link) => Some(link.url.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn image_references() {
    let u = used("![alt][key]\n\n[key]: <a.png> \"图\"\n\n`![](code.png)` [link](b.png)");
    assert_eq!(u.into_iter().collect::<Vec<_>>(), ["a.png"]);
}

pub fn list(state: &State, ui: &Desktop, id: &str) -> Result<()> {
    let d = state.docs.get(id).context("请选择文章")?;
    let mut all = d.pictures.clone();
    let folder = catalog::file(&state.drafts, "assets")?;
    if folder.is_dir() {
        for f in fs::read_dir(folder)? {
            let key = f?.file_name().to_string_lossy().into_owned();
            if key.starts_with("img-") && !all.contains_key(&key) {
                all.insert(key.clone(), preview::decode(&uri(&state.drafts, &key)?)?);
            }
        }
    }
    let usage_index: BTreeMap<_, _> = state
        .docs
        .iter()
        .map(|(key, doc)| (key.as_str(), used(&doc.draft.markdown)))
        .collect();
    let items = all
        .into_iter()
        .map(|(key, picture)| {
            let usage = if d.draft.cover == key {
                "当前封面"
            } else if usage_index[id].contains(&key) {
                "正文使用"
            } else if !d.pictures.contains_key(&key) {
                "共享素材"
            } else {
                "未引用"
            };
            let refs = state
                .docs
                .iter()
                .filter_map(|(other, doc)| {
                    if !key.starts_with("img-")
                        && other != id
                        && (d.draft.source.is_empty() || d.draft.source != doc.draft.source)
                    {
                        return None;
                    }
                    let cover = doc.draft.cover == key;
                    let body = usage_index[other.as_str()].contains(&key);
                    (cover || body).then(|| {
                        format!(
                            "{other} {}{}",
                            if cover { "封面" } else { "" },
                            if body { "正文" } else { "" }
                        )
                    })
                })
                .collect::<Vec<_>>();
            let usage = format!(
                "{usage} · {}",
                if refs.is_empty() {
                    "无引用".into()
                } else {
                    refs.join("、")
                }
            );
            Media {
                key: key.into(),
                picture,
                usage: usage.into(),
            }
        })
        .filter(|m| {
            (ui.get_asset_filter() == "全部" || m.usage.contains(ui.get_asset_filter().as_str()))
                && format!("{} {}", m.key, m.usage)
                    .to_lowercase()
                    .contains(&ui.get_asset_query().to_lowercase())
        })
        .collect();
    ui.set_media(model(items));
    ui.set_asset_index(0);
    Ok(())
}
pub fn attach(state: &mut State, ui: &Desktop, id: &str, key: &str, op: i32) -> Result<()> {
    let d = state.docs.get_mut(id).context("无稿件")?;
    if !d.pictures.contains_key(key) {
        ensure!(d.draft.media.len() < 64, "稿件图片过多");
        let image = preview::decode(&uri(&state.drafts, key)?)?;
        d.draft.media.push(key.to_string());
        d.pictures.insert(key.to_string(), image);
    }
    if op == 1 {
        d.draft.cover = key.into();
        d.cover = d.pictures[key].clone();
    }
    if op == 2 {
        let text = format!("{}\n\n![]({key})\n", ui.get_markdown().trim_end());
        ui.set_markdown(text.into());
    }
    ui.set_insert_images(model(
        std::iter::once("在光标处插入图片".into())
            .chain(d.pictures.keys().map(|k| k.as_str().into()))
            .collect(),
    ));
    state.update(ui)?;
    list(state, ui, id)?;
    if let Some(pos) = ui.get_media().iter().position(|v| v.key == key) {
        ui.set_asset_index(pos as i32);
    }
    Ok(())
}
pub fn import(state: &mut State, ui: &Desktop, id: &str, bytes: &[u8]) -> Result<()> {
    let key = store(&state.drafts, bytes, ui.get_compress())?;
    attach(state, ui, id, &key, 0)
}
pub fn file_bytes(path: &Path) -> Result<Vec<u8>> {
    ensure!(
        path.is_file() && path.metadata()?.len() <= LIMIT as u64,
        "请选择不超过 10 MiB 的图片"
    );
    Ok(fs::read(path)?)
}
pub fn pick(clipboard: bool) -> Result<Vec<u8>> {
    let app = std::env::current_exe()?.with_file_name("MotePressImages");
    let r = std::process::Command::new(app)
        .arg(if clipboard { "paste" } else { "open" })
        .output()?;
    ensure!(r.status.success(), "未选图片或剪贴板没有图片");
    Ok(r.stdout)
}
#[test]
fn compression_and_dedup() -> Result<()> {
    let t = tempfile::tempdir()?;
    let bytes = include_bytes!("../../../examples/diamond.png");
    let a = store(t.path(), bytes, false)?;
    assert_eq!(a, store(t.path(), bytes, false)?);
    assert!(store(t.path(), bytes, true)?.ends_with(".jpg"));
    assert!(store(t.path(), b"broken", false).is_err());
    assert_eq!(fs::read_dir(t.path().join("assets"))?.count(), 2);
    Ok(())
}

pub fn crop(uri: &str, square: bool) -> Result<Vec<u8>> {
    let bytes = STANDARD.decode(uri.split_once(',').context("图片格式异常")?.1)?;
    let (w, h) = ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()?
        .into_dimensions()?;
    ensure!(
        w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 32_000_000,
        "图片尺寸异常"
    );
    let im = image::load_from_memory(&bytes)?;
    let ratio = if square { 1.0 } else { 2.35 };
    let cw = w.min((h as f64 * ratio).round() as u32).max(1);
    let ch = h.min((w as f64 / ratio).round() as u32).max(1);
    let mut out = Cursor::new(Vec::new());
    im.crop_imm((w - cw) / 2, (h - ch) / 2, cw, ch)
        .write_to(&mut out, ImageFormat::Png)?;
    Ok(out.into_inner())
}
#[test]
fn crop_preserves_original() -> Result<()> {
    let mut buf = Cursor::new(vec![]);
    image::RgbImage::new(470, 400).write_to(&mut buf, ImageFormat::Png)?;
    let uri = format!("data:image/png;base64,{}", STANDARD.encode(buf.get_ref()));
    for (sq, dims) in [(true, (400, 400)), (false, (470, 200))] {
        let im = image::load_from_memory(&crop(&uri, sq)?)?;
        assert_eq!((im.width(), im.height()), dims);
    }
    Ok(())
}
