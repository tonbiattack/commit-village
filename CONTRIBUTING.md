# Contributing to Commit Village

Commit Village へ興味を持っていただきありがとうございます。
バグ報告・機能提案・ドキュメントの修正・コードの改善など、どんな形の貢献も歓迎します。

## はじめかた

1. リポジトリをフォークします。
2. `main` から作業ブランチを切ります（例: `feat/short-feature-name`）。
3. 変更を実装し、テストを追加・更新します。
4. ローカルで CI と同じチェックを通します。
5. 変更内容が分かる Pull Request を作成します。

大きめの変更（新しいゲーム要素、データベースのスキーマ変更、依存関係の追加など）は、
実装前に Issue で方針を相談してください。手戻りを減らすためです。

## 必要な環境

| ツール | バージョン |
| --- | --- |
| Node.js | 20 以上 |
| pnpm | 9 以上 |
| Rust | stable（`rustup`） |
| Tauri CLI | `pnpm tauri` 経由で利用 |

Windows では WebView2 ランタイムが必要です（Windows 11 は標準搭載）。

```powershell
pnpm install
pnpm tauri dev
```

## チェック

Pull Request の前に、次をすべて通してください（CI と同じ内容です）。

```powershell
pnpm exec tsc --noEmit      # 型チェック
pnpm test                   # フロントエンドのテスト
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo fmt --manifest-path src-tauri/Cargo.toml --check
pnpm build                  # フロントエンドのビルド
```

実トークンを使う同期テストは通常の `cargo test` では実行されません。
手元で確認する場合のみ、`COMMIT_VILLAGE_LIVE_TOKEN` を設定して `--ignored` を付けます。
**トークンをコミット・ログ出力しないでください。**

## コーディング方針

- 既存の構造・命名・スタイルに合わせてください。
- ゲームの状態は SQLite（`src-tauri/src/db.rs`）に保存し、読み取りは `views.rs` の組み立て関数に集約します。
- フロントエンドは `src/` 配下で、Vite + TypeScript + PixiJS です。
- ユーザーに見える文言は日本語を基本にします（英語の併記は任意）。
- 新しい設定を追加する場合は、`settings.rs` の許可リストとバリデーション、`set_settings` の検証テストも更新してください。
- 秘密情報（トークン、DB の中身、個人情報）をコード・テスト・スクリーンショットに含めないでください。

## コミットメッセージ

Conventional Commits に従います。

```
feat: add weekly recap card
fix: keep village visible after wake from sleep
docs: clarify fine-grained token scopes
test: cover placement clamping
```

Issue を閉じる場合は、本文に `Closes #123` を含めてください。

## Pull Request

- 変更の目的と、確認した内容（スクリーンショットがあると助かります）を書いてください。
- 破壊的変更やデータ移行がある場合は、その旨と影響を明記してください。
- レビュー指摘への対応は、追加コミットでも force-push でも構いません。
- マージは squash を基本とします。

## ライセンス

貢献いただいたコードは [MIT License](LICENSE) の下で公開されることに同意したものとみなします。
