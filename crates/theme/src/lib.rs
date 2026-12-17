//! Trusted themes are bundled into the executable. No downloaded styles.
use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    pub name: String,
    pub label: String,
    pub ink: String,
    pub paper: String,
    pub accent: String,
    pub wash: String,
    pub code: String,
    pub style: String,
}

macro_rules! themes {
    ($($id:literal),+) => {
        pub const THEMES:&[(&str,&str)] = &[$(($id,include_str!(concat!("../../../themes/",$id,"/theme.toml")))),+];
    };
}
themes!(
    "blue-lab",
    "paper-letter",
    "terminal-night",
    "jade-minimal",
    "comic-story"
);

pub fn find(id: &str) -> Result<Theme> {
    let (_, source) = THEMES
        .iter()
        .find(|(key, _)| *key == id)
        .context("unknown theme, run motepress themes")?;
    Ok(toml::from_str(source)?)
}
