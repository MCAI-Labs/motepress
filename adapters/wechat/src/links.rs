//! An anchor and a visible, copyable URL are different delivery outcomes.
use super::*;
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
pub(crate) struct Links {
    pub expected: usize,
    pub clickable: usize,
    pub copy_only: usize,
    pub missing: usize,
    pub unexpected: usize,
}

fn anchors(doc: &Html) -> Vec<(String, String)> {
    doc.select(&Selector::parse("a[href]").unwrap())
        .map(|a| {
            (
                a.value().attr("href").unwrap().to_owned(),
                a.text().collect::<String>().trim().to_owned(),
            )
        })
        .collect()
}

fn addresses(doc: &Html) -> HashSet<String> {
    doc.root_element()
        .text()
        .flat_map(str::split_whitespace)
        .filter(|s| s.starts_with("https://") || s.starts_with("http://"))
        .map(str::to_string)
        .collect()
}

pub(super) fn appendix(html: &str, source: &str) -> Result<String> {
    let doc = Html::parse_fragment(html);
    let mut seen = addresses(&doc);
    let mut items = String::new();
    for (url, label) in anchors(&doc) {
        if !url.starts_with("https://") && !url.starts_with("http://") {
            continue;
        }
        let parsed = reqwest::Url::parse(&url).context("invalid link")?;
        ensure!(
            parsed.username().is_empty()
                && parsed.password().is_none()
                && !url.contains(char::is_whitespace),
            "invalid public link"
        );
        if parsed.host_str() == Some("mp.weixin.qq.com") || !seen.insert(url.clone()) {
            continue;
        }
        let name = if label.is_empty() {
            "相关链接"
        } else {
            &label
        };
        let name = layout::escape(name);
        let hint = if url == source {
            format!("点文末「阅读原文」打开{name}，也可以复制下面的地址。")
        } else {
            format!("{name}（复制地址打开）")
        };
        items.push_str(&format!(r#"<p style="margin:14px 0 4px;font-size:15px;line-height:1.7">{hint}</p><p style="margin:0 0 16px;font-size:14px;line-height:1.65;overflow-wrap:anywhere;word-break:break-all">{}</p>"#,layout::escape(&url)));
    }
    Ok(items)
}

pub(crate) fn compare(wanted: &str, actual: &str) -> Links {
    let expected = anchors(&Html::parse_fragment(wanted));
    let doc = Html::parse_fragment(actual);
    let mut got = anchors(&doc);
    let visible = addresses(&doc);
    let mut links = Links {
        expected: expected.len(),
        ..Default::default()
    };
    for pair in expected {
        if let Some(pos) = got.iter().position(|item| item == &pair) {
            got.remove(pos);
            links.clickable += 1;
        } else if visible.contains(&pair.0) {
            links.copy_only += 1;
        } else {
            links.missing += 1;
        }
    }
    links.unexpected = got.len();
    links
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_destinations_are_counted_per_anchor_but_printed_once() {
        let html = r#"<a href="https://example.org/a">Read</a><a href="https://example.org/a">https://example.org/a</a><a href="https://example.org/b#part">Lab</a><a href="https://example.org/c?a=1&amp;b=2">A &amp; B</a>"#;
        let copy = appendix(html, "https://example.org/b#part").unwrap();
        assert!(!copy.contains("example.org/a"));
        assert!(
            copy.contains("阅读原文") && copy.contains("A &amp; B") && copy.contains("a=1&amp;b=2")
        );
        let old = "<p>Read</p><p>https://example.org/a</p><p>Lab</p><p>A &amp; B</p>";
        let before = compare(html, old);
        assert_eq!(
            (
                before.expected,
                before.clickable,
                before.copy_only,
                before.missing
            ),
            (4, 0, 2, 2)
        );
        let after = compare(html, &format!("{old}{copy}"));
        assert_eq!((after.clickable, after.copy_only, after.missing), (0, 4, 0));
        assert_eq!(compare(html, html).clickable, 4);
        assert_eq!(
            compare(html, &html.replace("#part", "#other")).unexpected,
            1
        );
        assert_eq!(compare(html, &html.replace("#part", "#other")).missing, 1);
    }

    #[test]
    fn avoid_internal_links_and_escape_labels() {
        let html = r##"<a href="https://mp.weixin.qq.com/s/test">WeChat</a><a href="#part">local</a><a href="https://example.org/">A &lt;b&gt;</a><a href="https://example.org/">duplicate</a>"##;
        let extra = appendix(html, "").unwrap();
        assert_eq!(extra.matches("https://").count(), 1);
        assert!(extra.contains("&lt;b&gt;") && !extra.contains("duplicate"));
        assert!(appendix(r#"<a href="https://user@example.org/">link</a>"#, "").is_err());
    }
}
