# 第2章: データベース設計

## この章で学ぶこと

- SQLiteの基本セットアップ
- ブログサービスに必要なテーブル設計
- マイグレーションの実装
- データベース接続の設定

## SQLiteの特徴とメリット

### なぜSQLiteを選ぶか

✅ **簡単セットアップ**: サーバー不要、ファイルベース  
✅ **軽量**: 小〜中規模アプリケーションに最適  
✅ **ACID準拠**: トランザクション対応で信頼性が高い  
✅ **SQL標準**: 他のDBMSへの移行も容易  
✅ **組み込み対応**: アプリケーションと一緒に配布可能

### 制限事項の理解

❌ **並行書き込み**: 同時書き込みが制限される  
❌ **大規模データ**: テラバイト級のデータには不向き  
❌ **ネットワーク**: 複数サーバーからの同時アクセス不可

## データベーススキーマ設計

### エンティティ関連図 (ER図)

```
[Users] 1 ---- ∞ [Posts]
   |               |
user_id         user_id (FK)
```

### テーブル設計の原則

1. **正規化**: データ重複を避ける
2. **制約**: データ整合性を保つ  
3. **インデックス**: 検索性能を向上
4. **セキュリティ**: 機密情報の保護

## テーブル定義

### 1. Usersテーブル

```sql
CREATE TABLE users (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    username TEXT UNIQUE NOT NULL CHECK(length(username) >= 3),
    email TEXT UNIQUE NOT NULL CHECK(email LIKE '%@%'),
    password_hash TEXT NOT NULL CHECK(length(password_hash) >= 60),
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

-- インデックス作成
CREATE INDEX idx_users_email ON users(email);
CREATE INDEX idx_users_username ON users(username);
```

**設計のポイント:**
- `id`: 主キー、自動増分
- `username`: ユニーク制約、3文字以上
- `email`: ユニーク制約、基本的なバリデーション
- `password_hash`: bcryptハッシュ（60文字固定）
- タイムスタンプ: 自動設定

### 2. Postsテーブル

```sql
CREATE TABLE posts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    title TEXT NOT NULL CHECK(length(title) >= 1 AND length(title) <= 200),
    content TEXT NOT NULL CHECK(length(content) >= 1),
    user_id INTEGER NOT NULL,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (user_id) REFERENCES users (id) ON DELETE CASCADE
);

-- インデックス作成
CREATE INDEX idx_posts_user_id ON posts(user_id);
CREATE INDEX idx_posts_created_at ON posts(created_at DESC);
```

**設計のポイント:**
- `title`: 1〜200文字の制限
- `content`: 空でないこと
- `user_id`: 外部キー制約、カスケード削除
- インデックス: ユーザー別、日付順検索を最適化

## マイグレーションの実装

### Rustでのマイグレーション

`backend/src/database.rs` を作成：

```rust
use sqlx::{sqlite::SqlitePool, migrate::MigrateDatabase, Sqlite};
use anyhow::Result;

pub async fn initialize_database() -> Result<SqlitePool> {
    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "../database/blog.db".to_string());
    
    // データベースが存在しない場合は作成
    if !Sqlite::database_exists(&database_url).await.unwrap_or(false) {
        println!("Creating database {}", database_url);
        match Sqlite::create_database(&database_url).await {
            Ok(_) => println!("Create db success"),
            Err(error) => panic!("error: {}", error),
        }
    } else {
        println!("Database already exists");
    }
    
    // コネクションプールを作成
    let pool = SqlitePool::connect(&database_url).await?;
    
    // マイグレーション実行
    run_migrations(&pool).await?;
    
    Ok(pool)
}

async fn run_migrations(pool: &SqlitePool) -> Result<()> {
    println!("Running database migrations...");
    
    // Usersテーブル作成
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS users (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            username TEXT UNIQUE NOT NULL CHECK(length(username) >= 3),
            email TEXT UNIQUE NOT NULL CHECK(email LIKE '%@%'),
            password_hash TEXT NOT NULL CHECK(length(password_hash) >= 60),
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
        )
        "#
    ).execute(pool).await?;
    
    // Usersテーブルのインデックス
    sqlx::query("CREATE INDEX IF NOT EXISTS idx_users_email ON users(email)")
        .execute(pool).await?;
    sqlx::query("CREATE INDEX IF NOT EXISTS idx_users_username ON users(username)")
        .execute(pool).await?;
    
    // Postsテーブル作成
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS posts (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            title TEXT NOT NULL CHECK(length(title) >= 1 AND length(title) <= 200),
            content TEXT NOT NULL CHECK(length(content) >= 1),
            user_id INTEGER NOT NULL,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (user_id) REFERENCES users (id) ON DELETE CASCADE
        )
        "#
    ).execute(pool).await?;
    
    // Postsテーブルのインデックス
    sqlx::query("CREATE INDEX IF NOT EXISTS idx_posts_user_id ON posts(user_id)")
        .execute(pool).await?;
    sqlx::query("CREATE INDEX IF NOT EXISTS idx_posts_created_at ON posts(created_at DESC)")
        .execute(pool).await?;
        
    println!("Migrations completed successfully");
    Ok(())
}
```

### データモデルの定義

`backend/src/models.rs` を作成：

```rust
use serde::{Deserialize, Serialize};
use chrono::{DateTime, Utc};

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub email: String,
    #[serde(skip_serializing)]  // レスポンスにパスワードハッシュを含めない
    pub password_hash: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct Post {
    pub id: i64,
    pub title: String,
    pub content: String,
    pub user_id: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

// API用の入力データ構造
#[derive(Debug, Deserialize)]
pub struct CreateUserRequest {
    pub username: String,
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct CreatePostRequest {
    pub title: String,
    pub content: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdatePostRequest {
    pub title: Option<String>,
    pub content: Option<String>,
}

// API用の出力データ構造（JOINクエリ用）
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct PostWithUser {
    pub id: i64,
    pub title: String,
    pub content: String,
    pub user_id: i64,
    pub username: String,  // JOINで取得
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}
```

## データベース操作の実装

### Repository パターンの実装

`backend/src/repositories/users.rs` を作成：

```rust
use sqlx::SqlitePool;
use anyhow::Result;
use crate::models::{User, CreateUserRequest};

pub struct UserRepository {
    pool: SqlitePool,
}

impl UserRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
    
    pub async fn create_user(&self, request: &CreateUserRequest, password_hash: &str) -> Result<User> {
        let user = sqlx::query_as!(
            User,
            r#"
            INSERT INTO users (username, email, password_hash)
            VALUES (?, ?, ?)
            RETURNING id, username, email, password_hash, 
                     created_at as "created_at: DateTime<Utc>", 
                     updated_at as "updated_at: DateTime<Utc>"
            "#,
            request.username,
            request.email,
            password_hash
        ).fetch_one(&self.pool).await?;
        
        Ok(user)
    }
    
    pub async fn find_by_email(&self, email: &str) -> Result<Option<User>> {
        let user = sqlx::query_as!(
            User,
            r#"
            SELECT id, username, email, password_hash,
                   created_at as "created_at: DateTime<Utc>",
                   updated_at as "updated_at: DateTime<Utc>"
            FROM users WHERE email = ?
            "#,
            email
        ).fetch_optional(&self.pool).await?;
        
        Ok(user)
    }
    
    pub async fn find_by_id(&self, id: i64) -> Result<Option<User>> {
        let user = sqlx::query_as!(
            User,
            r#"
            SELECT id, username, email, password_hash,
                   created_at as "created_at: DateTime<Utc>",
                   updated_at as "updated_at: DateTime<Utc>"
            FROM users WHERE id = ?
            "#,
            id
        ).fetch_optional(&self.pool).await?;
        
        Ok(user)
    }
}
```

### メイン関数での初期化

`backend/src/main.rs` を更新：

```rust
use anyhow::Result;

mod database;
mod models;
mod repositories;

#[tokio::main]
async fn main() -> Result<()> {
    // 環境変数読み込み
    dotenv::dotenv().ok();
    
    // トレーシング初期化
    tracing_subscriber::init();
    
    // データベース初期化
    let pool = database::initialize_database().await?;
    
    println!("Database initialized successfully");
    println!("Backend server ready to start...");
    
    Ok(())
}
```

## セキュリティ考慮事項

### 1. SQLインジェクション対策

**❌ 危険な方法:**
```rust
// 絶対にやってはいけない
let query = format!("SELECT * FROM users WHERE email = '{}'", email);
```

**✅ 安全な方法:**
```rust
// プリペアードステートメントを使用
sqlx::query!("SELECT * FROM users WHERE email = ?", email)
```

### 2. パスワードの取り扱い

**原則:**
- プレーンテキストパスワードは絶対に保存しない
- bcryptなど適切なハッシュ関数を使用
- ハッシュ化時にソルトを自動生成

**実装例:**
```rust
use bcrypt::{hash, verify, DEFAULT_COST};

// パスワードハッシュ化
let password_hash = hash(&password, DEFAULT_COST)?;

// パスワード照合
let is_valid = verify(&password, &stored_hash)?;
```

### 3. データベース制約による保護

```sql
-- 最低限の長さ制約
CHECK(length(username) >= 3)
CHECK(length(password_hash) >= 60)  -- bcryptは60文字固定

-- フォーマット制約  
CHECK(email LIKE '%@%')

-- NOT NULL制約
username TEXT NOT NULL
email TEXT NOT NULL
```

## パフォーマンス最適化

### インデックス戦略

```sql
-- よく使用される検索条件にインデックス
CREATE INDEX idx_users_email ON users(email);      -- ログイン用
CREATE INDEX idx_posts_user_id ON posts(user_id);  -- ユーザーの投稿一覧
CREATE INDEX idx_posts_created_at ON posts(created_at DESC);  -- 時系列ソート
```

### クエリ最適化のポイント

1. **必要な列のみ取得**
2. **LIMIT句の使用** (ページネーション)
3. **適切なJOIN使用**
4. **N+1問題の回避**

## トラブルシューティング

### よくあるエラー

**エラー:** `UNIQUE constraint failed`
**原因:** 既に存在するusernameやemailで登録しようとした
**対策:** 事前にINSERT前にチェック

**エラー:** `FOREIGN KEY constraint failed`  
**原因:** 存在しないuser_idでポスト作成しようとした
**対策:** user_idの存在確認

**エラー:** `CHECK constraint failed`
**原因:** テーブル定義の制約に違反
**対策:** 入力値の事前バリデーション

## 次のステップ

データベース設計が完了したら、[第3章: Axumバックエンド](03-axum-backend.md) に進みましょう。

## まとめ

この章では以下を学びました：

✅ SQLiteの特徴と適用場面の理解  
✅ 正規化されたテーブル設計  
✅ セキュリティを意識した制約設定  
✅ マイグレーションの実装  
✅ Repository パターンでのデータアクセス層構築  
✅ SQLインジェクション対策の重要性