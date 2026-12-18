mod catalog;
mod desk;
mod home;
mod ui;
use anyhow::{Result, ensure};
use axum::{
    Router,
    extract::{Path, Request, State},
    http::{HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use clap::Parser;
use std::{path::PathBuf, sync::Arc};

#[derive(Parser)]
#[command(version, about = "MotePress Studio on IPv4 loopback")]
struct Args {
    #[arg(long, default_value = ".motepress")]
    workspace: PathBuf,
    /// Optional separate article, preview and channel directory.
    #[arg(long)]
    library: Option<PathBuf>,
    /// Read visible appointment rows from the open WeChat home tab on macOS.
    #[arg(long)]
    chrome_home: bool,
    /// Opt into editing in a separate private directory.
    #[arg(long)]
    desk: Option<PathBuf>,
    /// Explicitly enable updates to existing drafts with local receipts.
    #[arg(long, requires = "desk")]
    wechat_config: Option<PathBuf>,
    /// Use 0 to let the OS choose a free port.
    #[arg(long, default_value_t = 7310)]
    port: u16,
}
struct Sources {
    live: PathBuf,
    library: PathBuf,
    chrome: bool,
    desk: Option<desk::Desk>,
}
type Root = Arc<Sources>;
async fn guard(State(host): State<String>, req: Request, next: Next) -> Response {
    if req
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        != Some(&host)
        || req
            .headers()
            .get("sec-fetch-site")
            .is_some_and(|v| v == "cross-site")
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    if req.uri().path() == "/edit"
        && req.method() == axum::http::Method::POST
        && (req
            .headers()
            .get(header::ORIGIN)
            .and_then(|v| v.to_str().ok())
            != Some(&format!("http://{host}"))
            || req
                .headers()
                .get("x-motepress")
                .is_none_or(|v| v != "editor"))
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let editor = req.uri().path() == "/editor";
    let preview = req.uri().path().starts_with("/preview/");
    let mut r = next.run(req).await;
    let h = r.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    h.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    h.insert(
        "cross-origin-resource-policy",
        HeaderValue::from_static("same-origin"),
    );
    h.insert("content-security-policy",HeaderValue::from_static(if preview{
        "sandbox; default-src 'none'; img-src data:; style-src 'unsafe-inline'; frame-ancestors 'self'; base-uri 'none'; form-action 'none'"
    }else if editor{
        "default-src 'none'; style-src 'self' 'unsafe-inline'; script-src 'self'; connect-src 'self'; img-src data:; frame-src 'self' about:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'"
    }else{
        "default-src 'none'; style-src 'self'; script-src 'self'; connect-src 'self'; img-src 'self' data:; frame-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'"
    }));
    r
}
async fn index(State(root): State<Root>) -> Result<Html<String>, StatusCode> {
    tokio::task::spawn_blocking(move || {
        let mut data = catalog::load(&root.live, &root.library).ok()?;
        if root.chrome {
            home::read(&mut data);
        }
        Some(Html(ui::page(data, root.desk.is_some())))
    })
    .await
    .ok()
    .flatten()
    .ok_or(StatusCode::INTERNAL_SERVER_ERROR)
}
async fn picture(
    State(root): State<Root>,
    Path((id, n)): Path<(String, usize)>,
) -> Result<Response, StatusCode> {
    tokio::task::spawn_blocking(move || {
        let a = catalog::article(&root.library, &id).ok()?;
        let (prefix, data) = a.assets.values().nth(n)?.split_once(',')?;
        let mime = match prefix {
            "data:image/jpeg;base64" => "image/jpeg",
            "data:image/png;base64" => "image/png",
            "data:image/gif;base64" => "image/gif",
            "data:image/webp;base64" => "image/webp",
            _ => return None,
        };
        Some(([(header::CONTENT_TYPE, mime)], STANDARD.decode(data).ok()?).into_response())
    })
    .await
    .ok()
    .flatten()
    .ok_or(StatusCode::NOT_FOUND)
}
async fn preview(
    State(root): State<Root>,
    Path((id, theme)): Path<(String, String)>,
) -> Result<Html<String>, StatusCode> {
    tokio::task::spawn_blocking(move || {
        motepress_core::check_id(&id).ok()?;
        if theme == "paper-letter" {
            let name = format!("previews/{id}-paper-letter-wechat.mobile.html");
            if catalog::file(&root.library, &name).ok()?.exists() {
                return String::from_utf8(catalog::bytes(&root.library, &name).ok()?)
                    .ok()
                    .map(Html);
            }
        }
        let mut a = catalog::article(&root.library, &id).ok()?;
        let t = motepress_theme::find(&theme).ok()?;
        a.markdown = a
            .markdown
            .lines()
            .filter(|l| !matches!(l.trim(), "[[signature]]" | "[[tutorial]]"))
            .collect::<Vec<_>>()
            .join("\n");
        motepress_render::render(&a, &t).ok().map(Html)
    })
    .await
    .ok()
    .flatten()
    .ok_or(StatusCode::NOT_FOUND)
}
fn app(root: Sources, host: String) -> Router {
    let router = Router::new()
        .route("/", get(index))
        .route("/asset/{id}/{n}", get(picture))
        .route("/preview/{id}/{theme}", get(preview))
        .route(
            "/studio.css",
            get(async || {
                (
                    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
                    include_str!("studio.css"),
                )
            }),
        )
        .route(
            "/studio.js",
            get(async || {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_str!("studio.js"),
                )
            }),
        );
    let router = if root.desk.is_some() {
        desk::routes(router)
    } else {
        router
    };
    router
        .with_state(Arc::new(root))
        .layer(middleware::from_fn_with_state(host, guard))
}
#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    ensure!(
        args.workspace.is_dir(),
        "choose an existing workspace with --workspace"
    );
    let live = args.workspace.canonicalize()?;
    let library = args
        .library
        .unwrap_or_else(|| live.clone())
        .canonicalize()?;
    ensure!(library.is_dir(), "choose an existing article library");
    ensure!(
        !args.chrome_home || cfg!(target_os = "macos"),
        "--chrome-home requires macOS"
    );
    let desk = args
        .desk
        .map(|dir| desk::Desk::open(dir, &live, &library, args.wechat_config))
        .transpose()?;
    let root = Sources {
        desk,
        live,
        library,
        chrome: args.chrome_home,
    };
    let listener =
        tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, args.port)).await?;
    let host = listener.local_addr()?.to_string();
    println!("MotePress Studio · http://{host}/");
    axum::serve(listener, app(root, host)).await?;
    Ok(())
}
