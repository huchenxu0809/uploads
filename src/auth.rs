use axum::{
    extract::{FromRequestParts, State},
    http::{header, request::Parts, HeaderMap},
    response::Redirect,
};
use std::{collections::HashSet, sync::Mutex};

use crate::state::AppState;

const COOKIE_NAME: &str = "sid";
const SESSION_TTL_SECS: u64 = 7 * 24 * 3600;

#[derive(Default)]
pub struct Sessions {
    inner: Mutex<HashSet<String>>,
}

impl Sessions {
    pub fn create(&self) -> String {
        let token = crate::util::rand_code(48);
        self.inner.lock().unwrap().insert(token.clone());
        token
    }

    pub fn verify(&self, token: &str) -> bool {
        self.inner.lock().unwrap().contains(token)
    }

    pub fn remove(&self, token: &str) {
        self.inner.lock().unwrap().remove(token);
    }
}

fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    raw.split(';').find_map(|pair| {
        let pair = pair.trim();
        pair.strip_prefix(name)
            .and_then(|rest| rest.strip_prefix('='))
            .map(|v| v.trim().to_string())
    })
}

pub fn session_cookie(token: &str, secure: bool) -> String {
    let mut c = format!(
        "{COOKIE_NAME}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={SESSION_TTL_SECS}"
    );
    if secure {
        c.push_str("; Secure");
    }
    c
}

pub fn clear_cookie(secure: bool) -> String {
    let mut c = format!("{COOKIE_NAME}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0");
    if secure {
        c.push_str("; Secure");
    }
    c
}

pub fn is_https(headers: &HeaderMap) -> bool {
    headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .map(|v| v.split(',').next().unwrap_or("").trim() == "https")
        .unwrap_or(false)
}

/// 提取器：管理后台已登录会话；未登录一律 302 到登录页
pub struct Admin;

impl<S> FromRequestParts<S> for Admin
where
    S: Send + Sync,
    AppState: axum::extract::FromRef<S>,
{
    type Rejection = Redirect;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let st = State::<AppState>::from_request_parts(parts, state)
            .await
            .unwrap_or_else(|_| unreachable!("AppState: FromRef<S> 由调用方保证"));
        let ok = cookie_value(&parts.headers, COOKIE_NAME)
            .map(|sid| st.sessions.verify(&sid))
            .unwrap_or(false);
        if ok {
            Ok(Admin)
        } else {
            Err(Redirect::to("/admin/login"))
        }
    }
}

pub fn sid_from_headers(headers: &HeaderMap) -> Option<String> {
    cookie_value(headers, COOKIE_NAME)
}
