//! Portable, source-level article snapshot. No HTML, platform state or secrets.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Metadata {
    pub id: String,
    pub title: String,
    pub author: String,
    pub brand: String,
    pub language: String,
    pub tags: Vec<String>,
    pub cover: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Article {
    pub schema: u8,
    pub meta: Metadata,
    pub markdown: String,
    /// Markdown path -> data URI. The import is independent of the original files.
    pub assets: BTreeMap<String, String>,
}

pub fn check_id(id: &str) -> Result<()> {
    ensure!(
        (1..=80).contains(&id.chars().count())
            && id
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_')),
        "ID must contain 1–80 letters, numbers, '-' or '_'"
    );
    Ok(())
}

impl Article {
    pub fn check(&self) -> Result<()> {
        ensure!(self.schema == 1, "unsupported article schema");
        check_id(&self.meta.id)?;
        ensure!(
            !self.meta.title.trim().is_empty(),
            "title or leading H1 required"
        );
        ensure!(!self.markdown.trim().is_empty(), "empty article body");
        Ok(())
    }
}
