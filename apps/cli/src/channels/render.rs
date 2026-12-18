//! Derive the two public tutorial formats and the private WeChat preview from one article.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use motepress_wechat::{Byline, Plan};
use regex::Regex;
use url::Url;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    article: String,
    owner: String,
    repo: String,
    lesson: String,
    revision: String,
    site: String,
    summary: String,
    english: String,
    #[serde(default)]
    series: Option<String>,
    #[serde(default)]
    cover_alt: Option<String>,
    #[serde(default)]
    public_lines: BTreeMap<String, String>,
    #[serde(default)]
    tutorial: Option<String>,
    #[serde(default)]
    files: Vec<String>,
    #[serde(default)]
    wechat_url: Option<String>,
    #[serde(default)]
    native_author: bool,
}

fn part(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('.')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}
fn relative(s: &str) -> bool {
    s.split('/').all(part)
}
fn local(base: &Path, s: &str) -> Result<PathBuf> {
    ensure!(
        !s.is_empty()
            && Path::new(s)
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_))),
        "expected a relative file path"
    );
    let p = base.join(s).canonicalize()?;
    ensure!(p.starts_with(base) && p.is_file(), "file outside bundle");
    Ok(p)
}
fn summary(s: &str) -> bool {
    !s.trim().is_empty() && !s.chars().any(char::is_control)
}
fn check(c: &Config) -> Result<()> {
    ensure!(
        part(&c.owner) && part(&c.repo) && relative(&c.lesson),
        "invalid repository path"
    );
    ensure!(
        c.revision.len() == 40 && c.revision.bytes().all(|b| b.is_ascii_hexdigit()),
        "expected full source revision"
    );
    let url = Url::parse(&c.site)?;
    ensure!(
        url.scheme() == "https"
            && url.has_host()
            && url.username().is_empty()
            && url.password().is_none()
            && url.path() == "/"
            && url.query().is_none()
            && url.fragment().is_none()
            && url.as_str() == c.site,
        "use an HTTPS site root with trailing slash"
    );
    ensure!(
        summary(&c.summary) && summary(&c.english),
        "missing single-line summary"
    );
    ensure!(
        c.series
            .iter()
            .chain(c.cover_alt.iter())
            .chain(c.public_lines.keys())
            .chain(c.public_lines.values())
            .all(|s| summary(s)),
        "expected nonempty single-line public metadata"
    );
    if let Some(url) = &c.wechat_url {
        ensure!(
            motepress_wechat::publication::public_url(url),
            "expected a public WeChat link"
        );
    }
    Ok(())
}
fn put(out: &mut Files, path: String, data: Vec<u8>) -> Result<()> {
    ensure!(
        relative(&path) && !out.keys().any(|k| k.eq_ignore_ascii_case(&path)),
        "duplicate or unsafe output: {path}"
    );
    out.insert(path, data);
    Ok(())
}

struct Tutorial<'a> {
    article: &'a Article,
    config: &'a Config,
    slug: String,
    site: String,
    github: String,
    folder: String,
}
impl Tutorial<'_> {
    fn export(&self, tail: &str, web: bool) -> Result<Files> {
        let mut out = Files::new();
        let a = self.article;
        let c = self.config;
        let slug = &self.slug;
        let m = &a.meta;
        let series = c
            .series
            .as_ref()
            .map(|s| format!(" · {s}"))
            .unwrap_or_default();
        let mut edits = c.public_lines.clone();
        let mut body = format!(
            "{} · {}{series}\n\n**摘要**　{}\n\n**English summary**　{}\n\n",
            m.author, m.brand, c.summary, c.english
        );
        let mut n = 0;
        let mut image = |name: &str, alt: &str, num: usize| -> Result<String> {
            let uri = a.assets.get(name).context("missing image")?;
            let (kind, raw) = uri.split_once(',').context("invalid data URI")?;
            let ext = match kind {
                "data:image/jpeg;base64" => "jpg",
                "data:image/png;base64" => "png",
                "data:image/gif;base64" => "gif",
                "data:image/webp;base64" => "webp",
                _ => anyhow::bail!("unsupported image"),
            };
            let f = format!("{num}.{ext}");
            let (path, link) = if web {
                (
                    format!("static/media/{slug}/{f}"),
                    format!("/media/{slug}/{f}"),
                )
            } else {
                (format!("{}/images/{f}", self.folder), format!("images/{f}"))
            };
            put(&mut out, path, STANDARD.decode(raw)?)?;
            Ok(format!("![{alt}]({link})"))
        };
        if let Some(cover) = &m.cover {
            body.push_str(&image(cover, c.cover_alt.as_deref().unwrap_or("封面"), 0)?);
            body.push_str("\n\n");
        }
        let img = Regex::new(r"^!\[([^\]]*)\]\(([^)]+)\)$")?;
        let mut fence = None;
        for line in a.markdown.lines() {
            if fenced(line, &mut fence) {
                body.push_str(line);
            } else if matches!(line.trim(), "[[tutorial]]" | "[[signature]]") {
                if body.ends_with("\n\n") {
                    body.pop();
                }
                continue;
            } else if let Some(cap) = img.captures(line.trim()) {
                n += 1;
                body.push_str(&image(&cap[2], &cap[1], n)?);
            } else {
                ensure!(
                    !line.contains("!["),
                    "place each Markdown image on its own line"
                );
                if let Some(replacement) = edits.remove(line) {
                    ensure!(
                        a.markdown.lines().filter(|s| *s == line).count() == 1
                            && !replacement.contains("!["),
                        "ambiguous public variant"
                    );
                    body.push_str(&replacement);
                } else {
                    body.push_str(line);
                }
            }
            body.push('\n');
        }
        ensure!(fence.is_none(), "unclosed code block");
        ensure!(
            edits.is_empty(),
            "public variant is stale; check the changed source line"
        );
        if !tail.trim().is_empty() {
            body.push_str("\n---\n\n");
            body.push_str(tail.trim());
        }
        body.push_str("\n\n");
        let (label, url) = if web {
            ("GitHub 教程与源码", &self.github)
        } else {
            ("技术网站", &self.site)
        };
        body.push_str(&format!("[{label}]({url})"));
        if let Some(wx) = &c.wechat_url {
            body.push_str(&format!(" · [微信公众号]({wx})"));
        }
        body.push('\n');
        if web {
            let weight =
                m.id.rsplit('-')
                    .next()
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(0);
            let front = toml::to_string(&serde_json::json!({
                "title":m.title,"description":c.summary.replace('`',""),"weight":weight,
                "extra":{"code":m.id,"source":self.github,"repo":c.repo,"rev":c.revision,"published":"","wechat":c.wechat_url.as_deref().unwrap_or("")}
            }))?;
            let rendered = web_links(&body, c)?;
            put(
                &mut out,
                format!("content/{}/{slug}.md", c.repo),
                format!("+++\n{front}+++\n\n{rendered}").into_bytes(),
            )?;
        } else {
            put(
                &mut out,
                format!("{}/README.md", self.folder),
                format!("# {} · {}\n\n{body}", m.id, m.title).into_bytes(),
            )?;
        }
        Ok(out)
    }
}
fn fenced(line: &str, state: &mut Option<(char, usize)>) -> bool {
    let l = line.trim_start();
    if let Some((ch, len)) = *state {
        if l.chars().take_while(|&c| c == ch).count() >= len
            && l.trim_start_matches(ch).trim().is_empty()
        {
            *state = None;
        }
        return true;
    }
    if let Some(ch @ ('`' | '~')) = l.chars().next() {
        let len = l.chars().take_while(|&c| c == ch).count();
        if len >= 3 {
            *state = Some((ch, len));
            return true;
        }
    }
    false
}
fn web_links(body: &str, c: &Config) -> Result<String> {
    let re = Regex::new(r"\]\(([^)\s]+)\)")?;
    let prefix = format!(
        "https://github.com/{}/{}/blob/{}/",
        c.owner, c.repo, c.revision
    );
    let base = Url::parse(&format!("{prefix}{}/", c.lesson))?;
    let mut out = String::new();
    let mut fence = None;
    for line in body.lines() {
        let mut cursor = 0;
        if !fenced(line, &mut fence) {
            for caps in re.captures_iter(line) {
                let m = caps.get(1).unwrap();
                let s = m.as_str();
                if ["https://", "http://", "mailto:", "#", "/media/"]
                    .iter()
                    .any(|p| s.starts_with(p))
                {
                    continue;
                }
                let target = base.join(s)?;
                ensure!(
                    target.as_str().starts_with(&prefix),
                    "link escapes tutorial repository"
                );
                out.push_str(&line[cursor..m.start()]);
                out.push_str(target.as_str());
                cursor = m.end();
            }
        }
        out.push_str(&line[cursor..]);
        out.push('\n');
    }
    ensure!(fence.is_none(), "unclosed tutorial code block");
    Ok(out)
}

pub(super) fn render(input: &Input) -> Result<Outputs> {
    let cfg = input
        .config
        .clone()
        .unwrap_or_else(|| PathBuf::from(format!("{}.channels.json", input.id)))
        .canonicalize()?;
    let dir = cfg.parent().context("missing config directory")?;
    let c: Config = serde_json::from_slice(&fs::read(&cfg)?)?;
    check(&c)?;
    let article = motepress_content::load(&local(dir, &c.article)?, None, None)?;
    let m = &article.meta;
    ensure!(
        m.id == input.id && summary(&m.title) && summary(&m.author) && summary(&m.brand),
        "article identity mismatch"
    );
    let slug = m.id.to_ascii_lowercase();
    ensure!(part(&slug), "use ASCII channel IDs");
    let site = format!("{}{}/{slug}/", c.site, c.repo);
    let github = format!(
        "https://github.com/{}/{}/tree/main/{}",
        c.owner, c.repo, c.lesson
    );
    let folder = format!("{}/{}", c.repo, c.lesson);
    let t = Tutorial {
        article: &article,
        config: &c,
        slug,
        site,
        github,
        folder,
    };
    let tail = c
        .tutorial
        .as_ref()
        .map(|f| -> Result<String> { Ok(fs::read_to_string(local(dir, f)?)?) })
        .transpose()?
        .unwrap_or_default();
    let (avatar, bio) = profile::resolve(&article, "paper-letter", None)?;
    let plan = Plan::with_byline(
        &article,
        "paper-letter",
        "",
        &t.site,
        avatar.as_deref(),
        &bio,
        if c.native_author {
            Byline::Native
        } else {
            Byline::Automatic
        },
    )?;
    let metadata = serde_json::json!({"id":m.id,"title":m.title,"brand":m.brand,"author":m.author,"content_source_url":t.site,"text_hash":plan.text_digest(),"images":plan.images.len(),"links":plan.link_digests()});
    let wx = Files::from([
        ("preview.html".into(), plan.preview().into_bytes()),
        ("mobile.html".into(), plan.mobile_preview().into_bytes()),
        ("article.json".into(), serde_json::to_vec_pretty(&metadata)?),
    ]);
    let mut gh = t.export(&tail, false)?;
    for file in &c.files {
        ensure!(relative(file), "unsafe companion path");
        put(
            &mut gh,
            format!("{}/{file}", t.folder),
            fs::read(local(dir, file)?)?,
        )?;
    }
    let web = t.export(&tail, true)?;
    Ok(BTreeMap::from([
        ("github".into(), gh),
        ("zola".into(), web),
        ("wechat".into(), wx),
    ]))
}
