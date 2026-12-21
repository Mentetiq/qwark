//! Embedded web UI. `rust-embed` reads `web/` from disk in debug builds and bakes
//! it into the binary in release builds, so the shipped app has no external assets.

use axum::Json;
use axum::body::Body;
use axum::http::{Uri, header};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;
use serde_json::json;

#[derive(RustEmbed)]
#[folder = "web/"]
struct WebAssets;

const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
img-src 'self' data: blob:; font-src 'self'; connect-src 'self'; media-src 'self' blob:; \
object-src 'none'; base-uri 'none'; frame-ancestors 'none'";

fn asset_response(path: &str, file: rust_embed::EmbeddedFile) -> Response {
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    let mut content_type = mime.to_string();
    if content_type.starts_with("text/")
        || content_type == "application/json"
        || content_type == "application/javascript"
        || content_type == "image/svg+xml"
    {
        content_type.push_str("; charset=utf-8");
    }
    let mut builder = Response::builder()
        .status(axum::http::StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, "no-cache")
        .header("x-content-type-options", "nosniff")
        .header("referrer-policy", "no-referrer");
    if path.ends_with(".html") {
        builder = builder.header("content-security-policy", CSP);
    }
    match builder.body(Body::from(file.data.into_owned())) {
        Ok(response) => response,
        Err(err) => {
            tracing::error!(error = %err, path, "could not build static response");
            (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "asset response error",
            )
                .into_response()
        }
    }
}

fn index_response() -> Response {
    match WebAssets::get("index.html") {
        Some(file) => asset_response("index.html", file),
        None => (
            axum::http::StatusCode::NOT_FOUND,
            "web UI is missing from this build",
        )
            .into_response(),
    }
}

/// Serve embedded static files; unknown non-API paths fall back to the SPA shell.
pub async fn spa_fallback(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path.starts_with("api/") || path == "api" {
        return (
            axum::http::StatusCode::NOT_FOUND,
            Json(json!({ "error": "That API route does not exist.", "code": "not_found" })),
        )
            .into_response();
    }
    if path.is_empty() {
        return index_response();
    }
    if let Some(file) = WebAssets::get(path) {
        return asset_response(path, file);
    }
    // Missing files with an extension are real 404s; extension-less paths get the SPA shell.
    if path
        .rsplit('/')
        .next()
        .is_some_and(|last| last.contains('.'))
    {
        return (axum::http::StatusCode::NOT_FOUND, "not found").into_response();
    }
    index_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_web_folder_has_index() {
        // The file is expected in the repository; this guards against a broken embed path.
        assert!(
            WebAssets::get("index.html").is_some(),
            "web/index.html must be embedded"
        );
    }
}
