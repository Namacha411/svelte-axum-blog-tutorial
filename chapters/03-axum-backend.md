# 第3章: Axumバックエンド開発

## この章で学ぶこと

- Axumの基本概念とルーティング
- RESTful APIの実装
- ミドルウェアとエラーハンドリング  
- CORS対応
- ログイン・認証機能の実装

## Axumの基本概念

### Axumとは

Axumは、Rust製の非同期Webフレームワークで、以下の特徴があります：

✅ **高性能**: Rust の安全性 + tokio の非同期性能  
✅ **型安全**: コンパイル時にエラー検出  
✅ **エルゴノミクス**: 使いやすいAPI設計  
✅ **拡張性**: 豊富なミドルウェアエコシステム

### 基本アーキテクチャ

```
HTTP Request → Router → Handler → Response
              ↓
         Middleware (CORS, Auth, Logging)
              ↓  
         Extract (Path, Query, Json, State)
```

## プロジェクト構成

```
backend/src/
├── main.rs              # エントリーポイント
├── database.rs          # DB接続・マイグレーション
├── models.rs           # データモデル
├── handlers/           # HTTPハンドラー
│   ├── mod.rs
│   ├── auth.rs         # 認証関連
│   └── posts.rs        # ブログ投稿関連
├── repositories/       # データアクセス層
│   ├── mod.rs
│   ├── users.rs        
│   └── posts.rs
├── middleware/         # カスタムミドルウェア
│   ├── mod.rs
│   └── auth.rs
└── errors.rs          # エラー型定義
```

## エラーハンドリングの設計

### カスタムエラー型の定義

`backend/src/errors.rs` を作成：

```rust
use axum::{
    http::StatusCode,
    response::{IntoResponse, Json},
};
use serde_json::json;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum AppError {
    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),
    
    #[error("Validation error: {0}")]
    Validation(String),
    
    #[error("Authentication failed")]
    Unauthorized,
    
    #[error("Forbidden")]
    Forbidden,
    
    #[error("Resource not found")]
    NotFound,
    
    #[error("Internal server error")]
    Internal(#[from] anyhow::Error),
    
    #[error("Bad request: {0}")]
    BadRequest(String),
    
    #[error("Password hashing error")]
    PasswordHash(#[from] bcrypt::BcryptError),
    
    #[error("JWT error: {0}")]
    Jwt(#[from] jsonwebtoken::errors::Error),
}

impl IntoResponse for AppError {
    fn into_response(self) -> axum::response::Response {
        let (status, error_message) = match self {
            AppError::Database(e) => {
                tracing::error!("Database error: {}", e);
                (StatusCode::INTERNAL_SERVER_ERROR, "Internal server error")
            }
            AppError::Validation(msg) => (StatusCode::BAD_REQUEST, msg.as_str()),
            AppError::Unauthorized => (StatusCode::UNAUTHORIZED, "Unauthorized"),
            AppError::Forbidden => (StatusCode::FORBIDDEN, "Forbidden"),  
            AppError::NotFound => (StatusCode::NOT_FOUND, "Not found"),
            AppError::BadRequest(msg) => (StatusCode::BAD_REQUEST, msg.as_str()),
            AppError::Internal(e) => {
                tracing::error!("Internal error: {}", e);
                (StatusCode::INTERNAL_SERVER_ERROR, "Internal server error")
            }
            AppError::PasswordHash(e) => {
                tracing::error!("Password hash error: {}", e);
                (StatusCode::INTERNAL_SERVER_ERROR, "Internal server error")
            }
            AppError::Jwt(e) => {
                tracing::error!("JWT error: {}", e);
                (StatusCode::UNAUTHORIZED, "Invalid token")
            }
        };

        let body = Json(json!({
            "error": error_message,
            "success": false
        }));

        (status, body).into_response()
    }
}

// Resultのエイリアス
pub type AppResult<T> = Result<T, AppError>;
```

## JWT認証の実装

### JWT関連の構造体とユーティリティ

`backend/src/auth.rs` を作成：

```rust
use serde::{Deserialize, Serialize};
use jsonwebtoken::{encode, decode, Header, Validation, EncodingKey, DecodingKey};
use chrono::{Utc, Duration};
use crate::errors::{AppError, AppResult};

#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: i64,        // user_id
    pub username: String,
    pub exp: usize,      // 有効期限
    pub iat: usize,      // 発行時刻
}

#[derive(Debug, Serialize)]
pub struct TokenResponse {
    pub token: String,
    pub expires_in: i64,
}

pub fn create_jwt(user_id: i64, username: &str) -> AppResult<TokenResponse> {
    let jwt_secret = std::env::var("JWT_SECRET")
        .map_err(|_| AppError::Internal(anyhow::anyhow!("JWT_SECRET not found")))?;
    
    let now = Utc::now();
    let expires_in = Duration::hours(24);
    let exp = (now + expires_in).timestamp() as usize;
    
    let claims = Claims {
        sub: user_id,
        username: username.to_string(),
        exp,
        iat: now.timestamp() as usize,
    };

    let token = encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(jwt_secret.as_ref()),
    )?;

    Ok(TokenResponse {
        token,
        expires_in: expires_in.num_seconds(),
    })
}

pub fn verify_jwt(token: &str) -> AppResult<Claims> {
    let jwt_secret = std::env::var("JWT_SECRET")
        .map_err(|_| AppError::Internal(anyhow::anyhow!("JWT_SECRET not found")))?;

    let token_data = decode::<Claims>(
        token,
        &DecodingKey::from_secret(jwt_secret.as_ref()),
        &Validation::default(),
    )?;

    Ok(token_data.claims)
}
```

### 認証ミドルウェア

`backend/src/middleware/auth.rs` を作成：

```rust
use axum::{
    extract::{Request, State},
    http::{header, HeaderMap},
    middleware::Next,
    response::Response,
};
use crate::{auth, errors::{AppError, AppResult}, models::User, repositories::users::UserRepository};

#[derive(Clone)]
pub struct AuthState {
    pub user: User,
}

pub async fn auth_middleware(
    State(user_repo): State<UserRepository>,
    headers: HeaderMap,
    mut req: Request,
    next: Next,
) -> AppResult<Response> {
    // Authorization ヘッダーから JWT を取得
    let auth_header = headers
        .get(header::AUTHORIZATION)
        .and_then(|header| header.to_str().ok())
        .ok_or(AppError::Unauthorized)?;

    if !auth_header.starts_with("Bearer ") {
        return Err(AppError::Unauthorized);
    }

    let token = auth_header.trim_start_matches("Bearer ");
    
    // JWTを検証してClaimsを取得
    let claims = auth::verify_jwt(token)?;
    
    // データベースからユーザー情報を取得
    let user = user_repo
        .find_by_id(claims.sub)
        .await?
        .ok_or(AppError::Unauthorized)?;

    // リクエストにユーザー情報を追加
    req.extensions_mut().insert(AuthState { user });
    
    Ok(next.run(req).await)
}

// 認証が必要なハンドラーで使用する抽出子
#[axum::async_trait]
impl<S> axum::extract::FromRequestParts<S> for AuthState
where
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _state: &S,
    ) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<AuthState>()
            .cloned()
            .ok_or(AppError::Unauthorized)
    }
}
```

## 認証API の実装

### 認証ハンドラー

`backend/src/handlers/auth.rs` を作成：

```rust
use axum::{extract::State, Json};
use bcrypt::{hash, verify, DEFAULT_COST};
use serde_json::json;
use crate::{
    auth::{create_jwt, TokenResponse},
    errors::{AppError, AppResult},
    models::{CreateUserRequest, LoginRequest, User},
    repositories::users::UserRepository,
};

// ユーザー登録
pub async fn register(
    State(user_repo): State<UserRepository>,
    Json(request): Json<CreateUserRequest>,
) -> AppResult<Json<serde_json::Value>> {
    // バリデーション
    validate_register_request(&request)?;
    
    // メールアドレスの重複チェック
    if user_repo.find_by_email(&request.email).await?.is_some() {
        return Err(AppError::BadRequest("Email already exists".to_string()));
    }
    
    // ユーザー名の重複チェック
    if user_repo.find_by_username(&request.username).await?.is_some() {
        return Err(AppError::BadRequest("Username already exists".to_string()));
    }

    // パスワードをハッシュ化
    let password_hash = hash(&request.password, DEFAULT_COST)?;

    // ユーザーをデータベースに保存
    let user = user_repo.create_user(&request, &password_hash).await?;

    // JWTトークンを生成
    let token_response = create_jwt(user.id, &user.username)?;

    Ok(Json(json!({
        "success": true,
        "message": "User registered successfully",
        "user": {
            "id": user.id,
            "username": user.username,
            "email": user.email
        },
        "token": token_response.token,
        "expires_in": token_response.expires_in
    })))
}

// ログイン
pub async fn login(
    State(user_repo): State<UserRepository>,
    Json(request): Json<LoginRequest>,
) -> AppResult<Json<serde_json::Value>> {
    // バリデーション
    validate_login_request(&request)?;

    // ユーザーを検索
    let user = user_repo
        .find_by_email(&request.email)
        .await?
        .ok_or(AppError::Unauthorized)?;

    // パスワード検証
    if !verify(&request.password, &user.password_hash)? {
        return Err(AppError::Unauthorized);
    }

    // JWTトークンを生成
    let token_response = create_jwt(user.id, &user.username)?;

    Ok(Json(json!({
        "success": true,
        "message": "Login successful",
        "user": {
            "id": user.id,
            "username": user.username,
            "email": user.email
        },
        "token": token_response.token,
        "expires_in": token_response.expires_in
    })))
}

// プロファイル取得（認証必要）
pub async fn profile(
    auth_state: crate::middleware::auth::AuthState,
) -> AppResult<Json<serde_json::Value>> {
    let user = auth_state.user;
    
    Ok(Json(json!({
        "success": true,
        "user": {
            "id": user.id,
            "username": user.username,
            "email": user.email,
            "created_at": user.created_at,
            "updated_at": user.updated_at
        }
    })))
}

// バリデーション関数
fn validate_register_request(request: &CreateUserRequest) -> AppResult<()> {
    if request.username.len() < 3 {
        return Err(AppError::Validation("Username must be at least 3 characters".to_string()));
    }
    
    if request.username.len() > 50 {
        return Err(AppError::Validation("Username must be less than 50 characters".to_string()));
    }
    
    if !request.email.contains('@') {
        return Err(AppError::Validation("Invalid email format".to_string()));
    }
    
    if request.password.len() < 6 {
        return Err(AppError::Validation("Password must be at least 6 characters".to_string()));
    }
    
    Ok(())
}

fn validate_login_request(request: &LoginRequest) -> AppResult<()> {
    if request.email.is_empty() {
        return Err(AppError::Validation("Email is required".to_string()));
    }
    
    if request.password.is_empty() {
        return Err(AppError::Validation("Password is required".to_string()));
    }
    
    Ok(())
}
```

## ブログ投稿APIの実装

### Postsリポジトリ

`backend/src/repositories/posts.rs` を作成：

```rust
use sqlx::SqlitePool;
use anyhow::Result;
use crate::models::{Post, PostWithUser, CreatePostRequest, UpdatePostRequest};

pub struct PostRepository {
    pool: SqlitePool,
}

impl PostRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
    
    pub async fn create_post(&self, request: &CreatePostRequest, user_id: i64) -> Result<Post> {
        let post = sqlx::query_as!(
            Post,
            r#"
            INSERT INTO posts (title, content, user_id)
            VALUES (?, ?, ?)
            RETURNING id, title, content, user_id,
                     created_at as "created_at: DateTime<Utc>",
                     updated_at as "updated_at: DateTime<Utc>"
            "#,
            request.title,
            request.content,
            user_id
        ).fetch_one(&self.pool).await?;
        
        Ok(post)
    }
    
    pub async fn get_posts(&self, limit: i64, offset: i64) -> Result<Vec<PostWithUser>> {
        let posts = sqlx::query_as!(
            PostWithUser,
            r#"
            SELECT p.id, p.title, p.content, p.user_id, u.username,
                   p.created_at as "created_at: DateTime<Utc>",
                   p.updated_at as "updated_at: DateTime<Utc>"
            FROM posts p
            JOIN users u ON p.user_id = u.id
            ORDER BY p.created_at DESC
            LIMIT ? OFFSET ?
            "#,
            limit,
            offset
        ).fetch_all(&self.pool).await?;
        
        Ok(posts)
    }
    
    pub async fn get_post_by_id(&self, id: i64) -> Result<Option<PostWithUser>> {
        let post = sqlx::query_as!(
            PostWithUser,
            r#"
            SELECT p.id, p.title, p.content, p.user_id, u.username,
                   p.created_at as "created_at: DateTime<Utc>",
                   p.updated_at as "updated_at: DateTime<Utc>"
            FROM posts p
            JOIN users u ON p.user_id = u.id
            WHERE p.id = ?
            "#,
            id
        ).fetch_optional(&self.pool).await?;
        
        Ok(post)
    }
    
    pub async fn update_post(&self, id: i64, user_id: i64, request: &UpdatePostRequest) -> Result<Option<Post>> {
        // 投稿の所有者確認
        let existing_post = sqlx::query_scalar!(
            "SELECT user_id FROM posts WHERE id = ?",
            id
        ).fetch_optional(&self.pool).await?;
        
        match existing_post {
            Some(owner_id) if owner_id == user_id => {
                // 更新対象のフィールドを動的に構築
                let mut query = "UPDATE posts SET updated_at = CURRENT_TIMESTAMP".to_string();
                let mut params: Vec<&str> = Vec::new();
                
                if let Some(title) = &request.title {
                    query.push_str(", title = ?");
                    params.push(title);
                }
                
                if let Some(content) = &request.content {
                    query.push_str(", content = ?");
                    params.push(content);
                }
                
                query.push_str(" WHERE id = ? RETURNING *");
                
                // TODO: 動的クエリの実装（簡略化のため固定実装）
                if request.title.is_some() && request.content.is_some() {
                    let post = sqlx::query_as!(
                        Post,
                        r#"
                        UPDATE posts SET title = ?, content = ?, updated_at = CURRENT_TIMESTAMP
                        WHERE id = ? AND user_id = ?
                        RETURNING id, title, content, user_id,
                                 created_at as "created_at: DateTime<Utc>",
                                 updated_at as "updated_at: DateTime<Utc>"
                        "#,
                        request.title,
                        request.content,
                        id,
                        user_id
                    ).fetch_optional(&self.pool).await?;
                    
                    Ok(post)
                } else {
                    Ok(None)
                }
            }
            _ => Ok(None),
        }
    }
    
    pub async fn delete_post(&self, id: i64, user_id: i64) -> Result<bool> {
        let result = sqlx::query!(
            "DELETE FROM posts WHERE id = ? AND user_id = ?",
            id,
            user_id
        ).execute(&self.pool).await?;
        
        Ok(result.rows_affected() > 0)
    }
}
```

### ブログ投稿ハンドラー

`backend/src/handlers/posts.rs` を作成：

```rust
use axum::{
    extract::{Path, Query, State},
    Json,
};
use serde::Deserialize;
use serde_json::json;
use crate::{
    errors::{AppError, AppResult},
    middleware::auth::AuthState,
    models::{CreatePostRequest, UpdatePostRequest},
    repositories::posts::PostRepository,
};

#[derive(Deserialize)]
pub struct GetPostsQuery {
    pub page: Option<i64>,
    pub limit: Option<i64>,
}

// ブログ投稿作成
pub async fn create_post(
    State(post_repo): State<PostRepository>,
    auth_state: AuthState,
    Json(request): Json<CreatePostRequest>,
) -> AppResult<Json<serde_json::Value>> {
    // バリデーション
    validate_create_post_request(&request)?;
    
    // 投稿を作成
    let post = post_repo.create_post(&request, auth_state.user.id).await?;
    
    Ok(Json(json!({
        "success": true,
        "message": "Post created successfully",
        "post": {
            "id": post.id,
            "title": post.title,
            "content": post.content,
            "created_at": post.created_at,
            "updated_at": post.updated_at
        }
    })))
}

// ブログ投稿一覧取得
pub async fn get_posts(
    State(post_repo): State<PostRepository>,
    Query(params): Query<GetPostsQuery>,
) -> AppResult<Json<serde_json::Value>> {
    let page = params.page.unwrap_or(1).max(1);
    let limit = params.limit.unwrap_or(10).min(100).max(1);
    let offset = (page - 1) * limit;
    
    let posts = post_repo.get_posts(limit, offset).await?;
    
    Ok(Json(json!({
        "success": true,
        "posts": posts,
        "pagination": {
            "page": page,
            "limit": limit,
            "has_more": posts.len() as i64 == limit
        }
    })))
}

// ブログ投稿詳細取得
pub async fn get_post(
    State(post_repo): State<PostRepository>,
    Path(id): Path<i64>,
) -> AppResult<Json<serde_json::Value>> {
    let post = post_repo
        .get_post_by_id(id)
        .await?
        .ok_or(AppError::NotFound)?;
    
    Ok(Json(json!({
        "success": true,
        "post": post
    })))
}

// ブログ投稿更新
pub async fn update_post(
    State(post_repo): State<PostRepository>,
    Path(id): Path<i64>,
    auth_state: AuthState,
    Json(request): Json<UpdatePostRequest>,
) -> AppResult<Json<serde_json::Value>> {
    // バリデーション
    validate_update_post_request(&request)?;
    
    // 投稿を更新
    let post = post_repo
        .update_post(id, auth_state.user.id, &request)
        .await?
        .ok_or(AppError::NotFound)?;
    
    Ok(Json(json!({
        "success": true,
        "message": "Post updated successfully",
        "post": post
    })))
}

// ブログ投稿削除
pub async fn delete_post(
    State(post_repo): State<PostRepository>,
    Path(id): Path<i64>,
    auth_state: AuthState,
) -> AppResult<Json<serde_json::Value>> {
    let deleted = post_repo.delete_post(id, auth_state.user.id).await?;
    
    if !deleted {
        return Err(AppError::NotFound);
    }
    
    Ok(Json(json!({
        "success": true,
        "message": "Post deleted successfully"
    })))
}

// バリデーション関数
fn validate_create_post_request(request: &CreatePostRequest) -> AppResult<()> {
    if request.title.trim().is_empty() {
        return Err(AppError::Validation("Title cannot be empty".to_string()));
    }
    
    if request.title.len() > 200 {
        return Err(AppError::Validation("Title must be less than 200 characters".to_string()));
    }
    
    if request.content.trim().is_empty() {
        return Err(AppError::Validation("Content cannot be empty".to_string()));
    }
    
    Ok(())
}

fn validate_update_post_request(request: &UpdatePostRequest) -> AppResult<()> {
    if let Some(title) = &request.title {
        if title.trim().is_empty() {
            return Err(AppError::Validation("Title cannot be empty".to_string()));
        }
        if title.len() > 200 {
            return Err(AppError::Validation("Title must be less than 200 characters".to_string()));
        }
    }
    
    if let Some(content) = &request.content {
        if content.trim().is_empty() {
            return Err(AppError::Validation("Content cannot be empty".to_string()));
        }
    }
    
    if request.title.is_none() && request.content.is_none() {
        return Err(AppError::Validation("At least one field must be provided for update".to_string()));
    }
    
    Ok(())
}
```

## メインアプリケーションの構築

### ルーターの設定

`backend/src/main.rs` を完全更新：

```rust
use axum::{
    middleware,
    routing::{get, post, put, delete},
    Router,
    http::{header, Method},
};
use tower::ServiceBuilder;
use tower_http::cors::{CorsLayer, Any};
use std::net::SocketAddr;
use anyhow::Result;

mod auth;
mod database;
mod errors;
mod models;
mod handlers;
mod repositories;
mod middleware as custom_middleware;

use handlers::{auth as auth_handlers, posts as post_handlers};
use repositories::{users::UserRepository, posts::PostRepository};

#[tokio::main]
async fn main() -> Result<()> {
    // 環境変数読み込み
    dotenv::dotenv().ok();
    
    // トレーシング初期化
    tracing_subscriber::init();
    
    // データベース初期化
    let pool = database::initialize_database().await?;
    
    // リポジトリ作成
    let user_repo = UserRepository::new(pool.clone());
    let post_repo = PostRepository::new(pool.clone());
    
    // CORS設定
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE]);
    
    // パブリックルート（認証不要）
    let public_routes = Router::new()
        .route("/auth/register", post(auth_handlers::register))
        .route("/auth/login", post(auth_handlers::login))
        .route("/posts", get(post_handlers::get_posts))
        .route("/posts/:id", get(post_handlers::get_post))
        .with_state(user_repo.clone())
        .with_state(post_repo.clone());
    
    // プライベートルート（認証必要）
    let private_routes = Router::new()
        .route("/auth/profile", get(auth_handlers::profile))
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
        .layer(ServiceBuilder::new().layer(cors))
        .fallback(|| async { "API endpoint not found" });
    
    // サーバー起動
    let port = std::env::var("PORT")
        .unwrap_or_else(|_| "3000".to_string())
        .parse::<u16>()
        .unwrap_or(3000);
    
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    
    println!("🚀 Server starting on http://{}", addr);
    
    axum::Server::bind(&addr)
        .serve(app.into_make_service())
        .await?;
    
    Ok(())
}
```

## セキュリティ対策

### 1. HTTPS の使用

```rust
// 本番環境では必ずHTTPS
let cors = CorsLayer::new()
    .allow_origin("https://yourdomain.com".parse::<HeaderValue>().unwrap());
```

### 2. レート制限

```toml
# Cargo.toml に追加
tower-governor = "0.0.4"
```

```rust
use tower_governor::{governor::GovernorLayer, key_extractor::SmartIpKeyExtractor};

// レート制限設定（1分間に100リクエスト）
let governor_conf = Arc::new(
    GovernorConfigBuilder::default()
        .per_second(100)
        .burst_size(10)
        .finish()
        .unwrap(),
);

let app = Router::new()
    .layer(GovernorLayer {
        config: Arc::clone(&governor_conf),
        key_extractor: SmartIpKeyExtractor,
    });
```

### 3. セキュリティヘッダー

```rust
use tower_http::set_header::SetResponseHeaderLayer;

let app = Router::new()
    .layer(SetResponseHeaderLayer::if_not_present(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    ))
    .layer(SetResponseHeaderLayer::if_not_present(
        header::X_FRAME_OPTIONS,
        HeaderValue::from_static("DENY"),
    ));
```

## API テストの実行

### Curlでのテスト例

```bash
# ユーザー登録
curl -X POST http://localhost:3000/api/auth/register \
  -H "Content-Type: application/json" \
  -d '{
    "username": "testuser",
    "email": "test@example.com", 
    "password": "password123"
  }'

# ログイン
curl -X POST http://localhost:3000/api/auth/login \
  -H "Content-Type: application/json" \
  -d '{
    "email": "test@example.com",
    "password": "password123"
  }'

# ブログ投稿作成（JWTトークンが必要）
curl -X POST http://localhost:3000/api/posts \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer <JWT_TOKEN>" \
  -d '{
    "title": "My First Post",
    "content": "This is the content of my first post."
  }'
```

## 次のステップ

バックエンドAPIが完成したら、[第4章: Svelteフロントエンド](04-svelte-frontend.md) に進みましょう。

## まとめ

この章では以下を学びました：

✅ Axumの基本概念とルーティング  
✅ RESTful API設計の実践  
✅ JWT認証システムの実装  
✅ カスタムエラーハンドリング  
✅ CORS対応とセキュリティ対策  
✅ Repository パターンでのデータアクセス  
✅ ミドルウェアを使った横断的関心事の処理