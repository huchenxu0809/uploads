use axum::{
    extract::{
        multipart::{Field, Multipart, MultipartError},
        Path, Query, State,
    },
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Redirect, Response},
    Form,
};
use serde::Deserialize;
use tokio::io::AsyncWriteExt;

use crate::{auth, db, play, qr, state::AppState, util};

// ---------- 错误 ----------

pub struct AppError(anyhow::Error);

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        tracing::error!("后台请求出错: {:#}", self.0);
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "服务器内部错误，请查看日志",
        )
            .into_response()
    }
}

impl From<anyhow::Error> for AppError {
    fn from(e: anyhow::Error) -> Self {
        Self(e)
    }
}

impl From<MultipartError> for AppError {
    fn from(e: MultipartError) -> Self {
        Self(anyhow::anyhow!("multipart 读取失败: {e}"))
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        Self(anyhow::Error::new(e))
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        Self(anyhow::Error::new(e))
    }
}

// ---------- 登录 ----------

pub async fn login_page() -> Html<String> {
    Html(format!(
        "<!doctype html><html lang=\"zh\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>登录 · 视频活码管理</title><style>{CSS}</style></head>\
         <body><div class=\"login\">\
         <h1>视频活码管理</h1>\
         <form method=\"post\" action=\"/admin/login\">\
         <input type=\"password\" name=\"password\" placeholder=\"管理密码\" required autofocus>\
         <button type=\"submit\">登录</button></form></div></body></html>"
    ))
}

#[derive(Deserialize)]
pub struct LoginReq {
    pub password: String,
}

pub async fn login_do(
    State(st): State<AppState>,
    headers: HeaderMap,
    Form(f): Form<LoginReq>,
) -> Response {
    // 常量时间比较，避免时序侧信道
    if !constant_time_eq(f.password.as_bytes(), st.cfg.admin_password.as_bytes()) {
        return (
            StatusCode::UNAUTHORIZED,
            [("content-type", "text/html; charset=utf-8")],
            "<!doctype html><meta charset=\"utf-8\">密码错误，<a href=\"/admin/login\">返回重试</a>"
                .to_string(),
        )
            .into_response();
    }
    let token = st.sessions.create();
    let cookie = auth::session_cookie(&token, auth::is_https(&headers));
    ([(header::SET_COOKIE, cookie)], Redirect::to("/admin")).into_response()
}

pub async fn logout(State(st): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(sid) = auth::sid_from_headers(&headers) {
        st.sessions.remove(&sid);
    }
    (
        [(
            header::SET_COOKIE,
            auth::clear_cookie(auth::is_https(&headers)),
        )],
        Redirect::to("/admin/login"),
    )
        .into_response()
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter()
        .zip(b.iter())
        .fold(0u8, |acc, (x, y)| acc | (x ^ y))
        == 0
}

// ---------- 后台首页 ----------

#[derive(Deserialize)]
pub struct ListQuery {
    pub created: Option<i64>,
}

pub async fn dashboard(
    State(st): State<AppState>,
    _a: auth::Admin,
    headers: HeaderMap,
    Query(q): Query<ListQuery>,
) -> Result<Html<String>, AppError> {
    let videos = {
        let conn = st.db.lock().unwrap();
        db::list(&conn)?
    };
    let base = play::base_url(&st.cfg, &headers);
    let flash = match q.created {
        Some(id) => {
            let v = {
                let conn = st.db.lock().unwrap();
                db::get_by_id(&conn, id)?
            };
            v.map(|v| {
                let url = play::play_url(&st.cfg, &headers, &v.code);
                format!(
                    "<div class=\"flash\">✅ 活码已生成：<a href=\"{url}\" target=\"_blank\">{url}</a>\
                     &nbsp;请<a href=\"/admin/videos/{id}/qr\"><b>下载二维码</b></a>打印使用。\
                     以后可随时替换视频，二维码不变。</div>"
                )
            })
        }
        None => None,
    };
    let flash = flash.unwrap_or_default();

    let mut rows = String::new();
    for v in &videos {
        let url = format!("{base}/v/{}", v.code);
        rows.push_str(&format!(
            "<tr>\
             <td>{id}</td>\
             <td class=\"t\" title=\"{orig}\">{title}</td>\
             <td><a href=\"{url}\" target=\"_blank\">{code}</a></td>\
             <td class=\"qrtd\"><a href=\"/admin/videos/{id}/qr\" target=\"_blank\"><img class=\"qr\" src=\"/admin/videos/{id}/qr?inline=1\" alt=\"二维码\"></a></td>\
             <td>{scans}</td>\
             <td>{size}</td>\
             <td>{updated}</td>\
             <td class=\"ops\">\
               <form method=\"post\" action=\"/admin/videos/{id}/rename\" class=\"op rename\">\
                 <input type=\"text\" name=\"title\" value=\"{title_attr}\" required maxlength=\"100\">\
                 <button type=\"submit\">改名</button></form>\
               <form method=\"post\" action=\"/admin/videos/{id}/replace\" enctype=\"multipart/form-data\" class=\"op\">\
                 <input type=\"file\" name=\"file\" accept=\"video/*\" required>\
                 <button type=\"submit\">替换视频</button></form>\
               <form method=\"post\" action=\"/admin/videos/{id}/delete\" class=\"op\" onsubmit=\"return confirm('删除后该二维码立即失效，确定删除？')\">\
                 <button type=\"submit\" class=\"danger\">删除</button></form>\
             </td></tr>",
            id = v.id,
            orig = util::escape_html(&v.orig_name),
            title = util::escape_html(&v.title),
            title_attr = util::escape_html(&v.title),
            code = util::escape_html(&v.code),
            url = util::escape_html(&url),
            scans = v.scan_count,
            size = util::human_size(v.size.max(0) as u64),
            updated = util::escape_html(&v.updated_at),
        ));
    }
    if videos.is_empty() {
        rows.push_str(
            "<tr><td colspan=\"8\" class=\"empty\">还没有视频，先上传一个吧 👆</td></tr>",
        );
    }

    Ok(Html(format!(
        "<!doctype html><html lang=\"zh\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>视频活码管理</title><style>{CSS}</style></head><body>\
         <div class=\"wrap\">\
         <header><h1>视频活码管理</h1>\
         <form method=\"post\" action=\"/admin/logout\" class=\"logout\"><button type=\"submit\">退出登录</button></form></header>\
         {flash}\
         <section class=\"upload\">\
         <h2>上传新视频</h2>\
         <form method=\"post\" action=\"/admin/videos\" enctype=\"multipart/form-data\" class=\"upform\">\
           <input type=\"text\" name=\"title\" placeholder=\"视频标题（可选）\" maxlength=\"100\">\
           <input type=\"file\" name=\"file\" accept=\"video/*\" required>\
           <button type=\"submit\">上传并生成活码</button>\
         </form>\
         <p class=\"hint\">二维码指向固定链接，之后「替换视频」不会改变二维码，扫码永远看到最新视频。</p>\
         </section>\
         <table><thead><tr>\
           <th>ID</th><th>标题</th><th>活码链接</th><th>二维码</th><th>扫码次数</th><th>大小</th><th>更新时间</th><th>操作</th>\
         </tr></thead><tbody>{rows}</tbody></table>\
         </div></body></html>"
    )))
}

// ---------- 上传 ----------

pub async fn upload(
    State(st): State<AppState>,
    _a: auth::Admin,
    mut mp: Multipart,
) -> Result<Redirect, AppError> {
    let mut title: Option<String> = None;
    let mut staged: Option<Staged> = None;

    while let Some(field) = mp.next_field().await? {
        match field.name().unwrap_or("") {
            "title" => title = Some(field.text().await?),
            "file" => {
                if let Some(s) = stage_field(&st, field).await? {
                    staged = Some(s);
                }
            }
            _ => {}
        }
    }

    let staged = staged.ok_or_else(|| anyhow::anyhow!("缺少视频文件"))?;
    let title = title
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "未命名视频".into());

    // 落盘为最终文件名
    let final_path = st.cfg.videos_dir().join(&staged.filename);
    tokio::fs::rename(&staged.tmp_path, &final_path).await?;

    // 写库（code 冲突极小概率，重试）
    let mut id = None;
    for _ in 0..5 {
        let code = util::rand_code(8);
        let res = {
            let conn = st.db.lock().unwrap();
            db::insert(
                &conn,
                &code,
                &title,
                &staged.filename,
                &staged.orig_name,
                &staged.mime,
                staged.size as i64,
            )
        };
        match res {
            Ok(new_id) => {
                id = Some(new_id);
                break;
            }
            Err(rusqlite::Error::SqliteFailure(e, _))
                if e.code == rusqlite::ErrorCode::ConstraintViolation => {}
            Err(e) => {
                let _ = tokio::fs::remove_file(&final_path).await;
                return Err(e.into());
            }
        }
    }
    let Some(id) = id else {
        let _ = tokio::fs::remove_file(&final_path).await;
        return Err(AppError(anyhow::anyhow!("生成活码失败，请重试")));
    };

    tracing::info!(id, file = %staged.filename, size = staged.size, "上传完成");
    Ok(Redirect::to(format!("/admin?created={id}").as_str()))
}

struct Staged {
    tmp_path: std::path::PathBuf,
    filename: String,
    orig_name: String,
    mime: String,
    size: u64,
}

async fn stage_field(
    st: &AppState,
    mut field: Field<'_>,
) -> Result<Option<Staged>, AppError> {
    let Some(orig_name) = field.file_name().map(|s| s.to_string()) else {
        // 没有文件名的 file 字段（如浏览器把空文件框提交上来）跳过
        return Ok(None);
    };
    if orig_name.is_empty() {
        return Ok(None);
    }
    let ext = util::ext_of(&orig_name);
    let mime = mime_guess::from_ext(ext.trim_start_matches('.'))
        .first_or_octet_stream()
        .to_string();
    let filename = format!("{}{}", util::rand_code(12), ext);
    let tmp_path = st
        .cfg
        .videos_dir()
        .join(format!(".tmp-{}", util::rand_code(16)));

    let limit = st.cfg.upload_max_mb * 1024 * 1024;
    let mut size: u64 = 0;
    let mut f = tokio::fs::File::create(&tmp_path).await?;
    while let Some(chunk) = field.chunk().await? {
        size += chunk.len() as u64;
        if size > limit {
            drop(f);
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(AppError(anyhow::anyhow!(
                "文件超过大小限制（{} MB）",
                st.cfg.upload_max_mb
            )));
        }
        f.write_all(&chunk).await?;
    }
    f.flush().await?;
    drop(f);

    Ok(Some(Staged {
        tmp_path,
        filename,
        orig_name,
        mime,
        size,
    }))
}

// ---------- 替换视频（活码不变） ----------

pub async fn replace(
    State(st): State<AppState>,
    _a: auth::Admin,
    Path(id): Path<i64>,
    mut mp: Multipart,
) -> Result<Redirect, AppError> {
    let mut staged: Option<Staged> = None;
    while let Some(field) = mp.next_field().await? {
        if field.name() == Some("file") {
            if let Some(s) = stage_field(&st, field).await? {
                staged = Some(s);
            }
        }
    }
    let staged = staged.ok_or_else(|| anyhow::anyhow!("缺少视频文件"))?;

    let final_path = st.cfg.videos_dir().join(&staged.filename);
    tokio::fs::rename(&staged.tmp_path, &final_path).await?;

    let old = {
        let conn = st.db.lock().unwrap();
        db::replace_file(
            &conn,
            id,
            &staged.filename,
            &staged.orig_name,
            &staged.mime,
            staged.size as i64,
        )?
    };
    let Some(old_filename) = old else {
        let _ = tokio::fs::remove_file(&final_path).await;
        return Err(AppError(anyhow::anyhow!("视频不存在（id={id}）")));
    };

    // 新文件已生效，再清旧文件
    if old_filename != staged.filename {
        let _ = tokio::fs::remove_file(st.cfg.videos_dir().join(old_filename)).await;
    }
    tracing::info!(id, file = %staged.filename, "替换视频完成，活码不变");
    Ok(Redirect::to("/admin"))
}

// ---------- 改名 / 删除 / 二维码 ----------

#[derive(Deserialize)]
pub struct RenameReq {
    pub title: String,
}

pub async fn rename(
    State(st): State<AppState>,
    _a: auth::Admin,
    Path(id): Path<i64>,
    Form(f): Form<RenameReq>,
) -> Result<Redirect, AppError> {
    let title = f.title.trim().to_string();
    if title.is_empty() {
        return Err(AppError(anyhow::anyhow!("标题不能为空")));
    }
    let conn = st.db.lock().unwrap();
    db::rename(&conn, id, &title)?;
    Ok(Redirect::to("/admin"))
}

pub async fn delete(
    State(st): State<AppState>,
    _a: auth::Admin,
    Path(id): Path<i64>,
) -> Result<Redirect, AppError> {
    let filename = {
        let conn = st.db.lock().unwrap();
        db::delete(&conn, id)?
    };
    if let Some(f) = filename {
        if !f.is_empty() {
            let _ = tokio::fs::remove_file(st.cfg.videos_dir().join(f)).await;
        }
    }
    tracing::info!(id, "视频已删除");
    Ok(Redirect::to("/admin"))
}

#[derive(Deserialize)]
pub struct QrQuery {
    pub inline: Option<u8>,
}

pub async fn qr_image(
    State(st): State<AppState>,
    _a: auth::Admin,
    Path(id): Path<i64>,
    headers: HeaderMap,
    Query(q): Query<QrQuery>,
) -> Result<Response, AppError> {
    let code = {
        let conn = st.db.lock().unwrap();
        db::get_by_id(&conn, id)?
            .map(|v| v.code)
            .ok_or_else(|| anyhow::anyhow!("视频不存在（id={id}）"))?
    };
    let inline = q.inline == Some(1);
    let url = play::play_url(&st.cfg, &headers, &code);
    let png = qr::qr_png(&url, if inline { 3 } else { 10 })?;

    let mut resp = ([(header::CONTENT_TYPE, "image/png")], png).into_response();
    if !inline {
        let cd = format!("attachment; filename=\"qr-{code}.png\"");
        resp.headers_mut().insert(
            header::CONTENT_DISPOSITION,
            header::HeaderValue::from_str(&cd)
                .map_err(|_| anyhow::anyhow!("非法文件名"))?,
        );
    }
    Ok(resp)
}

// ---------- 样式 ----------

const CSS: &str = r#"
:root { --accent: #07c160; }
* { box-sizing: border-box; }
body { margin: 0; font-family: -apple-system, "PingFang SC", "Microsoft YaHei", sans-serif; background: #f5f6f7; color: #222; }
.wrap { max-width: 1080px; margin: 0 auto; padding: 24px 16px 60px; }
header { display: flex; align-items: center; justify-content: space-between; margin-bottom: 20px; }
header h1 { font-size: 22px; margin: 0; }
button { background: var(--accent); color: #fff; border: 0; border-radius: 6px; padding: 8px 14px; font-size: 14px; cursor: pointer; }
button:hover { filter: brightness(1.05); }
button.danger { background: #e64340; }
.login { max-width: 360px; margin: 15vh auto 0; background: #fff; border-radius: 12px; padding: 32px; box-shadow: 0 4px 24px rgba(0,0,0,.08); text-align: center; }
.login h1 { font-size: 20px; margin-bottom: 24px; }
.login input { width: 100%; padding: 10px 12px; margin-bottom: 14px; border: 1px solid #ddd; border-radius: 6px; font-size: 15px; }
.login button { width: 100%; padding: 10px; }
.flash { background: #e8f8ee; border: 1px solid #bfe8cf; color: #0a7d3f; border-radius: 8px; padding: 12px 16px; margin-bottom: 18px; line-height: 1.8; }
.upload { background: #fff; border-radius: 12px; padding: 20px; margin-bottom: 24px; box-shadow: 0 1px 6px rgba(0,0,0,.05); }
.upload h2 { font-size: 16px; margin: 0 0 14px; }
.upform { display: flex; gap: 10px; flex-wrap: wrap; }
.upform input[type=text] { flex: 1; min-width: 180px; padding: 9px 12px; border: 1px solid #ddd; border-radius: 6px; }
.upform input[type=file] { flex: 1.4; min-width: 220px; }
.hint { color: #888; font-size: 13px; margin: 12px 0 0; }
table { width: 100%; border-collapse: collapse; background: #fff; border-radius: 12px; overflow: hidden; box-shadow: 0 1px 6px rgba(0,0,0,.05); }
th, td { padding: 12px 10px; text-align: left; border-bottom: 1px solid #f0f0f0; font-size: 13px; vertical-align: middle; }
th { background: #fafafa; color: #666; font-weight: 500; white-space: nowrap; }
td.t { max-width: 160px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
td a { color: #1677ff; text-decoration: none; }
td a:hover { text-decoration: underline; }
td.qrtd { text-align: center; }
img.qr { width: 84px; height: 84px; display: block; margin: 0 auto 4px; border: 1px solid #eee; border-radius: 4px; }
td.ops { max-width: 320px; }
form.op { display: flex; gap: 6px; margin: 6px 0; align-items: center; }
form.op button { padding: 6px 10px; font-size: 12px; white-space: nowrap; }
form.op input[type=text] { flex: 1; min-width: 90px; padding: 6px 8px; border: 1px solid #ddd; border-radius: 5px; font-size: 12px; }
td.empty { text-align: center; color: #999; padding: 40px; }
.logout button { background: #eee; color: #555; }
"#;
