//! Selection ranges are UTF-8 byte offsets, including for reverse selections.
use super::*;

fn edit(text: &str, anchor: i32, cursor: i32, style: &str) -> Snippet {
    let bound = |i: i32| text.floor_char_boundary((i.max(0) as usize).min(text.len()));
    let mut start = bound(anchor.min(cursor));
    let mut end = bound(anchor.max(cursor));
    let block = matches!(style, "H1" | "H2" | "H3" | "引用" | "列表" | "编号");
    if block {
        start = text[..start].rfind('\n').map_or(0, |p| p + 1);
        if end > start && text[..end].ends_with('\n') {
            end -= 1;
        } else {
            end += text[end..].find('\n').unwrap_or(text.len() - end);
        }
    }
    let selected = &text[start..end];
    let body = if block {
        selected
            .split('\n')
            .enumerate()
            .map(|(i, line)| {
                if line.trim().is_empty() && !selected.is_empty() {
                    return line.to_owned();
                }
                match style {
                    "引用" => format!("> {line}"),
                    "列表" => format!("- {line}"),
                    "编号" => format!("{}. {line}", i + 1),
                    _ => {
                        let level = match style {
                            "H1" => "#",
                            "H2" => "##",
                            _ => "###",
                        };
                        let raw = line.trim_start_matches('#');
                        let title = if raw.len() != line.len() && raw.starts_with(' ') {
                            raw.trim_start()
                        } else {
                            line
                        };
                        format!("{level} {title}")
                    }
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        let value = if selected.is_empty() {
            "文字"
        } else {
            selected
        };
        match style {
            "B" => format!("**{value}**"),
            "I" => format!("*{value}*"),
            "链接" => format!("[{}](https://)", value.replace(']', "\\]")),
            "行内" => {
                let fence =
                    "`".repeat(value.split(|c| c != '`').map(str::len).max().unwrap_or(0) + 1);
                if value.starts_with('`') || value.ends_with('`') {
                    format!("{fence} {value} {fence}")
                } else {
                    format!("{fence}{value}{fence}")
                }
            }
            _ => selected.to_owned(),
        }
    };
    Snippet {
        start: start as i32,
        end: end as i32,
        body: body.into(),
    }
}

pub fn connect(ui: &Desktop) {
    ui.on_safe_offset(|s, i| s.floor_char_boundary((i.max(0) as usize).min(s.len())) as i32);
    ui.on_format_text(|text, a, b, style| edit(&text, a, b, &style));
    ui.on_line_at(|s, n| {
        s[..s.floor_char_boundary((n.max(0) as usize).min(s.len()))]
            .bytes()
            .filter(|b| *b == b'\n')
            .count() as i32
            + 1
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backwards_utf8_selection() {
        let s = "甲🦀乙";
        let x = edit(s, 7, 3, "B");
        assert_eq!((x.start, x.end, x.body.as_str()), (3, 7, "**🦀**"));
        assert_eq!(edit(s, 0, 3, "链接").body, "[甲](https://)");
        assert_eq!(edit("a`b", 0, 3, "行内").body, "``a`b``");
        assert_eq!(edit(s, 0, 0, "I").body, "*文字*");
    }
    #[test]
    fn complete_lines_only() {
        let s = "前\n甲\n乙\n后";
        let x = edit(s, 7, 12, "编号");
        assert_eq!((x.start, x.end, x.body.as_str()), (4, 11, "1. 甲\n2. 乙"));
        assert_eq!(edit("### 标题", 6, 6, "H2").body, "## 标题");
        assert_eq!(edit("前\n", 4, 4, "列表").body, "- ");
        assert_eq!(edit("甲\n乙", 0, 7, "引用").body, "> 甲\n> 乙");
    }
}
