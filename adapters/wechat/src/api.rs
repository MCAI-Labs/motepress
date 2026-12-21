//! The production client has a fixed origin, no redirects and no automatic write retries.
use super::Picture;
use anyhow::{Context, Result, bail, ensure};
use reqwest::{
    blocking::{Client, RequestBuilder, multipart},
    redirect, retry,
};
use serde_json::{Value, json};
use std::time::Duration;

pub(crate) trait Api {
    fn list(&self, offset: u64) -> Result<Value>;
    fn upload(&self, p: &Picture, cover: bool) -> Result<String>;
    fn add(&self, request: &Value) -> Result<String>;
    fn get(&self, id: &str) -> Result<Value>;
    fn update(&self, request: &Value) -> Result<()>;
}

pub(crate) struct Wechat {
    http: Client,
    origin: String,
    token: String,
}

#[derive(Debug)]
pub(crate) struct Transient;
impl std::fmt::Display for Transient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("temporary service or network failure")
    }
}
impl std::error::Error for Transient {}

fn receive(req: RequestBuilder, step: &str) -> Result<Value> {
    let response = req
        .send()
        .map_err(|_| Transient)
        .with_context(|| format!("{step}: network failure, check remote state"))?;
    if response.status().is_server_error() || response.status().as_u16() == 408 {
        return Err(Transient)
            .with_context(|| format!("{step}: HTTP {}", response.status().as_u16()));
    }
    ensure!(
        response.status().is_success(),
        "{step}: HTTP {}",
        response.status().as_u16()
    );
    let data: Value = response
        .json()
        .map_err(|_| anyhow::anyhow!("{step}: invalid JSON response"))?;
    if let Some(code) = data.get("errcode").filter(|c| c.as_i64() != Some(0)) {
        let code = code.as_i64().context("invalid error code")?;
        if code == -1 {
            return Err(Transient).with_context(|| format!("{step}: WeChat busy"));
        }
        let hint = match code {
            88000 => "account lacks comment permission",
            40164 => "check the official API IP allowlist",
            48001 => "account lacks API permission",
            40013 | 40125 => "check account configuration",
            40014 | 42001 => "token invalid or expired",
            45009 => "API quota exceeded",
            _ => "consult WeChat API error codes",
        };
        bail!("{step}: WeChat {code}, {hint}");
    }
    Ok(data)
}

fn field(data: &Value, key: &str) -> Result<String> {
    Ok(data[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .context("incomplete API response")?
        .to_owned())
}

#[cfg(target_os = "macos")]
pub(super) fn credential(account: &str, key: &str) -> Result<String> {
    let output = std::process::Command::new("/usr/bin/security")
        .args([
            "find-generic-password",
            "-a",
            account,
            "-s",
            &format!("motepress.wechat.{key}"),
            "-w",
        ])
        .output()?;
    ensure!(
        output.status.success(),
        "missing or inaccessible Keychain entry motepress.wechat.{key}"
    );
    let value = std::str::from_utf8(&output.stdout)
        .context("invalid credential encoding")?
        .trim();
    ensure!(!value.is_empty(), "empty credential");
    Ok(value.into())
}

#[cfg(not(target_os = "macos"))]
pub(super) fn credential(_: &str, _: &str) -> Result<String> {
    bail!("live access requires macOS Keychain")
}

impl Wechat {
    pub fn connect(account: &str) -> Result<(Self, String)> {
        motepress_core::check_id(account)?;
        let appid = credential(account, "appid")?;
        let secret = credential(account, "secret")?;
        ensure!(
            appid.starts_with("wx") && appid.len() == 18 && appid.is_ascii() && secret.len() >= 16,
            "check AppID and secret in Keychain"
        );
        let origin = "https://api.weixin.qq.com/cgi-bin".to_string();
        let http = Client::builder()
            .https_only(true)
            .redirect(redirect::Policy::none())
            .retry(retry::never())
            .timeout(Duration::from_secs(35))
            .build()?;
        Self::authenticate(http, origin, appid, secret)
    }
    fn authenticate(
        http: Client,
        origin: String,
        appid: String,
        secret: String,
    ) -> Result<(Self, String)> {
        let data = receive(
            http.post(format!("{origin}/stable_token")).json(&json!({
                "grant_type":"client_credential","appid":appid,"secret":secret,"force_refresh":false
            })),
            "stable_token",
        )?;
        Ok((
            Self {
                http,
                origin,
                token: field(&data, "access_token")?,
            },
            appid,
        ))
    }
    fn post(&self, path: &str) -> RequestBuilder {
        self.http
            .post(format!("{}/{path}", self.origin))
            .query(&[("access_token", &self.token)])
    }
}

impl Api for Wechat {
    fn list(&self, offset: u64) -> Result<Value> {
        receive(
            self.post("draft/batchget")
                .json(&json!({"offset":offset,"count":20,"no_content":1})),
            "draft/batchget",
        )
    }
    fn upload(&self, p: &Picture, cover: bool) -> Result<String> {
        let name = if p.mime == "image/jpeg" {
            "asset.jpg"
        } else {
            "asset.png"
        };
        let part = multipart::Part::bytes(p.data.clone())
            .file_name(name)
            .mime_str(p.mime)?;
        let form = multipart::Form::new().part("media", part);
        let (req, key) = if cover {
            (
                self.post("material/add_material")
                    .query(&[("type", "image")]),
                "media_id",
            )
        } else {
            (self.post("media/uploadimg"), "url")
        };
        let value = field(&receive(req.multipart(form), "image upload")?, key)?;
        if !cover {
            let parsed = reqwest::Url::parse(&value)?;
            ensure!(
                matches!(parsed.scheme(), "http" | "https")
                    && parsed
                        .host_str()
                        .is_some_and(|s| s.ends_with(".qpic.cn") || s.ends_with(".qlogo.cn")),
                "unexpected image origin"
            );
        }
        Ok(value)
    }
    fn add(&self, request: &Value) -> Result<String> {
        field(
            &receive(self.post("draft/add").json(request), "draft/add")?,
            "media_id",
        )
    }
    fn update(&self, request: &Value) -> Result<()> {
        let reply = receive(self.post("draft/update").json(request), "draft/update")?;
        ensure!(reply["errcode"] == 0, "unconfirmed update");
        Ok(())
    }
    fn get(&self, id: &str) -> Result<Value> {
        receive(
            self.post("draft/get").json(&json!({"media_id":id})),
            "draft/get",
        )
    }
}

impl Wechat {
    pub(crate) fn published(&self) -> Result<Value> {
        receive(
            self.post("freepublish/batchget")
                .json(&json!({"offset":0,"count":20,"no_content":0})),
            "published records",
        )
    }
}

/// Read-only capability. Never accepts arbitrary URLs or write paths.
pub struct Statistics(Wechat);
pub const SERIES: [&str; 6] = [
    "getbizsummary",
    "getarticleread",
    "getarticleshare",
    "getarticletotaldetail",
    "getusersummary",
    "getusercumulate",
];
impl Statistics {
    pub fn connect(account: &str) -> Result<(Self, String)> {
        use sha2::{Digest, Sha256};
        let (api, id) = Wechat::connect(account)?;
        Ok((Self(api), format!("{:x}", Sha256::digest(id))))
    }
    pub fn day(&self, series: &str, date: &str) -> Result<Value> {
        ensure!(SERIES.contains(&series), "unknown metric");
        let api = &self.0;
        for attempt in 0..3 {
            let req = api
                .http
                .post(format!("https://api.weixin.qq.com/datacube/{series}"))
                .query(&[("access_token", &api.token)])
                .json(&json!({"begin_date":date,"end_date":date}));
            match receive(req, series) {
                Err(e) if attempt < 2 && e.is::<Transient>() => {
                    std::thread::sleep(Duration::from_secs(1 << attempt))
                }
                result => return result,
            }
        }
        unreachable!()
    }
}

#[cfg(test)]
mod wire {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
        thread,
    };

    #[test]
    fn local_http_contract_and_redaction() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}/cgi-bin", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let mut article = Value::Null;
            for route in [
                "stable_token",
                "freepublish/batchget",
                "draft/batchget",
                "media/uploadimg",
                "material/add_material",
                "draft/batchget",
                "draft/add",
                "draft/get",
                "draft/batchget",
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut reader = BufReader::new(&stream);
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                assert!(line.starts_with(&format!("POST /cgi-bin/{route}")));
                if route != "stable_token" {
                    assert!(line.contains("access_token=test-token"));
                }
                if route == "material/add_material" {
                    assert!(line.contains("type=image"));
                }
                let mut length = 0;
                loop {
                    let mut h = String::new();
                    assert!(reader.read_line(&mut h).unwrap() > 0);
                    if h == "\r\n" {
                        break;
                    }
                    if let Some(n) = h.to_lowercase().strip_prefix("content-length: ") {
                        length = n.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let payload = || serde_json::from_slice::<Value>(&body).unwrap();
                let reply=match route {
                    "stable_token"=>{
                        assert_eq!(payload()["force_refresh"],false);
                        json!({"access_token":"test-token","expires_in":7200})
                    }
                    "freepublish/batchget"=>{
                        assert_eq!(payload(),json!({"offset":0,"count":20,"no_content":0}));
                        json!({"item":[]})
                    }
                    "draft/batchget" if article.is_null()=>{
                        assert_eq!(payload()["offset"],0);
                        json!({"total_count":1,"item":[{"content":{"news_item":[{"title":"known"}]}}]})
                    }
                    "media/uploadimg"|"material/add_material"=>{
                        assert!(String::from_utf8_lossy(&body).contains("name=\"media\""));
                        if route=="media/uploadimg" {json!({"url":"https://mmbiz.qpic.cn/demo"})}else{json!({"media_id":"cover-id"})}
                    }
                    "draft/add"=>{
                        article=payload()["articles"][0].clone();
                        assert_eq!(article["author"],"示例作者");
                        assert_eq!(article["thumb_media_id"],"cover-id");
                        assert!(article["content"].as_str().unwrap().contains("https://mmbiz.qpic.cn/demo"));
                        json!({"media_id":"draft-id"})
                    }
                    "draft/get"=>{assert_eq!(payload()["media_id"],"draft-id");json!({"news_item":[article]})}
                    _=>json!({"errcode":40164,"errmsg":"not for logs test-token"})
                }.to_string();
                write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",reply.len(),reply).unwrap();
            }
        });
        let client = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let (api, app) =
            Wechat::authenticate(client, origin, "local".into(), "fixture".into()).unwrap();
        let d = tempfile::tempdir().unwrap();
        assert_eq!(api.published().unwrap()["item"], json!([]));
        crate::execute(&api, &crate::tests::plan(), d.path(), &app, "known").unwrap();
        let msg = api.list(0).unwrap_err().to_string();
        assert!(
            msg.contains("40164") && !msg.contains("test-token") && !msg.contains("not for logs")
        );
        server.join().unwrap();
    }
}
