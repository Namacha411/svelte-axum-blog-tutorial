# 第6章: セキュリティ対策

## この章で学ぶこと

- OWASP Top 10 への対策
- 入力検証とサニタイゼーション
- HTTPS とセキュリティヘッダー
- データベースセキュリティ
- 監査ログとモニタリング
- セキュリティテスト

## OWASP Top 10 対策

### 1. インジェクション攻撃対策

#### SQLインジェクション

**❌ 危険な実装:**
```rust
// 絶対にしてはいけない
let query = format!("SELECT * FROM users WHERE id = {}", user_id);
sqlx::query(&query).execute(pool).await?;
```

**✅ 安全な実装:**
```rust
// パラメータ化クエリを使用
let user = sqlx::query_as!(
    User,
    "SELECT * FROM users WHERE id = ?",
    user_id
).fetch_one(pool).await?;

// またはquery!マクロでコンパイル時チェック
let user = sqlx::query!(
    "SELECT id, username, email FROM users WHERE id = ?",
    user_id
).fetch_one(pool).await?;
```

#### NoSQLインジェクション対策

```rust
use serde_json::Value;

fn sanitize_json_query(input: &Value) -> AppResult<Value> {
    match input {
        Value::Object(map) => {
            let mut clean_map = serde_json::Map::new();
            for (key, value) in map {
                // 危険なオペレータをチェック
                if key.starts_with('$') {
                    return Err(AppError::Validation(
                        "MongoDB operators not allowed".to_string()
                    ));
                }
                clean_map.insert(key.clone(), sanitize_json_query(value)?);
            }
            Ok(Value::Object(clean_map))
        }
        Value::Array(arr) => {
            let clean_arr: Result<Vec<Value>, AppError> = arr
                .iter()
                .map(sanitize_json_query)
                .collect();
            Ok(Value::Array(clean_arr?))
        }
        _ => Ok(input.clone()),
    }
}
```

### 2. 認証とセッション管理

#### セキュアなセッション設定

```rust
use axum_extra::extract::cookie::{Cookie, SameSite};
use tower_sessions::{MemoryStore, SessionManagerLayer};
use time::Duration;

// セッション設定
let session_store = MemoryStore::default();
let session_layer = SessionManagerLayer::new(session_store)
    .with_secure(true)      // HTTPS 必須
    .with_same_site(SameSite::Strict)
    .with_http_only(true)   // XSS 防御
    .with_expiry(Some(Duration::hours(24)));
```

#### セッションハイジャック対策

```rust
use axum::{extract::Request, http::HeaderMap};

pub fn validate_session_fingerprint(
    headers: &HeaderMap,
    stored_fingerprint: &str,
) -> AppResult<bool> {
    let user_agent = headers
        .get("user-agent")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    
    let accept_encoding = headers
        .get("accept-encoding")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    
    // フィンガープリント生成（簡略化）
    let current_fingerprint = format!("{}|{}", user_agent, accept_encoding);
    let hashed_fingerprint = sha256::digest(current_fingerprint);
    
    Ok(hashed_fingerprint == stored_fingerprint)
}
```

### 3. XSS (Cross-Site Scripting) 対策

#### 出力エスケープ

```rust
use html_escape::{encode_text, encode_attribute};

pub fn escape_html_content(content: &str) -> String {
    encode_text(content).to_string()
}

pub fn escape_html_attribute(attr: &str) -> String {
    encode_attribute(attr).to_string()
}

// テンプレートエンジンでの使用例（Tera）
pub fn setup_template_engine() -> tera::Tera {
    let mut tera = tera::Tera::new("templates/**/*").unwrap();
    
    // カスタムフィルター追加
    tera.register_filter("escape_html", |value: &Value, _: &HashMap<String, Value>| {
        match value.as_str() {
            Some(s) => Ok(Value::String(escape_html_content(s))),
            None => Ok(value.clone()),
        }
    });
    
    tera
}
```

#### Content Security Policy (CSP)

```rust
use axum::{
    http::{header, HeaderValue},
    response::Response,
    middleware::Next,
};

pub async fn csp_middleware(
    request: Request,
    next: Next,
) -> Result<Response, AppError> {
    let mut response = next.run(request).await;
    
    // Content Security Policy設定
    let csp_policy = "default-src 'self'; \
                     script-src 'self' 'unsafe-inline'; \
                     style-src 'self' 'unsafe-inline'; \
                     img-src 'self' data: https:; \
                     font-src 'self'; \
                     connect-src 'self'; \
                     frame-ancestors 'none'";
    
    response.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(csp_policy),
    );
    
    Ok(response)
}
```

### 4. XML外部実体参照（XXE）対策

```rust
use quick_xml::{Reader, events::Event};

pub fn parse_xml_safely(xml_data: &[u8]) -> AppResult<()> {
    let mut reader = Reader::from_reader(xml_data);
    
    // 外部実体参照を無効化
    reader.config_mut().enable_all_checks = false;
    reader.config_mut().check_end_names = true;
    
    let mut buf = Vec::new();
    
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                // 危険な要素をチェック
                let name = e.name();
                if name.as_ref() == b"!DOCTYPE" || name.as_ref() == b"!ENTITY" {
                    return Err(AppError::Validation(
                        "External entities not allowed".to_string()
                    ));
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(AppError::Internal(anyhow::anyhow!("XML parse error: {}", e))),
            _ => (),
        }
        buf.clear();
    }
    
    Ok(())
}
```

### 5. アクセス制御の不具合

#### Role-Based Access Control (RBAC)

```rust
#[derive(Debug, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "user_role", rename_all = "lowercase")]
pub enum UserRole {
    Admin,
    Editor,
    User,
}

#[derive(Debug, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "permission", rename_all = "snake_case")]
pub enum Permission {
    ReadPosts,
    WritePosts,
    EditPosts,
    DeletePosts,
    ManageUsers,
    SystemAdmin,
}

pub struct AccessControl;

impl AccessControl {
    pub fn can_user_perform_action(user_role: &UserRole, permission: &Permission) -> bool {
        match (user_role, permission) {
            (UserRole::Admin, _) => true,
            (UserRole::Editor, Permission::ReadPosts) => true,
            (UserRole::Editor, Permission::WritePosts) => true,
            (UserRole::Editor, Permission::EditPosts) => true,
            (UserRole::User, Permission::ReadPosts) => true,
            (UserRole::User, Permission::WritePosts) => true,
            _ => false,
        }
    }
}

// ミドルウェアでの使用
pub async fn authorize_middleware(
    auth_state: AuthState,
    required_permission: Permission,
    request: Request,
    next: Next,
) -> AppResult<Response> {
    if !AccessControl::can_user_perform_action(&auth_state.user.role, &required_permission) {
        return Err(AppError::Forbidden);
    }
    
    Ok(next.run(request).await)
}
```

#### リソースレベルアクセス制御

```rust
pub async fn check_post_ownership(
    post_repo: &PostRepository,
    post_id: i64,
    user_id: i64,
    required_permission: Permission,
) -> AppResult<bool> {
    let post = post_repo
        .get_post_by_id(post_id)
        .await?
        .ok_or(AppError::NotFound)?;
    
    match required_permission {
        Permission::ReadPosts => Ok(true), // 誰でも読める
        Permission::EditPosts | Permission::DeletePosts => {
            Ok(post.user_id == user_id) // 作者のみ
        }
        _ => Ok(false),
    }
}
```

### 6. セキュリティ設定ミス対策

#### セキュリティヘッダーの実装

```rust
use axum::{
    http::{header, HeaderValue},
    response::Response,
};

pub async fn security_headers_middleware(
    request: Request,
    next: Next,
) -> Result<Response, AppError> {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    
    // X-Frame-Options: クリックジャッキング対策
    headers.insert(
        header::X_FRAME_OPTIONS,
        HeaderValue::from_static("DENY"),
    );
    
    // X-Content-Type-Options: MIMEタイプスニッフィング防御
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    
    // X-XSS-Protection: XSS フィルター有効化
    headers.insert(
        HeaderValue::from_static("X-XSS-Protection"),
        HeaderValue::from_static("1; mode=block"),
    );
    
    // Strict-Transport-Security: HTTPS 強制
    headers.insert(
        header::STRICT_TRANSPORT_SECURITY,
        HeaderValue::from_static("max-age=31536000; includeSubDomains"),
    );
    
    // Referrer-Policy: リファラー情報制御
    headers.insert(
        HeaderValue::from_static("Referrer-Policy"),
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    
    // Permissions-Policy: 機能制限
    headers.insert(
        HeaderValue::from_static("Permissions-Policy"),
        HeaderValue::from_static("camera=(), microphone=(), geolocation=()"),
    );
    
    Ok(response)
}
```

### 7. 機密データ露出対策

#### 設定ファイルの暗号化

```rust
use aes_gcm::{Aes256Gcm, Key, Nonce, aead::{Aead, NewAead}};
use base64::{Engine as _, engine::general_purpose};

pub struct ConfigEncryption {
    cipher: Aes256Gcm,
}

impl ConfigEncryption {
    pub fn new(key: &[u8; 32]) -> Self {
        let key = Key::from_slice(key);
        let cipher = Aes256Gcm::new(key);
        Self { cipher }
    }
    
    pub fn encrypt(&self, plaintext: &str) -> AppResult<String> {
        let nonce = Nonce::from_slice(b"unique nonce"); // 実際は暗号学的乱数を使用
        
        let ciphertext = self.cipher
            .encrypt(nonce, plaintext.as_bytes())
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Encryption failed: {}", e)))?;
        
        Ok(general_purpose::STANDARD.encode(ciphertext))
    }
    
    pub fn decrypt(&self, encrypted_data: &str) -> AppResult<String> {
        let nonce = Nonce::from_slice(b"unique nonce");
        let ciphertext = general_purpose::STANDARD
            .decode(encrypted_data)
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Base64 decode failed: {}", e)))?;
        
        let plaintext = self.cipher
            .decrypt(nonce, ciphertext.as_ref())
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Decryption failed: {}", e)))?;
        
        String::from_utf8(plaintext)
            .map_err(|e| AppError::Internal(anyhow::anyhow!("UTF8 decode failed: {}", e)))
    }
}
```

#### データベース暗号化

```rust
// フィールドレベル暗号化
pub trait EncryptableField {
    fn encrypt(&self, key: &[u8]) -> AppResult<String>;
    fn decrypt(encrypted_data: &str, key: &[u8]) -> AppResult<String>;
}

impl EncryptableField for String {
    fn encrypt(&self, key: &[u8; 32]) -> AppResult<String> {
        let encryption = ConfigEncryption::new(key);
        encryption.encrypt(self)
    }
    
    fn decrypt(encrypted_data: &str, key: &[u8; 32]) -> AppResult<String> {
        let encryption = ConfigEncryption::new(key);
        encryption.decrypt(encrypted_data)
    }
}

// 機密データモデル
#[derive(Debug, Serialize, Deserialize)]
pub struct EncryptedUserData {
    pub id: i64,
    pub username: String,
    pub email_encrypted: String, // 暗号化済み
    pub phone_encrypted: Option<String>, // 暗号化済み
}

impl EncryptedUserData {
    pub fn decrypt_email(&self, key: &[u8; 32]) -> AppResult<String> {
        String::decrypt(&self.email_encrypted, key)
    }
    
    pub fn decrypt_phone(&self, key: &[u8; 32]) -> AppResult<Option<String>> {
        match &self.phone_encrypted {
            Some(encrypted) => Ok(Some(String::decrypt(encrypted, key)?)),
            None => Ok(None),
        }
    }
}
```

### 8. ログ・モニタリング不足対策

#### 包括的ログシステム

```rust
use tracing::{info, warn, error, Instrument};
use uuid::Uuid;

#[derive(Debug)]
pub struct RequestContext {
    pub request_id: String,
    pub user_id: Option<i64>,
    pub ip_address: String,
    pub user_agent: Option<String>,
}

// ログフォーマット構造体
#[derive(Serialize)]
pub struct SecurityLog {
    pub timestamp: DateTime<Utc>,
    pub request_id: String,
    pub event_type: String,
    pub user_id: Option<i64>,
    pub ip_address: String,
    pub user_agent: Option<String>,
    pub resource: String,
    pub action: String,
    pub result: String,
    pub details: serde_json::Value,
}

// ログミドルウェア
pub async fn logging_middleware(
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    request: Request,
    next: Next,
) -> Result<Response, AppError> {
    let request_id = Uuid::new_v4().to_string();
    let ip_address = addr.ip().to_string();
    let user_agent = headers
        .get("user-agent")
        .and_then(|h| h.to_str().ok())
        .map(|s| s.to_string());
    
    let method = request.method().clone();
    let uri = request.uri().clone();
    let start_time = Instant::now();
    
    // リクエスト開始ログ
    info!(
        request_id = %request_id,
        method = %method,
        uri = %uri,
        ip = %ip_address,
        "Request started"
    );
    
    let response = next.run(request).await;
    let duration = start_time.elapsed();
    let status = response.status();
    
    // リクエスト完了ログ
    if status.is_success() {
        info!(
            request_id = %request_id,
            status = %status,
            duration_ms = duration.as_millis(),
            "Request completed successfully"
        );
    } else if status.is_client_error() {
        warn!(
            request_id = %request_id,
            status = %status,
            duration_ms = duration.as_millis(),
            "Request failed with client error"
        );
    } else {
        error!(
            request_id = %request_id,
            status = %status,
            duration_ms = duration.as_millis(),
            "Request failed with server error"
        );
    }
    
    Ok(response)
}
```

#### 異常検知システム

```rust
pub struct AnomalyDetector {
    normal_patterns: HashMap<String, NormalBehavior>,
}

#[derive(Debug)]
pub struct NormalBehavior {
    pub avg_requests_per_minute: f64,
    pub common_endpoints: HashSet<String>,
    pub typical_user_agents: HashSet<String>,
}

impl AnomalyDetector {
    pub fn detect_anomalies(&self, event: &SecurityEvent) -> Vec<AnomalyAlert> {
        let mut alerts = Vec::new();
        
        // 異常なリクエスト頻度
        if self.is_request_rate_abnormal(&event.ip_address) {
            alerts.push(AnomalyAlert {
                severity: AlertSeverity::High,
                alert_type: AlertType::HighRequestRate,
                details: json!({
                    "ip": event.ip_address,
                    "rate": "Above normal threshold"
                }),
            });
        }
        
        // 異常なエンドポイントアクセス
        if self.is_endpoint_access_abnormal(&event.details) {
            alerts.push(AnomalyAlert {
                severity: AlertSeverity::Medium,
                alert_type: AlertType::UnusualEndpoint,
                details: event.details.clone(),
            });
        }
        
        alerts
    }
    
    fn is_request_rate_abnormal(&self, ip: &str) -> bool {
        // 実装: 過去のデータと比較してレート異常を検知
        false // プレースホルダー
    }
    
    fn is_endpoint_access_abnormal(&self, details: &serde_json::Value) -> bool {
        // 実装: 通常アクセスされないエンドポイントへのアクセス検知
        false // プレースホルダー
    }
}

#[derive(Debug, Serialize)]
pub enum AlertSeverity {
    Low,
    Medium,
    High,
    Critical,
}

#[derive(Debug, Serialize)]
pub enum AlertType {
    HighRequestRate,
    UnusualEndpoint,
    SuspiciousLogin,
    DataAccess,
}

#[derive(Debug, Serialize)]
pub struct AnomalyAlert {
    pub severity: AlertSeverity,
    pub alert_type: AlertType,
    pub details: serde_json::Value,
}
```

## 入力検証とサニタイゼーション

### 包括的入力検証

```rust
use validator::{Validate, ValidationError};
use regex::Regex;

#[derive(Debug, Deserialize, Validate)]
pub struct ValidatedUserInput {
    #[validate(length(min = 3, max = 50))]
    #[validate(regex = "USERNAME_REGEX")]
    pub username: String,
    
    #[validate(email)]
    pub email: String,
    
    #[validate(custom = "validate_password_strength")]
    pub password: String,
    
    #[validate(length(max = 500))]
    #[validate(custom = "validate_content")]
    pub bio: Option<String>,
}

lazy_static! {
    static ref USERNAME_REGEX: Regex = Regex::new(r"^[a-zA-Z0-9_-]+$").unwrap();
    static ref HTML_TAG_REGEX: Regex = Regex::new(r"<[^>]*>").unwrap();
    static ref SCRIPT_REGEX: Regex = Regex::new(r"(?i)<script[^>]*>.*?</script>").unwrap();
}

fn validate_password_strength(password: &str) -> Result<(), ValidationError> {
    let strength = crate::utils::password::check_password_strength(password);
    if strength.is_acceptable {
        Ok(())
    } else {
        Err(ValidationError::new("password_too_weak"))
    }
}

fn validate_content(content: &str) -> Result<(), ValidationError> {
    // HTMLタグの検出
    if HTML_TAG_REGEX.is_match(content) {
        return Err(ValidationError::new("html_not_allowed"));
    }
    
    // スクリプトタグの検出
    if SCRIPT_REGEX.is_match(content) {
        return Err(ValidationError::new("script_not_allowed"));
    }
    
    // 危険な文字列パターンの検出
    let dangerous_patterns = [
        "javascript:",
        "vbscript:",
        "onload=",
        "onerror=",
        "onclick=",
        "eval(",
        "document.cookie",
        "document.write",
    ];
    
    let content_lower = content.to_lowercase();
    for pattern in &dangerous_patterns {
        if content_lower.contains(pattern) {
            return Err(ValidationError::new("dangerous_content"));
        }
    }
    
    Ok(())
}
```

### サニタイゼーション実装

```rust
use ammonia::{Builder, UrlRelative};

pub struct ContentSanitizer {
    html_cleaner: Builder<'static>,
}

impl ContentSanitizer {
    pub fn new() -> Self {
        let html_cleaner = Builder::default()
            .tags(hashset![
                "p", "br", "strong", "em", "u", "h1", "h2", "h3", "h4", "h5", "h6",
                "ul", "ol", "li", "a", "blockquote", "code", "pre"
            ])
            .generic_attributes(hashset!["class", "id"])
            .tag_attributes(hashmap![
                "a" => hashset!["href", "title"],
                "blockquote" => hashset!["cite"],
            ])
            .url_relative(UrlRelative::Deny)
            .link_rel(Some("nofollow noopener noreferrer"));
            
        Self { html_cleaner }
    }
    
    pub fn sanitize_html(&self, input: &str) -> String {
        self.html_cleaner.clean(input).to_string()
    }
    
    pub fn sanitize_plain_text(&self, input: &str) -> String {
        // HTMLエンティティエスケープ
        html_escape::encode_text(input).to_string()
    }
    
    pub fn sanitize_for_search(&self, input: &str) -> AppResult<String> {
        let mut sanitized = input.to_string();
        
        // SQL特殊文字をエスケープ
        sanitized = sanitized.replace('\'', "''");
        sanitized = sanitized.replace('\\', "\\\\");
        sanitized = sanitized.replace('%', "\\%");
        sanitized = sanitized.replace('_', "\\_");
        
        // 制御文字を削除
        sanitized = sanitized.chars()
            .filter(|c| !c.is_control() || c.is_whitespace())
            .collect();
        
        // 長さ制限
        if sanitized.len() > 100 {
            sanitized.truncate(100);
        }
        
        Ok(sanitized)
    }
}
```

## HTTPS とネットワークセキュリティ

### TLS設定

```rust
// Cargo.toml
[dependencies]
axum-server = { version = "0.5", features = ["tls-rustls"] }
tower-http = { version = "0.4", features = ["fs", "cors", "compression", "trace"] }

use axum_server::tls_rustls::RustlsConfig;
use std::path::PathBuf;

pub async fn create_https_server(app: Router) -> AppResult<()> {
    // TLS設定を読み込み
    let cert_path = std::env::var("TLS_CERT_PATH")
        .unwrap_or_else(|_| "cert.pem".to_string());
    let key_path = std::env::var("TLS_KEY_PATH")
        .unwrap_or_else(|_| "key.pem".to_string());
    
    let config = RustlsConfig::from_pem_file(
        PathBuf::from(cert_path),
        PathBuf::from(key_path),
    ).await?;
    
    let addr = SocketAddr::from(([0, 0, 0, 0], 443));
    
    println!("🔒 HTTPS Server starting on https://{}", addr);
    
    axum_server::bind_rustls(addr, config)
        .serve(app.into_make_service())
        .await?;
    
    Ok(())
}

// HTTP to HTTPS リダイレクト
pub async fn redirect_http_to_https() {
    let app = Router::new()
        .fallback(|uri: Uri| async move {
            let https_uri = format!("https://yourdomain.com{}", uri.path_and_query()
                .map(|pq| pq.as_str())
                .unwrap_or("/"));
            Redirect::permanent(&https_uri)
        });
    
    let addr = SocketAddr::from(([0, 0, 0, 0], 80));
    axum::Server::bind(&addr)
        .serve(app.into_make_service())
        .await
        .unwrap();
}
```

## セキュリティテスト

### ユニットテストでのセキュリティチェック

```rust
#[cfg(test)]
mod security_tests {
    use super::*;
    
    #[tokio::test]
    async fn test_sql_injection_prevention() {
        let malicious_input = "'; DROP TABLE users; --";
        
        // データベース操作をテスト
        let result = user_repo.find_by_username(malicious_input).await;
        
        // テーブルが存在することを確認（削除されていない）
        assert!(result.is_ok());
        let users_count = sqlx::query_scalar!("SELECT COUNT(*) FROM users")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(users_count >= 0);
    }
    
    #[test]
    fn test_xss_sanitization() {
        let malicious_input = "<script>alert('xss')</script>";
        let sanitizer = ContentSanitizer::new();
        
        let sanitized = sanitizer.sanitize_html(malicious_input);
        assert!(!sanitized.contains("<script>"));
        assert!(!sanitized.contains("alert"));
    }
    
    #[test]
    fn test_password_strength_validation() {
        let weak_passwords = vec![
            "123456",
            "password",
            "qwerty",
            "abc",
        ];
        
        for password in weak_passwords {
            let strength = check_password_strength(password);
            assert!(!strength.is_acceptable);
        }
        
        let strong_password = "MyStr0ng!Pass_2024";
        let strength = check_password_strength(strong_password);
        assert!(strength.is_acceptable);
        assert!(strength.score >= 80);
    }
    
    #[tokio::test]
    async fn test_authorization_checks() {
        let user = User {
            id: 1,
            role: UserRole::User,
            // ...
        };
        
        // 管理者権限が必要な操作
        assert!(!AccessControl::can_user_perform_action(
            &user.role, 
            &Permission::ManageUsers
        ));
        
        // 一般ユーザーが可能な操作
        assert!(AccessControl::can_user_perform_action(
            &user.role, 
            &Permission::ReadPosts
        ));
    }
    
    #[test]
    fn test_jwt_token_validation() {
        let config = TokenConfig::default();
        let token_pair = create_token_pair(1, "testuser", &config).unwrap();
        
        // 有効なトークンの検証
        let claims = verify_token(&token_pair.access_token, "access").unwrap();
        assert_eq!(claims.sub, 1);
        assert_eq!(claims.username, "testuser");
        
        // 改ざんされたトークンの検証
        let tampered_token = token_pair.access_token.replace("a", "b");
        let result = verify_token(&tampered_token, "access");
        assert!(result.is_err());
    }
}
```

### 侵入テストの自動化

```rust
// セキュリティテストヘルパー
pub struct SecurityTestSuite {
    client: reqwest::Client,
    base_url: String,
}

impl SecurityTestSuite {
    pub fn new(base_url: String) -> Self {
        Self {
            client: reqwest::Client::new(),
            base_url,
        }
    }
    
    pub async fn test_sql_injection_endpoints(&self) -> Vec<SecurityTestResult> {
        let mut results = Vec::new();
        let sql_payloads = vec![
            "' OR '1'='1",
            "'; DROP TABLE users; --",
            "' UNION SELECT NULL--",
            "admin'--",
        ];
        
        for payload in sql_payloads {
            let result = self.test_login_endpoint(payload, "password").await;
            results.push(result);
        }
        
        results
    }
    
    pub async fn test_xss_endpoints(&self) -> Vec<SecurityTestResult> {
        let mut results = Vec::new();
        let xss_payloads = vec![
            "<script>alert('xss')</script>",
            "javascript:alert('xss')",
            "<img src=x onerror=alert('xss')>",
            "<svg onload=alert('xss')>",
        ];
        
        for payload in xss_payloads {
            let result = self.test_comment_endpoint(payload).await;
            results.push(result);
        }
        
        results
    }
    
    async fn test_login_endpoint(&self, username: &str, password: &str) -> SecurityTestResult {
        let response = self.client
            .post(&format!("{}/api/auth/login", self.base_url))
            .json(&json!({
                "email": username,
                "password": password
            }))
            .send()
            .await;
            
        match response {
            Ok(resp) => SecurityTestResult {
                test_name: format!("SQL Injection test with payload: {}", username),
                passed: resp.status() == 401, // 認証失敗であることを期待
                details: format!("Status: {}", resp.status()),
            },
            Err(e) => SecurityTestResult {
                test_name: "Login endpoint test".to_string(),
                passed: false,
                details: format!("Request failed: {}", e),
            },
        }
    }
}

#[derive(Debug)]
pub struct SecurityTestResult {
    pub test_name: String,
    pub passed: bool,
    pub details: String,
}
```

## 次のステップ

セキュリティ対策の実装が完了したら、[第7章: デプロイメント](07-deployment.md) に進んで、安全な本番環境での運用について学びましょう。

## まとめ

この章では以下を学びました：

✅ OWASP Top 10 への具体的対策  
✅ 包括的な入力検証とサニタイゼーション  
✅ セキュリティヘッダーとHTTPS設定  
✅ ログ・監視システムの実装  
✅ セキュリティテストの自動化  
✅ 暗号化による機密データ保護  
✅ アクセス制御とRBAC実装  
✅ 異常検知とインシデント対応