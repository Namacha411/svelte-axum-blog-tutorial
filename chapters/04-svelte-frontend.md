# 第4章: Svelteフロントエンド開発

## この章で学ぶこと

- Svelteの基本概念とコンポーネント設計
- APIとの通信（HTTP クライアント）
- 状態管理とルーティング
- フォームバリデーション
- ユーザー認証UI の実装

## Svelteの基本概念

### Svelteの特徴

✅ **コンパイル時最適化**: バンドルサイズが小さい  
✅ **リアクティビティ**: 状態変化の自動検知  
✅ **学習コストが低い**: HTML/CSS/JS に近い構文  
✅ **仮想DOMなし**: 直接DOM操作で高パフォーマンス

### コンポーネントアーキテクチャ

```
App.svelte
├── Layout/
│   ├── Header.svelte      # ナビゲーション
│   └── Footer.svelte      # フッター
├── Auth/
│   ├── Login.svelte       # ログインフォーム
│   └── Register.svelte    # 登録フォーム
├── Blog/
│   ├── PostList.svelte    # 投稿一覧
│   ├── PostDetail.svelte  # 投稿詳細
│   ├── PostForm.svelte    # 投稿作成・編集
│   └── PostCard.svelte    # 投稿カード
└── Common/
    ├── Modal.svelte       # モーダル
    ├── Button.svelte      # ボタン
    └── Input.svelte       # 入力フィールド
```

## プロジェクト構成

### ディレクトリ構造

```
frontend/
├── src/
│   ├── lib/
│   │   ├── components/    # 再利用可能コンポーネント
│   │   ├── stores/        # 状態管理
│   │   ├── utils/         # ユーティリティ関数
│   │   └── api.js         # API クライアント
│   ├── routes/           # SvelteKitルート
│   │   ├── +layout.svelte # レイアウト
│   │   ├── +page.svelte   # ホームページ
│   │   ├── auth/          # 認証ページ
│   │   └── posts/         # ブログページ
│   └── app.html
├── static/               # 静的ファイル
├── package.json
└── svelte.config.js
```

## API クライアントの実装

### HTTP クライアント設定

`frontend/src/lib/api.js` を作成：

```javascript
import axios from 'axios';
import { browser } from '$app/environment';
import { goto } from '$app/navigation';

// API ベースURL
const API_BASE_URL = 'http://localhost:3000/api';

// Axiosインスタンスを作成
const apiClient = axios.create({
  baseURL: API_BASE_URL,
  timeout: 10000,
  headers: {
    'Content-Type': 'application/json',
  }
});

// リクエストインターセプター（JWTトークンを自動付与）
apiClient.interceptors.request.use(
  (config) => {
    if (browser) {
      const token = localStorage.getItem('auth_token');
      if (token) {
        config.headers.Authorization = `Bearer ${token}`;
      }
    }
    return config;
  },
  (error) => Promise.reject(error)
);

// レスポンスインターセプター（エラーハンドリング）
apiClient.interceptors.response.use(
  (response) => response,
  (error) => {
    if (browser && error.response?.status === 401) {
      // 認証エラーの場合、ログイン画面にリダイレクト
      localStorage.removeItem('auth_token');
      localStorage.removeItem('user_info');
      goto('/auth/login');
    }
    return Promise.reject(error);
  }
);

// 認証API
export const authAPI = {
  async register(userData) {
    const response = await apiClient.post('/auth/register', userData);
    return response.data;
  },

  async login(credentials) {
    const response = await apiClient.post('/auth/login', credentials);
    return response.data;
  },

  async getProfile() {
    const response = await apiClient.get('/auth/profile');
    return response.data;
  }
};

// ブログAPI
export const blogAPI = {
  async getPosts(page = 1, limit = 10) {
    const response = await apiClient.get(`/posts?page=${page}&limit=${limit}`);
    return response.data;
  },

  async getPost(id) {
    const response = await apiClient.get(`/posts/${id}`);
    return response.data;
  },

  async createPost(postData) {
    const response = await apiClient.post('/posts', postData);
    return response.data;
  },

  async updatePost(id, postData) {
    const response = await apiClient.put(`/posts/${id}`, postData);
    return response.data;
  },

  async deletePost(id) {
    const response = await apiClient.delete(`/posts/${id}`);
    return response.data;
  }
};

export default apiClient;
```

## 状態管理の実装

### 認証状態ストア

`frontend/src/lib/stores/auth.js` を作成：

```javascript
import { writable } from 'svelte/store';
import { browser } from '$app/environment';
import { authAPI } from '../api.js';

// 初期状態
const initialState = {
  user: null,
  isAuthenticated: false,
  loading: false,
  error: null
};

// ストア作成
export const authStore = writable(initialState);

// アクション関数
export const authActions = {
  // 初期化（ローカルストレージからトークン復元）
  async init() {
    if (!browser) return;
    
    authStore.update(state => ({ ...state, loading: true }));
    
    try {
      const token = localStorage.getItem('auth_token');
      const userInfo = localStorage.getItem('user_info');
      
      if (token && userInfo) {
        const user = JSON.parse(userInfo);
        authStore.update(state => ({
          ...state,
          user,
          isAuthenticated: true,
          loading: false
        }));
        
        // トークンの有効性を確認
        await authAPI.getProfile();
      } else {
        authStore.update(state => ({ ...state, loading: false }));
      }
    } catch (error) {
      console.error('Auth init error:', error);
      await authActions.logout();
    }
  },

  // ログイン
  async login(credentials) {
    authStore.update(state => ({ 
      ...state, 
      loading: true, 
      error: null 
    }));

    try {
      const response = await authAPI.login(credentials);
      
      if (response.success) {
        const { user, token } = response;
        
        // ローカルストレージに保存
        localStorage.setItem('auth_token', token);
        localStorage.setItem('user_info', JSON.stringify(user));
        
        authStore.update(state => ({
          ...state,
          user,
          isAuthenticated: true,
          loading: false,
          error: null
        }));
        
        return { success: true };
      }
    } catch (error) {
      const errorMessage = error.response?.data?.error || 'ログインに失敗しました';
      authStore.update(state => ({
        ...state,
        loading: false,
        error: errorMessage
      }));
      return { success: false, error: errorMessage };
    }
  },

  // 登録
  async register(userData) {
    authStore.update(state => ({ 
      ...state, 
      loading: true, 
      error: null 
    }));

    try {
      const response = await authAPI.register(userData);
      
      if (response.success) {
        const { user, token } = response;
        
        // ローカルストレージに保存
        localStorage.setItem('auth_token', token);
        localStorage.setItem('user_info', JSON.stringify(user));
        
        authStore.update(state => ({
          ...state,
          user,
          isAuthenticated: true,
          loading: false,
          error: null
        }));
        
        return { success: true };
      }
    } catch (error) {
      const errorMessage = error.response?.data?.error || '登録に失敗しました';
      authStore.update(state => ({
        ...state,
        loading: false,
        error: errorMessage
      }));
      return { success: false, error: errorMessage };
    }
  },

  // ログアウト
  async logout() {
    if (browser) {
      localStorage.removeItem('auth_token');
      localStorage.removeItem('user_info');
    }
    
    authStore.update(state => ({
      ...initialState
    }));
  }
};
```

### ブログ投稿状態ストア

`frontend/src/lib/stores/posts.js` を作成：

```javascript
import { writable } from 'svelte/store';
import { blogAPI } from '../api.js';

// 初期状態
const initialState = {
  posts: [],
  currentPost: null,
  loading: false,
  error: null,
  pagination: {
    page: 1,
    limit: 10,
    hasMore: false
  }
};

export const postsStore = writable(initialState);

// アクション関数
export const postsActions = {
  // 投稿一覧取得
  async fetchPosts(page = 1, limit = 10) {
    postsStore.update(state => ({ ...state, loading: true, error: null }));

    try {
      const response = await blogAPI.getPosts(page, limit);
      
      if (response.success) {
        postsStore.update(state => ({
          ...state,
          posts: response.posts,
          loading: false,
          pagination: {
            page: response.pagination.page,
            limit: response.pagination.limit,
            hasMore: response.pagination.has_more
          }
        }));
      }
    } catch (error) {
      const errorMessage = error.response?.data?.error || '投稿の取得に失敗しました';
      postsStore.update(state => ({
        ...state,
        loading: false,
        error: errorMessage
      }));
    }
  },

  // 投稿詳細取得
  async fetchPost(id) {
    postsStore.update(state => ({ ...state, loading: true, error: null }));

    try {
      const response = await blogAPI.getPost(id);
      
      if (response.success) {
        postsStore.update(state => ({
          ...state,
          currentPost: response.post,
          loading: false
        }));
      }
    } catch (error) {
      const errorMessage = error.response?.data?.error || '投稿の取得に失敗しました';
      postsStore.update(state => ({
        ...state,
        loading: false,
        error: errorMessage
      }));
    }
  },

  // 投稿作成
  async createPost(postData) {
    postsStore.update(state => ({ ...state, loading: true, error: null }));

    try {
      const response = await blogAPI.createPost(postData);
      
      if (response.success) {
        // 新しい投稿を一覧の先頭に追加
        postsStore.update(state => ({
          ...state,
          posts: [response.post, ...state.posts],
          loading: false
        }));
        
        return { success: true, post: response.post };
      }
    } catch (error) {
      const errorMessage = error.response?.data?.error || '投稿の作成に失敗しました';
      postsStore.update(state => ({
        ...state,
        loading: false,
        error: errorMessage
      }));
      return { success: false, error: errorMessage };
    }
  },

  // 投稿更新
  async updatePost(id, postData) {
    postsStore.update(state => ({ ...state, loading: true, error: null }));

    try {
      const response = await blogAPI.updatePost(id, postData);
      
      if (response.success) {
        postsStore.update(state => ({
          ...state,
          posts: state.posts.map(post => 
            post.id === id ? response.post : post
          ),
          currentPost: response.post,
          loading: false
        }));
        
        return { success: true };
      }
    } catch (error) {
      const errorMessage = error.response?.data?.error || '投稿の更新に失敗しました';
      postsStore.update(state => ({
        ...state,
        loading: false,
        error: errorMessage
      }));
      return { success: false, error: errorMessage };
    }
  },

  // 投稿削除
  async deletePost(id) {
    postsStore.update(state => ({ ...state, loading: true, error: null }));

    try {
      const response = await blogAPI.deletePost(id);
      
      if (response.success) {
        postsStore.update(state => ({
          ...state,
          posts: state.posts.filter(post => post.id !== id),
          loading: false
        }));
        
        return { success: true };
      }
    } catch (error) {
      const errorMessage = error.response?.data?.error || '投稿の削除に失敗しました';
      postsStore.update(state => ({
        ...state,
        loading: false,
        error: errorMessage
      }));
      return { success: false, error: errorMessage };
    }
  }
};
```

## 共通コンポーネントの実装

### 入力フィールドコンポーネント

`frontend/src/lib/components/Input.svelte` を作成：

```svelte
<script>
  export let type = 'text';
  export let id = '';
  export let name = '';
  export let value = '';
  export let placeholder = '';
  export let required = false;
  export let error = '';
  export let label = '';
  export let disabled = false;

  // リアクティブに値を更新
  $: if (value === undefined) value = '';
</script>

<div class="input-group">
  {#if label}
    <label for={id} class="label">{label}</label>
  {/if}
  
  <input
    {type}
    {id}
    {name}
    bind:value
    {placeholder}
    {required}
    {disabled}
    class="input"
    class:error={error}
  />
  
  {#if error}
    <div class="error-message">{error}</div>
  {/if}
</div>

<style>
  .input-group {
    margin-bottom: 1rem;
  }

  .label {
    display: block;
    margin-bottom: 0.5rem;
    font-weight: 600;
    color: #374151;
  }

  .input {
    width: 100%;
    padding: 0.75rem;
    border: 1px solid #d1d5db;
    border-radius: 0.375rem;
    font-size: 1rem;
    transition: border-color 0.2s, box-shadow 0.2s;
  }

  .input:focus {
    outline: none;
    border-color: #3b82f6;
    box-shadow: 0 0 0 3px rgba(59, 130, 246, 0.1);
  }

  .input.error {
    border-color: #ef4444;
  }

  .input:disabled {
    background-color: #f3f4f6;
    cursor: not-allowed;
  }

  .error-message {
    margin-top: 0.25rem;
    color: #ef4444;
    font-size: 0.875rem;
  }
</style>
```

### ボタンコンポーネント

`frontend/src/lib/components/Button.svelte` を作成：

```svelte
<script>
  export let type = 'button';
  export let variant = 'primary'; // primary, secondary, danger
  export let size = 'md'; // sm, md, lg
  export let loading = false;
  export let disabled = false;
  export let fullWidth = false;

  $: isDisabled = disabled || loading;
</script>

<button
  {type}
  class="btn {variant} {size}"
  class:full-width={fullWidth}
  class:loading
  disabled={isDisabled}
  on:click
>
  {#if loading}
    <div class="spinner"></div>
  {/if}
  <slot />
</button>

<style>
  .btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.5rem;
    font-weight: 500;
    border-radius: 0.375rem;
    border: 1px solid transparent;
    cursor: pointer;
    transition: all 0.2s;
    text-decoration: none;
  }

  .btn:disabled {
    opacity: 0.6;
    cursor: not-allowed;
  }

  /* Variants */
  .btn.primary {
    background-color: #3b82f6;
    color: white;
  }

  .btn.primary:hover:not(:disabled) {
    background-color: #2563eb;
  }

  .btn.secondary {
    background-color: white;
    color: #374151;
    border-color: #d1d5db;
  }

  .btn.secondary:hover:not(:disabled) {
    background-color: #f9fafb;
  }

  .btn.danger {
    background-color: #ef4444;
    color: white;
  }

  .btn.danger:hover:not(:disabled) {
    background-color: #dc2626;
  }

  /* Sizes */
  .btn.sm {
    padding: 0.5rem 0.75rem;
    font-size: 0.875rem;
  }

  .btn.md {
    padding: 0.75rem 1rem;
    font-size: 1rem;
  }

  .btn.lg {
    padding: 1rem 1.5rem;
    font-size: 1.125rem;
  }

  .btn.full-width {
    width: 100%;
  }

  .spinner {
    width: 1rem;
    height: 1rem;
    border: 2px solid transparent;
    border-top: 2px solid currentColor;
    border-radius: 50%;
    animation: spin 1s linear infinite;
  }

  @keyframes spin {
    to { transform: rotate(360deg); }
  }
</style>
```

## 認証UIの実装

### ログインページ

`frontend/src/routes/auth/login/+page.svelte` を作成：

```svelte
<script>
  import { goto } from '$app/navigation';
  import { onMount } from 'svelte';
  import Input from '$lib/components/Input.svelte';
  import Button from '$lib/components/Button.svelte';
  import { authStore, authActions } from '$lib/stores/auth.js';

  let email = '';
  let password = '';
  let errors = {};

  $: isAuthenticated = $authStore.isAuthenticated;
  $: loading = $authStore.loading;
  $: error = $authStore.error;

  // 既にログイン済みの場合はホームページへリダイレクト
  onMount(() => {
    if (isAuthenticated) {
      goto('/');
    }
  });

  // リアクティブに認証状態を監視
  $: if (isAuthenticated) {
    goto('/');
  }

  // バリデーション
  function validateForm() {
    errors = {};
    
    if (!email) {
      errors.email = 'メールアドレスを入力してください';
    } else if (!email.includes('@')) {
      errors.email = '有効なメールアドレスを入力してください';
    }
    
    if (!password) {
      errors.password = 'パスワードを入力してください';
    }
    
    return Object.keys(errors).length === 0;
  }

  async function handleSubmit() {
    if (!validateForm()) return;

    const result = await authActions.login({ email, password });
    
    if (!result.success) {
      // エラーは authStore.error に設定される
      console.error('Login failed:', result.error);
    }
  }
</script>

<svelte:head>
  <title>ログイン - Blog Service</title>
</svelte:head>

<div class="container">
  <div class="login-card">
    <h1>ログイン</h1>
    
    {#if error}
      <div class="error-alert">
        {error}
      </div>
    {/if}

    <form on:submit|preventDefault={handleSubmit}>
      <Input
        type="email"
        id="email"
        name="email"
        label="メールアドレス"
        bind:value={email}
        error={errors.email}
        required
        disabled={loading}
      />

      <Input
        type="password"
        id="password"
        name="password"
        label="パスワード"
        bind:value={password}
        error={errors.password}
        required
        disabled={loading}
      />

      <Button
        type="submit"
        variant="primary"
        size="lg"
        fullWidth
        {loading}
      >
        {loading ? 'ログイン中...' : 'ログイン'}
      </Button>
    </form>

    <div class="footer">
      <p>
        アカウントをお持ちでないですか？
        <a href="/auth/register">新規登録</a>
      </p>
    </div>
  </div>
</div>

<style>
  .container {
    min-height: 100vh;
    display: flex;
    align-items: center;
    justify-content: center;
    background-color: #f3f4f6;
    padding: 1rem;
  }

  .login-card {
    background: white;
    padding: 2rem;
    border-radius: 0.5rem;
    box-shadow: 0 10px 15px -3px rgba(0, 0, 0, 0.1);
    width: 100%;
    max-width: 400px;
  }

  h1 {
    text-align: center;
    margin-bottom: 2rem;
    color: #111827;
  }

  .error-alert {
    background-color: #fef2f2;
    color: #991b1b;
    padding: 0.75rem;
    border-radius: 0.375rem;
    margin-bottom: 1rem;
    border: 1px solid #fecaca;
  }

  .footer {
    text-align: center;
    margin-top: 1.5rem;
    padding-top: 1.5rem;
    border-top: 1px solid #e5e7eb;
  }

  .footer a {
    color: #3b82f6;
    text-decoration: none;
  }

  .footer a:hover {
    text-decoration: underline;
  }
</style>
```

### 登録ページ

`frontend/src/routes/auth/register/+page.svelte` を作成：

```svelte
<script>
  import { goto } from '$app/navigation';
  import { onMount } from 'svelte';
  import Input from '$lib/components/Input.svelte';
  import Button from '$lib/components/Button.svelte';
  import { authStore, authActions } from '$lib/stores/auth.js';

  let username = '';
  let email = '';
  let password = '';
  let confirmPassword = '';
  let errors = {};

  $: isAuthenticated = $authStore.isAuthenticated;
  $: loading = $authStore.loading;
  $: error = $authStore.error;

  // 既にログイン済みの場合はホームページへリダイレクト
  onMount(() => {
    if (isAuthenticated) {
      goto('/');
    }
  });

  // リアクティブに認証状態を監視
  $: if (isAuthenticated) {
    goto('/');
  }

  // バリデーション
  function validateForm() {
    errors = {};
    
    if (!username) {
      errors.username = 'ユーザー名を入力してください';
    } else if (username.length < 3) {
      errors.username = 'ユーザー名は3文字以上で入力してください';
    }
    
    if (!email) {
      errors.email = 'メールアドレスを入力してください';
    } else if (!email.includes('@')) {
      errors.email = '有効なメールアドレスを入力してください';
    }
    
    if (!password) {
      errors.password = 'パスワードを入力してください';
    } else if (password.length < 6) {
      errors.password = 'パスワードは6文字以上で入力してください';
    }
    
    if (!confirmPassword) {
      errors.confirmPassword = 'パスワード確認を入力してください';
    } else if (password !== confirmPassword) {
      errors.confirmPassword = 'パスワードが一致しません';
    }
    
    return Object.keys(errors).length === 0;
  }

  async function handleSubmit() {
    if (!validateForm()) return;

    const result = await authActions.register({
      username,
      email,
      password
    });
    
    if (!result.success) {
      console.error('Registration failed:', result.error);
    }
  }
</script>

<svelte:head>
  <title>新規登録 - Blog Service</title>
</svelte:head>

<div class="container">
  <div class="register-card">
    <h1>新規登録</h1>
    
    {#if error}
      <div class="error-alert">
        {error}
      </div>
    {/if}

    <form on:submit|preventDefault={handleSubmit}>
      <Input
        type="text"
        id="username"
        name="username"
        label="ユーザー名"
        bind:value={username}
        error={errors.username}
        required
        disabled={loading}
      />

      <Input
        type="email"
        id="email"
        name="email"
        label="メールアドレス"
        bind:value={email}
        error={errors.email}
        required
        disabled={loading}
      />

      <Input
        type="password"
        id="password"
        name="password"
        label="パスワード"
        bind:value={password}
        error={errors.password}
        required
        disabled={loading}
      />

      <Input
        type="password"
        id="confirmPassword"
        name="confirmPassword"
        label="パスワード確認"
        bind:value={confirmPassword}
        error={errors.confirmPassword}
        required
        disabled={loading}
      />

      <Button
        type="submit"
        variant="primary"
        size="lg"
        fullWidth
        {loading}
      >
        {loading ? '登録中...' : '新規登録'}
      </Button>
    </form>

    <div class="footer">
      <p>
        既にアカウントをお持ちですか？
        <a href="/auth/login">ログイン</a>
      </p>
    </div>
  </div>
</div>

<style>
  .container {
    min-height: 100vh;
    display: flex;
    align-items: center;
    justify-content: center;
    background-color: #f3f4f6;
    padding: 1rem;
  }

  .register-card {
    background: white;
    padding: 2rem;
    border-radius: 0.5rem;
    box-shadow: 0 10px 15px -3px rgba(0, 0, 0, 0.1);
    width: 100%;
    max-width: 400px;
  }

  h1 {
    text-align: center;
    margin-bottom: 2rem;
    color: #111827;
  }

  .error-alert {
    background-color: #fef2f2;
    color: #991b1b;
    padding: 0.75rem;
    border-radius: 0.375rem;
    margin-bottom: 1rem;
    border: 1px solid #fecaca;
  }

  .footer {
    text-align: center;
    margin-top: 1.5rem;
    padding-top: 1.5rem;
    border-top: 1px solid #e5e7eb;
  }

  .footer a {
    color: #3b82f6;
    text-decoration: none;
  }

  .footer a:hover {
    text-decoration: underline;
  }
</style>
```

## ブログUI の実装

### 投稿一覧ページ

`frontend/src/routes/+page.svelte` を作成：

```svelte
<script>
  import { onMount } from 'svelte';
  import Button from '$lib/components/Button.svelte';
  import { postsStore, postsActions } from '$lib/stores/posts.js';
  import { authStore } from '$lib/stores/auth.js';

  $: posts = $postsStore.posts;
  $: loading = $postsStore.loading;
  $: error = $postsStore.error;
  $: pagination = $postsStore.pagination;
  $: isAuthenticated = $authStore.isAuthenticated;

  onMount(async () => {
    await postsActions.fetchPosts();
  });

  async function loadMore() {
    if (!pagination.hasMore) return;
    await postsActions.fetchPosts(pagination.page + 1, pagination.limit);
  }

  function formatDate(dateString) {
    const date = new Date(dateString);
    return date.toLocaleDateString('ja-JP', {
      year: 'numeric',
      month: 'long',
      day: 'numeric',
      hour: '2-digit',
      minute: '2-digit'
    });
  }
</script>

<svelte:head>
  <title>Blog Service - ホーム</title>
</svelte:head>

<div class="container">
  <header class="header">
    <h1>Blog Service</h1>
    {#if isAuthenticated}
      <Button variant="primary" on:click={() => window.location.href = '/posts/new'}>
        新規投稿
      </Button>
    {/if}
  </header>

  {#if error}
    <div class="error-alert">
      エラーが発生しました: {error}
    </div>
  {/if}

  {#if loading && posts.length === 0}
    <div class="loading">
      <div class="spinner"></div>
      <p>投稿を読み込み中...</p>
    </div>
  {:else if posts.length === 0}
    <div class="empty-state">
      <h2>投稿がありません</h2>
      <p>最初の投稿を作成しましょう！</p>
      {#if isAuthenticated}
        <Button variant="primary" on:click={() => window.location.href = '/posts/new'}>
          新規投稿を作成
        </Button>
      {:else}
        <p>
          <a href="/auth/register">新規登録</a> または 
          <a href="/auth/login">ログイン</a> して投稿を始めましょう
        </p>
      {/if}
    </div>
  {:else}
    <div class="posts-grid">
      {#each posts as post (post.id)}
        <article class="post-card">
          <div class="post-header">
            <h2>
              <a href="/posts/{post.id}" class="post-title">
                {post.title}
              </a>
            </h2>
            <div class="post-meta">
              <span class="author">by {post.username}</span>
              <span class="date">{formatDate(post.created_at)}</span>
            </div>
          </div>
          
          <div class="post-content">
            <p>{post.content.slice(0, 200)}{post.content.length > 200 ? '...' : ''}</p>
          </div>
          
          <div class="post-footer">
            <a href="/posts/{post.id}" class="read-more">続きを読む →</a>
          </div>
        </article>
      {/each}
    </div>

    {#if pagination.hasMore}
      <div class="load-more">
        <Button 
          variant="secondary" 
          size="lg"
          {loading}
          on:click={loadMore}
        >
          {loading ? '読み込み中...' : 'さらに読み込む'}
        </Button>
      </div>
    {/if}
  {/if}
</div>

<style>
  .container {
    max-width: 1200px;
    margin: 0 auto;
    padding: 2rem;
  }

  .header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 2rem;
    padding-bottom: 1rem;
    border-bottom: 2px solid #e5e7eb;
  }

  h1 {
    color: #111827;
    margin: 0;
  }

  .error-alert {
    background-color: #fef2f2;
    color: #991b1b;
    padding: 1rem;
    border-radius: 0.5rem;
    margin-bottom: 2rem;
    border: 1px solid #fecaca;
  }

  .loading {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: 4rem;
  }

  .spinner {
    width: 2rem;
    height: 2rem;
    border: 3px solid #e5e7eb;
    border-top: 3px solid #3b82f6;
    border-radius: 50%;
    animation: spin 1s linear infinite;
    margin-bottom: 1rem;
  }

  @keyframes spin {
    to { transform: rotate(360deg); }
  }

  .empty-state {
    text-align: center;
    padding: 4rem 2rem;
    background: white;
    border-radius: 0.5rem;
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.1);
  }

  .empty-state h2 {
    color: #6b7280;
    margin-bottom: 1rem;
  }

  .empty-state p {
    color: #9ca3af;
    margin-bottom: 2rem;
  }

  .empty-state a {
    color: #3b82f6;
    text-decoration: none;
  }

  .empty-state a:hover {
    text-decoration: underline;
  }

  .posts-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(350px, 1fr));
    gap: 2rem;
    margin-bottom: 3rem;
  }

  .post-card {
    background: white;
    border-radius: 0.5rem;
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.1);
    padding: 1.5rem;
    transition: box-shadow 0.2s;
  }

  .post-card:hover {
    box-shadow: 0 4px 6px rgba(0, 0, 0, 0.1);
  }

  .post-title {
    color: #111827;
    text-decoration: none;
    font-weight: 600;
    font-size: 1.25rem;
    line-height: 1.4;
  }

  .post-title:hover {
    color: #3b82f6;
  }

  .post-meta {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin: 0.5rem 0 1rem 0;
    font-size: 0.875rem;
    color: #6b7280;
  }

  .post-content {
    margin-bottom: 1rem;
    line-height: 1.6;
    color: #374151;
  }

  .post-footer {
    display: flex;
    justify-content: flex-end;
  }

  .read-more {
    color: #3b82f6;
    text-decoration: none;
    font-weight: 500;
  }

  .read-more:hover {
    text-decoration: underline;
  }

  .load-more {
    display: flex;
    justify-content: center;
  }

  @media (max-width: 768px) {
    .posts-grid {
      grid-template-columns: 1fr;
    }

    .container {
      padding: 1rem;
    }

    .header {
      flex-direction: column;
      gap: 1rem;
      text-align: center;
    }
  }
</style>
```

## セキュリティ対策

### 1. XSS対策

```svelte
<!-- ❌ 危険: HTML をそのまま出力 -->
{@html userInput}

<!-- ✅ 安全: Svelte が自動的にエスケープ -->
{userInput}

<!-- HTML を表示する必要がある場合のサニタイゼーション -->
<script>
  import DOMPurify from 'dompurify';
  
  $: sanitizedContent = DOMPurify.sanitize(htmlContent);
</script>

{@html sanitizedContent}
```

### 2. CSRF対策（SvelteKitのCSRF保護）

```javascript
// hooks.server.js で CSRF 保護を有効化
import { sequence } from '@sveltejs/kit/hooks';

export const handle = sequence(
  // その他のミドルウェア
);
```

### 3. 入力バリデーション

```javascript
// フロントエンドバリデーション（UX向上のため）
function validateInput(value, rules) {
  const errors = [];
  
  if (rules.required && !value.trim()) {
    errors.push('この項目は必須です');
  }
  
  if (rules.minLength && value.length < rules.minLength) {
    errors.push(`${rules.minLength}文字以上で入力してください`);
  }
  
  if (rules.email && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(value)) {
    errors.push('有効なメールアドレスを入力してください');
  }
  
  return errors;
}
```

### 4. 認証状態の保護

```svelte
<script>
  import { onMount } from 'svelte';
  import { authStore } from '$lib/stores/auth.js';
  import { goto } from '$app/navigation';

  $: isAuthenticated = $authStore.isAuthenticated;

  onMount(() => {
    // 認証が必要なページで認証チェック
    if (!isAuthenticated) {
      goto('/auth/login');
    }
  });
</script>
```

## パフォーマンス最適化

### 1. 遅延読み込み

```svelte
<script>
  import { onMount } from 'svelte';
  
  let LazyComponent;
  
  onMount(async () => {
    // 動的インポートでコンポーネントを遅延読み込み
    const module = await import('./LazyComponent.svelte');
    LazyComponent = module.default;
  });
</script>

{#if LazyComponent}
  <svelte:component this={LazyComponent} />
{/if}
```

### 2. 画像の最適化

```svelte
<script>
  let imageLoaded = false;
</script>

<div class="image-container">
  {#if !imageLoaded}
    <div class="image-placeholder">読み込み中...</div>
  {/if}
  
  <img
    src={imageUrl}
    alt={altText}
    loading="lazy"
    on:load={() => imageLoaded = true}
    class:loaded={imageLoaded}
  />
</div>
```

## 次のステップ

フロントエンドの実装が完了したら、[第5章: 認証システム](05-authentication.md) に進んで、より詳細な認証機能を学びましょう。

## まとめ

この章では以下を学びました：

✅ Svelteコンポーネントの設計とアーキテクチャ  
✅ 状態管理とリアクティビティの活用  
✅ APIクライアントの実装と非同期処理  
✅ ユーザー認証UIの実装  
✅ ブログ投稿機能のUI実装  
✅ XSS対策などのフロントエンドセキュリティ  
✅ パフォーマンス最適化の手法