pub mod firestore;
pub mod handlers;
pub mod storage;

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::Arc;

use axum::http::{HeaderValue, Method};
use axum::Router;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, RwLock};
use tower_cookies::CookieManagerLayer;
use tower_http::cors::CorsLayer;

// ---------------------------------------------------------------------------
// Shared types (referenced by handlers via crate::)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SessionInfo {
    pub user_id: String,
    pub role: String,
    pub circle: String,
    pub name: String,
    pub email: String,
    pub created_at: DateTime<Utc>,
    pub last_active: DateTime<Utc>,
}

#[derive(Clone)]
pub struct AppState {
    pub excel_path: String,
    pub excel_lock: Arc<Mutex<()>>,
    pub firestore: Option<Arc<firestore::FirestoreClient>>,
    pub wifi_subnets: Vec<ipnet::IpNet>,
    pub sessions: Arc<RwLock<HashMap<String, SessionInfo>>>,
    pub rate_limits: Arc<Mutex<HashMap<String, Vec<DateTime<Utc>>>>>,
    pub captchas: Arc<RwLock<HashMap<String, (String, DateTime<Utc>)>>>,
    pub cooldown_seconds: i64,
    pub session_idle_minutes: i64,
    pub rate_limit_max: usize,
    pub cookie_secure: bool,
    pub admin_roles: HashSet<String>,
    pub all_roles: HashSet<String>,
    pub circles: Vec<String>,
}

// ---------------------------------------------------------------------------
// main
// ---------------------------------------------------------------------------

#[tokio::main]
async fn main() {
    // ---- env vars ----
    let wifi_subnet_str = std::env::var("WIFI_SUBNET").unwrap_or_else(|_| "10.1.1.0/24".to_string());
    let wifi_subnets: Vec<ipnet::IpNet> = wifi_subnet_str
        .split(',')
        .filter_map(|s| s.trim().parse().ok())
        .collect();

    let excel_path = std::env::var("EXCEL_PATH").unwrap_or_else(|_| "./attendance.xlsx".to_string());
    let port: u16 = std::env::var("PORT")
        .unwrap_or_else(|_| "5000".to_string())
        .parse()
        .unwrap_or(5000);
    let session_idle_minutes: i64 = std::env::var("SESSION_IDLE_MINUTES")
        .unwrap_or_else(|_| "15".to_string())
        .parse()
        .unwrap_or(15);
    let cooldown_seconds: i64 = std::env::var("COOLDOWN_SECONDS")
        .unwrap_or_else(|_| "60".to_string())
        .parse()
        .unwrap_or(60);
    let cors_origin = std::env::var("CORS_ORIGIN")
        .unwrap_or_else(|_| "https://localhost:5173,http://localhost:5173".to_string());
    let cors_origins: Vec<HeaderValue> = cors_origin
        .split(',')
        .filter_map(|s| s.trim().parse::<HeaderValue>().ok())
        .collect();
    let cookie_secure = matches!(
        std::env::var("COOKIE_SECURE").unwrap_or_default().to_lowercase().as_str(),
        "true" | "1" | "yes"
    );

    // ---- roles and circles ----
    let admin_roles: HashSet<String> = ["super_admin", "admin", "lead", "mentor", "manager"]
        .iter().map(|s| s.to_string()).collect();
    let all_roles: HashSet<String> = [
        "super_admin", "admin", "mentor", "lead", "manager",
        "research intern", "research associate", "member",
    ].iter().map(|s| s.to_string()).collect();
    let circles: Vec<String> = vec![
        "Bioscience Research Circle",
        "Textile Research Circle",
        "Assistive Technology Research Circle",
        "Artificial Intelligence Research Circle",
        "Management Team",
    ].into_iter().map(String::from).collect();

    let firestore = std::env::var("FIREBASE_SERVICE_ACCOUNT_JSON")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("FIREBASE_SERVICE_ACCOUNT_PATH")
                .ok()
                .and_then(|p| std::fs::read_to_string(p).ok())
        })
        .map(|raw| {
            println!("🔥 Firebase Firestore storage enabled");
            Arc::new(firestore::FirestoreClient::from_json_str(&raw).expect("Invalid Firebase service account JSON"))
        });

    // ---- app state ----
    let state = Arc::new(AppState {
        excel_path: excel_path.clone(),
        excel_lock: Arc::new(Mutex::new(())),
        firestore: firestore.clone(),
        wifi_subnets,
        sessions: Arc::new(RwLock::new(HashMap::new())),
        rate_limits: Arc::new(Mutex::new(HashMap::new())),
        captchas: Arc::new(RwLock::new(HashMap::new())),
        cooldown_seconds,
        session_idle_minutes,
        rate_limit_max: 10,
        cookie_secure,
        admin_roles,
        all_roles,
        circles,
    });

    // ---- bootstrap data ----
    if let Some(fs) = &firestore {
        if let Ok(existing) = fs.list_collection("users").await {
            if existing.is_empty() {
                for (uid, email, name, role, circle, password) in storage::DEFAULT_SEED_USERS {
                    let hash = bcrypt::hash(password, bcrypt::DEFAULT_COST).unwrap();
                    let mut m = HashMap::new();
                    m.insert("id".into(), (*uid).into());
                    m.insert("email".into(), (*email).into());
                    m.insert("name".into(), (*name).into());
                    m.insert("role".into(), (*role).into());
                    m.insert("research_circle".into(), (*circle).into());
                    m.insert("microsoft_id".into(), String::new());
                    m.insert("active".into(), "True".into());
                    m.insert("password_hash".into(), hash);
                    let _ = fs.upsert_doc("users", uid, &m).await;
                }
            }
        }
    } else {
        storage::ensure_workbook(&excel_path);
        storage::seed_users(&excel_path);
    }

    // ---- router ----
    let app = Router::new()
        // Auth
        .route("/auth/login", axum::routing::post(handlers::login))
        .route("/auth/logout", axum::routing::post(handlers::logout))
        .route("/auth/change-password", axum::routing::post(handlers::change_password))
        .route("/auth/captcha", axum::routing::get(handlers::get_captcha))
        .route("/auth/forgot-password", axum::routing::post(handlers::forgot_password))
        // Me
        .route("/me", axum::routing::get(handlers::me_handler))
        // Attendance
        .route("/attendance", axum::routing::post(handlers::mark_attendance))
        .route("/attendance/my", axum::routing::get(handlers::my_attendance))
        .route("/attendance/all", axum::routing::get(handlers::all_attendance))
        .route("/attendance/export", axum::routing::get(handlers::export_attendance))
        .route("/attendance/status", axum::routing::get(handlers::attendance_status))
        // Users
        .route("/users", axum::routing::get(handlers::list_users).post(handlers::add_user))
        .route("/users/import", axum::routing::post(handlers::import_users))
        .route("/users/:uid", axum::routing::patch(handlers::edit_user).delete(handlers::deactivate_user))
        .route("/users/:uid/reset-password", axum::routing::post(handlers::admin_reset_password))
        // Config
        .route("/config", axum::routing::get(handlers::get_config))
        .route("/config/wifi", axum::routing::post(handlers::toggle_wifi))
        // State & middleware
        .with_state(state)
        .layer(CookieManagerLayer::new())
        .layer(
            CorsLayer::new()
                .allow_origin(cors_origins)
                .allow_methods([Method::GET, Method::POST, Method::PATCH, Method::DELETE, Method::OPTIONS])
                .allow_headers([
                    axum::http::header::CONTENT_TYPE,
                    axum::http::header::AUTHORIZATION,
                    axum::http::header::ACCEPT,
                    axum::http::header::COOKIE,
                ])
                .allow_credentials(true),
        );

    // ---- serve ----
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    println!("🚀 Ré Attendance (Rust) listening on http://{}", addr);
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .await
        .unwrap();
}
