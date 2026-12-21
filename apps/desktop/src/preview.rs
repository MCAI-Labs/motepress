use crate::Block;
use anyhow::{Context, Result};
use base64::{Engine, engine::general_purpose::STANDARD};
use comrak::{Arena, Options, nodes::NodeValue, parse_document};
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::collections::BTreeMap;

pub type Pictures = BTreeMap<String, Image>;
pub fn decode(uri: &str) -> Result<Image> {
    let data = STANDARD.decode(uri.split_once(",").context("invalid picture")?.1)?;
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
    let doc = parse_document(&arena, md, &Options::default());
    let mut out = vec![];
    for node in doc.descendants() {
        let mut text = String::new();
        let mut kind = match &node.data.borrow().value {
            NodeValue::Heading(_) => 1,
            NodeValue::CodeBlock(code) => {
                text.push_str(&code.literal);
                2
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
