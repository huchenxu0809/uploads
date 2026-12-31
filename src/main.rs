mod admin;
mod auth;
mod config;
mod db;
mod play;
mod qr;
mod state;
mod util;

use axum::{
    extract::DefaultBodyLimit,
    response::Redirect,
    routing::{get, post},
    Router,
};
use std::sync::{Arc, Mutex};
use tower_http::{
    services::ServeDir,
    trace::{DefaultMakeSpan, DefaultOnResponse, TraceLayer},
};
use tracing::Level;

use crate::state::AppState;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info,tower_http=info")),
        )
        .init();

    let cfg = std::sync::Arc::new(config::Config::from_env());
    tokio::fs::create_dir_all(cfg.videos_dir()).await?;

    let conn = db::open(&cfg.data_dir.join("uploads.db"))?;
    db::migrate(&conn)?;

    let state = AppState {
        db: Arc::new(Mutex::new(conn)),
        sessions: Arc::new(auth::Sessions::default()),
        cfg: cfg.clone(),
    };

    // 视频文件静态服务（支持 Range 分段播放）
    let media = ServeDir::new(cfg.videos_dir()).append_index_html_on_directories(false);

    let app = Router::new()
        .route("/", get(|| async { Redirect::to("/admin") }))
        .route("/healthz", get(|| async { "ok" }))
        .route("/v/{code}", get(play::play))
        .route("/admin/login", get(admin::login_page).post(admin::login_do))
        .route("/admin/logout", post(admin::logout))
        .route("/admin", get(admin::dashboard))
        .route("/admin/videos", post(admin::upload))
        .route("/admin/videos/{id}/qr", get(admin::qr_image))
        .route("/admin/videos/{id}/rename", post(admin::rename))
        .route("/admin/videos/{id}/replace", post(admin::replace))
        .route("/admin/videos/{id}/delete", post(admin::delete))
        .nest_service("/media", media)
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(DefaultMakeSpan::new().level(Level::INFO))
                .on_response(DefaultOnResponse::new().level(Level::INFO)),
        )
        .layer(DefaultBodyLimit::max(
            (cfg.upload_max_mb * 1024 * 1024).min(usize::MAX as u64) as usize,
        ))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&cfg.listen_addr).await?;
    if cfg.generated_password {
        tracing::warn!(
            "未设置 ADMIN_PASSWORD，已自动生成管理密码：{}（重启后会重新生成，请尽快通过环境变量固定）",
            cfg.admin_password
        );
    }
    tracing::info!("监听 {}，数据目录 {}，活码 BASE_URL={}",
        cfg.listen_addr,
        cfg.data_dir.display(),
        cfg.base_url.as_deref().unwrap_or("<由请求 Host 推导>")
    );

    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
            tracing::info!("收到退出信号，正在关闭…");
        })
        .await?;

    Ok(())
}
