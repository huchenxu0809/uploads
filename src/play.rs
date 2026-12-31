use axum::{
    extract::{Path, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
};

use crate::{config::Config, db, state::AppState, util};

/// 对外访问基地址：优先 BASE_URL，否则从请求头推导（需反代设置 X-Forwarded-Proto/Host）
pub fn base_url(cfg: &Config, headers: &HeaderMap) -> String {
    if let Some(b) = &cfg.base_url {
        return b.clone();
    }
    let scheme = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .map(|v| v.trim())
        .filter(|v| !v.is_empty())
        .unwrap_or("http");
    let host = headers
        .get("x-forwarded-host")
        .or_else(|| headers.get(header::HOST))
        .and_then(|v| v.to_str().ok())
        .unwrap_or("localhost");
    format!("{scheme}://{host}")
}

pub fn play_url(cfg: &Config, headers: &HeaderMap, code: &str) -> String {
    format!("{}/v/{code}", base_url(cfg, headers))
}

/// 扫码入口：/v/{code} —— 微信内置浏览器打开的 H5 播放页
pub async fn play(
    State(st): State<AppState>,
    Path(code): Path<String>,
) -> Result<Response, (StatusCode, Html<String>)> {
    if code.len() > 64 || !code.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Ok(not_found_page());
    }
    let video = {
        let conn = st.db.lock().unwrap();
        match db::get_by_code(&conn, &code) {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("查询活码失败: {e:#}");
                return Err((StatusCode::INTERNAL_SERVER_ERROR, Html(server_error_html())));
            }
        }
    };
    let Some(v) = video else {
        return Ok(not_found_page());
    };
    {
        let conn = st.db.lock().unwrap();
        let _ = db::bump_scan(&conn, v.id);
    }
    Ok(Html(play_html(&v.title, &v.filename)).into_response())
}

fn play_html(title: &str, filename: &str) -> String {
    let t = util::escape_html(title);
    let src = format!("/media/{}", util::escape_html(filename));
    format!(
        r#"<!doctype html>
<html lang="zh">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<title>{t}</title>
<style>
  * {{ box-sizing: border-box; }}
  body {{ margin: 0; background: #111; font-family: -apple-system, "PingFang SC", "Helvetica Neue", sans-serif; }}
  .wrap {{ max-width: 720px; margin: 0 auto; min-height: 100svh; display: flex; flex-direction: column; background: #111; }}
  h1 {{ color: #fff; font-size: 16px; font-weight: 500; margin: 0; padding: 14px 16px; line-height: 1.5; }}
  video {{ width: 100%; background: #000; display: block; }}
  .tip {{ color: #666; font-size: 12px; text-align: center; padding: 24px 16px; margin-top: auto; }}
</style>
</head>
<body>
<div class="wrap">
  <h1>{t}</h1>
  <video src="{src}" controls playsinline webkit-playsinline x5-video-player-type="h5" preload="metadata"></video>
  <div class="tip">若无法播放，请点击画面中的播放按钮</div>
</div>
</body>
</html>"#
    )
}

fn not_found_page() -> Response {
    (
        StatusCode::NOT_FOUND,
        Html(format!(
            "<!doctype html><html lang=\"zh\"><head><meta charset=\"utf-8\">\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
             <title>二维码已失效</title></head>\
             <body style=\"font-family:sans-serif;text-align:center;padding-top:80px;\">\
             <h2 style=\"color:#333;\">二维码已失效</h2>\
             <p style=\"color:#888;\">该活码不存在或已被管理员删除</p></body></html>"
        )),
    )
        .into_response()
}

fn server_error_html() -> String {
    "<!doctype html><html lang=\"zh\"><head><meta charset=\"utf-8\">\
     <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
     <title>服务出错</title></head>\
     <body style=\"font-family:sans-serif;text-align:center;padding-top:80px;\">\
     <h2 style=\"color:#333;\">服务出错</h2>\
     <p style=\"color:#888;\">请稍后重试</p></body></html>"
        .to_string()
}
