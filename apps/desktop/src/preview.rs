use crate::Block;
use anyhow::{Context, Result};
use base64::{Engine, engine::general_purpose::STANDARD};
use comrak::{Arena, Options, nodes::NodeValue, parse_document};
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::collections::BTreeMap;

pub type Pictures = BTreeMap<String, Image>;
thread_local! {
    static CACHE: std::cell::RefCell<std::collections::VecDeque<([u8;32],Image)>> = const {std::cell::RefCell::new(std::collections::VecDeque::new())};
}

pub fn decode(uri: &str) -> Result<Image> {
    use sha2::{Digest, Sha256};
    let hash: [u8; 32] = Sha256::digest(uri.as_bytes()).into();
    CACHE.with(|cache| {
        let mut images = cache.borrow_mut();
        let img = if let Some(i) = images.iter().position(|(key, _)| key == &hash) {
            images.remove(i).unwrap().1
        } else {
            thumbnail(uri)?
        };
        images.push_front((hash, img.clone()));
        images.truncate(12);
        Ok(img)
    })
}
fn thumbnail(uri: &str) -> Result<Image> {
    let data = STANDARD.decode(uri.split_once(",").context("invalid picture")?.1)?;
    let (w, h) = image::ImageReader::new(std::io::Cursor::new(&data))
        .with_guessed_format()?
        .into_dimensions()?;
    anyhow::ensure!(u64::from(w) * u64::from(h) <= 32_000_000, "图片像素过多");
    let rgba = image::load_from_memory(&data)?
        .thumbnail(900, 700)
        .to_rgba8();
    Ok(Image::from_rgba8(
        SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
            rgba.as_raw(),
            rgba.width(),
            rgba.height(),
        ),
    ))
}

fn push_text(out: &mut Vec<Block>, text: &mut String, kind: i32) {
    let body = text.trim();
    if !body.is_empty() && !matches!(body, "[[signature]]" | "[[tutorial]]") {
        out.push(Block {
            body: body.into(),
            kind,
            ..Default::default()
        });
    }
    text.clear();
}

pub fn render(md: &str, pictures: &Pictures) -> Vec<Block> {
    let arena = Arena::new();
    let mut options = Options::default();
    options.extension.table = true;
    let doc = parse_document(&arena, md, &options);
    let starts = std::iter::once(0)
        .chain(md.match_indices('\n').map(|(i, _)| i + 1))
        .collect::<Vec<_>>();
    let mut out = vec![];
    for node in doc.descendants() {
        let row = node.data.borrow().sourcepos.start.line.saturating_sub(1);
        let start = starts.get(row).copied().unwrap_or_default() as i32;
        let mut text = String::new();
        let mut kind = match &node.data.borrow().value {
            NodeValue::TableRow(header) => {
                let cells: Vec<slint::SharedString> = node
                    .children()
                    .map(|cell| {
                        let mut label = String::new();
                        for c in cell.descendants() {
                            match &c.data.borrow().value {
                                NodeValue::Text(t) => label.push_str(t),
                                NodeValue::Code(code) => label.push_str(&code.literal),
                                _ => {}
                            }
                        }
                        label.into()
                    })
                    .collect();
                out.push(Block {
                    kind: if *header { 6 } else { 5 },
                    row: row as i32,
                    start,
                    body: md[start as usize..]
                        .lines()
                        .next()
                        .unwrap_or_default()
                        .into(),
                    cells: crate::model(cells),
                    ..Default::default()
                });
                continue;
            }
            NodeValue::Heading(_) => 1,
            NodeValue::CodeBlock(code) => {
                // A tall code fence needs one clickable anchor per logical line.
                for (n, line) in code.literal.lines().enumerate() {
                    let line_row = row + usize::from(code.fenced) + n;
                    out.push(Block {
                        kind: 2,
                        code_line: true,
                        body: if line.is_empty() {
                            " ".into()
                        } else {
                            line.into()
                        },
                        row: line_row as i32,
                        start: starts.get(line_row).copied().unwrap_or(start as usize) as i32,
                        ..Default::default()
                    });
                }
                continue;
            }
            NodeValue::Paragraph => 0,
            _ => continue,
        };
        for ancestor in node.ancestors() {
            match ancestor.data.borrow().value {
                NodeValue::Item(item) if item.list_type == comrak::nodes::ListType::Ordered => {
                    text.push_str(&format!("{}.  ", item.start));
                }
                NodeValue::Item(_) => text.push_str("•  "),
                NodeValue::BlockQuote => kind = 2,
                _ => (),
            }
        }
        let previous = out.len();
        let mut styled = false;
        let mut has_image = false;
        for child in node.descendants() {
            match &child.data.borrow().value {
                NodeValue::Text(t) => text.push_str(t),
                NodeValue::Code(c) => {
                    styled = true;
                    text.push_str(&c.literal);
                }
                NodeValue::Emph | NodeValue::Link(_) => styled = true,
                NodeValue::LineBreak | NodeValue::SoftBreak => text.push('\n'),
                NodeValue::Strong => styled = true,
                NodeValue::Image(link) => {
                    has_image = true;
                    push_text(&mut out, &mut text, kind);
                    if let Some(img) = pictures.get(&link.url) {
                        let size = img.size();
                        out.push(Block {
                            kind: 3,
                            picture: img.clone(),
                            ratio: size.height as f32 / size.width.max(1) as f32,
                            ..Default::default()
                        });
                    } else {
                        text.push_str("〔图片未载入〕");
                    }
                }
                _ => (),
            }
        }
        push_text(&mut out, &mut text, kind);
        for block in &mut out[previous..] {
            block.row = row as i32;
            block.start = start;
        }
        // Preserve inline emphasis without passing user HTML or fetching remote media.
        if styled
            && !has_image
            && kind == 0
            && out.len() > previous
            && !node
                .ancestors()
                .any(|ancestor| matches!(ancestor.data.borrow().value, NodeValue::Item(_)))
        {
            let mut buf = Vec::new();
            if comrak::format_commonmark(node, &Options::default(), &mut buf).is_ok()
                && let Ok(md) = std::str::from_utf8(&buf)
                && let Ok(rich) = slint::StyledText::from_markdown(md.trim())
            {
                out[previous].rich = rich;
                out[previous].kind = 4;
            }
        }
    }
    out
}

#[test]
fn native_blocks_do_not_fetch_images() {
    let blocks = render(
        "# 标题\n\n> 中文 [链接](https://example.org)\n\n![](https://example.org/i)\n\n- 列表\n\n```rust\nlet n = 2;\n```",
        &Pictures::new(),
    );
    assert_eq!(blocks.len(), 5);
    assert_eq!(blocks[0].kind, 1);
    assert_eq!(blocks[1].body, "中文 链接");
    assert_eq!(blocks[2].body, "〔图片未载入〕");
    assert_eq!(blocks[3].body, "•  列表");
    assert_eq!(blocks[4].body, "let n = 2;");
}

#[test]
fn inline_and_ordered() {
    let rows = render(
        "甲 **加粗** *斜体* [链接](https://example.org)\n\n1. 第一项\n2. 第二项",
        &Pictures::new(),
    );
    assert_eq!(rows[0].kind, 4);
    assert_eq!(rows[1].body, "1.  第一项");
    assert_eq!(rows[2].body, "2.  第二项");
}

#[test]
fn source_anchors_include_tables_and_unicode() {
    let md = "前🦀\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n## 后";
    let out = render(md, &Pictures::new());
    assert_eq!(
        out.iter().map(|v| v.row).collect::<Vec<_>>(),
        vec![0, 2, 4, 6]
    );
    assert_eq!(out[1].kind, 6);
    assert_eq!(out[2].kind, 5);
    assert_eq!(&md[out[3].start as usize..], "## 后");
}

#[test]
fn code_lines_and_wrapped_table_cells() {
    use slint::Model;
    let md = "~~~rust\n  甲\n\n  乙\n~~~\n\n| X | Y |\n|---|---|\n| 🦀 | **很长** |";
    let rows = render(md, &Pictures::new());
    assert_eq!(rows[0].body, "  甲");
    assert_eq!(rows[1].row, 2);
    assert!(md[rows[2].start as usize..].starts_with("  乙"));
    assert_eq!(rows[4].cells.row_data(1).unwrap(), "很长");
}

#[test]
fn large_fence_anchors() {
    let mut md = String::from("```rust\n");
    for i in 0..10000 {
        md.push_str(&format!("// 示例 {i}\n"));
    }
    md.push_str("```");
    let rows = render(&md, &Pictures::new());
    assert_eq!(rows.len(), 10000);
    assert!(md[rows[9999].start as usize..].starts_with("// 示例 9999"));
}

#[test]
fn bounded_thumbnail_cache() -> Result<()> {
    let b = STANDARD.encode(include_bytes!("../../../examples/diamond.png"));
    for i in 0..15 {
        decode(&format!("data:image/png;x={i};base64,{b}"))?;
    }
    decode(&format!("data:image/png;x=14;base64,{b}"))?;
    CACHE.with(|images| assert_eq!(images.borrow().len(), 12));
    Ok(())
}
