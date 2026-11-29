use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::{ConnectInfo, Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use tower_cookies::{Cookie, Cookies};

use crate::storage;
use crate::{AppState, SessionInfo};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------
fn client_ip(addr: &SocketAddr) -> String {
    addr.ip().to_string()
}

fn in_wifi(ip: &str, subnets: &[ipnet::IpNet]) -> bool {
    let addr: std::net::IpAddr = match ip.parse() {
        Ok(a) => a,
        Err(_) => return false,
    };
    subnets.iter().any(|net| net.contains(&addr))
}

pub async fn get_session(cookies: &Cookies, state: &AppState) -> Option<SessionInfo> {
    let sid = cookies.get("sid").map(|c| c.value().to_string())?;
    let mut sessions = state.sessions.write().await;
    let info = sessions.get_mut(&sid)?;
    let now = Utc::now();
    let idle = (now - info.last_active).num_seconds();
    if idle > state.session_idle_minutes * 60 {
        sessions.remove(&sid);
        return None;
    }
    info.last_active = now;
    Some(info.clone())
}

async fn require_auth(cookies: &Cookies, state: &AppState) -> Result<SessionInfo, (StatusCode, Json<Value>)> {
    get_session(cookies, state).await
        .ok_or((StatusCode::UNAUTHORIZED, Json(json!({"error": "Unauthorized"}))))
}

async fn require_admin(cookies: &Cookies, state: &AppState) -> Result<SessionInfo, (StatusCode, Json<Value>)> {
    let sess = require_auth(cookies, state).await?;
    if !state.admin_roles.contains(&sess.role) {
        return Err((StatusCode::FORBIDDEN, Json(json!({"error": "Forbidden: admin only"}))));
    }
    Ok(sess)
}

async fn require_super_admin(cookies: &Cookies, state: &AppState) -> Result<SessionInfo, (StatusCode, Json<Value>)> {
    let sess = require_auth(cookies, state).await?;
    if sess.role != "super_admin" {
        return Err((StatusCode::FORBIDDEN, Json(json!({"error": "Forbidden: super admin only"}))));
    }
    Ok(sess)
}

fn has_global_attendance_access(sess: &SessionInfo) -> bool {
    if sess.role == "super_admin" || sess.role == "admin" || sess.role == "manager" {
        return true;
    }
    sess.circle.trim().to_lowercase().contains("management")
}

async fn rate_limited(ip: &str, state: &AppState) -> bool {
    let now = Utc::now();
    let window = now - chrono::Duration::seconds(60);
    let mut limits = state.rate_limits.lock().await;
    limits.retain(|_, hits| {
        hits.retain(|t| *t > window);
        !hits.is_empty()
    });
    let hits = limits.entry(ip.to_string()).or_default();
    if hits.len() >= state.rate_limit_max {
        return true;
    }
    hits.push(now);
    false
}

fn current_status_from_rows(rows: &[HashMap<String, String>], user_id: &str) -> String {
    let mut user_rows: Vec<_> = rows.iter()
        .filter(|r| r.get("user_id").map(|s| s.as_str()) == Some(user_id)
                  && r.get("status").map(|s| s.as_str()) == Some("OK"))
        .collect();
    user_rows.sort_by(|a, b| {
        let ta = a.get("timestamp").map(|s| s.as_str()).unwrap_or("");
        let tb = b.get("timestamp").map(|s| s.as_str()).unwrap_or("");
        ta.cmp(tb)
    });
    user_rows.last()
        .and_then(|r| r.get("action"))
        .cloned()
        .unwrap_or_else(|| "OUT".to_string())
}

fn parse_wifi_config_rows(
    rows: &[HashMap<String, String>],
    fallback: &[ipnet::IpNet],
) -> (bool, String, Vec<ipnet::IpNet>) {
    let mut enabled = true;
    let mut wifi_name = "KI Re WiFi".to_string();
    let mut subnets: Vec<ipnet::IpNet> = Vec::new();
    for r in rows {
        let k = r.get("key").map(|s| s.trim()).unwrap_or("");
        let v = r.get("value").map(|s| s.trim()).unwrap_or("");
        match k {
            "wifi_gate_enabled" => enabled = matches!(v.to_lowercase().as_str(), "true" | "1" | "yes"),
            "wifi_name" if !v.is_empty() => wifi_name = v.to_string(),
            "wifi_subnets" if !v.is_empty() => {
                subnets = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
            }
            _ => {}
        }
    }
    if subnets.is_empty() {
        subnets = fallback.to_vec();
    }
    (enabled, wifi_name, subnets)
}

async fn db_audit(state: &AppState, event: &str, uid: &str, ip: &str, reason: &str) {
    if let Some(fs) = &state.firestore {
        let mut m = HashMap::new();
        m.insert("timestamp".into(), Utc::now().to_rfc3339());
        m.insert("event".into(), event.into());
        m.insert("user_id".into(), uid.into());
        m.insert("ip_address".into(), ip.into());
        m.insert("reason".into(), reason.into());
        let _ = fs.create_doc("audit", &m).await;
    } else {
        let p = state.excel_path.clone();
        let (e, u, i, r) = (event.to_string(), uid.to_string(), ip.to_string(), reason.to_string());
        let _g = state.excel_lock.lock().await;
        tokio::task::spawn_blocking(move || storage::audit(&p, &e, &u, &i, &r)).await.ok();
    }
}

async fn db_read_users(state: &AppState) -> Vec<HashMap<String, String>> {
    if let Some(fs) = &state.firestore {
        fs.list_collection("users").await.unwrap_or_default()
    } else {
        let p = state.excel_path.clone();
        let _g = state.excel_lock.lock().await;
        tokio::task::spawn_blocking(move || storage::read_rows(&p, "Users")).await.unwrap()
    }
}

async fn db_upsert_user(state: &AppState, user: &HashMap<String, String>) {
    if let Some(fs) = &state.firestore {
        if let Some(uid) = user.get("id") {
            let _ = fs.upsert_doc("users", uid, user).await;
        }
    } else {
        let p = state.excel_path.clone();
        let u = user.clone();
        let _g = state.excel_lock.lock().await;
        tokio::task::spawn_blocking(move || {
            let mut users = storage::read_rows(&p, "Users");
            let uid = u.get("id").cloned().unwrap_or_default();
            if let Some(ex) = users.iter_mut().find(|x| x.get("id").map(|s| s.as_str()) == Some(&uid)) {
                *ex = u;
            } else {
                users.push(u);
            }
            storage::rewrite_users(&p, &users);
        }).await.unwrap();
    }
}

async fn db_read_attendance(state: &AppState) -> Vec<HashMap<String, String>> {
    if let Some(fs) = &state.firestore {
        fs.list_collection("attendance").await.unwrap_or_default()
    } else {
        let p = state.excel_path.clone();
        let _g = state.excel_lock.lock().await;
        tokio::task::spawn_blocking(move || storage::read_rows(&p, "Attendance")).await.unwrap()
    }
}

async fn db_get_wifi_config(state: &AppState) -> (bool, String, Vec<ipnet::IpNet>) {
    if let Some(fs) = &state.firestore {
        let rows = fs.list_collection("config").await.unwrap_or_default();
        parse_wifi_config_rows(&rows, &state.wifi_subnets)
    } else {
        let p = state.excel_path.clone();
        let def = state.wifi_subnets.clone();
        let _g = state.excel_lock.lock().await;
        tokio::task::spawn_blocking(move || {
            let book = storage::open_workbook(&p);
            storage::get_wifi_config_in_book(&book, &def)
        }).await.unwrap()
    }
}

async fn db_set_wifi_config(
    state: &AppState,
    enabled: Option<bool>,
    wifi_name: Option<&str>,
    subnets_csv: Option<&str>,
) -> (bool, String, Vec<ipnet::IpNet>) {
    if let Some(fs) = &state.firestore {
        if let Some(en) = enabled {
            let mut m = HashMap::new();
            m.insert("key".into(), "wifi_gate_enabled".into());
            m.insert("value".into(), if en { "true".into() } else { "false".into() });
            let _ = fs.upsert_doc("config", "wifi_gate_enabled", &m).await;
        }
        if let Some(name) = wifi_name {
            let clean = name.trim();
            if !clean.is_empty() {
                let mut m = HashMap::new();
                m.insert("key".into(), "wifi_name".into());
                m.insert("value".into(), clean.into());
                let _ = fs.upsert_doc("config", "wifi_name", &m).await;
            }
        }
        if let Some(subs) = subnets_csv {
            let mut m = HashMap::new();
            m.insert("key".into(), "wifi_subnets".into());
            m.insert("value".into(), subs.trim().into());
            let _ = fs.upsert_doc("config", "wifi_subnets", &m).await;
        }
        db_get_wifi_config(state).await
    } else {
        let p = state.excel_path.clone();
        let def = state.wifi_subnets.clone();
        let wn = wifi_name.map(|s| s.to_string());
        let sc = subnets_csv.map(|s| s.to_string());
        let _g = state.excel_lock.lock().await;
        tokio::task::spawn_blocking(move || {
            storage::set_wifi_config(&p, enabled, wn.as_deref(), sc.as_deref());
            let book = storage::open_workbook(&p);
            storage::get_wifi_config_in_book(&book, &def)
        }).await.unwrap()
    }
}

fn cooldown_ok_from_rows(rows: &[HashMap<String, String>], user_id: &str, cooldown_secs: i64) -> (bool, String) {
    let mut user_rows: Vec<_> = rows.iter()
        .filter(|r| r.get("user_id").map(|s| s.as_str()) == Some(user_id)
                  && r.get("status").map(|s| s.as_str()) == Some("OK"))
        .collect();
    if user_rows.is_empty() {
        return (true, String::new());
    }
    user_rows.sort_by(|a, b| {
        let ta = a.get("timestamp").map(|s| s.as_str()).unwrap_or("");
        let tb = b.get("timestamp").map(|s| s.as_str()).unwrap_or("");
        ta.cmp(tb)
    });
    let last = user_rows.last().unwrap();
    let ts_str = last.get("timestamp").map(|s| s.as_str()).unwrap_or("");
    let last_ts = match chrono::DateTime::parse_from_rfc3339(ts_str) {
        Ok(t) => t.with_timezone(&Utc),
        Err(_) => return (true, String::new()),
    };
    let elapsed = (Utc::now() - last_ts).num_seconds();
    if elapsed < cooldown_secs {
        return (false, format!("Cooldown: wait {}s", cooldown_secs - elapsed));
    }
    (true, String::new())
}

// ---------------------------------------------------------------------------
// Request bodies
// ---------------------------------------------------------------------------
#[derive(Deserialize)]
pub struct LoginBody {
    email: Option<String>,
    username: Option<String>,
    password: Option<String>,
}

#[derive(Deserialize)]
pub struct AttendanceBody {
    action: Option<String>,
    password: Option<String>,
}

#[derive(Deserialize)]
pub struct AddUserBody {
    id: Option<String>,
    email: Option<String>,
    name: Option<String>,
    role: Option<String>,
    research_circle: Option<String>,
    password: Option<String>,
}

#[derive(Deserialize)]
pub struct EditUserBody {
    email: Option<String>,
    name: Option<String>,
    role: Option<String>,
    research_circle: Option<String>,
    active: Option<Value>,
}

#[derive(Deserialize)]
pub struct WifiToggleBody {
    enabled: Option<bool>,
    wifi_name: Option<String>,
    wifi_subnets: Option<Vec<String>>,
}

#[derive(Deserialize)]
pub struct ChangePasswordBody {
    old_password: Option<String>,
    new_password: Option<String>,
}

#[derive(Deserialize)]
pub struct ResetPasswordBody {
    password: Option<String>,
}

#[derive(Deserialize)]
pub struct ForgotPasswordBody {
    username: Option<String>,
    email: Option<String>,
    new_password: Option<String>,
    captcha_token: Option<String>,
    captcha_answer: Option<String>,
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------
pub async fn login(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    cookies: Cookies,
    Json(body): Json<LoginBody>,
) -> impl IntoResponse {
    let email = body.email.or(body.username).unwrap_or_default().trim().to_string();
    let password = body.password.unwrap_or_default();
    let ip = client_ip(&addr);

    if email.is_empty() || password.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "email and password required"}))).into_response();
    }

    if rate_limited(&ip, &state).await {
        return (StatusCode::TOO_MANY_REQUESTS, Json(json!({"error": "Too many attempts"}))).into_response();
    }

    let users = db_read_users(&state).await;
    let email_c = email.clone();
    let password_c = password.clone();
    let (user, password_ok) = tokio::task::spawn_blocking(move || {
        let ident = email_c.to_lowercase();
        let user = users.into_iter().find(|u| {
            u.get("email").map(|s| s.trim().to_lowercase()) == Some(ident.clone())
            || u.get("id").map(|s| s.trim().to_lowercase()) == Some(ident.clone())
        });

        // Constant-time: always run bcrypt
        let dummy = "$2b$12$dummydummydummydummydu.dummydummydummydummydummydummy12";
        let stored = user.as_ref()
            .and_then(|u| u.get("password_hash"))
            .map(|s| s.as_str())
            .unwrap_or(dummy);
        let password_ok = bcrypt::verify(&password_c, stored).unwrap_or(false);

        (user, password_ok)
    }).await.unwrap();

    if user.is_none() || !password_ok {
        let uid = user.as_ref().and_then(|u| u.get("id")).cloned().unwrap_or_default();
        db_audit(&state, "login_fail", &uid, &ip, &format!("bad credentials for {}", email)).await;
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Invalid credentials"}))).into_response();
    }

    let user = user.unwrap();
    let active = user.get("active").map(|s| s.trim().to_lowercase()).unwrap_or_else(|| "true".to_string());
    if matches!(active.as_str(), "false" | "0" | "") {
        return (StatusCode::FORBIDDEN, Json(json!({"error": "Account deactivated"}))).into_response();
    }

    let uid = user.get("id").cloned().unwrap_or_default();
    let role = user.get("role").cloned().unwrap_or_default();
    let name = user.get("name").cloned().unwrap_or_default();
    let uemail = user.get("email").cloned().unwrap_or_default();
    let circle = user.get("research_circle").cloned().unwrap_or_default();

    // Create session
    let sid = uuid::Uuid::new_v4().to_string();
    let now = Utc::now();
    let sess = SessionInfo {
        user_id: uid.clone(),
        role: role.clone(),
        circle: circle.clone(),
        name: name.clone(),
        email: uemail.clone(),
        created_at: now,
        last_active: now,
    };

    // Prune expired sessions and invalidate prior sessions for this user
    {
        let mut sessions = state.sessions.write().await;
        let max_idle = state.session_idle_minutes * 60;
        sessions.retain(|_, v| v.user_id != uid && (now - v.last_active).num_seconds() <= max_idle);
        sessions.insert(sid.clone(), sess);
    }

    let mut cookie = Cookie::new("sid", sid);
    cookie.set_path("/");
    cookie.set_http_only(true);
    cookie.set_same_site(tower_cookies::cookie::SameSite::Lax);
    if state.cookie_secure {
        cookie.set_secure(true);
    }
    cookies.add(cookie);

    db_audit(&state, "login_ok", &uid, &ip, &format!("role={}", role)).await;

    (StatusCode::OK, Json(json!({
        "user": {
            "id": uid, "email": uemail, "name": name,
            "role": role, "research_circle": circle,
        }
    }))).into_response()
}

pub async fn logout(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    cookies: Cookies,
) -> impl IntoResponse {
    let ip = client_ip(&addr);
    if let Some(c) = cookies.get("sid") {
        let sid = c.value().to_string();
        let info = {
            let mut sessions = state.sessions.write().await;
            sessions.remove(&sid)
        };
        if let Some(info) = info {
            db_audit(&state, "logout", &info.user_id, &ip, "user logged out").await;
        }
    }
    cookies.remove(Cookie::from("sid"));
    Json(json!({"ok": true}))
}

pub async fn me_handler(
    State(state): State<Arc<AppState>>,
    cookies: Cookies,
) -> impl IntoResponse {
    let sess = match require_auth(&cookies, &state).await {
        Ok(s) => s,
        Err(e) => return e.into_response(),
    };
    let uid = sess.user_id.clone();
    let user = if let Some(fs) = &state.firestore {
        fs.get_doc("users", &uid).await.ok().flatten()
    } else {
        db_read_users(&state).await.into_iter()
            .find(|u| u.get("id").map(|s| s.as_str()) == Some(&uid))
    };

    match user {
        Some(u) => (StatusCode::OK, Json(json!({
            "user": {
                "id": u.get("id"), "email": u.get("email"),
                "name": u.get("name"), "role": u.get("role"),
                "research_circle": u.get("research_circle"),
                "active": u.get("active"),
            }
        }))).into_response(),
        None => (StatusCode::UNAUTHORIZED, Json(json!({"error": "Unauthorized"}))).into_response(),
    }
}

pub async fn mark_attendance(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    cookies: Cookies,
    Json(body): Json<AttendanceBody>,
) -> impl IntoResponse {
    let sess = match require_auth(&cookies, &state).await {
        Ok(s) => s,
        Err(e) => return e.into_response(),
    };
    let action = body.action.unwrap_or_default().to_uppercase();
    if action != "IN" && action != "OUT" {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "action must be IN or OUT"}))).into_response();
    }
    let password = body.password.unwrap_or_default();
    if password.is_empty() {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Password verification required"}))).into_response();
    }

    let ip = client_ip(&addr);
    let default_subnets = state.wifi_subnets.clone();
    let p = state.excel_path.clone();
    let uid_c = sess.user_id.clone();
    let cooldown = state.cooldown_seconds;

    if let Some(fs) = &state.firestore {
        let (wifi_enabled, wifi_name, allowed_subnets) = db_get_wifi_config(&state).await;
        if wifi_enabled && !in_wifi(&ip, &allowed_subnets) {
            return (StatusCode::FORBIDDEN, Json(json!({"error": format!("{} is required to check in and check out.", wifi_name)}))).into_response();
        }
        let user_doc = fs.get_doc("users", &uid_c).await.ok().flatten();
        let stored_hash = user_doc.as_ref().and_then(|u| u.get("password_hash")).cloned().unwrap_or_default();
        let pw_ok = tokio::task::spawn_blocking(move || {
            bcrypt::verify(&password, &stored_hash).unwrap_or(false)
        }).await.unwrap();
        if !pw_ok {
            db_audit(&state, "attendance_fail", &uid_c, &ip, "identity password mismatch").await;
            return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Incorrect password. Attendance not recorded."}))).into_response();
        }

        let att_rows = fs.query_eq("attendance", "user_id", &uid_c).await.unwrap_or_default();
        let (ok, reason) = cooldown_ok_from_rows(&att_rows, &uid_c, cooldown);
        if !ok {
            return (StatusCode::TOO_MANY_REQUESTS, Json(json!({"error": reason, "retry_after": cooldown}))).into_response();
        }
        let status = current_status_from_rows(&att_rows, &uid_c);
        if action == status {
            let msg = if action == "IN" { "Already IN. Check out first." } else { "Already OUT. Check in first." };
            return (StatusCode::CONFLICT, Json(json!({"error": msg}))).into_response();
        }

        let now = Utc::now();
        let ts = now.to_rfc3339();
        let row_id = format!("rec-{}-{}", now.timestamp_millis(), &uuid::Uuid::new_v4().to_string()[..6]);
        let mut rec = HashMap::new();
        rec.insert("id".into(), row_id.clone());
        rec.insert("timestamp".into(), ts.clone());
        rec.insert("user_id".into(), uid_c.clone());
        rec.insert("name".into(), sess.name.clone());
        rec.insert("role".into(), sess.role.clone());
        rec.insert("research_circle".into(), sess.circle.clone());
        rec.insert("action".into(), action.clone());
        rec.insert("ip_address".into(), ip.clone());
        rec.insert("status".into(), "OK".into());
        if let Err(e) = fs.upsert_doc("attendance", &row_id, &rec).await {
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": e}))).into_response();
        }
        db_audit(&state, "attendance_ok", &uid_c, &ip, &format!("action={}", action)).await;
        return (StatusCode::OK, Json(json!({
            "id": row_id, "timestamp": ts, "user_id": uid_c,
            "name": sess.name, "role": sess.role,
            "research_circle": sess.circle,
            "action": action, "ip_address": ip, "status": "OK",
        }))).into_response();
    }

    // 1. Read WiFi config & user's password hash under lock, then release lock before bcrypt
    let precheck = {
        let p_read = p.clone();
        let uid_read = uid_c.clone();
        let ip_read = ip.clone();
        let _guard = state.excel_lock.lock().await;
        tokio::task::spawn_blocking(move || {
            let book = storage::open_workbook(&p_read);
            let (wifi_enabled, wifi_name, allowed_subnets) =
                storage::get_wifi_config_in_book(&book, &default_subnets);
            if wifi_enabled && !in_wifi(&ip_read, &allowed_subnets) {
                return Err((StatusCode::FORBIDDEN, json!({"error": format!("{} is required to check in and check out.", wifi_name)})));
            }
            let users = storage::read_rows_from_book(&book, "Users");
            let stored_hash = users.iter()
                .find(|u| u.get("id").map(|s| s.as_str()) == Some(&uid_read))
                .and_then(|u| u.get("password_hash"))
                .cloned()
                .unwrap_or_default();
            Ok(stored_hash)
        }).await.unwrap()
    };
    let stored_hash = match precheck {
        Ok(h) => h,
        Err((code, val)) => return (code, Json(val)).into_response(),
    };

    // 2. Run CPU-heavy bcrypt verification in parallel without holding excel_lock
    let pw_ok = tokio::task::spawn_blocking(move || {
        bcrypt::verify(&password, &stored_hash).unwrap_or(false)
    }).await.unwrap();

    if !pw_ok {
        let p_audit = p.clone();
        let uid_audit = uid_c.clone();
        let ip_audit = ip.clone();
        let _guard = state.excel_lock.lock().await;
        tokio::task::spawn_blocking(move || {
            storage::audit(&p_audit, "attendance_fail", &uid_audit, &ip_audit, "identity password mismatch");
        }).await.ok();
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Incorrect password. Attendance not recorded."}))).into_response();
    }

    // 3. Acquire excel_lock only for fast cooldown/status check + append + atomic save
    let _guard = state.excel_lock.lock().await;
    let result = tokio::task::spawn_blocking(move || {
        let mut book = storage::open_workbook(&p);
        let att_rows = storage::read_rows_from_book(&book, "Attendance");
        let (ok, reason) = cooldown_ok_from_rows(&att_rows, &uid_c, cooldown);
        if !ok {
            return Err((StatusCode::TOO_MANY_REQUESTS, json!({"error": reason, "retry_after": cooldown})));
        }
        let status = current_status_from_rows(&att_rows, &uid_c);
        if action == status {
            let msg = if action == "IN" { "Already IN. Check out first." } else { "Already OUT. Check in first." };
            return Err((StatusCode::CONFLICT, json!({"error": msg})));
        }

        // 4. Append Attendance + Audit and write workbook once
        let now = Utc::now();
        let row_id = format!("rec-{}", now.timestamp_millis());
        storage::append_row_to_book(&mut book, "Attendance", &[
            row_id.clone(), now.to_rfc3339(), uid_c.clone(),
            sess.name.clone(), sess.role.clone(), sess.circle.clone(),
            action.clone(), ip.clone(), "OK".to_string(),
        ]);
        storage::audit_in_book(&mut book, "attendance_ok", &uid_c, &ip, &format!("action={}", action));
        storage::save_workbook(&book, &p);

        Ok(json!({
            "id": row_id, "timestamp": now.to_rfc3339(), "user_id": uid_c,
            "name": sess.name, "role": sess.role,
            "research_circle": sess.circle,
            "action": action, "ip_address": ip, "status": "OK",
        }))
    }).await.unwrap();

    match result {
        Ok(val) => (StatusCode::OK, Json(val)).into_response(),
        Err((code, val)) => (code, Json(val)).into_response(),
    }
}

pub async fn my_attendance(
    State(state): State<Arc<AppState>>,
    cookies: Cookies,
) -> impl IntoResponse {
    let sess = match require_auth(&cookies, &state).await {
        Ok(s) => s,
        Err(e) => return e.into_response(),
    };
    let uid = sess.user_id.clone();
    let (wifi_enabled, wifi_name, _) = db_get_wifi_config(&state).await;
    let mut rows = if let Some(fs) = &state.firestore {
        fs.query_eq("attendance", "user_id", &uid).await.unwrap_or_default()
    } else {
        db_read_attendance(&state).await.into_iter()
            .filter(|r| r.get("user_id").map(|s| s.as_str()) == Some(&uid))
            .collect()
    };
    rows.sort_by(|a, b| {
        let ta = a.get("timestamp").cloned().unwrap_or_default();
        let tb = b.get("timestamp").cloned().unwrap_or_default();
        tb.cmp(&ta)
    });
    let status = current_status_from_rows(&rows, &uid);
    (StatusCode::OK, Json(json!({
        "records": rows,
        "current_status": status,
        "wifi_name": wifi_name,
        "wifi_gate_enabled": wifi_enabled,
    }))).into_response()
}

pub async fn all_attendance(
    State(state): State<Arc<AppState>>,
    cookies: Cookies,
) -> impl IntoResponse {
    let sess = match require_admin(&cookies, &state).await {
        Ok(s) => s,
        Err(e) => return e.into_response(),
    };
    let global = has_global_attendance_access(&sess);
    let user_circle = sess.circle.trim().to_lowercase();
    let mut rows = db_read_attendance(&state).await;
    if !global {
        rows.retain(|r| {
            r.get("research_circle")
                .map(|s| s.trim().to_lowercase() == user_circle)
                .unwrap_or(false)
        });
    }
    rows.sort_by(|a, b| {
        let ta = a.get("timestamp").cloned().unwrap_or_default();
        let tb = b.get("timestamp").cloned().unwrap_or_default();
        tb.cmp(&ta)
    });
    (StatusCode::OK, Json(json!({"records": rows}))).into_response()
}

pub async fn export_attendance(
    State(state): State<Arc<AppState>>,
    cookies: Cookies,
) -> impl IntoResponse {
    let sess = match require_admin(&cookies, &state).await {
        Ok(s) => s,
        Err(e) => return e.into_response(),
    };
    let global = has_global_attendance_access(&sess);
    if global && state.firestore.is_none() {
        let path = state.excel_path.clone();
        let _guard = state.excel_lock.lock().await;
        return match tokio::fs::read(&path).await {
            Ok(bytes) => {
                let headers = [
                    (axum::http::header::CONTENT_TYPE, "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
                    (axum::http::header::CONTENT_DISPOSITION, "attachment; filename=\"attendance.xlsx\""),
                ];
                (headers, bytes).into_response()
            }
            Err(_) => (StatusCode::NOT_FOUND, Json(json!({"error": "File not found"}))).into_response(),
        };
    }

    let user_circle = sess.circle.trim().to_lowercase();
    let mut rows = db_read_attendance(&state).await;
    if !global {
        rows.retain(|r| {
            r.get("research_circle")
                .map(|s| s.trim().to_lowercase() == user_circle)
                .unwrap_or(false)
        });
    }
    let bytes = tokio::task::spawn_blocking(move || {
        let mut book = umya_spreadsheet::new_file();
        book.get_sheet_mut(&0).unwrap().set_name("Attendance");
        let sheet = book.get_sheet_by_name_mut("Attendance").unwrap();
        for (ci, col) in storage::ATTENDANCE_COLS.iter().enumerate() {
            sheet.get_cell_mut(((ci as u32) + 1, 1)).set_value(*col);
        }
        for (ri, r) in rows.iter().enumerate() {
            let row_idx = (ri as u32) + 2;
            for (ci, col) in storage::ATTENDANCE_COLS.iter().enumerate() {
                let val = r.get(*col).cloned().unwrap_or_default();
                sheet.get_cell_mut(((ci as u32) + 1, row_idx)).set_value(storage::sanitize(&val));
            }
        }
        let mut buf = std::io::Cursor::new(Vec::new());
        umya_spreadsheet::writer::xlsx::write_writer(&book, &mut buf).ok();
        buf.into_inner()
    }).await.unwrap();

    let fname = if global { "attendance.xlsx" } else { "team_attendance.xlsx" };
    let disp = format!("attachment; filename=\"{}\"", fname);
    let headers = [
        (axum::http::header::CONTENT_TYPE, "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_string()),
        (axum::http::header::CONTENT_DISPOSITION, disp),
    ];
    (headers, bytes).into_response()
}

pub async fn attendance_status(
    State(state): State<Arc<AppState>>,
    cookies: Cookies,
) -> impl IntoResponse {
    let sess = match require_admin(&cookies, &state).await {
        Ok(s) => s,
        Err(e) => return e.into_response(),
    };
    let global = has_global_attendance_access(&sess);
    let user_circle = sess.circle.trim().to_lowercase();
    let rows = db_read_attendance(&state).await;
    let all_users = if global { db_read_users(&state).await } else { vec![] };

    let mut by_user: HashMap<String, Vec<HashMap<String, String>>> = HashMap::new();
    for r in rows {
        if r.get("status").map(|s| s.as_str()) != Some("OK") { continue; }
        if !global {
            let matches_circle = r.get("research_circle")
                .map(|s| s.trim().to_lowercase() == user_circle)
                .unwrap_or(false);
            if !matches_circle { continue; }
        }
        let uid = r.get("user_id").cloned().unwrap_or_default();
        by_user.entry(uid).or_default().push(r);
    }

    let mut canonical_names: HashMap<String, String> = HashMap::new();
    let mut present: HashMap<String, Vec<Value>> = HashMap::new();

    if global {
        for u in all_users {
            let raw = u.get("research_circle").map(|s| s.trim()).unwrap_or("");
            if !raw.is_empty() {
                let key = raw.to_lowercase();
                let label = canonical_names.entry(key).or_insert_with(|| raw.to_string()).clone();
                present.entry(label).or_default();
            }
        }
    } else if !sess.circle.trim().is_empty() {
        let label = sess.circle.trim().to_string();
        canonical_names.insert(user_circle.clone(), label.clone());
        present.entry(label).or_default();
    }

    for (uid, mut recs) in by_user {
        recs.sort_by(|a, b| {
            let ta = a.get("timestamp").cloned().unwrap_or_default();
            let tb = b.get("timestamp").cloned().unwrap_or_default();
            ta.cmp(&tb)
        });
        if let Some(last) = recs.last() {
            if last.get("action").map(|s| s.as_str()) == Some("IN") {
                let raw_circle = last.get("research_circle").map(|s| s.trim()).unwrap_or("");
                let raw_circle = if raw_circle.is_empty() { "Unknown" } else { raw_circle };
                let key = raw_circle.to_lowercase();
                let label = canonical_names.entry(key).or_insert_with(|| raw_circle.to_string()).clone();
                present.entry(label).or_default().push(json!({
                    "user_id": uid,
                    "name": last.get("name").cloned().unwrap_or_default(),
                    "role": last.get("role").cloned().unwrap_or_default(),
                    "last_in": last.get("timestamp").cloned().unwrap_or_default(),
                }));
            }
        }
    }
    (StatusCode::OK, Json(json!({"present_per_circle": present}))).into_response()
}

pub async fn list_users(
    State(state): State<Arc<AppState>>,
    cookies: Cookies,
) -> impl IntoResponse {
    if let Err(e) = require_super_admin(&cookies, &state).await { return e.into_response(); }
    let mut users = db_read_users(&state).await;
    for u in &mut users { u.remove("password_hash"); }
    (StatusCode::OK, Json(json!({"users": users}))).into_response()
}

pub async fn add_user(
    State(state): State<Arc<AppState>>,
    cookies: Cookies,
    Json(body): Json<AddUserBody>,
) -> impl IntoResponse {
    if let Err(e) = require_super_admin(&cookies, &state).await { return e.into_response(); }
    let email = body.email.unwrap_or_default().trim().to_string();
    let name = body.name.unwrap_or_default().trim().to_string();
    if email.is_empty() || name.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "email and name required"}))).into_response();
    }
    let role = body.role.unwrap_or_else(|| "research intern".to_string());
    if !state.all_roles.contains(&role) {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": format!("invalid role {}", role)}))).into_response();
    }
    let circle = body.research_circle.unwrap_or_else(|| state.circles.first().cloned().unwrap_or_default());
    let uid = body.id.unwrap_or_else(|| format!("U{}", Utc::now().timestamp()));
    let password = body.password.unwrap_or_else(|| uuid::Uuid::new_v4().to_string()[..16].to_string());

    let hash = tokio::task::spawn_blocking(move || bcrypt::hash(&password, bcrypt::DEFAULT_COST).unwrap()).await.unwrap();
    let mut user = HashMap::new();
    user.insert("id".into(), uid.clone());
    user.insert("email".into(), email.clone());
    user.insert("name".into(), name.clone());
    user.insert("role".into(), role.clone());
    user.insert("research_circle".into(), circle.clone());
    user.insert("microsoft_id".into(), String::new());
    user.insert("active".into(), "True".into());
    user.insert("password_hash".into(), hash);
    db_upsert_user(&state, &user).await;

    (StatusCode::CREATED, Json(json!({
        "user": {"id": uid, "email": email, "name": name, "role": role, "research_circle": circle, "active": true}
    }))).into_response()
}

pub async fn edit_user(
    State(state): State<Arc<AppState>>,
    cookies: Cookies,
    Path(uid): Path<String>,
    Json(body): Json<EditUserBody>,
) -> impl IntoResponse {
    if let Err(e) = require_super_admin(&cookies, &state).await { return e.into_response(); }
    let users = db_read_users(&state).await;
    let mut u = match users.into_iter().find(|u| u.get("id").map(|s| s.as_str()) == Some(&uid)) {
        Some(u) => u,
        None => return (StatusCode::NOT_FOUND, Json(json!({"error": "Not found"}))).into_response(),
    };
    if let Some(v) = body.email { u.insert("email".to_string(), v); }
    if let Some(v) = body.name { u.insert("name".to_string(), v); }
    if let Some(v) = body.role { u.insert("role".to_string(), v); }
    if let Some(v) = body.research_circle { u.insert("research_circle".to_string(), v); }
    if let Some(v) = &body.active { u.insert("active".to_string(), v.to_string()); }
    db_upsert_user(&state, &u).await;
    u.remove("password_hash");
    (StatusCode::OK, Json(json!({"user": u}))).into_response()
}

pub async fn deactivate_user(
    State(state): State<Arc<AppState>>,
    cookies: Cookies,
    Path(uid): Path<String>,
) -> impl IntoResponse {
    if let Err(e) = require_super_admin(&cookies, &state).await { return e.into_response(); }
    let users = db_read_users(&state).await;
    let mut u = match users.into_iter().find(|u| u.get("id").map(|s| s.as_str()) == Some(&uid)) {
        Some(u) => u,
        None => return (StatusCode::NOT_FOUND, Json(json!({"error": "Not found"}))).into_response(),
    };
    u.insert("active".to_string(), "False".to_string());
    db_upsert_user(&state, &u).await;
    Json(json!({"ok": true})).into_response()
}

pub async fn import_users(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    cookies: Cookies,
    body: axum::body::Bytes,
) -> impl IntoResponse {
    let sess = match require_super_admin(&cookies, &state).await {
        Ok(s) => s,
        Err(e) => return e.into_response(),
    };
    if body.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "Empty file uploaded"}))).into_response();
    }

    let path = state.excel_path.clone();
    let ip = client_ip(&addr);
    let admin_uid = sess.user_id.clone();
    let all_roles = state.all_roles.clone();
    let default_circle = state.circles.first().cloned().unwrap_or_else(|| "Management Team".to_string());

    let existing_users = db_read_users(&state).await;
    let parsed = tokio::task::spawn_blocking(move || {
        let imported_book = umya_spreadsheet::reader::xlsx::read_reader(std::io::Cursor::new(body), true)
            .map_err(|_| "Invalid .xlsx file")?;
        let sheet_name = if imported_book.get_sheet_by_name("Users").is_some() {
            "Users".to_string()
        } else {
            imported_book.get_sheet(&0)
                .map(|s| s.get_name().to_string())
                .ok_or("Workbook has no sheets")?
        };
        let raw_rows = storage::read_rows_from_book(&imported_book, &sheet_name);
        if raw_rows.is_empty() {
            return Err("No user rows found in uploaded sheet");
        }

        let default_hash = bcrypt::hash("Re@2026", bcrypt::DEFAULT_COST).unwrap();
        let mut users = existing_users;
        let mut touched = Vec::new();
        let mut added = 0usize;
        let mut updated = 0usize;
        let mut skipped = 0usize;

        for r in raw_rows {
            let get_ci = |keys: &[&str]| -> String {
                for (k, v) in &r {
                    let kl = k.trim().to_lowercase();
                    if keys.iter().any(|t| *t == kl) {
                        return v.trim().to_string();
                    }
                }
                String::new()
            };

            let email = get_ci(&["email", "college_email", "mail"]).to_lowercase();
            let name = get_ci(&["name", "full_name"]);
            if email.is_empty() || name.is_empty() {
                skipped += 1;
                continue;
            }
            let uid = {
                let v = get_ci(&["id", "user_id", "roll", "roll_no"]);
                if v.is_empty() { format!("U{}", Utc::now().timestamp_micros()) } else { v }
            };
            let role = {
                let v = get_ci(&["role"]).to_lowercase();
                if all_roles.contains(&v) { v } else { "research intern".to_string() }
            };
            let circle = {
                let v = get_ci(&["research_circle", "circle", "domain", "team"]);
                if v.is_empty() { default_circle.clone() } else { v }
            };
            let active = {
                let v = get_ci(&["active", "status"]);
                if matches!(v.to_lowercase().as_str(), "false" | "0" | "inactive" | "no") {
                    "False".to_string()
                } else {
                    "True".to_string()
                }
            };
            let pw_hash = {
                let h = get_ci(&["password_hash"]);
                if h.starts_with("$2") {
                    h
                } else {
                    let p = get_ci(&["password"]);
                    if p.is_empty() {
                        default_hash.clone()
                    } else {
                        bcrypt::hash(&p, bcrypt::DEFAULT_COST).unwrap()
                    }
                }
            };

            if let Some(existing) = users.iter_mut().find(|u| {
                u.get("id").map(|s| s.trim().eq_ignore_ascii_case(&uid)).unwrap_or(false)
                    || u.get("email").map(|s| s.trim().eq_ignore_ascii_case(&email)).unwrap_or(false)
            }) {
                existing.insert("email".into(), email);
                existing.insert("name".into(), name);
                existing.insert("role".into(), role);
                existing.insert("research_circle".into(), circle);
                existing.insert("active".into(), active);
                existing.insert("password_hash".into(), pw_hash);
                touched.push(existing.clone());
                updated += 1;
            } else {
                let mut row = HashMap::new();
                row.insert("id".into(), uid);
                row.insert("email".into(), email);
                row.insert("name".into(), name);
                row.insert("role".into(), role);
                row.insert("research_circle".into(), circle);
                row.insert("microsoft_id".into(), String::new());
                row.insert("active".into(), active);
                row.insert("password_hash".into(), pw_hash);
                touched.push(row.clone());
                users.push(row);
                added += 1;
            }
        }
        Ok((users, touched, added, updated, skipped))
    }).await.unwrap();

    match parsed {
        Ok((users, touched, added, updated, skipped)) => {
            let total = users.len();
            if let Some(fs) = &state.firestore {
                let mut set = tokio::task::JoinSet::new();
                for u in touched {
                    if let Some(uid) = u.get("id").cloned() {
                        let fs_c = fs.clone();
                        set.spawn(async move {
                            let _ = fs_c.upsert_doc("users", &uid, &u).await;
                        });
                        if set.len() >= 20 {
                            let _ = set.join_next().await;
                        }
                    }
                }
                while set.join_next().await.is_some() {}
            } else {
                let _guard = state.excel_lock.lock().await;
                tokio::task::spawn_blocking(move || storage::rewrite_users(&path, &users)).await.unwrap();
            }
            db_audit(&state, "users_imported", &admin_uid, &ip, &format!("added={}, updated={}, skipped={}", added, updated, skipped)).await;
            (StatusCode::OK, Json(json!({
                "ok": true, "added": added, "updated": updated, "skipped": skipped, "total": total,
            }))).into_response()
        }
        Err(msg) => (StatusCode::BAD_REQUEST, Json(json!({"error": msg}))).into_response(),
    }
}

pub async fn get_config(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    cookies: Cookies,
) -> impl IntoResponse {
    if let Err(e) = require_super_admin(&cookies, &state).await { return e.into_response(); }
    let detected_subnet = match addr.ip() {
        std::net::IpAddr::V4(v4) => {
            let o = v4.octets();
            format!("{}.{}.{}.0/24", o[0], o[1], o[2])
        }
        std::net::IpAddr::V6(v6) => format!("{}/64", v6),
    };
    let (wifi_enabled, wifi_name, subnets) = db_get_wifi_config(&state).await;
    (StatusCode::OK, Json(json!({
        "wifi_gate_enabled": wifi_enabled,
        "wifi_name": wifi_name,
        "wifi_subnets": subnets.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        "detected_subnet": detected_subnet,
        "circles": state.circles,
        "roles": state.all_roles.iter().collect::<Vec<_>>(),
    }))).into_response()
}

pub async fn toggle_wifi(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    cookies: Cookies,
    Json(body): Json<WifiToggleBody>,
) -> impl IntoResponse {
    let sess = match require_super_admin(&cookies, &state).await {
        Ok(s) => s,
        Err(e) => return e.into_response(),
    };
    let parsed_subnets: Option<Vec<String>> = match body.wifi_subnets {
        Some(list) => {
            let mut valid = Vec::new();
            for item in list {
                let s = item.trim().to_string();
                if s.is_empty() { continue; }
                if s.parse::<ipnet::IpNet>().is_err() {
                    return (StatusCode::BAD_REQUEST, Json(json!({"error": format!("Invalid network CIDR: {}", s)}))).into_response();
                }
                valid.push(s);
            }
            Some(valid)
        }
        None => None,
    };
    let subnets_csv = parsed_subnets.as_ref().map(|v| v.join(","));
    let ip = client_ip(&addr);
    let uid = sess.user_id.clone();
    let (wifi_enabled, wifi_name, subnets) = db_set_wifi_config(
        &state,
        body.enabled,
        body.wifi_name.as_deref(),
        subnets_csv.as_deref(),
    ).await;
    db_audit(&state, "wifi_config_updated", &uid, &ip, "updated wifi settings").await;
    (StatusCode::OK, Json(json!({
        "wifi_gate_enabled": wifi_enabled,
        "wifi_name": wifi_name,
        "wifi_subnets": subnets.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
    }))).into_response()
}

pub async fn change_password(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    cookies: Cookies,
    Json(body): Json<ChangePasswordBody>,
) -> impl IntoResponse {
    let sess = match require_auth(&cookies, &state).await {
        Ok(s) => s,
        Err(e) => return e.into_response(),
    };
    let old_pw = body.old_password.unwrap_or_default();
    let new_pw = body.new_password.unwrap_or_default();
    if old_pw.is_empty() || new_pw.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "current and new password required"}))).into_response();
    }
    if new_pw.len() < 6 {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "new password must be at least 6 characters"}))).into_response();
    }
    let uid = sess.user_id.clone();
    let ip = client_ip(&addr);
    let users = db_read_users(&state).await;
    let mut u = match users.into_iter().find(|u| u.get("id").map(|s| s.as_str()) == Some(&uid)) {
        Some(u) => u,
        None => return (StatusCode::UNAUTHORIZED, Json(json!({"error": "user not found"}))).into_response(),
    };
    let stored = u.get("password_hash").cloned().unwrap_or_default();
    let ok = tokio::task::spawn_blocking(move || bcrypt::verify(&old_pw, &stored).unwrap_or(false)).await.unwrap();
    if !ok {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "incorrect current password"}))).into_response();
    }
    let new_hash = tokio::task::spawn_blocking(move || bcrypt::hash(&new_pw, bcrypt::DEFAULT_COST).unwrap()).await.unwrap();
    u.insert("password_hash".to_string(), new_hash);
    db_upsert_user(&state, &u).await;
    db_audit(&state, "password_changed", &uid, &ip, "user changed password").await;
    Json(json!({"ok": true, "message": "Password changed successfully"})).into_response()
}

pub async fn admin_reset_password(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    cookies: Cookies,
    Path(uid): Path<String>,
    Json(body): Json<ResetPasswordBody>,
) -> impl IntoResponse {
    let sess = match require_super_admin(&cookies, &state).await {
        Ok(s) => s,
        Err(e) => return e.into_response(),
    };
    let new_pw = body.password.unwrap_or_else(|| "Re@2026".to_string());
    let ip = client_ip(&addr);
    let admin_uid = sess.user_id.clone();
    let users = db_read_users(&state).await;
    let mut u = match users.into_iter().find(|u| u.get("id").map(|s| s.as_str()) == Some(&uid)) {
        Some(u) => u,
        None => return (StatusCode::NOT_FOUND, Json(json!({"error": "user not found"}))).into_response(),
    };
    let name = u.get("name").cloned().unwrap_or_default();
    let hash = tokio::task::spawn_blocking(move || bcrypt::hash(&new_pw, bcrypt::DEFAULT_COST).unwrap()).await.unwrap();
    u.insert("password_hash".to_string(), hash);
    db_upsert_user(&state, &u).await;
    db_audit(&state, "admin_password_reset", &admin_uid, &ip, &format!("reset password for {}", uid)).await;
    Json(json!({"ok": true, "message": format!("Password reset for {}", name)})).into_response()
}

pub async fn get_captcha(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> impl IntoResponse {
    let ip = client_ip(&addr);
    if rate_limited(&ip, &state).await {
        return (StatusCode::TOO_MANY_REQUESTS, Json(json!({"error": "Too many attempts"}))).into_response();
    }
    const CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let raw = uuid::Uuid::new_v4();
    let b = raw.as_bytes();
    let code: String = (0..5)
        .map(|i| CHARS[(b[i] as usize) % CHARS.len()] as char)
        .collect();
    let mut glyphs = String::new();
    for (i, ch) in code.chars().enumerate() {
        let x = 16 + i * 26;
        let y = 26 + ((b[5 + i] as i32 % 7) - 3);
        let rot = (b[10 + i] as i32 % 25) - 12;
        glyphs.push_str(&format!(
            "<text x='{x}' y='{y}' font-family='monospace' font-size='22' font-weight='800' fill='#1e293b' transform='rotate({rot} {x} {y})'>{ch}</text>"
        ));
    }
    let y1 = 10 + (b[15] as i32 % 20);
    let y2 = 12 + (b[0] as i32 % 20);
    let svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='156' height='42' viewBox='0 0 156 42'><rect width='156' height='42' rx='6' fill='#f1f5f9'/><line x1='4' y1='{y1}' x2='152' y2='{y2}' stroke='#94a3b8' stroke-width='1.5'/>{glyphs}</svg>"
    );
    let token = uuid::Uuid::new_v4().to_string();
    let now = Utc::now();
    let expires = now + chrono::Duration::minutes(5);
    {
        let mut captchas = state.captchas.write().await;
        captchas.retain(|_, (_, exp)| *exp > now);
        captchas.insert(token.clone(), (code, expires));
    }
    (StatusCode::OK, Json(json!({ "token": token, "svg": svg }))).into_response()
}

pub async fn forgot_password(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(body): Json<ForgotPasswordBody>,
) -> impl IntoResponse {
    let ip = client_ip(&addr);
    if rate_limited(&ip, &state).await {
        return (StatusCode::TOO_MANY_REQUESTS, Json(json!({"error": "Too many attempts"}))).into_response();
    }
    let login_id = body.username.or(body.email).unwrap_or_default().trim().to_string();
    let new_pw = body.new_password.unwrap_or_default();
    let captcha_token = body.captcha_token.unwrap_or_default().trim().to_string();
    let captcha_answer = body.captcha_answer.unwrap_or_default().trim().to_string();

    if login_id.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "College email or User ID required"}))).into_response();
    }
    if new_pw.is_empty() || new_pw.len() < 6 {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "New password must be at least 6 characters"}))).into_response();
    }

    let expected = {
        let mut captchas = state.captchas.write().await;
        captchas.remove(&captcha_token)
    };
    let valid_captcha = match expected {
        Some((code, exp)) if Utc::now() <= exp => {
            !captcha_answer.is_empty() && captcha_answer.eq_ignore_ascii_case(&code)
        }
        _ => false,
    };
    if !valid_captcha {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "Invalid or expired captcha verification code"}))).into_response();
    }

    let users = db_read_users(&state).await;
    let ident = login_id.to_lowercase();
    let mut u = match users.into_iter().find(|u| {
        u.get("email").map(|s| s.trim().to_lowercase()) == Some(ident.clone())
        || u.get("id").map(|s| s.trim().to_lowercase()) == Some(ident.clone())
    }) {
        Some(u) => u,
        None => return (StatusCode::NOT_FOUND, Json(json!({"error": "Account not found for that email or ID"}))).into_response(),
    };
    if u.get("role").map(|s| s.as_str()) == Some("super_admin") {
        return (StatusCode::FORBIDDEN, Json(json!({"error": "Super Admin password cannot be reset via public portal"}))).into_response();
    }
    let uid = u.get("id").cloned().unwrap_or_default();
    let email = u.get("email").cloned().unwrap_or_default();
    let hash = tokio::task::spawn_blocking(move || bcrypt::hash(&new_pw, bcrypt::DEFAULT_COST).unwrap()).await.unwrap();
    u.insert("password_hash".to_string(), hash);
    db_upsert_user(&state, &u).await;
    db_audit(&state, "forgot_password_reset", &uid, &ip, &format!("self password reset with captcha for {}", email)).await;
    Json(json!({"ok": true, "message": "Password updated successfully! You can now sign in with your new password."})).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_xlsx_path(name: &str) -> String {
        let p = std::env::temp_dir().join(format!("re_att_test_{}_{}.xlsx", name, uuid::Uuid::new_v4()));
        p.to_string_lossy().to_string()
    }

    #[test]
    fn test_duplicate_in_and_cooldown_on_temp_workbook() {
        let path = temp_xlsx_path("dup_cooldown");
        let mut book = storage::open_workbook(&path);
        let now = Utc::now().to_rfc3339();
        storage::append_row_to_book(&mut book, "Attendance", &[
            "rec-1".into(), now, "U070".into(), "Fahima".into(),
            "lead".into(), "BioScience Research Circle".into(),
            "IN".into(), "10.1.1.5".into(), "OK".into(),
        ]);
        storage::save_workbook(&book, &path);

        let reopened = storage::open_workbook(&path);
        let rows = storage::read_rows_from_book(&reopened, "Attendance");
        assert_eq!(current_status_from_rows(&rows, "U070"), "IN");
        let (ok, reason) = cooldown_ok_from_rows(&rows, "U070", 60);
        assert!(!ok);
        assert!(reason.starts_with("Cooldown:"));

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn test_wifi_subnet_and_gate_toggle() {
        let path = temp_xlsx_path("wifi");
        let subnets: Vec<ipnet::IpNet> = vec!["10.1.1.0/24".parse().unwrap()];
        assert!(in_wifi("10.1.1.42", &subnets));
        assert!(!in_wifi("192.168.1.10", &subnets));

        storage::ensure_workbook(&path);
        storage::set_wifi_gate(&path, false);
        let book = storage::open_workbook(&path);
        assert!(!storage::is_wifi_gate_enabled_in_book(&book));

        storage::set_wifi_config(&path, Some(true), Some("Campus Lab WiFi"), Some("192.168.50.0/24"));
        let book2 = storage::open_workbook(&path);
        let (enabled, name, subs) = storage::get_wifi_config_in_book(&book2, &subnets);
        assert!(enabled);
        assert_eq!(name, "Campus Lab WiFi");
        assert_eq!(subs, vec!["192.168.50.0/24".parse::<ipnet::IpNet>().unwrap()]);

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn test_domain_vs_global_attendance_access() {
        let now = Utc::now();
        let make_sess = |role: &str, circle: &str| SessionInfo {
            user_id: "U1".into(),
            role: role.into(),
            circle: circle.into(),
            name: "Test".into(),
            email: "t@kct.ac.in".into(),
            created_at: now,
            last_active: now,
        };
        assert!(!has_global_attendance_access(&make_sess("lead", "BioScience Research Circle")));
        assert!(has_global_attendance_access(&make_sess("lead", "Management Team")));
        assert!(has_global_attendance_access(&make_sess("manager", "Bioscience Research Circle")));
        assert!(has_global_attendance_access(&make_sess("super_admin", "Management Team")));
    }

    fn make_test_state(excel_path: String) -> Arc<AppState> {
        Arc::new(AppState {
            excel_path,
            excel_lock: Arc::new(tokio::sync::Mutex::new(())),
            firestore: None,
            wifi_subnets: vec!["127.0.0.0/8".parse().unwrap()],
            sessions: Arc::new(tokio::sync::RwLock::new(HashMap::new())),
            rate_limits: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
            captchas: Arc::new(tokio::sync::RwLock::new(HashMap::new())),
            cooldown_seconds: 60,
            session_idle_minutes: 15,
            rate_limit_max: 10,
            cookie_secure: false,
            admin_roles: ["super_admin", "admin", "lead", "mentor", "manager"]
                .iter().map(|s| s.to_string()).collect(),
            all_roles: ["super_admin", "admin", "lead", "mentor", "manager", "research intern"]
                .iter().map(|s| s.to_string()).collect(),
            circles: vec!["Bioscience Research Circle".into()],
        })
    }

    #[tokio::test]
    async fn test_forgot_password_captcha_single_use_and_expiry() {
        let path = temp_xlsx_path("captcha");
        storage::ensure_workbook(&path);
        let hash = bcrypt::hash("OldPass1", 4).unwrap();
        storage::append_row(&path, "Users", &[
            "U100".into(), "u100@kct.ac.in".into(), "Test User".into(),
            "research intern".into(), "Bioscience Research Circle".into(),
            "".into(), "True".into(), hash,
        ]);
        let state = make_test_state(path.clone());
        let addr: SocketAddr = "127.0.0.1:12345".parse().unwrap();

        // Insert valid challenge and consume it with wrong answer -> rejected and deleted
        {
            let mut c = state.captchas.write().await;
            c.insert("tok-1".into(), ("ABCDE".into(), Utc::now() + chrono::Duration::minutes(5)));
            c.insert("tok-exp".into(), ("XYZ12".into(), Utc::now() - chrono::Duration::seconds(1)));
        }
        let res_wrong = forgot_password(
            State(state.clone()), ConnectInfo(addr),
            Json(ForgotPasswordBody {
                username: Some("U100".into()), email: None, new_password: Some("NewPass1".into()),
                captcha_token: Some("tok-1".into()), captcha_answer: Some("WRONG".into()),
            }),
        ).await.into_response();
        assert_eq!(res_wrong.status(), StatusCode::BAD_REQUEST);
        assert!(!state.captchas.read().await.contains_key("tok-1"));

        // Expired token rejected
        let res_exp = forgot_password(
            State(state.clone()), ConnectInfo(addr),
            Json(ForgotPasswordBody {
                username: Some("U100".into()), email: None, new_password: Some("NewPass1".into()),
                captcha_token: Some("tok-exp".into()), captcha_answer: Some("XYZ12".into()),
            }),
        ).await.into_response();
        assert_eq!(res_exp.status(), StatusCode::BAD_REQUEST);

        // Valid token resets password once, then cannot be reused
        state.captchas.write().await.insert("tok-ok".into(), ("QWERT".into(), Utc::now() + chrono::Duration::minutes(5)));
        let res_ok = forgot_password(
            State(state.clone()), ConnectInfo(addr),
            Json(ForgotPasswordBody {
                username: Some("U100".into()), email: None, new_password: Some("NewPass1".into()),
                captcha_token: Some("tok-ok".into()), captcha_answer: Some("qwert".into()),
            }),
        ).await.into_response();
        assert_eq!(res_ok.status(), StatusCode::OK);

        let res_reuse = forgot_password(
            State(state.clone()), ConnectInfo(addr),
            Json(ForgotPasswordBody {
                username: Some("U100".into()), email: None, new_password: Some("OtherPass".into()),
                captcha_token: Some("tok-ok".into()), captcha_answer: Some("qwert".into()),
            }),
        ).await.into_response();
        assert_eq!(res_reuse.status(), StatusCode::BAD_REQUEST);

        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn test_mark_attendance_verifies_password_before_writing() {
        let path = temp_xlsx_path("att_pw");
        storage::ensure_workbook(&path);
        let hash = bcrypt::hash("Secret123", 4).unwrap();
        storage::append_row(&path, "Users", &[
            "U200".into(), "u200@kct.ac.in".into(), "Tester".into(),
            "research intern".into(), "Bioscience Research Circle".into(),
            "".into(), "True".into(), hash,
        ]);
        let state = make_test_state(path.clone());
        let now = Utc::now();
        state.sessions.write().await.insert("sid-200".into(), SessionInfo {
            user_id: "U200".into(), role: "research intern".into(),
            circle: "Bioscience Research Circle".into(), name: "Tester".into(),
            email: "u200@kct.ac.in".into(), created_at: now, last_active: now,
        });

        let cookies = Cookies::default();
        cookies.add(Cookie::new("sid", "sid-200"));
        let addr: SocketAddr = "127.0.0.1:23456".parse().unwrap();

        // Wrong password -> 401 and no Attendance row written
        let bad = mark_attendance(
            State(state.clone()), ConnectInfo(addr), cookies.clone(),
            Json(AttendanceBody { action: Some("IN".into()), password: Some("WrongPw".into()) }),
        ).await.into_response();
        assert_eq!(bad.status(), StatusCode::UNAUTHORIZED);
        assert!(storage::read_rows(&path, "Attendance").is_empty());

        // Correct password -> 200 and 1 Attendance row written
        let good = mark_attendance(
            State(state.clone()), ConnectInfo(addr), cookies,
            Json(AttendanceBody { action: Some("IN".into()), password: Some("Secret123".into()) }),
        ).await.into_response();
        assert_eq!(good.status(), StatusCode::OK);
        assert_eq!(storage::read_rows(&path, "Attendance").len(), 1);

        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn test_import_users_from_xlsx_bytes() {
        let path = temp_xlsx_path("import_users");
        storage::ensure_workbook(&path);
        let state = make_test_state(path.clone());
        let now = Utc::now();
        state.sessions.write().await.insert("sid-sa".into(), SessionInfo {
            user_id: "U_DAKSH".into(), role: "super_admin".into(),
            circle: "Management Team".into(), name: "Daksh".into(),
            email: "daksh@kct.ac.in".into(), created_at: now, last_active: now,
        });

        let mut upload_book = umya_spreadsheet::new_file();
        let sheet = upload_book.get_sheet_mut(&0).unwrap();
        sheet.set_name("Users");
        for (i, h) in ["id", "email", "name", "role", "research_circle", "password"].iter().enumerate() {
            sheet.get_cell_mut(((i as u32) + 1, 1)).set_value(*h);
        }
        for (i, v) in ["U500", "u500@kct.ac.in", "Member Five", "lead", "Renewable Research Circle", "Pass@500"].iter().enumerate() {
            sheet.get_cell_mut(((i as u32) + 1, 2)).set_value(*v);
        }
        let mut cursor = std::io::Cursor::new(Vec::new());
        umya_spreadsheet::writer::xlsx::write_writer(&upload_book, &mut cursor).unwrap();
        let bytes = axum::body::Bytes::from(cursor.into_inner());

        let cookies = Cookies::default();
        cookies.add(Cookie::new("sid", "sid-sa"));
        let addr: SocketAddr = "127.0.0.1:34567".parse().unwrap();

        let res = import_users(State(state.clone()), ConnectInfo(addr), cookies, bytes)
            .await
            .into_response();
        assert_eq!(res.status(), StatusCode::OK);
        let users = storage::read_rows(&path, "Users");
        assert_eq!(users.len(), 1);
        assert_eq!(users[0].get("email").map(|s| s.as_str()), Some("u500@kct.ac.in"));
        assert_eq!(users[0].get("role").map(|s| s.as_str()), Some("lead"));

        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn test_100_concurrent_checkins() {
        let path = temp_xlsx_path("100_concurrent");
        storage::ensure_workbook(&path);
        let hash = bcrypt::hash("Re@2026", 4).unwrap();
        let mut book = storage::open_workbook(&path);
        let state = make_test_state(path.clone());
        let now = Utc::now();

        for i in 0..100 {
            let uid = format!("U{:03}", i);
            let email = format!("u{:03}@kct.ac.in", i);
            let name = format!("User {}", i);
            storage::append_row_to_book(&mut book, "Users", &[
                uid.clone(), email.clone(), name.clone(),
                "research intern".into(), "Bioscience Research Circle".into(),
                "".into(), "True".into(), hash.clone(),
            ]);
            state.sessions.write().await.insert(format!("sid-{}", i), SessionInfo {
                user_id: uid, role: "research intern".into(),
                circle: "Bioscience Research Circle".into(), name,
                email, created_at: now, last_active: now,
            });
        }
        storage::save_workbook(&book, &path);

        let mut handles = Vec::with_capacity(100);
        for i in 0..100 {
            let st = state.clone();
            handles.push(tokio::spawn(async move {
                let cookies = Cookies::default();
                cookies.add(Cookie::new("sid", format!("sid-{}", i)));
                let addr: SocketAddr = "127.0.0.1:40000".parse().unwrap();
                mark_attendance(
                    State(st),
                    ConnectInfo(addr),
                    cookies,
                    Json(AttendanceBody { action: Some("IN".into()), password: Some("Re@2026".into()) }),
                ).await.into_response().status()
            }));
        }

        for h in handles {
            assert_eq!(h.await.unwrap(), StatusCode::OK);
        }

        let rows = storage::read_rows(&path, "Attendance");
        assert_eq!(rows.len(), 100);

        let _ = std::fs::remove_file(&path);
    }
}
