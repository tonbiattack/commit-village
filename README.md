# Commit Village

GitHub のコミットで小さな村が育つ、Windows デスクトップ常駐アプリ。

![村のストリップ](docs/screenshots/strip.png)

## これは何か

Commit Village は、デスクトップの下端に常駐するピクセルアートの村です。
GitHub のアクティビティ（コミット、Pull Request、Issue、リリース）がゴールドになり、
村人たちの家や風車、噴水が増えていきます。

- **開発の積み重ねが村になる** — コミットだけでなく、マージされた PR、完了した Issue、リリースもゴールドになります
- **作業を邪魔しない** — ボーダーレスの細いストリップ。クリックを透過でき、必要なときだけパネルを開きます
- **公開範囲を選べる** — 公開リポジトリのみ／プライベートも含む。ローカルに保存する情報は最小限です

## 主な機能

| 機能 | 説明 |
| --- | --- |
| 常駐ストリップ | 画面下端に固定。ドラッグで移動、トレイメニューから表示／非表示 |
| 村の成長 | 選択したリポジトリごとに家が建ち、コミット数に応じてレベルアップ。言語ごとに屋根の色が変わる |
| 実績 | 「100 コミット」「PR を 10 回マージ」など 12 種類。達成するとゴールド報酬 |
| 次のレベル表示 | ストリップ中央に「つぎのレベルまで 42 コミット」を常時表示。いま伸ばすべき家が分かる |
| 連続ログイン | 毎日開くと 25 G × 連続日数（最大 7 日分）。1 日 1 回だけ |
| 装飾 | ゴールドで街灯・ベンチ・記念樹・井戸・噴水・記念像を購入。1 つごとに生産 +5%（最大 +35%） |
| ゴールド | コミット +10 / マージ済み PR +50 / 完了 Issue +30 / リリース +200 |
| オフライン生産 | 建物のレベルに応じてゴールドが貯まる。最大 24 時間分を遡って獲得 |
| レベルアップ演出 | 家の上にきらめきが舞い、効果音が鳴る。実績解除は金色の演出 |
| 活動量パネル | 今日／今週／今月／全期間のコミット数、直近 7 日の推移、実績の進捗 |
| マスクモード | スクリーンショット用にユーザー名・リポジトリ名をぼかす |
| デモモード | 実データに触れず、サンプルの村とゴールドで UI を試せる |
| 低負荷モード | アニメーションを止め、フレームレートを抑える |
| クリック透過 | 村の上をクリックしても下のアプリが操作できる（設定で切替） |

## 動作環境

- Windows 10 / 11（64-bit）
- WebView2 ランタイム（Windows 11 は標準搭載、Windows 10 は Microsoft Edge の更新で導入済みのことが多い）
- インターネット接続（同期時のみ）

## セットアップ

1. [Releases](https://github.com/tonbiattack/commit-village/releases) から `commit-village_x.y.z_x64-setup.exe` をダウンロードして実行します。
2. 起動すると右下に村が現れます。初回は設定パネルが開きます。
3. GitHub の Personal Access Token（classic）を貼り付けます。

### 必要なトークンスコープ

| スコープ | 用途 |
| --- | --- |
| `public_repo` | 公開リポジトリの読み取り（プライベートも含める場合は `repo`） |
| `read:user` | 自分のログイン名とコントリビューションの取得 |

トークンは Windows Credential Manager に保存され、DB には保存されません。
「トークンを削除」で即座に消せます。

## 使い方

- **ストリップをドラッグ** — 画面下端の好きな位置へ移動
- **建物をクリック** — そのリポジトリの記録（レベル、累計コミット、しきい値、公開範囲）を表示
- **右クリック** — 設定パネルを開く
- **トレイアイコン** — 表示／隠す、今すぐ同期、クリック操作の切替、終了
- **`Esc`** — パネルを閉じる

## スクリーンショット

| 設定パネル | 建物の記録 |
| --- | --- |
| ![設定パネル](docs/screenshots/panel.png) | ![建物の記録](docs/screenshots/building.png) |

![実績と進捗](docs/screenshots/achievements.png)

## 開発

### 必要なもの

- Node.js 22 以上 + pnpm 9 以上
- Rust 1.77 以上（stable、MSVC ツールチェーン）
- Visual Studio Build Tools（C++ ワークロード）

### コマンド

```powershell
pnpm install
pnpm dev            # Vite 開発サーバーのみ
pnpm tauri dev      # Tauri アプリとして起動（推奨）
pnpm build          # TypeScript 型チェック + フロントエンドビルド
pnpm test           # Vitest
pnpm tauri build    # インストーラーの作成
```

Rust 側のテスト:

```powershell
cd src-tauri
cargo test
```

### アーキテクチャ

```text
src/                 TypeScript フロントエンド
  village.ts         PixiJS の村レンダラー（決定論的な配置・アニメーション）
  panels.ts          設定／統計／建物パネル（DOM 構築、innerHTML 不使用）
  api.ts             Tauri コマンドのラッパー
src-tauri/           Rust バックエンド
  github.rs          GitHub REST API クライアント（レート制限・ETag 対応）
  sync.rs            同期パイプライン（リポジトリ → イベント → ゴールド）
  game.rs            ゲームルール（報酬・レベル・オフライン生産）
  achievements.rs    実績・連続ログイン・装飾ボーナス
  db.rs              SQLite スキーマとマイグレーション
  secrets.rs         Windows Credential Manager 連携
  panel.rs           下端固定ウィンドウのジオメトリ
```

### 遊びのループ

1. コミットすると村にゴールドが入る（家がレベルアップすると生産レートも上がる）
2. ストリップ中央の「つぎのレベルまで」を目標に、自然とコードを書く
3. 貯めたゴールドで装飾を買うと生産 +5%。さらに次の実績に近づく
4. 実績と連続ログインが、短期的な目標と毎日開く理由をつくる

演出は「気持ちよさ」を優先しています。レベルアップのきらめき、実績解除の金色の粒、
操作音は WebAudio で生成し、外部アセットを持ちません（設定でオフにできます）。

### SQLite について

Windows 同梱の `winsqlite3.dll` にリンクします（`rusqlite` の `in_gecko` 機能）。
C コンパイラを必要とせず、インストーラーも小さくなります。

### デモモードでの起動

```powershell
$env:COMMIT_VILLAGE_DEMO = "1"
$env:COMMIT_VILLAGE_DATA_DIR = "$pwd\.demo-data"
pnpm tauri dev
```

`COMMIT_VILLAGE_DATA_DIR` を指定すると、そのディレクトリに DB を作ります（実データと分離）。

## テスト

- `cargo test` — 報酬計算、しきい値、オフライン上限、イベント重複排除、レベルアップ、同期のブランチ処理、レート制限、DB マイグレーション、実績・連続ログイン・装飾ボーナス
- `pnpm test` — 数値・時間・ラベルのフォーマット

実 GitHub への同期は、トークンを環境変数に入れて手動で確認できます（通常のテストでは実行されません）。

```powershell
$env:COMMIT_VILLAGE_LIVE_TOKEN = (gh auth token)
cargo test --manifest-path src-tauri\Cargo.toml live_github -- --ignored --nocapture
```

## プライバシー

- GitHub API へ送るのは認証トークンと通常の GET リクエストのみ
- 取得したデータはローカルの SQLite（`%APPDATA%\dev.tonbiattack.commit-village\commit-village.db`）に保存
- トークンは OS の資格情報ストアに保存
- テレメトリ・クラッシュレポートの送信はありません

## アンインストール

1. 設定パネルの「ローカルデータを削除」を実行
2. Windows の「アプリと機能」から Commit Village を削除
3. 残っている場合は `%APPDATA%\dev.tonbiattack.commit-village` を削除

## ライセンス

[MIT](LICENSE)
