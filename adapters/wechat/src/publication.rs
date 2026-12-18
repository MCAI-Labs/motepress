//! Only public article URLs may leave the adapter. Never return raw API records.
use super::*;
use reqwest::Url;

pub fn public_url(raw: &str) -> bool {
    let Ok(u) = Url::parse(raw) else { return false };
    if !raw.starts_with("https://mp.weixin.qq.com/s") || u.as_str() != raw || u.fragment().is_some()
    {
        return false;
    }
    let key = |v: &str| {
        !v.is_empty()
            && v.len() <= 128
            && v.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_=".contains(&b))
    };
    if let Some(slug) = u.path().strip_prefix("/s/") {
        return u.query().is_none() && key(slug);
    }
    let fields: Vec<_> = u.query_pairs().collect();
    u.path() == "/s"
        && fields.len() == 4
        && ["__biz", "mid", "idx", "sn"]
            .iter()
            .all(|k| fields.iter().any(|(n, v)| n == *k && key(v)))
}

pub fn lookup(account: &str, title: &str, at: i64) -> Result<Option<String>> {
    let (client, _) = Wechat::connect(account)?;
    select(&client.published()?, title, at)
}
fn select(data: &Value, title: &str, at: i64) -> Result<Option<String>> {
    let mut result = None;
    for record in data["item"].as_array().context("missing records")? {
        let content = &record["content"];
        let Some(items) = content["news_item"].as_array() else {
            continue;
        };
        let [article] = items.as_slice() else {
            continue;
        };
        if article["title"] != title {
            continue;
        }
        // update_time narrows the search but is not a verified publish timestamp.
        let updated = content["update_time"]
            .as_i64()
            .or_else(|| record["update_time"].as_i64())
            .context("missing timestamp")?;
        if updated.abs_diff(at) > 3600 {
            continue;
        }
        let url = article["url"].as_str().context("missing article URL")?;
        ensure!(
            public_url(url) && result.is_none(),
            "ambiguous publication or unsafe URL"
        );
        result = Some(url.to_owned());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn unique_recent_public_only() {
        let url = "https://mp.weixin.qq.com/s/test";
        let item = json!({"content":{"update_time":5000,"news_item":[{"title":"Demo","url":url}]}});
        let data = json!({"item":[item]});
        assert_eq!(select(&data, "Demo", 4999).unwrap().as_deref(), Some(url));
        assert!(select(&data, "Demo", 0).unwrap().is_none());
        assert!(select(&json!({"item":[item,item]}), "Demo", 5000).is_err());
        for bad in [
            "https://mp.weixin.qq.com/s/foo?token=x",
            "https://mp.weixin.qq.com/cgi-bin/home",
            "https://mp.weixin.qq.com.evil.com/s/x",
            "https://mp.weixin.qq.com/s/x#secret",
        ] {
            assert!(!public_url(bad));
        }
    }
}
