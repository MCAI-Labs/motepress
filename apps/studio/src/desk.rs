//! Opt-in, isolated editing. No routes for publishing or altering a scheduler.
use crate::{Root, catalog};
use anyhow::{Context, Result, bail, ensure};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::{StatusCode, header},
    response::Html,
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use motepress_core::{Article, check_id};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Remote {
    account: String,
    witness: String,
    receipts: PathBuf,
}

pub struct Desk {
    dir: PathBuf,
    remote: Option<Remote>,
    gate: Mutex<()>,
    _lock: fs::File,
}
impl Desk {
    pub fn open(
        dir: PathBuf,
        live: &Path,
        library: &Path,
        config: Option<PathBuf>,
    ) -> Result<Self> {
        ensure!(!dir.is_symlink(), "linked desk");
        let live_path = live.canonicalize()?;
        let library_path = library.canonicalize()?;
        let (live, library) = (live_path.as_path(), library_path.as_path());
        let dir = dir
            .canonicalize()
            .context("supply an existing private desk directory")?;
        let remote = config
            .map(|p| -> Result<Remote> {
                let mut r: Remote = serde_json::from_slice(&fs::read(p)?)
                    .map_err(|_| anyhow::anyhow!("invalid remote configuration"))?;
                check_id(&r.account)?;
                r.receipts = r.receipts.canonicalize()?;
                ensure!(
                    r.receipts.is_dir()
                        && !r.receipts.starts_with(live)
                        && !r.receipts.starts_with(library)
                        && !r.witness.trim().is_empty()
                        && !r.witness.starts_with('-'),
                    "invalid draft settings"
                );
                Ok(r)
            })
            .transpose()?;
        for other in [live, library]
            .into_iter()
            .chain(remote.iter().map(|r| r.receipts.as_path()))
        {
            ensure!(
                !dir.starts_with(other) && !other.starts_with(&dir),
                "desk must be separate from inputs"
            );
        }
        let marker = catalog::file(&dir, "studio-v1")?;
        if !marker.exists() {
            ensure!(
                fs::read_dir(&dir)?.next().is_none(),
                "choose an empty directory"
            );
            write_new(&marker, b"MotePress Studio\n")?;
        }
        ensure!(fs::read(&marker)? == b"MotePress Studio\n", "invalid desk");
        let lock = fs::File::open(marker)?;
        lock.try_lock()
            .context("desk already open in another Studio")?;
        Ok(Self {
            _lock: lock,
            dir,
            remote,
            gate: Mutex::new(()),
        })
    }
}
pub fn routes(router: Router<Root>) -> Router<Root> {
    router
        .route("/editor", get(async || Html(include_str!("editor.html"))))
        .route(
            "/editor.js",
            get(async || {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_str!("editor.js"),
                )
            }),
        )
        .route(
            "/editor.css",
            get(async || {
                (
                    [(header::CONTENT_TYPE, "text/css")],
                    include_str!("editor.css"),
                )
            }),
        )
        .route(
            "/edit",
            post(api).layer(DefaultBodyLimit::max(48 * 1024 * 1024)),
        )
}
async fn api(
    State(root): State<Root>,
    Json(q): Json<Value>,
) -> Result<Json<Value>, (StatusCode, String)> {
    tokio::task::spawn_blocking(move || execute(&root, q))
        .await
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "操作异常".to_owned()))?
        .map(Json)
        .map_err(|e| {
            let msg = e.to_string();
            (
                StatusCode::CONFLICT,
                msg.strip_prefix("提示 ")
                    .unwrap_or("操作未完成，检查稿件、图像、配置与文件权限")
                    .to_owned(),
            )
        })
}
fn write_new(path: &Path, data: &[u8]) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().context("parent")?)?;
    tmp.write_all(data)?;
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(path)?;
    Ok(())
}
fn hash(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
fn field<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str().context("field")
}
fn list(dir: &Path) -> Result<Vec<String>> {
    if !dir.exists() {
        return Ok(vec![]);
    }
    let mut ids = vec![];
    for f in fs::read_dir(dir)? {
        let f = f?;
        let name = f.file_name().to_string_lossy().into_owned();
        if check_id(&name).is_ok() && f.file_type()?.is_dir() {
            ids.push(name);
        }
    }
    ids.sort();
    Ok(ids)
}
fn versions(dir: &Path) -> Result<u64> {
    if !dir.exists() {
        return Ok(0);
    }
    let mut n = 0;
    for f in fs::read_dir(dir)? {
        let name = f?.file_name();
        if let Some(v) = name
            .to_str()
            .and_then(|s| s.strip_suffix(".json"))
            .and_then(|s| s.parse::<u64>().ok())
        {
            n = n.max(v)
        }
    }
    Ok(n)
}
fn revision(dir: &Path, n: u64) -> Result<Value> {
    let mut doc: Value = serde_json::from_slice(&catalog::bytes(dir, &format!("{n}.json"))?)?;
    let assets = doc["article"]["assets"].as_object_mut().context("assets")?;
    for value in assets.values_mut() {
        let key = value.as_str().context("hash")?;
        ensure!(
            key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit()),
            "bad hash"
        );
        let bytes = catalog::bytes(dir, &format!("{key}.asset"))?;
        ensure!(hash(&bytes) == key, "bad asset");
        *value = Value::String(String::from_utf8(bytes)?);
    }
    Ok(doc)
}
fn asset(name: &str, uri: &str) -> Result<Vec<u8>> {
    ensure!(
        !name.starts_with('.')
            && name.len() <= 200
            && !name.contains(['/', '\\', ':'])
            && !name.is_empty(),
        "提示 请使用不含目录的图片名称"
    );
    let (prefix, data) = uri.split_once(',').context("image")?;
    let bytes = STANDARD.decode(data)?;
    ensure!(
        bytes.len() <= 10 * 1024 * 1024
            && match prefix {
                "data:image/jpeg;base64" => bytes.starts_with(&[255, 216, 255]),
                "data:image/png;base64" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
                "data:image/webp;base64" =>
                    bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
                "data:image/gif;base64" => bytes.starts_with(b"GIF8"),
                _ => false,
            },
        "提示 图片格式无效或超过 10 MB"
    );
    Ok(bytes)
}
fn save(dir: &Path, n: u64, id: &str, mut doc: Value) -> Result<Value> {
    let a: Article = serde_json::from_value(doc["article"].clone())?;
    ensure!(
        a.schema == 1 && a.meta.id == id && a.assets.len() <= 80,
        "bad id"
    );
    fs::create_dir_all(dir)?;
    for (name, uri) in a.assets {
        asset(&name, &uri)?;
        let key = hash(uri.as_bytes());
        let file = catalog::file(dir, &format!("{key}.asset"))?;
        if !file.exists() {
            write_new(&file, uri.as_bytes())?;
        }
        doc["article"]["assets"][name] = Value::String(key);
    }
    write_new(&dir.join(format!("{n}.json")), &serde_json::to_vec(&doc)?)?;
    Ok(json!({"version":n}))
}
// Read the latest metadata without loading any image payload.
fn agenda(desk: &Desk) -> Result<Vec<Value>> {
    let mut plans = vec![];
    for id in list(&catalog::file(&desk.dir, "drafts")?)? {
        let dir = catalog::file(&desk.dir, &format!("drafts/{id}"))?;
        let n = versions(&dir)?;
        if n == 0 {
            continue;
        }
        let doc: Value = serde_json::from_slice(&catalog::bytes(&dir, &format!("{n}.json"))?)?;
        if let Some(at) = doc["at"].as_str().filter(|v| !v.is_empty()) {
            let meta = &doc["article"]["meta"];
            plans.push(json!({"id":id,"title":meta["title"],"brand":meta["brand"],"at":at}));
        }
    }
    plans.sort_by(|a, b| a["at"].as_str().cmp(&b["at"].as_str()));
    Ok(plans)
}
fn execute(root: &Root, mut q: Value) -> Result<Value> {
    let desk = root.desk.as_ref().context("disabled")?;
    let op = field(&q, "op")?.to_owned();
    if op == "settings" {
        let settings = &q["settings"];
        ensure!(
            matches!(settings["delay"].as_str(), Some("1000" | "3000" | "5000"))
                && settings["alerts"].is_boolean()
                && settings["compress"].is_boolean()
                && matches!(settings["width"].as_str(), Some("360" | "390" | "430")),
            "invalid settings"
        );
        let data = json!({"alerts":settings["alerts"],"compress":settings["compress"],"delay":settings["delay"],"width":settings["width"]});
        let mut tmp = tempfile::NamedTempFile::new_in(&desk.dir)?;
        tmp.write_all(&serde_json::to_vec(&data)?)?;
        tmp.as_file().sync_all()?;
        tmp.persist(catalog::file(&desk.dir, "settings.json")?)?;
        return Ok(data);
    }
    if op == "list" {
        let settings: Value = if catalog::file(&desk.dir, "settings.json")?.exists() {
            serde_json::from_slice(&catalog::bytes(&desk.dir, "settings.json")?)?
        } else {
            json!({})
        };
        let data = catalog::load(&root.live, &root.library)?;
        let ids = data
            .rows
            .iter()
            .filter(|r| r.local)
            .map(|r| &r.id)
            .collect::<Vec<_>>();
        let alerts = data
            .rows
            .iter()
            .filter(|r| r.review)
            .map(|r| &r.id)
            .collect::<Vec<_>>();
        return Ok(
            json!({"settings":settings,"agenda":agenda(desk)?,"library":ids,"drafts":list(&catalog::file(&desk.dir,"drafts")?)?,"alerts":alerts,"invalid":data.invalid,"remote":desk.remote.is_some(),"name":desk.dir.file_name().and_then(|v|v.to_str())}),
        );
    }
    if op == "preview" {
        let mut a: Article = serde_json::from_value(q["article"].take())?;
        a.markdown = a
            .markdown
            .lines()
            .filter(|l| !matches!(l.trim(), "[[tutorial]]" | "[[signature]]"))
            .collect::<Vec<_>>()
            .join("\n");
        let theme = motepress_theme::find(field(&q, "theme")?)?;
        return Ok(
            json!({"html":motepress_render::render(&a,&theme).context("提示 请检查 Markdown 图片引用")?}),
        );
    }
    let id = field(&q, "id")?.to_owned();
    check_id(&id)?;
    let _guard = desk.gate.lock().map_err(|_| anyhow::anyhow!("locked"))?;
    let dir = catalog::file(&desk.dir, &format!("drafts/{id}"))?;
    let n = versions(&dir)?;
    let get = |version: u64| -> Result<Value> {
        if version > 0 {
            return revision(&dir, version);
        }
        let article = catalog::article(&root.library, &id)?;
        let plan = format!("schedules/{id}.schedule.json");
        let source = if catalog::file(&root.live, &plan)?.exists() {
            serde_json::from_slice::<Value>(&catalog::bytes(&root.live, &plan)?)?["source"].clone()
        } else {
            json!("")
        };
        Ok(json!({"article":article,"source":source}))
    };
    if op == "open" {
        let v = q["version"].as_u64().unwrap_or(n);
        ensure!(v <= n, "bad version");
        return Ok(json!({"doc":get(v)?,"version":n}));
    }
    ensure!(
        q["version"].as_u64() == Some(n),
        "提示 另一个窗口已保存，请先导出当前内容，再重新打开"
    );
    if op == "save" {
        if n == 0 && q["fresh"] == true {
            ensure!(
                !catalog::file(&root.library, &format!("articles/{id}.json"))?.exists(),
                "提示 编号已存在，请改用新编号"
            );
        }
        return save(&dir, n + 1, &id, q["doc"].take());
    }
    let doc = get(n)?;
    let article: Article = serde_json::from_value(doc["article"].clone())?;
    article.check().context("提示 请填写标题和正文")?;
    ensure!(
        article.meta.id == id
            && article.meta.cover.is_some()
            && !article.meta.author.trim().is_empty()
            && !article.meta.brand.trim().is_empty(),
        "提示 请填写作者、品牌并选择封面"
    );
    run(root, desk, &q, &doc, &article)
}

fn command(work: &Path) -> Result<Command> {
    let exe = std::env::current_exe()?
        .with_file_name(format!("motepress{}", std::env::consts::EXE_SUFFIX));
    ensure!(
        exe.is_file() && !exe.is_symlink(),
        "提示 请同时构建同目录的 motepress CLI"
    );
    let mut cmd = Command::new(exe);
    cmd.stdin(Stdio::null()).arg("--workspace").arg(work);
    Ok(cmd)
}
fn output(c: &mut Command, error: &str) -> Result<String> {
    let result = c.output()?;
    ensure!(result.status.success(), "提示 {error}");
    Ok(String::from_utf8(result.stdout)?)
}
fn digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
fn run(root: &Root, desk: &Desk, q: &Value, doc: &Value, a: &Article) -> Result<Value> {
    let id = &a.meta.id;
    let source = doc["source"].as_str().unwrap_or("");
    if !source.is_empty() {
        let u = url::Url::parse(source).context("提示 请填写 HTTPS 原文地址")?;
        ensure!(
            u.scheme() == "https"
                && u.has_host()
                && u.username().is_empty()
                && u.password().is_none()
                && u.query().is_none()
                && u.fragment().is_none(),
            "提示 原文地址须为不带参数的 HTTPS 链接"
        );
    }
    let tmp = tempfile::tempdir_in(&desk.dir)?;
    let bundle = tmp.path().join("input");
    fs::create_dir(&bundle)?;
    for (name, uri) in &a.assets {
        write_new(&bundle.join(name), &asset(name, uri)?)?;
    }
    let op = field(q, "op")?;
    let mut meta = serde_json::to_value(&a.meta)?;
    if op == "channels" {
        let alias = field(doc, "slug")?;
        check_id(alias)?;
        ensure!(
            alias.is_ascii() && !alias.starts_with('-'),
            "提示 渠道编号请使用英文字母、数字、连字符"
        );
        meta["id"] = json!(alias);
    }
    let input = bundle.join("article.md");
    write_new(
        &input,
        format!("---\n{meta}\n---\n{}", a.markdown).as_bytes(),
    )?;
    let approved = q["approval"].as_str().unwrap_or("");
    ensure!(approved.is_empty() || digest(approved), "invalid approval");
    let export = catalog::file(&desk.dir, &format!("exports/{id}"))?;
    let mut cmd = command(tmp.path())?;
    match op {
        "channels" => {
            let cfg = &doc["channels"];
            let mut config = json!({"article":"article.md","native_author":true});
            for k in [
                "owner", "repo", "lesson", "revision", "site", "summary", "english",
            ] {
                config[k] = json!(field(cfg, k)?);
            }
            let file = bundle.join("config.json");
            write_new(&file, &serde_json::to_vec(&config)?)?;
            let mut sync = command(&export)?;
            sync.args(["sync", field(doc, "slug")?, "--config"])
                .arg(file);
            if approved.is_empty() {
                sync.arg("--dry-run");
            } else {
                sync.args(["--apply", approved]);
            }
            let result = output(
                &mut sync,
                "三渠道检查未通过，请核对配置、40 位提交号、摘要和独立成行的配图，或重新比较版本",
            )?;
            let (summary, approval) = result.rsplit_once("sync --apply ").unwrap_or((&result, ""));
            Ok(
                json!({"message":summary.trim(),"approval":approval.trim(),"folder":format!("exports/{id}/channels")}),
            )
        }
        "draft" | "wechat" => {
            let remote = if op == "wechat" {
                let r = desk
                    .remote
                    .as_ref()
                    .context("提示 启动时未配置微信原草稿回执")?;
                ensure!(
                    {
                        let data = catalog::load(&root.live, &root.library)?;
                        data.invalid == 0
                            && !data.rows.iter().any(|r| {
                                !r.at.is_empty()
                                    && (r.id == *id
                                        || (r.brand == a.meta.brand && r.title == a.meta.title))
                            })
                    },
                    "提示 已排期文章禁止在线更新"
                );
                ensure!(!source.is_empty(), "提示 先核对原文链接");
                cmd = command(&r.receipts)?;
                Some(r)
            } else {
                None
            };
            cmd.arg("draft").arg(&input).args([
                "--theme",
                "paper-letter",
                "--native-author",
                "--mobile",
                "--source",
                source,
            ]);
            if let Some(r) = remote {
                cmd.args([
                    "--account",
                    &r.account,
                    "--expect-draft",
                    &r.witness,
                    "--sync-check",
                ]);
                if !approved.is_empty() {
                    cmd.args(["--apply-revision", approved]);
                }
                let status = output(
                    &mut cmd,
                    "微信核验未完成，请检查回执、身份和原草稿，写入结果不明时先回读，勿重复提交",
                )?;
                let summary = status.lines().last().context("empty remote report")?;
                let (message, tail) = summary
                    .rsplit_once("--apply-revision ")
                    .unwrap_or((summary, ""));
                let approval = tail.chars().take(64).collect::<String>();
                ensure!(
                    approval.is_empty() || digest(&approval),
                    "unexpected response"
                );
                return Ok(json!({"message":message,"approval":approval}));
            }
            output(
                &mut cmd,
                "微信预检失败，请核对标题、作者、封面、图片大小与正文链接",
            )?;
            let file = format!("previews/{id}-paper-letter-wechat.mobile.html");
            let html = catalog::bytes(tmp.path(), &file)?;
            let name = format!("draft-{}.html", hash(&html));
            fs::create_dir_all(&export)?;
            let dest = catalog::file(&export, &name)?;
            if !dest.exists() {
                write_new(&dest, &html)?;
            }
            Ok(
                json!({"message":"微信离线草稿已生成，未上传","folder":format!("exports/{id}/{name}"),"html":String::from_utf8(html)?}),
            )
        }
        "schedule" => {
            let at = field(doc, "at")?;
            let notify = doc["notify"] == true;
            cmd.args(["schedule", "plan"]).arg(&input).args([
                "--at",
                at,
                "--native-author",
                "--source",
                source,
            ]);
            if notify {
                cmd.args(["--notify", "--audience", "all"]);
            }
            output(
                &mut cmd,
                "排期预检失败，请检查未来北京时间、作者、配图及原文地址",
            )?;
            output(
                command(tmp.path())?.args(["schedule", "check"]).arg(&input),
                "排期与正文不匹配",
            )?;
            let plan: Value = serde_json::from_slice(&catalog::bytes(
                tmp.path(),
                &format!("schedules/{id}.schedule.json"),
            )?)?;
            let data = catalog::load(&root.live, &root.library)?;
            let blocked = data.invalid > 0
                || data.rows.iter().any(|r| {
                    !r.at.is_empty()
                        && (r.id == *id
                            || (r.brand == a.meta.brand && (r.title == a.meta.title || r.at == at)))
                });
            let clash = agenda(desk)?.iter().any(|p| {
                p["id"] != *id
                    && p["brand"] == a.meta.brand
                    && (p["at"] == at || p["title"] == a.meta.title)
            });
            if blocked || clash {
                return Ok(
                    json!({"message":"本地预检通过。已有排期、时间冲突或记录不完整，已阻止重复交接。","blocked":true}),
                );
            }
            Ok(
                json!({"message":"预检通过，尚未提交。下载任务并在微信原稿页使用 MotePress 扩展，核对后由本人扫码确认。","plan":plan}),
            )
        }
        _ => bail!("unknown action"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sources;
    use std::sync::Arc;

    #[test]
    fn revisions_are_immutable_and_stale_writers_fail() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path().join("desk");
        let live = tmp.path().join("live");
        fs::create_dir(&dir)?;
        fs::create_dir(&live)?;
        let desk = Desk::open(dir.clone(), &live, &live, None)?;
        assert!(Desk::open(dir.clone(), &live, &live, None).is_err());
        let root = Arc::new(Sources {
            live: live.clone(),
            library: live.clone(),
            chrome: false,
            desk: Some(desk),
        });
        let doc = json!({"article":{"schema":1,"meta":{"id":"DEMO","title":"Hello"},"assets":{},"markdown":"body"}});
        let mut q = json!({"op":"save","id":"DEMO","version":0,"doc":doc});
        assert_eq!(execute(&root, q.clone())?["version"], 1);
        assert!(execute(&root, q.clone()).is_err());
        q["doc"]["article"]["markdown"] = json!("second");
        q["version"] = json!(1);
        assert_eq!(execute(&root, q)?["version"], 2);
        let old = execute(&root, json!({"op":"open","id":"DEMO","version":1}))?;
        assert_eq!(old["doc"], doc);
        assert_eq!(old["version"], 2);
        assert_eq!(fs::read_dir(live)?.count(), 0);
        Ok(())
    }

    #[test]
    fn private_directory_and_media_boundaries() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        let live = root.join("live");
        fs::create_dir_all(live.join("child"))?;
        assert!(Desk::open(live.join("child"), &live, &live, None).is_err());
        assert!(Desk::open(root.to_owned(), &live, &live, None).is_err());
        let unrelated = root.join("unrelated");
        fs::create_dir(&unrelated)?;
        fs::write(unrelated.join("notes"), "keep")?;
        assert!(Desk::open(unrelated.clone(), &live, &live, None).is_err());
        assert!(!unrelated.join("studio-v1").exists());
        assert!(asset("../bad.jpg", "data:image/jpeg;base64,/9j/").is_err());
        assert!(asset("bad.jpg", "data:image/jpeg;base64,SGVsbG8=").is_err());
        assert!(asset("bad.svg", "data:image/svg+xml;base64,SGVsbG8=").is_err());
        Ok(())
    }
}
