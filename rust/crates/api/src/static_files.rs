//! 前端静态资源：rust-embed 嵌入 web/dist（不修改前端源码），SPA 回退。
//! 路径指向 ../web/dist（相对 api crate），编译期嵌入。
use axum::http::{header, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "../../../web/dist"]
struct Assets;

/// SPA 回退：任意非 /api 路径，命中资源则按 MIME 返回，否则回 index.html。
pub async fn serve(uri: Uri) -> Response {
    let raw = uri.path().trim_start_matches('/');
    // 根路径须按 index.html 取 MIME（空串会落到 application/octet-stream，
    // 导致 WebView 把首页当下载而不是渲染）。
    let path = if raw.is_empty() { "index.html" } else { raw };
    if let Some(file) = Assets::get(path) {
        let mime = mime_for(path);
        return (
            StatusCode::OK,
            [(header::CONTENT_TYPE, mime)],
            file.data.into_owned(),
        ).into_response();
    }
    // 回退 index.html（SPA 路由）。
    if let Some(index) = Assets::get("index.html") {
        return (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
            index.data.into_owned(),
        ).into_response();
    }
    (StatusCode::NOT_FOUND, "frontend not built").into_response()
}

fn mime_for(path: &str) -> &'static str {
    if path.ends_with(".js") { "application/javascript; charset=utf-8" }
    else if path.ends_with(".css") { "text/css; charset=utf-8" }
    else if path.ends_with(".html") { "text/html; charset=utf-8" }
    else if path.ends_with(".json") { "application/json; charset=utf-8" }
    else if path.ends_with(".svg") { "image/svg+xml" }
    else if path.ends_with(".png") { "image/png" }
    else if path.ends_with(".ico") { "image/x-icon" }
    else { "application/octet-stream" }
}
