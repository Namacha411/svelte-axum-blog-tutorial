# 第1章: 環境構築

## この章で学ぶこと

- 開発に必要なツールのインストール
- プロジェクトの初期化
- 開発環境の確認

## 必要なツール

### 1. Node.js (18.0+)
Svelteの開発に必要です。

```bash
# バージョン確認
node --version
npm --version
```

### 2. Rust (1.70+)
Axumの開発に必要です。

```bash
# Rustのインストール
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# バージョン確認
rustc --version
cargo --version
```

### 3. Git
バージョン管理に使用します。

```bash
# バージョン確認
git --version
```

## プロジェクト構造の作成

### 1. メインプロジェクトの作成

```bash
# プロジェクトディレクトリを作成
mkdir blog-service
cd blog-service

# Git初期化
git init
echo "target/" >> .gitignore
echo "node_modules/" >> .gitignore
echo ".env" >> .gitignore
echo "*.db" >> .gitignore
```

### 2. バックエンドプロジェクトの作成

```bash
# バックエンド用のRustプロジェクトを作成
cargo new backend --name blog-backend
cd backend

# 必要なクレートを追加
cargo add tokio --features full
cargo add axum --features tower-log
cargo add tower
cargo add tower-http --features cors,fs
cargo add serde --features derive
cargo add serde_json
cargo add sqlx --features runtime-tokio-rustls,sqlite,chrono,uuid
cargo add uuid --features v4,serde
cargo add bcrypt
cargo add jsonwebtoken
cargo add anyhow
cargo add thiserror
cargo add chrono --features serde
cargo add tracing
cargo add tracing-subscriber

cd ..
```

### 3. フロントエンドプロジェクトの作成

```bash
# Svelteプロジェクトを作成
npm create svelte@latest frontend
cd frontend

# 必要な設定を選択
# - Skeleton project: Yes
# - TypeScript: Yes (推奨)
# - ESLint: Yes
# - Prettier: Yes

# 依存関係をインストール
npm install

# 追加のパッケージをインストール
npm install axios
npm install @types/js-cookie js-cookie

cd ..
```

## 最終的なプロジェクト構造

```
blog-service/
├── backend/           # Rust/Axumバックエンド
│   ├── src/
│   │   └── main.rs
│   ├── Cargo.toml
│   └── Cargo.lock
├── frontend/          # Svelteフロントエンド
│   ├── src/
│   │   ├── lib/
│   │   ├── routes/
│   │   └── app.html
│   ├── package.json
│   └── svelte.config.js
├── database/          # SQLiteファイルが格納される
├── .gitignore
└── README.md
```

## 開発環境の確認

### バックエンドの動作確認

```bash
cd backend
cargo run
```

以下のような出力が表示されれば成功：
```
   Compiling blog-backend v0.1.0
    Finished dev [unoptimized + debuginfo] target(s) in 2.34s
     Running `target/debug/blog-backend`
Hello, world!
```

### フロントエンドの動作確認

```bash
cd frontend
npm run dev
```

以下のような出力が表示されれば成功：
```
  VITE v4.4.0  ready in 500 ms

  ➜  Local:   http://localhost:5173/
  ➜  Network: use --host to expose
```

ブラウザで `http://localhost:5173/` にアクセスしてSvelteの初期画面が表示されることを確認。

## VS Codeの推奨設定

### 推奨拡張機能

1. **Rust Analyzer** - Rustコードの支援
2. **Svelte for VS Code** - Svelteコードの支援  
3. **SQLite Viewer** - SQLiteファイルの閲覧
4. **Thunder Client** - API テスト用

### workspace設定ファイル

プロジェクトルートに `.vscode/settings.json` を作成：

```json
{
  "rust-analyzer.linkedProjects": ["backend/Cargo.toml"],
  "svelte.enable-ts-plugin": true,
  "editor.formatOnSave": true,
  "editor.codeActionsOnSave": {
    "source.fixAll.eslint": true
  }
}
```

## 環境変数の設定

### バックエンド用の環境変数

`backend/.env` を作成：

```env
DATABASE_URL=../database/blog.db
JWT_SECRET=your-super-secret-jwt-key-change-this-in-production
CORS_ORIGIN=http://localhost:5173
PORT=3000
```

**⚠️ セキュリティ注意点:**
- `JWT_SECRET` は本番環境では必ず長い複雑な文字列に変更
- `.env` ファイルは `.gitignore` に追加済み（絶対にコミットしない）

## トラブルシューティング

### よくあるエラーと解決方法

#### Rust関連

**エラー:** `cargo: command not found`
**解決:** Rustが正しくインストールされているか確認、環境変数のパス設定を確認

**エラー:** `linker 'cc' not found`  
**解決:** 
- Linux: `sudo apt install build-essential`
- macOS: `xcode-select --install`

#### Node.js関連

**エラー:** `npm: command not found`
**解決:** Node.jsが正しくインストールされているか確認

**エラー:** `node version too old`
**解決:** Node.jsを18以上にアップデート

## 次のステップ

環境構築が完了したら、[第2章: データベース設計](02-database-design.md) に進みましょう。

## まとめ

この章では以下を学びました：

✅ 開発に必要なツールのインストール方法  
✅ プロジェクト構造の作成  
✅ バックエンド・フロントエンドの初期セットアップ  
✅ 開発環境の動作確認  
✅ セキュリティを意識した環境変数の設定