use super::*;
use serde::Deserialize;
use std::collections::BTreeMap;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Preferences {
    account: String,
    brand: String,
    author: String,
    #[serde(default)]
    native_author: bool,
    comments: Option<String>,
    #[serde(default)]
    collections: BTreeMap<String, String>,
}

pub(super) fn load(args: &mut DraftArgs, article: &Article) -> Result<()> {
    let Some(path) = &args.preferences else {
        return Ok(());
    };
    let p: Preferences = serde_json::from_slice(&fs::read(path)?)?;
    check_id(&p.account)?;
    ensure!(
        args.account.as_ref().is_none_or(|a| a == &p.account)
            && !p.brand.trim().is_empty()
            && p.brand == article.meta.brand
            && args.author.as_ref().unwrap_or(&article.meta.author) == &p.author,
        "account, author or brand mismatch"
    );
    if let Some(c) = &p.comments {
        ensure!(
            matches!(c.as_str(), "all" | "fans" | "off"),
            "invalid comments"
        )
    }
    args.comments = args.comments.take().or(p.comments);
    args.native_author |= p.native_author;
    let id = &article.meta.id;
    if args.collection.is_none() {
        args.collection = p
            .collections
            .get(id)
            .or_else(|| {
                id.split_once('-')
                    .and_then(|(prefix, _)| p.collections.get(prefix))
            })
            .cloned()
    }
    Ok(())
}
