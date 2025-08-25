use axum::{
    http::{header, Method},
    middleware,
    routing::{delete, get, post, put},
    Router,
};
use std::net::SocketAddr;
use tower::ServiceBuilder;
use tower_http::cors::{Any, CorsLayer};
use anyhow::Result;

mod auth;
mod config;
mod database;
mod errors;
mod handlers;
mod middleware as custom_middleware;
mod models;
mod repositories;
mod utils;

use config::AppConfig;
use handlers::{auth as auth_handlers, posts as post_handlers, health};
use repositories::{posts::PostRepository, users::UserRepository};

#[tokio::main]
async fn main() -> Result<()> {
    // 設定読み込み
    let config = AppConfig::from_env()?;
    
    // ログ設定
    utils::logging::init_logging()?;
    
    // データベース初期化
    let pool = database::initialize_database(&config.database_url).await?;
    
    // リポジトリ作成
    let user_repo = UserRepository::new(pool.clone());
    let post_repo = PostRepository::new(pool.clone());
    
    // CORS設定
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE, header::ACCEPT]);
    
    // パブリックルート（認証不要）
    let public_routes = Router::new()
        .route("/health", get(health::health_check))
        .route("/metrics", get(health::metrics))
        .route("/auth/register", post(auth_handlers::register))
        .route("/auth/login", post(auth_handlers::login))
        .route("/auth/refresh", post(auth_handlers::refresh_token))
        .route("/posts", get(post_handlers::get_posts))
        .route("/posts/:id", get(post_handlers::get_post))
        .with_state(user_repo.clone())
        .with_state(post_repo.clone());
    
    // プライベートルート（認証必要）
    let private_routes = Router::new()
        .route("/auth/profile", get(auth_handlers::profile))
        .route("/auth/logout", post(auth_handlers::logout))
        .route("/auth/logout-all", post(auth_handlers::logout_all_devices))
        .route("/posts", post(post_handlers::create_post))
        .route("/posts/:id", put(post_handlers::update_post))
        .route("/posts/:id", delete(post_handlers::delete_post))
        .layer(middleware::from_fn_with_state(
            user_repo.clone(),
            custom_middleware::auth::auth_middleware,
        ))
        .with_state(user_repo.clone())
        .with_state(post_repo.clone());
    
    // メインアプリケーション
    let app = Router::new()
        .nest("/api", public_routes)
        .nest("/api", private_routes)
        .layer(
            ServiceBuilder::new()
                .layer(cors)
                .layer(middleware::from_fn(custom_middleware::logging::logging_middleware))
                .layer(middleware::from_fn(custom_middleware::security::security_headers_middleware))
                .layer(middleware::from_fn(custom_middleware::metrics::metrics_middleware)),
        )
        .fallback(|| async { 
            axum::Json(serde_json::json!({
                "error": "API endpoint not found",
                "success": false
            }))
        });
    
    // サーバー起動
    let addr = SocketAddr::from(([0, 0, 0, 0], config.port));
    
    tracing::info!("🚀 Server starting on http://{}", addr);
    tracing::info!("📊 Metrics available at http://{}/api/metrics", addr);
    tracing::info!("🏥 Health check at http://{}/api/health", addr);
    
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    
    Ok(())
}