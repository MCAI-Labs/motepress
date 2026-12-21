use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{ImageFormat, ImageReader, codecs::jpeg::JpegEncoder};
use motepress_core::Article;
use regex::{Captures, Regex};
use serde_json::{Value, json};
use std::io::Cursor;

pub struct Picture {
    pub data: Vec<u8>,
    pub mime: &'static str,
}
impl Picture {
    fn from_uri(uri: &str, cover: bool) -> Result<Self> {
        let (_, encoded) = uri.split_once(",").context("missing embedded picture")?;
        let data = STANDARD.decode(encoded)?;
        let mut reader = ImageReader::new(Cursor::new(&data)).with_guessed_format()?;
        let fmt = reader.format().context("invalid image")?;
        ensure!(
            matches!(fmt, ImageFormat::Jpeg | ImageFormat::Png),
            "WeChat requires PNG or JPEG"
        );
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(10000);
        limits.max_image_height = Some(10000);
        limits.max_alloc = Some(128 * 1024 * 1024);
        reader.limits(limits);
        let decoded = reader.decode()?;
        let max = if cover { 10_000_000 } else { 1_000_000 };
        if data.len() < max {
            return Ok(Self {
                data,
                mime: if fmt == ImageFormat::Jpeg {
                    "image/jpeg"
                } else {
                    "image/png"
                },
            });
        }
        ensure!(
            !decoded.color().has_alpha(),
            "resize oversized transparent PNG before upload"
        );
        let mut pixels = decoded.into_rgb8();
        loop {
            for q in [90, 82, 72] {
                let mut data = Vec::new();
                JpegEncoder::new_with_quality(&mut data, q).encode_image(&pixels)?;
                if data.len() < max {
                    return Ok(Self {
                        data,
                        mime: "image/jpeg",
                    });
                }
            }
            pixels = image::imageops::resize(
                &pixels,
                (pixels.width() * 3 / 4).max(1),
                (pixels.height() * 3 / 4).max(1),
                image::imageops::FilterType::Triangle,
            );
        }
    }
    pub fn portrait(bytes: &[u8]) -> Result<Self> {
        Self::from_uri(
            &format!("data:image/jpeg;base64,{}", STANDARD.encode(bytes)),
            false,
        )
    }
    pub fn uri(&self) -> String {
        format!("data:{};base64,{}", self.mime, STANDARD.encode(&self.data))
    }
}

/// Native uses WeChat's title line. This does not claim originality.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Byline {
    Automatic,
    Native,
    // Only used to locate receipts created before adaptive colors.
    Legacy,
}

pub struct Plan {
    pub title: String,
    pub author: String,
    portrait_header: bool,
    pub digest: String,
    pub source: String,
    pub cover: Picture,
    pub images: Vec<Picture>,
    pub comments: Option<super::Comments>,
    html: String,
    preview_css: String,
    pub(super) previous_receipt: Option<String>,
}

pub(super) fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

impl Plan {
    pub fn new(
        a: &Article,
        theme: &str,
        digest: &str,
        source: &str,
        avatar: Option<&[u8]>,
    ) -> Result<Self> {
        Self::with_bio(a, theme, digest, source, avatar, "")
    }
    pub fn with_bio(
        a: &Article,
        theme: &str,
        digest: &str,
        source: &str,
        avatar: Option<&[u8]>,
        bio: &str,
    ) -> Result<Self> {
        Self::with_byline(a, theme, digest, source, avatar, bio, Byline::Automatic)
    }

    pub fn with_byline(
        a: &Article,
        theme: &str,
        digest: &str,
        source: &str,
        avatar: Option<&[u8]>,
        bio: &str,
        byline: Byline,
    ) -> Result<Self> {
        let t = motepress_theme::find(theme)?;
        ensure!(
            byline != Byline::Native || theme == "paper-letter",
            "native byline requires paper-letter"
        );
        let native = byline == Byline::Native;
        let adaptive = theme == "paper-letter" && byline != Byline::Legacy;
        // WeChat adjusts the parent ink at night but can leave inline colors unchanged.
        let accent = if adaptive {
            "inherit"
        } else {
            t.accent.as_str()
        };
        let m = &a.meta;
        ensure!(m.title.chars().count() <= 32, "title exceeds 32 characters");
        ensure!(
            !m.author.trim().is_empty() && m.author.chars().count() <= 16,
            "author requires 1–16 characters"
        );
        ensure!(
            digest.chars().count() <= 120,
            "digest exceeds 120 characters"
        );
        if !source.is_empty() {
            let url = reqwest::Url::parse(source)?;
            ensure!(
                source.len() < 1024
                    && url.scheme() == "https"
                    && url.username().is_empty()
                    && url.password().is_none(),
                "use a public HTTPS source URL under 1 KB"
            );
        }
        let cover = Picture::from_uri(
            a.assets
                .get(m.cover.as_ref().context("set cover in YAML")?)
                .context("cover missing")?,
            true,
        )?;
        let mut images = Vec::new();
        let mut body = motepress_content::body_html(a)?
            .replace("<p>[[signature]]</p>", "<!-- signature -->")
            .replace("<p>[[tutorial]]</p>", "<!-- tutorial -->");
        ensure!(
            !body.contains("mp-image-slot-"),
            "reserved image marker in text"
        );
        let re = Regex::new(r#"<img src="(data:image/[^"]+)" alt="([^"]*)"[^>]*>"#)?;
        let mut normalized = String::new();
        let mut end = 0;
        let paper = theme == "paper-letter";
        for cap in re.captures_iter(&body) {
            let hit = cap.get(0).unwrap();
            normalized.push_str(&body[end..hit.start()]);
            let i = images.len();
            images.push(Picture::from_uri(&cap[1], false)?);
            normalized.push_str(&format!(r#"<img style="width:100%;height:auto;display:block;border-radius:7px" src="mp-image-slot-{i}!" alt="{}">"#,&cap[2]));
            if !cap[2].is_empty() {
                normalized.push_str(&format!(r#"<span style="display:block;font-size:12px;text-align:center;line-height:1.65;margin-top:8px">图 {:02}　{}</span>"#,i+1,&cap[2]));
            }
            end = hit.end();
        }
        normalized.push_str(&body[end..]);
        ensure!(!normalized.contains("data:image/"), "unconverted image");
        let mut chapter = 0;
        let h2 = Regex::new("<h2>(.*?)</h2>")?;
        body=h2.replace_all(&normalized,|c:&Captures<'_>|{
            chapter+=1;
            let label=["一","二","三","四","五","六","七","八","九","十"].get(chapter-1).map(|s|s.to_string()).unwrap_or_else(||chapter.to_string());
            if paper {
                format!(r#"<section style="margin:40px 0 22px;text-align:center"><section style="font-size:13px;color:{};letter-spacing:4px">—　{label}　—</section><section style="font-size:21px;line-height:1.55;font-weight:bold;margin-top:6px">{}</section></section>"#,accent,&c[1])
            }else{
                format!(r#"<h2 style="font-size:20px;color:{};margin:32px 0 16px">{chapter:02}　{}</h2>"#,accent,&c[1])
            }
        }).into_owned();
        if paper {
            let choice = Regex::new(r"<p><strong>(甲|乙|丙|丁)</strong>")?;
            body = choice.replace_all(&body,r#"<p style="margin:10px 0;padding:11px 14px;background:#f2e7d6;border-bottom:1px solid #cdbca6"><strong>$1</strong>"#).into_owned();
            let rule = Regex::new(r"<p><strong>([^<]+)</strong></p>")?;
            body = rule.replace_all(&body,r#"<p style="margin:25px 0;padding:12px 0;border-top:1px solid #a04b32;border-bottom:1px solid #a04b32"><strong>$1</strong></p>"#).into_owned();
            body = body.replace(
                "<blockquote>",
                &format!(r#"<blockquote><span style="display:block;color:{accent};font-size:22px">❝</span>"#),
            );
        }
        let font = if paper {
            "Songti SC,STSong,SimSun,serif"
        } else {
            "sans-serif"
        };
        let quote = if paper {
            "text-align:center;border-top:1px solid #caa581;border-bottom:1px solid #caa581"
        } else {
            "border-left:3px solid currentColor"
        };
        body=body.replace("<p>",r#"<p style="margin:0 0 20px;line-height:2;letter-spacing:.32px;overflow-wrap:anywhere">"#)
            .replace("<blockquote>",&format!(r#"<blockquote style="background:{};padding:14px 16px;margin:22px 0;{quote}">"#,t.wash))
            .replace("<strong>",&format!(r#"<strong style="color:{accent}{}">"#,if adaptive {";font-weight:700"}else{""}))
            .replace("<code>",&format!(r#"<code style="font:15px monospace;color:{};overflow-wrap:anywhere">"#,accent))
            .replace("<pre>",&format!(r#"<pre style="background:{};color:white;padding:14px;white-space:pre-wrap">"#,t.code))
            .replace("<a href=",&format!(r#"<a style="color:{accent};overflow-wrap:anywhere{}" href="#,if adaptive {";text-decoration:underline"}else{""}));
        if paper {
            body = body.replace(
                "<table>",
                r#"<table style="display:block;overflow-x:auto;max-width:100%">"#,
            );
        }
        let brand = if native && m.brand.trim().is_empty() {
            &t.name
        } else {
            &m.brand
        };
        let mut header = None;
        let mut footer = String::new();
        let mut signature = String::new();
        if let Some((main, tail)) = body.rsplit_once("<!-- signature -->") {
            signature =
                format!(r#"<section style="text-align:center;font-size:14px">{tail}</section>"#);
            body = main.to_owned();
        }
        const TUTORIAL: &str = "<!-- tutorial -->";
        if body.contains(TUTORIAL) || signature.contains(TUTORIAL) {
            ensure!(
                body.matches(TUTORIAL).count() == 1
                    && body.trim_end().ends_with(TUTORIAL)
                    && !signature.contains(TUTORIAL),
                "place [[tutorial]] once at the end, before [[signature]]"
            );
            ensure!(!source.is_empty(), "[[tutorial]] requires an HTTPS source");
            let hint = t
                .tutorial_footer
                .as_deref()
                .context("theme lacks tutorial footer")?;
            let card = format!(
                r#"<section style="margin:24px 0;padding:0 14px;border-left:3px solid {};color:inherit;font-size:15px;line-height:1.8"><strong style="display:block;color:inherit">配套实验</strong>{}</section>"#,
                t.accent,
                escape(hint)
            );
            body = body.replace(TUTORIAL, &card);
        }
        if let Some(bytes) = avatar {
            let picture = Picture::portrait(bytes)?;
            if t.portrait_header {
                ensure!(
                    ![&m.author, &m.brand, bio]
                        .iter()
                        .any(|s| s.contains("mp-image-slot-")),
                    "reserved image marker"
                );
                header = Some(motepress_theme::byline(
                    if native { "" } else { &m.author },
                    brand,
                    bio,
                    &format!("mp-image-slot-{}!", images.len()),
                    accent,
                    Some(&m.id),
                ));
            } else {
                footer = format!(
                    r#"<section style="text-align:center;border-top:1px solid #b89977;padding-top:22px"><img src="mp-image-slot-{}!" style="width:58px;height:58px;border-radius:50%" alt="{}"></section>"#,
                    images.len(),
                    escape(&m.author)
                );
            }
            images.push(picture);
        }
        let label = if native {
            escape(brand)
        } else {
            let label = if paper {
                format!("{}手记", escape(&m.author))
            } else {
                t.name.clone()
            };
            if brand.trim().is_empty() {
                label
            } else {
                format!("{}　·　{label}", escape(brand))
            }
        };
        let header=header.unwrap_or_else(||format!(r#"<section style="border-top:1px solid #b89977;text-align:center;padding:16px 0;color:{};font-size:13px;letter-spacing:1px">{label}　·　{}</section>"#,accent,escape(&m.id)));
        let links = if byline == Byline::Legacy {
            String::new()
        } else {
            super::links::appendix(&format!("{body}{signature}"), source)?
        };
        let html = format!(
            r#"<section style="background:{};color:{};font-family:{font};font-size:17px;line-height:2;padding:22px 18px;overflow-wrap:anywhere">{header}{body}{footer}{signature}{links}</section>"#,
            t.paper, t.ink
        );
        let plan = Self {
            comments: None,
            previous_receipt: None,
            title: m.title.clone(),
            author: m.author.clone(),
            portrait_header: !native && t.portrait_header && avatar.is_some(),
            digest: digest.into(),
            source: source.into(),
            cover,
            images,
            html,
            preview_css: t.preview_css,
        };
        plan.payload("preview", &vec!["x".repeat(256); plan.images.len()])?;
        Ok(plan)
    }

    /// A changed layout has a different hash. Only review may look up the
    /// previous receipt, and it must still verify the new payload in full.
    pub fn review_previous_layout(&mut self, previous: &Plan) -> Result<()> {
        self.previous_receipt = Some(super::receipt_name(previous)?);
        Ok(())
    }

    pub(crate) fn payload(&self, thumb: &str, urls: &[String]) -> Result<Value> {
        ensure!(urls.len() == self.images.len(), "missing body images");
        let body = self.fill(urls);
        ensure!(
            body.chars().count() < 20_000 && body.len() < 1_000_000,
            "WeChat HTML too long"
        );
        let mut payload = json!({"articles":[{"article_type":"news","title":self.title,"author":self.native_author(),"digest":self.digest,"content":body,"content_source_url":self.source,"thumb_media_id":thumb}]});
        if let Some(mode) = self.comments {
            mode.apply(&mut payload["articles"][0]);
        }
        Ok(payload)
    }
    fn fill(&self, urls: &[String]) -> String {
        let mut body = self.html.clone();
        for (i, url) in urls.iter().enumerate() {
            body = body.replace(&format!("mp-image-slot-{i}!"), &escape(url));
        }
        body
    }
    fn native_author(&self) -> &str {
        if self.portrait_header {
            ""
        } else {
            &self.author
        }
    }
    /// Match editor text without exporting draft HTML or media URLs.
    pub fn link_digests(&self) -> Vec<String> {
        use sha2::{Digest, Sha256};
        let doc = scraper::Html::parse_fragment(&self.html);
        doc.select(&scraper::Selector::parse("a[href]").unwrap())
            .filter_map(|a| a.value().attr("href"))
            .map(|s| format!("{:x}", Sha256::digest(s.as_bytes())))
            .collect()
    }

    pub fn text_digest(&self) -> String {
        use sha2::{Digest, Sha256};
        format!(
            "{:x}",
            Sha256::digest(super::summarize(&self.html).0.as_bytes())
        )
    }

    pub fn preview(&self) -> String {
        self.render_preview(false)
    }
    /// Bounded paper-letter controls. Keep adaptive emphasis in dark mode.
    pub fn typeset(mut self, size: u8, gap: u8, sans: bool, palette: u8) -> Result<Self> {
        ensure!(
            (15..=20).contains(&size) && [12, 16, 20, 24].contains(&gap) && palette <= 2,
            "invalid typography"
        );
        self.html = self
            .html
            .replacen(
                "font-size:17px;line-height:2;padding:22px",
                &format!("font-size:{size}px;line-height:2;padding:22px"),
                1,
            )
            .replace(
                "margin:0 0 20px;line-height:2;",
                &format!("margin:0 0 {gap}px;line-height:2;"),
            );
        if sans {
            self.html = self.html.replacen(
                "font-family:Songti SC,STSong,SimSun,serif",
                "font-family:sans-serif",
                1,
            );
        }
        if palette != 0 {
            self.html = self.html.replace(
                "1px solid #b89977",
                if palette == 1 {
                    "1px solid #074f91"
                } else {
                    "1px solid #156553"
                },
            );
        }
        self.payload("preview", &vec!["x".repeat(256); self.images.len()])?;
        Ok(self)
    }
    pub fn mobile_preview(&self) -> String {
        self.render_preview(true)
    }
    fn render_preview(&self, mobile: bool) -> String {
        let author = if self.portrait_header {
            String::new()
        } else {
            format!("<p>{}</p>", escape(&self.author))
        };
        let html = self.fill(&self.images.iter().map(Picture::uri).collect::<Vec<_>>());
        if mobile {
            return format!(
                r#"{}<img alt="封面预览" src="{}"><h1>{}</h1>{author}{html}</main></html>"#,
                include_str!("mobile.html"),
                self.cover.uri(),
                escape(&self.title)
            );
        }
        format!(
            r#"<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:"><title>{}</title><style>{}</style><body style="max-width:420px;margin:auto"><img style="width:100%" alt="封面预览" src="{}"><h1 style="font-size:22px">{}</h1>{author}{html}</body></html>"#,
            escape(&self.title),
            self.preview_css,
            self.cover.uri(),
            escape(&self.title)
        )
    }
}
