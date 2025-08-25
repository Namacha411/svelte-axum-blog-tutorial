# 第5章: 認証システムの詳細実装

## この章で学ぶこと

- JWT認証の詳細メカニズム
- セッション管理とセキュリティ
- パスワード管理のベストプラクティス
- リフレッシュトークンの実装
- 多要素認証の基礎

## JWT認証の深掘り

### JWTの構造理解

JWTは以下の3つの部分で構成されます：

```
Header.Payload.Signature
```

#### 1. Header
```json
{
  "alg": "HS256",  // 署名アルゴリズム
  "typ": "JWT"     // トークンタイプ
}
```

#### 2. Payload (Claims)
```json
{
  "sub": "1234567890",        // Subject (ユーザーID)
  "username": "john_doe",     // カスタムクレーム
  "exp": 1735689600,          // Expiration Time
  "iat": 1735603200,          // Issued At
  "iss": "blog-service",      // Issuer
  "aud": "blog-client"        // Audience
}
```

#### 3. Signature
```
HMACSHA256(
  base64UrlEncode(header) + "." + base64UrlEncode(payload),
  secret
)
```

### 拡張JWT実装

`backend/src/auth.rs` を拡張：

```rust
use serde::{Deserialize, Serialize};
use jsonwebtoken::{encode, decode, Header, Validation, EncodingKey, DecodingKey, Algorithm};
use chrono::{Utc, Duration};
use crate::errors::{AppError, AppResult};
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: i64,              // ユーザーID
    pub username: String,      // ユーザー名
    pub exp: usize,           // 有効期限
    pub iat: usize,           // 発行時刻
    pub iss: String,          // 発行者
    pub aud: String,          // 対象者
    pub jti: String,          // JWT ID (一意識別子)
    pub token_type: String,   // "access" or "refresh"
}

#[derive(Debug, Serialize)]
pub struct TokenPair {
    pub access_token: String,
    pub refresh_token: String,
    pub access_expires_in: i64,
    pub refresh_expires_in: i64,
    pub token_type: String,
}

pub struct TokenConfig {
    pub access_token_duration: Duration,
    pub refresh_token_duration: Duration,
    pub issuer: String,
    pub audience: String,
}

impl Default for TokenConfig {
    fn default() -> Self {
        Self {
            access_token_duration: Duration::hours(1),     // アクセストークン: 1時間
            refresh_token_duration: Duration::days(30),    // リフレッシュトークン: 30日
            issuer: "blog-service".to_string(),
            audience: "blog-client".to_string(),
        }
    }
}

pub fn create_token_pair(user_id: i64, username: &str, config: &TokenConfig) -> AppResult<TokenPair> {
    let jwt_secret = std::env::var("JWT_SECRET")
        .map_err(|_| AppError::Internal(anyhow::anyhow!("JWT_SECRET not found")))?;
    
    let now = Utc::now();
    
    // アクセストークン作成
    let access_exp = now + config.access_token_duration;
    let access_claims = Claims {
        sub: user_id,
        username: username.to_string(),
        exp: access_exp.timestamp() as usize,
        iat: now.timestamp() as usize,
        iss: config.issuer.clone(),
        aud: config.audience.clone(),
        jti: Uuid::new_v4().to_string(),
        token_type: "access".to_string(),
    };

    let access_token = encode(
        &Header::default(),
        &access_claims,
        &EncodingKey::from_secret(jwt_secret.as_ref()),
    )?;

    // リフレッシュトークン作成
    let refresh_exp = now + config.refresh_token_duration;
    let refresh_claims = Claims {
        sub: user_id,
        username: username.to_string(),
        exp: refresh_exp.timestamp() as usize,
        iat: now.timestamp() as usize,
        iss: config.issuer.clone(),
        aud: config.audience.clone(),
        jti: Uuid::new_v4().to_string(),
        token_type: "refresh".to_string(),
    };

    let refresh_token = encode(
        &Header::default(),
        &refresh_claims,
        &EncodingKey::from_secret(jwt_secret.as_ref()),
    )?;

    Ok(TokenPair {
        access_token,
        refresh_token,
        access_expires_in: config.access_token_duration.num_seconds(),
        refresh_expires_in: config.refresh_token_duration.num_seconds(),
        token_type: "Bearer".to_string(),
    })
}

pub fn verify_token(token: &str, expected_type: &str) -> AppResult<Claims> {
    let jwt_secret = std::env::var("JWT_SECRET")
        .map_err(|_| AppError::Internal(anyhow::anyhow!("JWT_SECRET not found")))?;

    let mut validation = Validation::new(Algorithm::HS256);
    validation.set_audience(&["blog-client"]);
    validation.set_issuer(&["blog-service"]);

    let token_data = decode::<Claims>(
        token,
        &DecodingKey::from_secret(jwt_secret.as_ref()),
        &validation,
    )?;

    // トークンタイプの検証
    if token_data.claims.token_type != expected_type {
        return Err(AppError::Unauthorized);
    }

    Ok(token_data.claims)
}

pub fn extract_token_from_header(auth_header: &str) -> AppResult<&str> {
    if !auth_header.starts_with("Bearer ") {
        return Err(AppError::Unauthorized);
    }
    Ok(auth_header.trim_start_matches("Bearer "))
}
```

## リフレッシュトークンの実装

### データベースでのトークン管理

`backend/src/models.rs` にテーブル追加：

```rust
#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct RefreshToken {
    pub id: i64,
    pub user_id: i64,
    pub token_id: String,     // JTI
    pub expires_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub is_revoked: bool,
}

#[derive(Debug, Deserialize)]
pub struct RefreshTokenRequest {
    pub refresh_token: String,
}
```

### データベースマイグレーション追加

`backend/src/database.rs` に追加：

```rust
// refresh_tokens テーブル作成
sqlx::query(
    r#"
    CREATE TABLE IF NOT EXISTS refresh_tokens (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        user_id INTEGER NOT NULL,
        token_id TEXT UNIQUE NOT NULL,
        expires_at DATETIME NOT NULL,
        created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
        is_revoked BOOLEAN DEFAULT FALSE,
        FOREIGN KEY (user_id) REFERENCES users (id) ON DELETE CASCADE
    )
    "#
).execute(pool).await?;

// インデックス作成
sqlx::query("CREATE INDEX IF NOT EXISTS idx_refresh_tokens_user_id ON refresh_tokens(user_id)")
    .execute(pool).await?;
sqlx::query("CREATE INDEX IF NOT EXISTS idx_refresh_tokens_token_id ON refresh_tokens(token_id)")
    .execute(pool).await?;
```

### リフレッシュトークンリポジトリ

`backend/src/repositories/tokens.rs` を作成：

```rust
use sqlx::SqlitePool;
use anyhow::Result;
use chrono::{DateTime, Utc};
use crate::models::RefreshToken;

pub struct TokenRepository {
    pool: SqlitePool,
}

impl TokenRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
    
    pub async fn save_refresh_token(
        &self, 
        user_id: i64, 
        token_id: &str, 
        expires_at: DateTime<Utc>
    ) -> Result<RefreshToken> {
        let token = sqlx::query_as!(
            RefreshToken,
            r#"
            INSERT INTO refresh_tokens (user_id, token_id, expires_at)
            VALUES (?, ?, ?)
            RETURNING id, user_id, token_id, expires_at,
                     created_at as "created_at: DateTime<Utc>",
                     is_revoked
            "#,
            user_id,
            token_id,
            expires_at
        ).fetch_one(&self.pool).await?;
        
        Ok(token)
    }
    
    pub async fn find_by_token_id(&self, token_id: &str) -> Result<Option<RefreshToken>> {
        let token = sqlx::query_as!(
            RefreshToken,
            r#"
            SELECT id, user_id, token_id, expires_at,
                   created_at as "created_at: DateTime<Utc>",
                   is_revoked
            FROM refresh_tokens 
            WHERE token_id = ? AND is_revoked = FALSE
            "#,
            token_id
        ).fetch_optional(&self.pool).await?;
        
        Ok(token)
    }
    
    pub async fn revoke_token(&self, token_id: &str) -> Result<bool> {
        let result = sqlx::query!(
            "UPDATE refresh_tokens SET is_revoked = TRUE WHERE token_id = ?",
            token_id
        ).execute(&self.pool).await?;
        
        Ok(result.rows_affected() > 0)
    }
    
    pub async fn revoke_all_user_tokens(&self, user_id: i64) -> Result<i64> {
        let result = sqlx::query!(
            "UPDATE refresh_tokens SET is_revoked = TRUE WHERE user_id = ?",
            user_id
        ).execute(&self.pool).await?;
        
        Ok(result.rows_affected() as i64)
    }
    
    pub async fn cleanup_expired_tokens(&self) -> Result<i64> {
        let result = sqlx::query!(
            "DELETE FROM refresh_tokens WHERE expires_at < CURRENT_TIMESTAMP"
        ).execute(&self.pool).await?;
        
        Ok(result.rows_affected() as i64)
    }
}
```

### 拡張認証ハンドラー

`backend/src/handlers/auth.rs` を拡張：

```rust
// トークンリフレッシュ
pub async fn refresh_token(
    State(user_repo): State<UserRepository>,
    State(token_repo): State<TokenRepository>,
    Json(request): Json<RefreshTokenRequest>,
) -> AppResult<Json<serde_json::Value>> {
    // リフレッシュトークンを検証
    let claims = auth::verify_token(&request.refresh_token, "refresh")?;
    
    // データベースでトークンの有効性を確認
    let stored_token = token_repo
        .find_by_token_id(&claims.jti)
        .await?
        .ok_or(AppError::Unauthorized)?;
    
    // トークンの有効期限チェック
    if stored_token.expires_at < Utc::now() {
        return Err(AppError::Unauthorized);
    }
    
    // ユーザー情報を取得
    let user = user_repo
        .find_by_id(claims.sub)
        .await?
        .ok_or(AppError::Unauthorized)?;
    
    // 新しいトークンペアを生成
    let config = auth::TokenConfig::default();
    let token_pair = auth::create_token_pair(user.id, &user.username, &config)?;
    
    // 古いリフレッシュトークンを無効化
    token_repo.revoke_token(&claims.jti).await?;
    
    // 新しいリフレッシュトークンを保存
    let refresh_claims = auth::verify_token(&token_pair.refresh_token, "refresh")?;
    token_repo.save_refresh_token(
        user.id,
        &refresh_claims.jti,
        DateTime::<Utc>::from_timestamp(refresh_claims.exp as i64, 0)
            .ok_or(AppError::Internal(anyhow::anyhow!("Invalid timestamp")))?
    ).await?;

    Ok(Json(json!({
        "success": true,
        "access_token": token_pair.access_token,
        "refresh_token": token_pair.refresh_token,
        "access_expires_in": token_pair.access_expires_in,
        "refresh_expires_in": token_pair.refresh_expires_in,
        "token_type": token_pair.token_type
    })))
}

// ログアウト（トークン無効化）
pub async fn logout(
    State(token_repo): State<TokenRepository>,
    auth_state: crate::middleware::auth::AuthState,
    Json(request): Json<RefreshTokenRequest>,
) -> AppResult<Json<serde_json::Value>> {
    // リフレッシュトークンを無効化
    let claims = auth::verify_token(&request.refresh_token, "refresh")?;
    token_repo.revoke_token(&claims.jti).await?;

    Ok(Json(json!({
        "success": true,
        "message": "Successfully logged out"
    })))
}

// 全デバイスからログアウト
pub async fn logout_all_devices(
    State(token_repo): State<TokenRepository>,
    auth_state: crate::middleware::auth::AuthState,
) -> AppResult<Json<serde_json::Value>> {
    let revoked_count = token_repo
        .revoke_all_user_tokens(auth_state.user.id)
        .await?;

    Ok(Json(json!({
        "success": true,
        "message": format!("Logged out from {} devices", revoked_count)
    })))
}
```

## パスワード管理のベストプラクティス

### パスワード強度チェック

`backend/src/utils/password.rs` を作成：

```rust
use regex::Regex;
use crate::errors::{AppError, AppResult};

pub struct PasswordStrength {
    pub score: u8,      // 0-100
    pub feedback: Vec<String>,
    pub is_acceptable: bool,
}

pub fn check_password_strength(password: &str) -> PasswordStrength {
    let mut score = 0u8;
    let mut feedback = Vec::new();
    
    // 長さチェック
    if password.len() < 8 {
        feedback.push("パスワードは8文字以上にしてください".to_string());
    } else if password.len() >= 8 {
        score += 20;
    }
    
    if password.len() >= 12 {
        score += 10;
    }
    
    // 文字種チェック
    if Regex::new(r"[a-z]").unwrap().is_match(password) {
        score += 10;
    } else {
        feedback.push("小文字を含めてください".to_string());
    }
    
    if Regex::new(r"[A-Z]").unwrap().is_match(password) {
        score += 10;
    } else {
        feedback.push("大文字を含めてください".to_string());
    }
    
    if Regex::new(r"\d").unwrap().is_match(password) {
        score += 10;
    } else {
        feedback.push("数字を含めてください".to_string());
    }
    
    if Regex::new(r"[!@#$%^&*()_+\-=\[\]{};':\"\\|,.<>\/?]").unwrap().is_match(password) {
        score += 15;
    } else {
        feedback.push("記号を含めることを推奨します".to_string());
    }
    
    // 共通パスワードチェック
    let common_passwords = vec![
        "password", "123456", "password123", "admin", "qwerty",
        "letmein", "welcome", "monkey", "1234567890"
    ];
    
    if common_passwords.contains(&password.to_lowercase().as_str()) {
        score = 0;
        feedback.push("よく使用されるパスワードは避けてください".to_string());
    }
    
    // 連続文字チェック
    if has_sequential_chars(password) {
        score = score.saturating_sub(20);
        feedback.push("連続した文字や数字の使用は避けてください".to_string());
    }
    
    // 繰り返し文字チェック
    if has_repeated_chars(password) {
        score = score.saturating_sub(15);
        feedback.push("同じ文字の繰り返しは避けてください".to_string());
    }
    
    // エントロピー計算
    let entropy_bonus = calculate_entropy_bonus(password);
    score = (score as f32 + entropy_bonus).min(100.0) as u8;
    
    PasswordStrength {
        score,
        is_acceptable: score >= 60 && feedback.is_empty(),
        feedback,
    }
}

fn has_sequential_chars(password: &str) -> bool {
    let chars: Vec<char> = password.chars().collect();
    for window in chars.windows(3) {
        if let [a, b, c] = window {
            let a_code = *a as u8;
            let b_code = *b as u8;
            let c_code = *c as u8;
            
            if (b_code == a_code + 1) && (c_code == b_code + 1) {
                return true;
            }
        }
    }
    false
}

fn has_repeated_chars(password: &str) -> bool {
    let chars: Vec<char> = password.chars().collect();
    for window in chars.windows(3) {
        if window[0] == window[1] && window[1] == window[2] {
            return true;
        }
    }
    false
}

fn calculate_entropy_bonus(password: &str) -> f32 {
    let mut charset_size = 0;
    
    if password.chars().any(|c| c.is_ascii_lowercase()) {
        charset_size += 26;
    }
    if password.chars().any(|c| c.is_ascii_uppercase()) {
        charset_size += 26;
    }
    if password.chars().any(|c| c.is_ascii_digit()) {
        charset_size += 10;
    }
    if password.chars().any(|c| !c.is_alphanumeric()) {
        charset_size += 33; // 特殊文字
    }
    
    if charset_size > 0 {
        let entropy = (password.len() as f32) * (charset_size as f32).log2();
        // エントロピーを0-25の範囲にスケール
        (entropy / 4.0).min(25.0)
    } else {
        0.0
    }
}

pub fn validate_password_requirements(password: &str) -> AppResult<()> {
    let strength = check_password_strength(password);
    
    if !strength.is_acceptable {
        let error_msg = if strength.feedback.is_empty() {
            "パスワードが弱すぎます".to_string()
        } else {
            strength.feedback.join(", ")
        };
        return Err(AppError::Validation(error_msg));
    }
    
    Ok(())
}
```

### セキュアなパスワードリセット

`backend/src/models.rs` に追加：

```rust
#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct PasswordResetToken {
    pub id: i64,
    pub user_id: i64,
    pub token: String,
    pub expires_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub used: bool,
}

#[derive(Debug, Deserialize)]
pub struct ForgotPasswordRequest {
    pub email: String,
}

#[derive(Debug, Deserialize)]
pub struct ResetPasswordRequest {
    pub token: String,
    pub new_password: String,
}
```

## レート制限の実装

### ログイン試行制限

`backend/src/middleware/rate_limit.rs` を作成：

```rust
use axum::{
    extract::{Request, ConnectInfo},
    http::StatusCode,
    middleware::Next,
    response::Response,
};
use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use crate::errors::AppError;

#[derive(Clone)]
pub struct RateLimiter {
    attempts: Arc<Mutex<HashMap<String, Vec<Instant>>>>,
    max_attempts: usize,
    window_duration: Duration,
    lockout_duration: Duration,
}

impl RateLimiter {
    pub fn new(max_attempts: usize, window_minutes: u64, lockout_minutes: u64) -> Self {
        Self {
            attempts: Arc::new(Mutex::new(HashMap::new())),
            max_attempts,
            window_duration: Duration::from_secs(window_minutes * 60),
            lockout_duration: Duration::from_secs(lockout_minutes * 60),
        }
    }
    
    pub fn check_rate_limit(&self, identifier: &str) -> Result<(), AppError> {
        let mut attempts = self.attempts.lock().unwrap();
        let now = Instant::now();
        
        // 古い試行記録を削除
        if let Some(user_attempts) = attempts.get_mut(identifier) {
            user_attempts.retain(|&attempt_time| {
                now.duration_since(attempt_time) < self.window_duration
            });
        }
        
        // 現在の試行回数をチェック
        let current_attempts = attempts
            .get(identifier)
            .map(|v| v.len())
            .unwrap_or(0);
        
        if current_attempts >= self.max_attempts {
            // 最後の試行から十分時間が経っているかチェック
            if let Some(user_attempts) = attempts.get(identifier) {
                if let Some(&last_attempt) = user_attempts.last() {
                    if now.duration_since(last_attempt) < self.lockout_duration {
                        return Err(AppError::BadRequest(
                            format!("Too many attempts. Try again in {} minutes", 
                                   self.lockout_duration.as_secs() / 60)
                        ));
                    }
                }
            }
        }
        
        Ok(())
    }
    
    pub fn record_attempt(&self, identifier: &str) {
        let mut attempts = self.attempts.lock().unwrap();
        attempts
            .entry(identifier.to_string())
            .or_insert_with(Vec::new)
            .push(Instant::now());
    }
    
    pub fn clear_attempts(&self, identifier: &str) {
        let mut attempts = self.attempts.lock().unwrap();
        attempts.remove(identifier);
    }
}

pub async fn login_rate_limit_middleware(
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    request: Request,
    next: Next,
) -> Result<Response, AppError> {
    let rate_limiter = RateLimiter::new(5, 15, 15); // 15分で5回まで、15分ロックアウト
    let client_ip = addr.ip().to_string();
    
    // POST /auth/login のみに適用
    if request.method() == "POST" && request.uri().path() == "/api/auth/login" {
        rate_limiter.check_rate_limit(&client_ip)?;
    }
    
    let response = next.run(request).await;
    
    // ログイン失敗時に試行を記録
    if response.status() == StatusCode::UNAUTHORIZED {
        rate_limiter.record_attempt(&client_ip);
    } else if response.status() == StatusCode::OK {
        rate_limiter.clear_attempts(&client_ip);
    }
    
    Ok(response)
}
```

## 多要素認証（MFA）の基礎

### TOTP（Time-based One-Time Password）の実装

`Cargo.toml` に追加：
```toml
totp-rs = "5.0"
qrcode = "0.14"
```

`backend/src/mfa.rs` を作成：

```rust
use totp_rs::{Algorithm, TOTP};
use qrcode::{QrCode, render::svg};
use crate::errors::{AppError, AppResult};

pub struct MfaConfig {
    pub issuer: String,
    pub algorithm: Algorithm,
    pub digits: usize,
    pub skew: u8,
    pub step: u64,
}

impl Default for MfaConfig {
    fn default() -> Self {
        Self {
            issuer: "Blog Service".to_string(),
            algorithm: Algorithm::SHA1,
            digits: 6,
            skew: 1,
            step: 30,
        }
    }
}

pub fn generate_totp_secret() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    let secret: Vec<u8> = (0..20).map(|_| rng.gen()).collect();
    base32::encode(base32::Alphabet::RFC4648 { padding: false }, &secret)
}

pub fn generate_qr_code(user_email: &str, secret: &str, config: &MfaConfig) -> AppResult<String> {
    let totp = TOTP::new(
        config.algorithm,
        config.digits,
        config.skew,
        config.step,
        secret.as_bytes(),
        Some(config.issuer.clone()),
        user_email.to_string(),
    ).map_err(|e| AppError::Internal(anyhow::anyhow!("TOTP creation failed: {}", e)))?;

    let url = totp.get_url();
    let qr = QrCode::new(&url)
        .map_err(|e| AppError::Internal(anyhow::anyhow!("QR code generation failed: {}", e)))?;
    
    let svg = qr.render::<svg::Color>()
        .min_dimensions(200, 200)
        .build();
    
    Ok(svg)
}

pub fn verify_totp_token(secret: &str, token: &str, config: &MfaConfig) -> AppResult<bool> {
    let totp = TOTP::new(
        config.algorithm,
        config.digits,
        config.skew,
        config.step,
        secret.as_bytes(),
        Some(config.issuer.clone()),
        "user".to_string(), // プレースホルダー
    ).map_err(|e| AppError::Internal(anyhow::anyhow!("TOTP creation failed: {}", e)))?;

    Ok(totp.check_current(token).unwrap_or(false))
}
```

## セキュリティ監視とログ

### セキュリティイベントのログ記録

`backend/src/security/logging.rs` を作成：

```rust
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tracing::{info, warn, error};

#[derive(Debug, Serialize, Deserialize)]
pub enum SecurityEventType {
    LoginSuccess,
    LoginFailure,
    LoginRateLimited,
    PasswordChanged,
    TokenRefreshed,
    UnauthorizedAccess,
    SuspiciousActivity,
    AccountLocked,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SecurityEvent {
    pub event_type: SecurityEventType,
    pub user_id: Option<i64>,
    pub ip_address: String,
    pub user_agent: Option<String>,
    pub timestamp: DateTime<Utc>,
    pub details: serde_json::Value,
}

pub struct SecurityLogger;

impl SecurityLogger {
    pub fn log_event(
        event_type: SecurityEventType,
        user_id: Option<i64>,
        ip_address: &str,
        user_agent: Option<&str>,
        details: serde_json::Value,
    ) {
        let event = SecurityEvent {
            event_type: event_type.clone(),
            user_id,
            ip_address: ip_address.to_string(),
            user_agent: user_agent.map(|s| s.to_string()),
            timestamp: Utc::now(),
            details,
        };

        match event_type {
            SecurityEventType::LoginSuccess => {
                info!(
                    user_id = user_id,
                    ip = ip_address,
                    "Successful login"
                );
            }
            SecurityEventType::LoginFailure => {
                warn!(
                    ip = ip_address,
                    "Failed login attempt"
                );
            }
            SecurityEventType::LoginRateLimited => {
                warn!(
                    ip = ip_address,
                    "Rate limited login attempt"
                );
            }
            SecurityEventType::UnauthorizedAccess => {
                error!(
                    ip = ip_address,
                    user_agent = user_agent,
                    "Unauthorized access attempt"
                );
            }
            SecurityEventType::SuspiciousActivity => {
                error!(
                    user_id = user_id,
                    ip = ip_address,
                    "Suspicious activity detected"
                );
            }
            _ => {
                info!(
                    event_type = ?event_type,
                    user_id = user_id,
                    ip = ip_address,
                    "Security event"
                );
            }
        }

        // 必要に応じてデータベースにも保存
        // self.save_to_database(event).await;
    }
}
```

## セキュリティ設定の環境変数

### 設定ファイルの拡張

`.env` ファイルに追加：

```env
# JWT設定
JWT_SECRET=your-super-secret-jwt-key-at-least-32-characters-long
JWT_ACCESS_EXPIRY_HOURS=1
JWT_REFRESH_EXPIRY_DAYS=30

# パスワード設定
BCRYPT_COST=12
MIN_PASSWORD_STRENGTH=60

# レート制限設定
LOGIN_RATE_LIMIT_ATTEMPTS=5
LOGIN_RATE_LIMIT_WINDOW_MINUTES=15
LOGIN_RATE_LIMIT_LOCKOUT_MINUTES=15

# MFA設定
MFA_ISSUER=Blog Service
TOTP_ALGORITHM=SHA1
TOTP_DIGITS=6
TOTP_STEP_SECONDS=30

# セキュリティ
REQUIRE_HTTPS=true
SECURE_COOKIES=true
CORS_ALLOWED_ORIGINS=https://yourdomain.com
```

## 次のステップ

認証システムの詳細実装が完了したら、[第6章: セキュリティ対策](06-security-practices.md) に進んで、さらなるセキュリティ強化策を学びましょう。

## まとめ

この章では以下を学びました：

✅ JWTの詳細構造と実装  
✅ リフレッシュトークンによる安全なトークン管理  
✅ パスワード強度チェックとベストプラクティス  
✅ レート制限による攻撃対策  
✅ TOTP による多要素認証の基礎  
✅ セキュリティイベントの監視とログ記録  
✅ セキュリティ設定の適切な管理