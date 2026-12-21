//! Small, local Markdown transformations. All cursor positions are UTF-8 bytes.
use super::*;

fn suggestion(text: &str, a: i32, b: i32, key: &str) -> Assist {
    let p = a.min(b).max(0) as usize;
    let q = a.max(b).max(0) as usize;
    let Some(selection) = text.get(p..q) else {
        return Assist::default();
    };
    let prefix = &text[..p];
    let line = prefix.rsplit('\n').next().unwrap_or("");
    let start = p - line.len();
    let mut action = Assist {
        start: p as i32,
        end: q as i32,
        caret: -1,
        ..Default::default()
    };
    let raw = line.trim_start();
    let indent = &line[..line.len() - raw.len()];
    match key {
        k if k.starts_with("fence:") => {
            let lang = &k[6..];
            if lang.contains(['\n', '\r', '`']) {
                return Assist::default();
            }
            let size = selection
                .split(|c| c != '`')
                .map(str::len)
                .max()
                .unwrap_or(0);
            let fence = "`".repeat(3.max(size + 1));
            let leading = if line.is_empty() { "" } else { "\n" };
            let trailing = if text[q..].starts_with('\n') {
                ""
            } else {
                "\n"
            };
            let header = format!("{leading}{fence}{lang}\n");
            action.caret = (p + header.len() + selection.len()) as i32;
            let newline = if selection.ends_with('\n') { "" } else { "\n" };
            action.body = format!("{header}{selection}{newline}{fence}{trailing}").into();
        }
        "match" => {
            let pairs = "()[]{}（）【】「」《》“”‘’";
            let Some((i, c)) = text[p..]
                .chars()
                .next()
                .filter(|c| pairs.contains(*c))
                .map(|c| (p, c))
                .or_else(|| {
                    prefix
                        .char_indices()
                        .next_back()
                        .filter(|(_, c)| pairs.contains(*c))
                })
            else {
                return Assist::default();
            };
            let n = pairs.chars().position(|v| v == c).unwrap();
            let other = pairs.chars().nth(n ^ 1).unwrap();
            let mut depth = 0;
            let mut seek = |(j, x): (usize, char)| {
                if x == c {
                    depth += 1;
                }
                if x == other {
                    depth -= 1;
                    if depth == 0 {
                        return Some(j);
                    }
                }
                None
            };
            let pos = if n % 2 == 0 {
                text[i..].char_indices().find_map(&mut seek).map(|j| i + j)
            } else {
                text[..i + c.len_utf8()]
                    .char_indices()
                    .rev()
                    .find_map(&mut seek)
            };
            let Some(j) = pos else {
                return Assist::default();
            };
            action.caret = j as i32;
        }
        "(" | "[" | "{" | "（" | "【" | "「" | "《" | "“" | "‘" => {
            let close = match key {
                "(" => ")",
                "[" => "]",
                "{" => "}",
                "（" => "）",
                "【" => "】",
                "《" => "》",
                "“" => "”",
                "‘" => "’",
                _ => "」",
            };
            if prefix.ends_with('\\') || text[q..].starts_with(close) {
                return Assist::default();
            }
            action.body = format!("{key}{selection}{close}").into();
            action.caret = (q + key.len()) as i32;
        }
        ")" | "]" | "}" | "）" | "】" | "」" | "》" | "”" | "’"
            if p == q && text[q..].starts_with(key) =>
        {
            action.caret = (q + key.len()) as i32;
        }
        "\n" if p == q && (q == text.len() || text[q..].starts_with('\n')) => {
            let mut fence = None;
            for prev in text[..start].lines() {
                let t = prev.trim_start();
                if let Some(marker) = fence {
                    if t.trim_end() == marker {
                        fence = None;
                    }
                } else if t.starts_with("```") || t.starts_with("~~~") {
                    fence = Some(&t[..3]);
                }
            }
            if fence.is_some() {
                return Assist::default();
            }
            if (raw.starts_with("```") || raw.starts_with("~~~"))
                && raw[3..]
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '+'))
            {
                if text[q..].lines().any(|t| t.trim() == &raw[..3]) {
                    return Assist::default();
                }
                action.body = format!("\n{indent}\n{indent}{}", &raw[..3]).into();
                action.caret = (p + 1 + indent.len()) as i32;
            } else {
                let Some((marker, rest)) = raw.split_once(' ') else {
                    return Assist::default();
                };
                let next = match marker {
                    "-" | "*" | "+" => marker.to_string(),
                    _ => {
                        let Some(n) = marker
                            .strip_suffix('.')
                            .and_then(|s| s.parse::<u32>().ok())
                            .and_then(|n| n.checked_add(1))
                        else {
                            return Assist::default();
                        };
                        format!("{n}.")
                    }
                };
                if rest.trim().is_empty() {
                    action.start = start as i32;
                    action.body = "\n".into();
                } else {
                    let task = if rest.starts_with("[ ] ") || rest.starts_with("[x] ") {
                        "[ ] "
                    } else {
                        ""
                    };
                    action.body = format!("\n{indent}{next} {task}").into();
                }
            }
        }
        "row" | "column" | "table" => {
            let table_line = |s: &str| s.trim().starts_with('|') && s.trim().ends_with('|');
            let rows: Vec<_> = text.split('\n').collect();
            let i = text[..start].lines().count();
            if !table_line(rows[i]) {
                if key != "table" {
                    return Assist::default();
                }
                action.body = "\n| 项目 | 说明 |\n|---|---|\n| A | B |\n".into();
                action.handled = true;
                return action;
            }
            let mut lo = i;
            let mut hi = i;
            while lo > 0 && table_line(rows[lo - 1]) {
                lo -= 1;
            }
            while hi + 1 < rows.len() && table_line(rows[hi + 1]) {
                hi += 1;
            }
            let count = rows[lo].matches('|').count().saturating_sub(1);
            if count == 0
                || lo == hi
                || rows[lo..=hi]
                    .iter()
                    .any(|r| r.contains("\\|") || r.matches('|').count() != count + 1)
                || !rows[lo + 1].trim().trim_matches('|').split('|').all(|s| {
                    let d = s.trim().trim_matches(':');
                    !d.is_empty() && d.bytes().all(|b| b == b'-')
                })
            {
                return Assist::default();
            }
            let first = rows[..lo].iter().map(|r| r.len() + 1).sum::<usize>();
            let last = first + rows[lo..=hi].iter().map(|r| r.len() + 1).sum::<usize>() - 1;
            if key == "column" {
                action.start = first as i32;
                action.end = last as i32;
                action.body = rows[lo..=hi]
                    .iter()
                    .enumerate()
                    .map(|(n, r)| {
                        format!(
                            "{r}{}",
                            match n {
                                0 => " 新列 |",
                                1 => "---|",
                                _ => "   |",
                            }
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
                    .into();
            } else {
                let at = if i <= lo + 1 { lo + 1 } else { i };
                action.start =
                    (first + rows[lo..=at].iter().map(|r| r.len() + 1).sum::<usize>() - 1) as i32;
                action.end = action.start;
                action.body = format!("\n|{}", "   |".repeat(count)).into();
                action.caret = action.start + 3;
            }
        }
        _ => return Assist::default(),
    }
    action.handled = true;
    action
}

// Lex individual lines without interpreting syntax as markup.
pub fn tokens(line: &str) -> slint::ModelRc<Token> {
    let mut parts = Vec::new();
    let mut s = line;
    while let Some(first) = s.chars().next() {
        let (n, kind) = if s.starts_with("//") || s.starts_with('#') {
            (s.len(), 3)
        } else if matches!(first, '"' | '\'') {
            let mut escaped = false;
            let mut n = s.len();
            for (i, c) in s.char_indices().skip(1) {
                if !escaped && c == first {
                    n = i + 1;
                    break;
                }
                escaped = !escaped && c == '\\';
            }
            (n, 2)
        } else if first.is_alphanumeric() || first == '_' {
            let n = s
                .find(|c: char| !c.is_alphanumeric() && c != '_')
                .unwrap_or(s.len());
            let k = match &s[..n] {
                "fn" | "let" | "mut" | "impl" | "enum" | "pub" | "struct" | "trait" | "match"
                | "use" | "mod" | "async" | "await" | "def" | "class" | "import" | "if"
                | "else" | "for" | "in" | "while" | "return" | "true" | "false" | "const"
                | "null" | "echo" => 1,
                _ if first.is_ascii_digit() => 4,
                _ => 0,
            };
            (n, k)
        } else {
            (first.len_utf8(), 0)
        };
        parts.push(Token {
            body: s[..n].into(),
            kind,
        });
        s = &s[n..];
    }
    model(parts)
}
pub fn connect(ui: &Desktop) {
    ui.on_suggest(|text, a, b, key| suggestion(&text, a, b, &key));
}
#[cfg(test)]
mod tests {
    use super::*;
    fn at_end(s: &str, key: &str) -> Assist {
        suggestion(s, s.len() as i32, s.len() as i32, key)
    }
    #[test]
    fn nested_match_and_fence() {
        assert_eq!(suggestion("《甲《乙》》", 0, 0, "match").caret, 15);
        assert_eq!(at_end("《甲《乙》》", "match").caret, 0);
        assert!(!at_end("《", "match").handled);
        let value = "中```";
        let a = suggestion(value, 0, value.len() as i32, "fence:rust");
        assert_eq!(a.body, "````rust\n中```\n````\n");
    }
    #[test]
    fn lists_and_fences() {
        assert_eq!(at_end("  9. 测试", "\n").body, "\n  10. ");
        assert_eq!(at_end("- [x] task", "\n").body, "\n- [ ] ");
        assert_eq!(at_end("a\n- ", "\n").start, 2);
        assert!(!at_end("```rust\n- a", "\n").handled);
        assert_eq!(at_end("```rust", "\n").body, "\n\n```");
        assert!(!at_end("hello", "\n").handled);
    }
    #[test]
    fn chinese_selection_and_closing_keys() {
        for (open, close) in [
            ("《", "》"),
            ("“", "”"),
            ("‘", "’"),
            ("【", "】"),
            ("（", "）"),
        ] {
            let item = suggestion("中🦀文", 7, 3, open);
            assert_eq!(item.body.as_str(), format!("{open}🦀{close}"));
            assert_eq!(item.caret, 10);
            assert_eq!(suggestion(&format!("中{close}"), 3, 3, close).caret, 6);
            assert!(!suggestion("中文", 1, 1, open).handled);
        }
    }
    #[test]
    fn utf8_and_code() {
        let a = suggestion("文🦀", 7, 3, "[");
        assert_eq!(a.body, "[🦀]");
        assert_eq!(a.caret, 8);
        assert_eq!(suggestion("()", 1, 1, ")").caret, 2);
        let s = "let 名 = \"a\"; // 中文";
        let t = tokens(s);
        assert_eq!(t.iter().map(|x| x.body.to_string()).collect::<String>(), s);
        assert_eq!(t.iter().filter(|x| x.kind != 0).count(), 3);
    }
    #[test]
    fn table_boundaries() {
        assert!(at_end("文", "table").handled);
        let s = "前\n| A | B |\n|---|---|\n| 1 | 2 |";
        assert_eq!(at_end(s, "row").body, "\n|   |   |");
        assert_eq!(
            at_end(s, "column").body,
            "| A | B | 新列 |\n|---|---|---|\n| 1 | 2 |   |"
        );
        assert!(!at_end("|A|\n|abc|", "column").handled);
    }
}
