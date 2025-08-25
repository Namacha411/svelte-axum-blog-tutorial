# 第7章: デプロイメント

## この章で学ぶこと

- 本番環境の構築と設定
- Docker化とコンテナデプロイ
- CI/CDパイプライン構築
- 監視・ログ管理
- パフォーマンス最適化
- 障害対応とバックアップ戦略

## 本番環境の準備

### 環境変数の管理

#### 本番用環境変数

```bash
# 本番用 .env ファイル
NODE_ENV=production
DATABASE_URL=postgresql://user:password@localhost/blog_prod
REDIS_URL=redis://localhost:6379

# セキュリティ
JWT_SECRET=super-secure-jwt-secret-at-least-32-characters-production
BCRYPT_COST=12

# HTTPS/TLS
TLS_CERT_PATH=/etc/ssl/certs/blog-service.crt
TLS_KEY_PATH=/etc/ssl/private/blog-service.key
HTTPS_ONLY=true

# 外部サービス
SMTP_HOST=smtp.gmail.com
SMTP_PORT=587
SMTP_USER=your-app@gmail.com
SMTP_PASS=app-specific-password

# 監視
SENTRY_DSN=https://your-sentry-dsn
LOG_LEVEL=info
```

#### 環境変数検証

`backend/src/config.rs` を作成：

```rust
use anyhow::Result;
use serde::Deserialize;

#[derive(Debug, Deserialize, Clone)]
pub struct AppConfig {
    pub database_url: String,
    pub jwt_secret: String,
    pub port: u16,
    pub environment: Environment,
    pub cors_origin: String,
    pub tls: Option<TlsConfig>,
    pub smtp: SmtpConfig,
    pub monitoring: MonitoringConfig,
}

#[derive(Debug, Deserialize, Clone)]
pub enum Environment {
    Development,
    Production,
    Test,
}

#[derive(Debug, Deserialize, Clone)]
pub struct TlsConfig {
    pub cert_path: String,
    pub key_path: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct MonitoringConfig {
    pub sentry_dsn: Option<String>,
    pub log_level: String,
}

impl AppConfig {
    pub fn from_env() -> Result<Self> {
        dotenv::dotenv().ok();
        
        let config = AppConfig {
            database_url: std::env::var("DATABASE_URL")
                .map_err(|_| anyhow::anyhow!("DATABASE_URL is required"))?,
            jwt_secret: std::env::var("JWT_SECRET")
                .map_err(|_| anyhow::anyhow!("JWT_SECRET is required"))?,
            port: std::env::var("PORT")
                .unwrap_or_else(|_| "3000".to_string())
                .parse()
                .unwrap_or(3000),
            environment: std::env::var("NODE_ENV")
                .unwrap_or_else(|_| "development".to_string())
                .parse()
                .unwrap_or(Environment::Development),
            cors_origin: std::env::var("CORS_ORIGIN")
                .unwrap_or_else(|_| "http://localhost:5173".to_string()),
            tls: if std::env::var("TLS_CERT_PATH").is_ok() {
                Some(TlsConfig {
                    cert_path: std::env::var("TLS_CERT_PATH")?,
                    key_path: std::env::var("TLS_KEY_PATH")?,
                })
            } else {
                None
            },
            smtp: SmtpConfig {
                host: std::env::var("SMTP_HOST")
                    .unwrap_or_else(|_| "localhost".to_string()),
                port: std::env::var("SMTP_PORT")
                    .unwrap_or_else(|_| "587".to_string())
                    .parse()
                    .unwrap_or(587),
                username: std::env::var("SMTP_USER")
                    .unwrap_or_default(),
                password: std::env::var("SMTP_PASS")
                    .unwrap_or_default(),
            },
            monitoring: MonitoringConfig {
                sentry_dsn: std::env::var("SENTRY_DSN").ok(),
                log_level: std::env::var("LOG_LEVEL")
                    .unwrap_or_else(|_| "info".to_string()),
            },
        };
        
        config.validate()?;
        Ok(config)
    }
    
    fn validate(&self) -> Result<()> {
        if self.jwt_secret.len() < 32 {
            return Err(anyhow::anyhow!("JWT_SECRET must be at least 32 characters"));
        }
        
        if matches!(self.environment, Environment::Production) {
            if self.tls.is_none() {
                return Err(anyhow::anyhow!("TLS configuration is required in production"));
            }
            
            if self.cors_origin.contains("localhost") {
                return Err(anyhow::anyhow!("Production CORS_ORIGIN should not be localhost"));
            }
        }
        
        Ok(())
    }
}
```

## Docker化

### Dockerfileの作成

#### バックエンド用Dockerfile

`backend/Dockerfile` を作成：

```dockerfile
# マルチステージビルド
FROM rust:1.70-alpine AS builder

# 必要なパッケージをインストール
RUN apk add --no-cache musl-dev sqlite-dev

# 作業ディレクトリ設定
WORKDIR /app

# Cargo.toml と Cargo.lock をコピー
COPY Cargo.toml Cargo.lock ./

# ダミーのsrcディレクトリを作成して依存関係をキャッシュ
RUN mkdir src && echo "fn main() {}" > src/main.rs
RUN cargo build --release
RUN rm -rf src

# 実際のソースコードをコピー
COPY src ./src

# アプリケーションをビルド
RUN touch src/main.rs
RUN cargo build --release

# 本番用イメージ
FROM alpine:3.18

# 必要なランタイムパッケージをインストール
RUN apk add --no-cache ca-certificates sqlite

# 非rootユーザーを作成
RUN adduser -D -s /bin/sh appuser

# 作業ディレクトリ設定
WORKDIR /app

# ビルドしたバイナリをコピー
COPY --from=builder /app/target/release/blog-backend ./

# データベースディレクトリを作成
RUN mkdir -p /app/database && chown -R appuser:appuser /app

# 非rootユーザーに切り替え
USER appuser

# ポートを公開
EXPOSE 3000

# ヘルスチェック
HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
    CMD wget --no-verbose --tries=1 --spider http://localhost:3000/health || exit 1

# アプリケーション実行
CMD ["./blog-backend"]
```

#### フロントエンド用Dockerfile

`frontend/Dockerfile` を作成：

```dockerfile
# ビルドステージ
FROM node:18-alpine AS builder

WORKDIR /app

# package.json と package-lock.json をコピー
COPY package*.json ./

# 依存関係をインストール
RUN npm ci --only=production

# ソースコードをコピー
COPY . .

# アプリケーションをビルド
RUN npm run build

# 本番用ステージ
FROM nginx:1.21-alpine

# Nginxの設定をコピー
COPY nginx.conf /etc/nginx/nginx.conf

# ビルドしたアプリケーションをコピー
COPY --from=builder /app/build /usr/share/nginx/html

# 非rootユーザーで実行
RUN chown -R nginx:nginx /usr/share/nginx/html
USER nginx

# ポートを公開
EXPOSE 80

# ヘルスチェック
HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
    CMD curl -f http://localhost/health || exit 1

CMD ["nginx", "-g", "daemon off;"]
```

### Docker Compose設定

`docker-compose.yml` を作成：

```yaml
version: '3.8'

services:
  backend:
    build: ./backend
    container_name: blog-backend
    restart: unless-stopped
    environment:
      - DATABASE_URL=sqlite:///app/database/blog.db
      - JWT_SECRET=${JWT_SECRET}
      - CORS_ORIGIN=http://localhost:80
    volumes:
      - blog_data:/app/database
    networks:
      - blog_network
    depends_on:
      - redis
    healthcheck:
      test: ["CMD", "wget", "--quiet", "--tries=1", "--spider", "http://localhost:3000/health"]
      interval: 30s
      timeout: 10s
      retries: 3

  frontend:
    build: ./frontend
    container_name: blog-frontend
    restart: unless-stopped
    ports:
      - "80:80"
      - "443:443"
    volumes:
      - ./ssl:/etc/nginx/ssl:ro
    networks:
      - blog_network
    depends_on:
      - backend
    healthcheck:
      test: ["CMD", "curl", "-f", "http://localhost/health"]
      interval: 30s
      timeout: 10s
      retries: 3

  redis:
    image: redis:7-alpine
    container_name: blog-redis
    restart: unless-stopped
    command: redis-server --appendonly yes
    volumes:
      - redis_data:/data
    networks:
      - blog_network
    healthcheck:
      test: ["CMD", "redis-cli", "ping"]
      interval: 30s
      timeout: 10s
      retries: 3

  nginx:
    image: nginx:1.21-alpine
    container_name: blog-nginx
    restart: unless-stopped
    ports:
      - "80:80"
      - "443:443"
    volumes:
      - ./nginx.conf:/etc/nginx/nginx.conf:ro
      - ./ssl:/etc/nginx/ssl:ro
    networks:
      - blog_network
    depends_on:
      - backend
      - frontend

volumes:
  blog_data:
    driver: local
  redis_data:
    driver: local

networks:
  blog_network:
    driver: bridge
```

### 本番用Docker Compose

`docker-compose.prod.yml` を作成：

```yaml
version: '3.8'

services:
  backend:
    build: 
      context: ./backend
      dockerfile: Dockerfile.prod
    restart: always
    environment:
      - NODE_ENV=production
      - DATABASE_URL=${DATABASE_URL}
      - JWT_SECRET=${JWT_SECRET}
      - REDIS_URL=redis://redis:6379
    volumes:
      - blog_data:/app/database
      - ./logs:/app/logs
    networks:
      - blog_network
    logging:
      driver: "json-file"
      options:
        max-size: "10m"
        max-file: "3"

  frontend:
    build:
      context: ./frontend
      dockerfile: Dockerfile.prod
    restart: always
    volumes:
      - ./ssl:/etc/nginx/ssl:ro
    networks:
      - blog_network
    logging:
      driver: "json-file"
      options:
        max-size: "10m"
        max-file: "3"

  redis:
    image: redis:7-alpine
    restart: always
    command: redis-server --appendonly yes --requirepass ${REDIS_PASSWORD}
    volumes:
      - redis_data:/data
    networks:
      - blog_network
    logging:
      driver: "json-file"
      options:
        max-size: "10m"
        max-file: "3"

  prometheus:
    image: prom/prometheus:latest
    restart: always
    ports:
      - "9090:9090"
    volumes:
      - ./monitoring/prometheus.yml:/etc/prometheus/prometheus.yml
      - prometheus_data:/prometheus
    networks:
      - blog_network

  grafana:
    image: grafana/grafana:latest
    restart: always
    ports:
      - "3001:3000"
    environment:
      - GF_SECURITY_ADMIN_PASSWORD=${GRAFANA_PASSWORD}
    volumes:
      - grafana_data:/var/lib/grafana
      - ./monitoring/grafana:/etc/grafana/provisioning
    networks:
      - blog_network

volumes:
  blog_data:
  redis_data:
  prometheus_data:
  grafana_data:

networks:
  blog_network:
    driver: bridge
```

## CI/CDパイプライン

### GitHub Actions設定

`.github/workflows/ci-cd.yml` を作成：

```yaml
name: CI/CD Pipeline

on:
  push:
    branches: [ main, develop ]
  pull_request:
    branches: [ main ]

env:
  CARGO_TERM_COLOR: always
  NODE_VERSION: 18

jobs:
  test:
    runs-on: ubuntu-latest
    
    steps:
    - name: Checkout code
      uses: actions/checkout@v3
      
    - name: Set up Rust
      uses: actions-rs/toolchain@v1
      with:
        toolchain: stable
        components: rustfmt, clippy
        
    - name: Set up Node.js
      uses: actions/setup-node@v3
      with:
        node-version: ${{ env.NODE_VERSION }}
        cache: 'npm'
        cache-dependency-path: frontend/package-lock.json
        
    - name: Cache Cargo dependencies
      uses: actions/cache@v3
      with:
        path: |
          ~/.cargo/registry
          ~/.cargo/git
          backend/target
        key: ${{ runner.os }}-cargo-${{ hashFiles('backend/Cargo.lock') }}
        
    # Rust tests
    - name: Run Rust fmt check
      run: cd backend && cargo fmt --all -- --check
      
    - name: Run Rust clippy
      run: cd backend && cargo clippy -- -D warnings
      
    - name: Run Rust tests
      run: cd backend && cargo test --verbose
      
    # Frontend tests  
    - name: Install frontend dependencies
      run: cd frontend && npm ci
      
    - name: Run frontend lint
      run: cd frontend && npm run lint
      
    - name: Run frontend tests
      run: cd frontend && npm run test
      
    - name: Build frontend
      run: cd frontend && npm run build

  security-scan:
    runs-on: ubuntu-latest
    needs: test
    
    steps:
    - name: Checkout code
      uses: actions/checkout@v3
      
    - name: Run Rust security audit
      uses: actions-rs/audit-check@v1
      with:
        token: ${{ secrets.GITHUB_TOKEN }}
        
    - name: Run frontend security audit
      run: cd frontend && npm audit --audit-level high
      
    - name: Run Trivy vulnerability scanner
      uses: aquasecurity/trivy-action@master
      with:
        scan-type: 'fs'
        scan-ref: '.'
        format: 'sarif'
        output: 'trivy-results.sarif'
        
    - name: Upload Trivy scan results
      uses: github/codeql-action/upload-sarif@v2
      if: always()
      with:
        sarif_file: 'trivy-results.sarif'

  build-and-push:
    runs-on: ubuntu-latest
    needs: [test, security-scan]
    if: github.ref == 'refs/heads/main'
    
    steps:
    - name: Checkout code
      uses: actions/checkout@v3
      
    - name: Set up Docker Buildx
      uses: docker/setup-buildx-action@v2
      
    - name: Log in to Docker Hub
      uses: docker/login-action@v2
      with:
        username: ${{ secrets.DOCKER_USERNAME }}
        password: ${{ secrets.DOCKER_PASSWORD }}
        
    - name: Build and push backend image
      uses: docker/build-push-action@v3
      with:
        context: ./backend
        push: true
        tags: |
          ${{ secrets.DOCKER_USERNAME }}/blog-backend:latest
          ${{ secrets.DOCKER_USERNAME }}/blog-backend:${{ github.sha }}
        cache-from: type=gha
        cache-to: type=gha,mode=max
        
    - name: Build and push frontend image
      uses: docker/build-push-action@v3
      with:
        context: ./frontend
        push: true
        tags: |
          ${{ secrets.DOCKER_USERNAME }}/blog-frontend:latest
          ${{ secrets.DOCKER_USERNAME }}/blog-frontend:${{ github.sha }}
        cache-from: type=gha
        cache-to: type=gha,mode=max

  deploy:
    runs-on: ubuntu-latest
    needs: build-and-push
    if: github.ref == 'refs/heads/main'
    
    steps:
    - name: Deploy to production
      uses: appleboy/ssh-action@v0.1.5
      with:
        host: ${{ secrets.PROD_HOST }}
        username: ${{ secrets.PROD_USERNAME }}
        key: ${{ secrets.PROD_SSH_KEY }}
        script: |
          cd /opt/blog-service
          docker-compose -f docker-compose.prod.yml pull
          docker-compose -f docker-compose.prod.yml up -d
          docker system prune -f
          
    - name: Health check
      run: |
        sleep 30
        curl -f https://yourdomain.com/health || exit 1
        
    - name: Notify deployment
      uses: 8398a7/action-slack@v3
      if: always()
      with:
        status: ${{ job.status }}
        text: "Deployment ${{ job.status }}: ${{ github.sha }}"
      env:
        SLACK_WEBHOOK_URL: ${{ secrets.SLACK_WEBHOOK_URL }}
```

### デプロイスクリプト

`scripts/deploy.sh` を作成：

```bash
#!/bin/bash

set -e

# 色付きログ関数
log_info() {
    echo -e "\033[0;32m[INFO]\033[0m $1"
}

log_warn() {
    echo -e "\033[0;33m[WARN]\033[0m $1"
}

log_error() {
    echo -e "\033[0;31m[ERROR]\033[0m $1"
}

# 環境チェック
check_environment() {
    log_info "Checking environment..."
    
    if [ ! -f ".env.prod" ]; then
        log_error "Production environment file (.env.prod) not found!"
        exit 1
    fi
    
    if ! command -v docker &> /dev/null; then
        log_error "Docker is not installed!"
        exit 1
    fi
    
    if ! command -v docker-compose &> /dev/null; then
        log_error "Docker Compose is not installed!"
        exit 1
    fi
    
    log_info "Environment check passed!"
}

# バックアップ作成
create_backup() {
    log_info "Creating backup..."
    
    BACKUP_DIR="/opt/backups/blog-service"
    TIMESTAMP=$(date +"%Y%m%d_%H%M%S")
    BACKUP_FILE="$BACKUP_DIR/backup_$TIMESTAMP.tar.gz"
    
    mkdir -p "$BACKUP_DIR"
    
    # データベースバックアップ
    docker-compose exec -T backend ./backup-db.sh > "$BACKUP_DIR/db_backup_$TIMESTAMP.sql"
    
    # アプリケーション設定バックアップ
    tar -czf "$BACKUP_FILE" \
        docker-compose.prod.yml \
        .env.prod \
        nginx.conf \
        ssl/ \
        || true
    
    log_info "Backup created: $BACKUP_FILE"
}

# ヘルスチェック
health_check() {
    log_info "Performing health check..."
    
    local max_attempts=10
    local attempt=1
    
    while [ $attempt -le $max_attempts ]; do
        if curl -f -s "http://localhost/health" > /dev/null; then
            log_info "Health check passed!"
            return 0
        fi
        
        log_warn "Health check failed (attempt $attempt/$max_attempts), retrying in 10s..."
        sleep 10
        ((attempt++))
    done
    
    log_error "Health check failed after $max_attempts attempts!"
    return 1
}

# メイン関数
main() {
    log_info "Starting deployment..."
    
    # 環境チェック
    check_environment
    
    # バックアップ作成
    create_backup
    
    # 最新イメージを取得
    log_info "Pulling latest images..."
    docker-compose -f docker-compose.prod.yml pull
    
    # サービス停止
    log_info "Stopping services..."
    docker-compose -f docker-compose.prod.yml down
    
    # サービス開始
    log_info "Starting services..."
    docker-compose -f docker-compose.prod.yml up -d
    
    # ヘルスチェック
    if health_check; then
        log_info "Deployment successful!"
        
        # 不要なイメージを削除
        docker system prune -f
        
        # Slack通知（オプション）
        if [ -n "$SLACK_WEBHOOK_URL" ]; then
            curl -X POST -H 'Content-type: application/json' \
                --data "{\"text\":\"✅ Blog service deployment successful!\"}" \
                "$SLACK_WEBHOOK_URL"
        fi
    else
        log_error "Deployment failed! Rolling back..."
        
        # ロールバック処理
        docker-compose -f docker-compose.prod.yml down
        # 必要に応じて前のバージョンを復元
        
        exit 1
    fi
}

# スクリプト実行
main "$@"
```

## 監視とログ管理

### Prometheus設定

`monitoring/prometheus.yml` を作成：

```yaml
global:
  scrape_interval: 15s
  evaluation_interval: 15s

rule_files:
  - "alert_rules.yml"

scrape_configs:
  - job_name: 'blog-backend'
    static_configs:
      - targets: ['backend:3000']
    metrics_path: /metrics
    scrape_interval: 30s
    
  - job_name: 'blog-frontend'
    static_configs:
      - targets: ['frontend:80']
    metrics_path: /metrics
    scrape_interval: 30s
    
  - job_name: 'redis'
    static_configs:
      - targets: ['redis:6379']

alerting:
  alertmanagers:
    - static_configs:
        - targets:
          - alertmanager:9093
```

### アプリケーションメトリクス

`backend/src/metrics.rs` を作成：

```rust
use prometheus::{
    Counter, Gauge, Histogram, IntCounter, IntGauge,
    register_counter, register_gauge, register_histogram,
    register_int_counter, register_int_gauge, Opts,
};
use lazy_static::lazy_static;

lazy_static! {
    // HTTPリクエスト関連
    pub static ref HTTP_REQUESTS_TOTAL: Counter = register_counter!(
        Opts::new("http_requests_total", "Total number of HTTP requests")
    ).unwrap();
    
    pub static ref HTTP_REQUEST_DURATION: Histogram = register_histogram!(
        Opts::new("http_request_duration_seconds", "HTTP request duration in seconds")
    ).unwrap();
    
    // データベース関連
    pub static ref DB_CONNECTIONS_ACTIVE: IntGauge = register_int_gauge!(
        Opts::new("db_connections_active", "Number of active database connections")
    ).unwrap();
    
    pub static ref DB_QUERIES_TOTAL: IntCounter = register_int_counter!(
        Opts::new("db_queries_total", "Total number of database queries")
    ).unwrap();
    
    pub static ref DB_QUERY_DURATION: Histogram = register_histogram!(
        Opts::new("db_query_duration_seconds", "Database query duration in seconds")
    ).unwrap();
    
    // 認証関連
    pub static ref AUTH_ATTEMPTS_TOTAL: Counter = register_counter!(
        Opts::new("auth_attempts_total", "Total number of authentication attempts")
    ).unwrap();
    
    pub static ref AUTH_FAILURES_TOTAL: Counter = register_counter!(
        Opts::new("auth_failures_total", "Total number of authentication failures")
    ).unwrap();
    
    // アプリケーション固有
    pub static ref POSTS_CREATED_TOTAL: IntCounter = register_int_counter!(
        Opts::new("posts_created_total", "Total number of posts created")
    ).unwrap();
    
    pub static ref ACTIVE_USERS: IntGauge = register_int_gauge!(
        Opts::new("active_users", "Number of currently active users")
    ).unwrap();
}

// メトリクス収集ミドルウェア
use axum::{extract::Request, response::Response, middleware::Next};
use std::time::Instant;

pub async fn metrics_middleware(
    request: Request,
    next: Next,
) -> Result<Response, crate::errors::AppError> {
    let start_time = Instant::now();
    let path = request.uri().path().to_string();
    let method = request.method().to_string();
    
    HTTP_REQUESTS_TOTAL.inc();
    
    let response = next.run(request).await;
    let duration = start_time.elapsed().as_secs_f64();
    
    HTTP_REQUEST_DURATION.observe(duration);
    
    // ステータスコード別カウント
    match response.status().as_u16() {
        200..=299 => { /* success */ }
        400..=499 => { /* client error */ }
        500..=599 => { /* server error */ }
        _ => {}
    }
    
    Ok(response)
}

// メトリクスエンドポイント
pub async fn metrics_handler() -> Result<String, crate::errors::AppError> {
    use prometheus::{Encoder, TextEncoder};
    
    let encoder = TextEncoder::new();
    let metric_families = prometheus::gather();
    let mut buffer = Vec::new();
    
    encoder.encode(&metric_families, &mut buffer)
        .map_err(|e| crate::errors::AppError::Internal(anyhow::anyhow!("Metrics encoding failed: {}", e)))?;
    
    String::from_utf8(buffer)
        .map_err(|e| crate::errors::AppError::Internal(anyhow::anyhow!("UTF8 conversion failed: {}", e)))
}
```

### ログ管理システム

`backend/src/logging.rs` を作成：

```rust
use tracing::{Level, Subscriber};
use tracing_subscriber::{
    fmt::{self, format::FmtSpan},
    layer::SubscriberExt,
    util::SubscriberInitExt,
    EnvFilter, Registry,
};
use serde_json::json;

pub fn init_logging() -> Result<(), anyhow::Error> {
    let env_filter = EnvFilter::try_from_default_env()
        .or_else(|_| EnvFilter::try_new("info"))?;
    
    // JSON形式のログ出力設定
    let formatting_layer = fmt::layer()
        .json()
        .with_current_span(false)
        .with_span_list(true)
        .with_target(true)
        .with_thread_ids(true)
        .with_thread_names(true);
    
    // Sentry連携（本番環境のみ）
    #[cfg(feature = "sentry")]
    let sentry_layer = sentry_tracing::layer();
    
    Registry::default()
        .with(env_filter)
        .with(formatting_layer)
        #[cfg(feature = "sentry")]
        .with(sentry_layer)
        .init();
    
    Ok(())
}

// 構造化ログマクロ
#[macro_export]
macro_rules! log_event {
    ($level:expr, $event_type:expr, $($key:expr => $value:expr),*) => {
        match $level {
            tracing::Level::ERROR => tracing::error!(
                event_type = $event_type,
                timestamp = %chrono::Utc::now().to_rfc3339(),
                $($key = $value),*
            ),
            tracing::Level::WARN => tracing::warn!(
                event_type = $event_type,
                timestamp = %chrono::Utc::now().to_rfc3339(),
                $($key = $value),*
            ),
            tracing::Level::INFO => tracing::info!(
                event_type = $event_type,
                timestamp = %chrono::Utc::now().to_rfc3339(),
                $($key = $value),*
            ),
            _ => tracing::debug!(
                event_type = $event_type,
                timestamp = %chrono::Utc::now().to_rfc3339(),
                $($key = $value),*
            ),
        }
    };
}

// ログ集約とアラート
pub struct LogAggregator {
    error_count: std::sync::atomic::AtomicU64,
    last_alert: std::sync::Mutex<std::time::Instant>,
}

impl LogAggregator {
    pub fn new() -> Self {
        Self {
            error_count: std::sync::atomic::AtomicU64::new(0),
            last_alert: std::sync::Mutex::new(std::time::Instant::now()),
        }
    }
    
    pub async fn process_error(&self, error: &str) {
        use std::sync::atomic::Ordering;
        
        let count = self.error_count.fetch_add(1, Ordering::Relaxed);
        
        // 1分間に10エラー以上でアラート
        if count % 10 == 0 {
            let mut last_alert = self.last_alert.lock().unwrap();
            let now = std::time::Instant::now();
            
            if now.duration_since(*last_alert).as_secs() > 60 {
                self.send_alert(error).await;
                *last_alert = now;
            }
        }
    }
    
    async fn send_alert(&self, error: &str) {
        // Slack/Discord/メール通知の実装
        log_event!(
            tracing::Level::ERROR,
            "high_error_rate",
            "error" => error,
            "action" => "alert_sent"
        );
    }
}
```

## パフォーマンス最適化

### データベース最適化

```rust
// 接続プール設定
pub async fn create_optimized_pool(database_url: &str) -> Result<SqlitePool, anyhow::Error> {
    let pool = SqlitePoolOptions::new()
        .max_connections(20)
        .min_connections(2)
        .acquire_timeout(Duration::from_secs(8))
        .idle_timeout(Some(Duration::from_secs(600)))
        .max_lifetime(Some(Duration::from_secs(3600)))
        .connect_with(
            SqliteConnectOptions::from_str(database_url)?
                .journal_mode(SqliteJournalMode::Wal)
                .synchronous(SqliteSynchronous::Normal)
                .pragma("cache_size", "-64000") // 64MB キャッシュ
                .pragma("temp_store", "memory")
                .pragma("mmap_size", "268435456") // 256MB mmap
                .foreign_keys(true)
        )
        .await?;
    
    Ok(pool)
}

// クエリ最適化
pub async fn get_posts_optimized(
    pool: &SqlitePool,
    limit: i64,
    offset: i64,
) -> Result<Vec<PostWithUser>, anyhow::Error> {
    let posts = sqlx::query_as!(
        PostWithUser,
        r#"
        SELECT 
            p.id, p.title, p.content, p.user_id, u.username,
            p.created_at as "created_at: DateTime<Utc>",
            p.updated_at as "updated_at: DateTime<Utc>"
        FROM posts p
        INNER JOIN users u ON p.user_id = u.id
        ORDER BY p.created_at DESC
        LIMIT ? OFFSET ?
        "#,
        limit,
        offset
    ).fetch_all(pool).await?;
    
    Ok(posts)
}
```

### キャッシュ戦略

```rust
use redis::{Client, Commands};
use serde::{Serialize, Deserialize};

#[derive(Clone)]
pub struct CacheManager {
    redis: Client,
}

impl CacheManager {
    pub fn new(redis_url: &str) -> Result<Self, anyhow::Error> {
        let redis = Client::open(redis_url)?;
        Ok(Self { redis })
    }
    
    pub async fn get<T>(&self, key: &str) -> Result<Option<T>, anyhow::Error>
    where
        T: for<'de> Deserialize<'de>,
    {
        let mut con = self.redis.get_connection()?;
        let data: Option<String> = con.get(key)?;
        
        match data {
            Some(json_str) => {
                let value = serde_json::from_str(&json_str)?;
                Ok(Some(value))
            }
            None => Ok(None),
        }
    }
    
    pub async fn set<T>(
        &self, 
        key: &str, 
        value: &T, 
        ttl_seconds: usize
    ) -> Result<(), anyhow::Error>
    where
        T: Serialize,
    {
        let mut con = self.redis.get_connection()?;
        let json_str = serde_json::to_string(value)?;
        con.setex(key, ttl_seconds, json_str)?;
        Ok(())
    }
    
    pub async fn invalidate(&self, pattern: &str) -> Result<(), anyhow::Error> {
        let mut con = self.redis.get_connection()?;
        let keys: Vec<String> = con.keys(pattern)?;
        
        if !keys.is_empty() {
            con.del(keys)?;
        }
        
        Ok(())
    }
}

// キャッシュ付きの投稿取得
pub async fn get_cached_posts(
    pool: &SqlitePool,
    cache: &CacheManager,
    page: i64,
    limit: i64,
) -> Result<Vec<PostWithUser>, anyhow::Error> {
    let cache_key = format!("posts:{}:{}", page, limit);
    
    // キャッシュから取得を試行
    if let Some(cached_posts) = cache.get::<Vec<PostWithUser>>(&cache_key).await? {
        return Ok(cached_posts);
    }
    
    // データベースから取得
    let offset = (page - 1) * limit;
    let posts = get_posts_optimized(pool, limit, offset).await?;
    
    // キャッシュに保存（5分間）
    cache.set(&cache_key, &posts, 300).await?;
    
    Ok(posts)
}
```

## 障害対応とバックアップ

### バックアップスクリプト

`scripts/backup.sh` を作成：

```bash
#!/bin/bash

# バックアップ設定
BACKUP_DIR="/opt/backups/blog-service"
RETENTION_DAYS=30
TIMESTAMP=$(date +"%Y%m%d_%H%M%S")

# バックアップディレクトリ作成
mkdir -p "$BACKUP_DIR"

# データベースバックアップ
log_info() {
    echo "[$(date '+%Y-%m-%d %H:%M:%S')] $1"
}

log_info "Starting database backup..."

# SQLiteバックアップ
docker exec blog-backend sqlite3 /app/database/blog.db ".backup /tmp/blog_backup_$TIMESTAMP.db"
docker cp blog-backend:/tmp/blog_backup_$TIMESTAMP.db "$BACKUP_DIR/"

# 設定ファイルバックアップ
log_info "Backing up configuration files..."
tar -czf "$BACKUP_DIR/config_backup_$TIMESTAMP.tar.gz" \
    docker-compose.prod.yml \
    .env.prod \
    nginx.conf \
    ssl/ \
    monitoring/

# ログバックアップ
log_info "Backing up logs..."
docker logs blog-backend > "$BACKUP_DIR/backend_logs_$TIMESTAMP.log" 2>&1
docker logs blog-frontend > "$BACKUP_DIR/frontend_logs_$TIMESTAMP.log" 2>&1

# 古いバックアップ削除
log_info "Cleaning up old backups..."
find "$BACKUP_DIR" -name "*.db" -mtime +$RETENTION_DAYS -delete
find "$BACKUP_DIR" -name "*.tar.gz" -mtime +$RETENTION_DAYS -delete
find "$BACKUP_DIR" -name "*.log" -mtime +$RETENTION_DAYS -delete

# バックアップ検証
log_info "Verifying backup integrity..."
if sqlite3 "$BACKUP_DIR/blog_backup_$TIMESTAMP.db" "PRAGMA integrity_check;" | grep -q "ok"; then
    log_info "Database backup verified successfully"
else
    log_error "Database backup verification failed!"
    exit 1
fi

log_info "Backup completed successfully"

# S3やリモートストレージにアップロード（オプション）
if [ -n "$AWS_S3_BUCKET" ]; then
    log_info "Uploading to S3..."
    aws s3 cp "$BACKUP_DIR/blog_backup_$TIMESTAMP.db" "s3://$AWS_S3_BUCKET/backups/"
    aws s3 cp "$BACKUP_DIR/config_backup_$TIMESTAMP.tar.gz" "s3://$AWS_S3_BUCKET/backups/"
fi
```

### 復旧スクリプト

`scripts/restore.sh` を作成：

```bash
#!/bin/bash

if [ $# -ne 1 ]; then
    echo "Usage: $0 <backup_timestamp>"
    echo "Example: $0 20240101_120000"
    exit 1
fi

TIMESTAMP=$1
BACKUP_DIR="/opt/backups/blog-service"
DB_BACKUP="$BACKUP_DIR/blog_backup_$TIMESTAMP.db"
CONFIG_BACKUP="$BACKUP_DIR/config_backup_$TIMESTAMP.tar.gz"

log_info "Starting restore process for backup: $TIMESTAMP"

# バックアップファイルの存在確認
if [ ! -f "$DB_BACKUP" ]; then
    log_error "Database backup file not found: $DB_BACKUP"
    exit 1
fi

if [ ! -f "$CONFIG_BACKUP" ]; then
    log_error "Configuration backup file not found: $CONFIG_BACKUP"
    exit 1
fi

# 現在のサービス停止
log_info "Stopping services..."
docker-compose -f docker-compose.prod.yml down

# 現在のデータのバックアップ
log_info "Backing up current data..."
CURRENT_BACKUP_TIMESTAMP=$(date +"%Y%m%d_%H%M%S")
cp -r . "/tmp/blog-service-backup-$CURRENT_BACKUP_TIMESTAMP"

# データベース復元
log_info "Restoring database..."
docker volume create blog_data
docker run --rm -v blog_data:/data -v "$BACKUP_DIR":/backup alpine \
    cp "/backup/blog_backup_$TIMESTAMP.db" /data/blog.db

# 設定ファイル復元
log_info "Restoring configuration..."
tar -xzf "$CONFIG_BACKUP" -C .

# サービス再開
log_info "Starting services..."
docker-compose -f docker-compose.prod.yml up -d

# ヘルスチェック
log_info "Performing health check..."
sleep 30
if curl -f -s "http://localhost/health" > /dev/null; then
    log_info "Restore completed successfully!"
else
    log_error "Health check failed after restore!"
    
    # ロールバック
    log_info "Rolling back to previous state..."
    docker-compose -f docker-compose.prod.yml down
    cp -r "/tmp/blog-service-backup-$CURRENT_BACKUP_TIMESTAMP/"* .
    docker-compose -f docker-compose.prod.yml up -d
    
    exit 1
fi
```

## まとめ

この章では以下を学びました：

✅ 本番環境向けの設定とセキュリティ対策  
✅ Dockerを使用したコンテナ化  
✅ CI/CDパイプラインの構築  
✅ 監視・ログ・メトリクス収集  
✅ パフォーマンス最適化とキャッシュ戦略  
✅ バックアップ・復旧戦略の実装  
✅ 自動デプロイとヘルスチェック  
✅ 障害対応とインシデント管理