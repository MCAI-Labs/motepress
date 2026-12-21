//! One replacement per native undo step. All offsets are UTF-8 byte offsets.
use super::*;
use regex::RegexBuilder;

fn span(s: &str, a: i32, b: i32) -> (usize, usize) {
    let clamp = |x: i32| s.floor_char_boundary((x.max(0) as usize).min(s.len()));
    (clamp(a.min(b)), clamp(a.max(b)))
}
fn change(start: usize, end: usize, body: &str) -> Snippet {
    Snippet {
        start: start as i32,
        end: end as i32,
        body: body.into(),
    }
}
fn lines(s: &str, a: i32, b: i32, op: &str) -> Result<Snippet> {
    let (mut lo, mut hi) = span(s, a, b);
    lo = s[..lo].rfind('\n').map_or(0, |p| p + 1);
    if hi > lo && s[..hi].ends_with('\n') && a != b {
        hi -= 1;
    } else {
        hi += s[hi..].find('\n').unwrap_or(s.len() - hi);
    }
    let part = &s[lo..hi];
    match op {
        "复制行" => Ok(change(lo, hi, &format!("{part}\n{part}"))),
        "上移" if lo > 0 => {
            let prev = s[..lo - 1].rfind('\n').map_or(0, |p| p + 1);
            Ok(change(prev, hi, &format!("{part}\n{}", &s[prev..lo - 1])))
        }
        "下移" if hi < s.len() => {
            let end = hi + 1 + s[hi + 1..].find('\n').unwrap_or(s.len() - hi - 1);
            Ok(change(lo, end, &format!("{}\n{part}", &s[hi + 1..end])))
        }
        "整理" => {
            if a == b {
                lo = 0;
                hi = s.len();
            }
            let mut out = String::new();
            let mut offset = 0;
            let arena = comrak::Arena::new();
            let doc = comrak::parse_document(&arena, s, &Default::default());
            let mut protected = std::collections::BTreeSet::new();
            for node in doc.descendants() {
                let d = node.data.borrow();
                if matches!(
                    d.value,
                    comrak::nodes::NodeValue::CodeBlock(_) | comrak::nodes::NodeValue::HtmlBlock(_)
                ) {
                    protected.extend(d.sourcepos.start.line..=d.sourcepos.end.line);
                }
            }
            for (idx, row) in s.split_inclusive('\n').enumerate() {
                let end = offset + row.len();
                if offset >= lo && offset <= hi {
                    let raw = &s[offset..hi.min(end)];
                    let line = raw.trim_end_matches('\n');
                    let clean = line.trim_end_matches([' ', '\t']);
                    if protected.contains(&(idx + 1)) {
                        out.push_str(line)
                    } else {
                        out.push_str(clean);
                        if !clean.is_empty() && line.ends_with("  ") {
                            out.push_str("  ");
                        }
                    }
                    if raw.ends_with('\n') {
                        out.push('\n');
                    }
                }
                offset = end;
            }
            ensure!(out != s[lo..hi], "无需整理");
            Ok(change(lo, hi, &out))
        }
        _ => anyhow::bail!("已到文档边界"),
    }
}
struct Query<'a> {
    pattern: &'a str,
    regex: bool,
    case: bool,
    replacement: &'a str,
}
impl Query<'_> {
    fn run(
        &self,
        source: &str,
        scope: (usize, usize),
        selection: (usize, usize),
        op: &str,
    ) -> Result<(Snippet, String)> {
        ensure!(!self.pattern.is_empty(), "请输入查找内容");
        let text = &source[scope.0..scope.1];
        let pattern = if self.regex {
            self.pattern.to_owned()
        } else {
            regex::escape(self.pattern)
        };
        let re = RegexBuilder::new(&pattern)
            .case_insensitive(!self.case)
            .size_limit(2 << 20)
            .build()
            .context("正则表达式无效或过于复杂")?;
        let mut hits = vec![];
        for m in re.find_iter(text) {
            ensure!(!m.is_empty(), "不支持零宽匹配");
            ensure!(hits.len() < 10000, "匹配过多，请缩小范围");
            hits.push((scope.0 + m.start(), scope.0 + m.end()));
        }
        ensure!(!hits.is_empty(), "没有匹配项");
        let count = hits.len();
        let i = match op {
            "上一处" => hits
                .iter()
                .rposition(|p| p.1 <= selection.0)
                .unwrap_or(count - 1),
            "替换" => hits
                .iter()
                .position(|p| *p == selection)
                .context("请先定位匹配项")?,
            _ => hits.iter().position(|p| p.0 >= selection.1).unwrap_or(0),
        };
        let (lo, hi) = hits[i];
        let msg = format!("{} / {count}", i + 1);
        if op == "全部替换" {
            ensure!(
                self.replacement.len().saturating_mul(count) <= 8 << 20,
                "替换内容过长"
            );
            return Ok((
                change(
                    scope.0,
                    scope.1,
                    &re.replace_all(text, regex::NoExpand(self.replacement)),
                ),
                format!("替换 {count} 处"),
            ));
        }
        Ok((
            change(lo, hi, if op == "替换" { self.replacement } else { "" }),
            msg,
        ))
    }
}
pub fn connect(ui: &Desktop) {
    let weak = ui.as_weak();
    ui.on_revise(move |op, a, b| {
        let ui = weak.unwrap();
        let text = ui.get_markdown();
        let pattern = ui.get_needle();
        let replacement = ui.get_replacement();
        let q = Query {
            pattern: &pattern,
            regex: ui.get_regex_mode(),
            case: ui.get_case_mode(),
            replacement: &replacement,
        };
        let scope = if ui.get_scoped() {
            span(&text, ui.get_scope_start(), ui.get_scope_end())
        } else {
            (0, text.len())
        };
        let result = match op.as_str() {
            "上移" | "下移" | "复制行" | "整理" => {
                lines(&text, a, b, &op).map(|v| (v, op.to_string()))
            }
            _ => q.run(&text, scope, span(&text, a, b), &op),
        };
        match result {
            Ok((v, msg)) => {
                ui.set_match_info(msg.into());
                v
            }
            Err(e) => {
                ui.set_match_info(e.to_string().into());
                Snippet {
                    start: -1,
                    ..Default::default()
                }
            }
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranges() -> Result<()> {
        let s = "甲aA🦀a";
        let mut q = Query {
            pattern: "a",
            regex: false,
            case: false,
            replacement: "$1",
        };
        assert_eq!(q.run(s, (3, 5), (5, 5), "下一处")?.0.start, 3);
        assert_eq!(q.run(s, (3, 5), (3, 3), "上一处")?.0.start, 4);
        assert_eq!(q.run(s, (3, 5), (3, 4), "全部替换")?.0.body, "$1$1");
        assert!(q.run(s, (3, 5), (3, 3), "替换").is_err());
        q.case = true;
        q.regex = true;
        q.pattern = "[a]";
        assert_eq!(q.run(s, (3, 5), (3, 4), "替换")?.0.body, "$1");
        q.pattern = "[";
        assert!(q.run(s, (3, 5), (3, 4), "替换").is_err());
        q.pattern = "^";
        assert!(q.run(s, (3, 5), (3, 4), "下一处").is_err());
        Ok(())
    }
    #[test]
    fn move_and_clean() -> Result<()> {
        assert_eq!(lines("甲\nb\nc", 5, 4, "上移")?.body, "b\n甲");
        assert_eq!(lines("甲\nb\nc", 0, 4, "下移")?.body, "b\n甲");
        assert_eq!(
            lines("a \nb   \n~~~\nc \n~~~", 0, 0, "整理")?.body,
            "a\nb  \n~~~\nc \n~~~"
        );
        Ok(())
    }
}
