# Commit Village

[![CI](https://github.com/tonbiattack/commit-village/actions/workflows/ci.yml/badge.svg)](https://github.com/tonbiattack/commit-village/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Release](https://img.shields.io/github/v/release/tonbiattack/commit-village)](https://github.com/tonbiattack/commit-village/releases)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D6.svg)](#動作環境)
[![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB.svg)](https://tauri.app)

> A pixel-art village that grows with your GitHub activity — a desktop companion for Windows.

GitHub のコミットで小さな村が育つ、Windows デスクトップ常駐アプリ。
エディタやターミナルの邪魔をしない細いストリップで、開発の積み重ねが家・風車・噴水になっていきます。

> このアプリの考え方や設計の背景は [docs/CONCEPT.md](docs/CONCEPT.md) にまとめています。
> 配布方法（Steam か GitHub Releases か）の検討は [docs/STEAM.md](docs/STEAM.md) にまとめています。
> 初めて触る場合は、こちらから読むと全体像がつかめます。

![村のストリップ](docs/screenshots/strip.png)

## これは何か

Commit Village は、デスクトップの下端に常駐するピクセルアートの村です。
GitHub のアクティビティ（コミット、Pull Request、Issue、リリース）がゴールドになり、
村人たちの家や風車、噴水が増えていきます。

- **開発の積み重ねが村になる** — コミットだけでなく、マージされた PR、完了した Issue、リリースもゴールドになります
- **見た目でわかる成長** — Lv1〜2 は小屋、Lv3〜5 は二階家、Lv6〜8 は塔屋、Lv9 以上は城。レベルに応じて窓・旗・夜の灯りが増え、レベルアップ時は家が跳ねて光ります
- **作業を邪魔しない** — ボーダーレスの細いストリップ。クリックを透過でき、必要なときだけパネルを開きます
- **公開範囲を選べる** — 公開リポジトリのみ／プライベートも含む。ローカルに保存する情報は最小限です

## 主な機能

| 機能 | 説明 |
| --- | --- |
| 常駐ストリップ | 画面下端に固定。ドラッグで移動、トレイメニューから表示／非表示 |
| 村の成長 | 選択したリポジトリごとに家が建ち、コミット数に応じてレベルアップ。言語ごとに屋根の色が変わる |
| 複数の村 | リポジトリを村ごとに分けて表示。切り替えるとその村の建物と村人だけが並び、ゴールド・履歴・実績は共通。村の追加・改名・削除とリポジトリの割り当てができる |
| 過去の取り込み | 設定パネルから 30日／90日／365日 を選んで、過去のコミットをまとめて取り込む。取り込み済みのコミットは二重に数えない |
| クエスト | デイリー（3コミット・PR 1件）とウィークリー（10コミット・Issue 1件）の目標を、実際の活動だけで進める。期間はローカル日付と月曜始まりの週で区切り、報酬は期間ごとに一度だけ受け取れる |
| 通知 | レベルアップ・クエスト達成・デイリーボーナスを Windows の通知で知らせる。設定パネルで「まとめて／重要のみ／オフ」のプリセットと、種類ごとのオン／オフを選べる。トレイアイコンの左クリックで活動量パネルを開く |
| 村人図鑑 | 8 人のレア村人を集める。通算コミット・建物レベル・実績・転生が条件のほか、同期すると 1 日 3% で旅人が立ち寄る。未解放でも条件がヒントで見える |
| 段階的発展 | 追跡コミットの累計で 集落 → 村（100）→ 町（1,000）→ 都市（5,000）→ 大都市（20,000）→ 巨大都市（50,000）。HUD の「建物」に現在の段階が出て、遠景のシルエットが増える |
| 転生と名声 | 累計 5,000 コミットごとに任意で転生できる。ゴールドと装飾をリセットして名声を得ると、名声 1 につき生産 +5% が永続で加わる。コミット・実績・記録は残る |
| 新規リポジトリ検出 | 同期で見つかった未追跡リポジトリを HUD の「+N 新しいリポジトリ」で通知し、設定パネルから追加すると村に家が建つ |
| 記念施設 | 追跡コミットの累計 500 / 2,000 / 5,000 で 図書館・天文台・城 が遠景に建つ。設定パネルに建設状況を表示 |
| 建物の種類 | 言語と名前に合わせて 住宅・工房・商店・遊技場 の外観を自動で選ぶ。設定パネルで 1 棟ずつ手動指定もできる |
| 建物の進化 | Lv3 と Lv6 で建物の進化先を 2 択から選べる。安い分岐は生産 +5〜12%、高い分岐は +9〜18% で、ゴールドを使う。選択は取り消せない |
| 実績 | 「100 コミット」「30 日連続」など 35 種類（コミット数・建物数・PR・Issue・リリース・言語・装飾・連続日数・村・AIエージェント・レア村人・転生・施設・クエスト）。達成するとゴールド報酬 |
| 次のレベル表示 | ストリップ中央に「つぎのレベルまで 42 コミット」を常時表示。いま伸ばすべき家が分かる |
| 連続ログイン | 毎日開くと 25 G × 連続日数（最大 7 日分）。1 日 1 回だけ |
| 装飾 | ゴールドで街灯・ベンチ・記念樹・井戸・噴水・記念像を購入。1 つごとに生産 +5%（最大 +35%） |
| 施設強化 | 図書館・工房・市場を各 Lv5 まで強化。1 Lv ごとに生産 +3%、費用は 400G から倍々。残高不足・最大レベルは購入できない |
| ゴールド | コミット +10 / マージ済み PR +50 / 完了 Issue +30 / リリース +200 |
| オフライン生産 | 建物のレベルに応じてゴールドが貯まる。最大 24 時間分を遡って獲得 |
| レベルアップ演出 | 家の上にきらめきが舞い、効果音が鳴る。実績解除は金色の演出 |
| 季節と時間帯 | 朝・昼・夕・夜で空と明かりが変わり、春夏秋冬で草・木の色と雪が変わる |
| 村の外側 | 右端に「新しい区画」と霧の区画が並ぶ。言語の種類が増えると区画が開き、家が建つと霧が晴れて地面が見える |
| 季節の収集 | 春夏秋冬それぞれの実りが村の右端に現れ、1日1つ集められる（1個 +60G）。集めた数は記録され、季節は設定で固定もできる |
| 土地 | 村の右端の区画をゴールドで購入できる。1 区画 600G から 1.6 倍ずつ、最大 4 区画。買った区画は開いた土地として並び、霧は晴れる |
| 活動アニメーション | コミットで作業員が現れてハンマーを振り、PR マージでリボン、Issue 完了でチェック、リリースで紙吹雪。直近の活動を最大3件まで再生 |
| 活動量パネル | 今日／今週／今月／全期間のコミット数、直近 7 日の推移、実績の進捗 |
| 成長の記録 | 毎日の村のスナップショットからゴールドとコミットの推移をスパークラインで表示。直近 14 日分をタイムラプス再生できる |
| 景観 | 時間帯・季節・天候を設定から固定できる（自動は端末の時刻と季節に追従）。雨・雪はパーティクルで表現し、低電力モードでは止まる |
| 村の配置 | 建物と装飾をドラッグで移動でき、位置は保存される。「配置を自動に戻す」で初期配置へ |
| AIエージェント | 名前と状態（作業中・休憩中・待機）を登録して村人として表示。リポジトリに割り当てると家の前に立ちます。作業中は小さな光、休憩中は「z」、作業が終わると小さな光の粒が上がります。活動量が多い村人ほど光が頻繁に出ます（並列数が多いときと低負荷モードでは控えめになります）。ローカルファイルのイベントで外部ツールから自動更新もできます。外部送信はありません |
| 活動量 | AIエージェントごとに、作業中だった時間（今日・今週）と作業完了の回数、直近7日の推移を表示。状態の切り替えから集計し、30分を超える空白は作業時間に数えません |
| トークン演出（任意） | 連携ツールが報告したトークン利用量に応じて、村人が金色の光を出す。未対応ツールは従来通り。量は「活動量」パネルに表示し、設定で演出を切れる |
| ローカルリポジトリ検出 | GitHub の origin を持つ Git フォルダをユーザーフォルダから探し、追跡対象に追加できる（読み取りのみ。深さ3階層・最大500件） |
| ローカルGit | 登録したフォルダのコミットを約2秒で反映（未pushでも可）。読み取り専用で監視し、push後のGitHub同期とはSHAで重複排除。割り当てたリポジトリにだけ報酬 |
| 絵葉書 | 村のスクリーンショットに、段階・季節・日付・建物数・累計コミット・ゴールドを添えた PNG を保存（Pictures、またはアプリのデータフォルダ）。同じ内容の説明文をコピーして SNS に貼れる |
| マスクモード | スクリーンショット用にユーザー名・リポジトリ名をぼかす |
| PR リンク | コミットメッセージの `(#123)` やマージコミットから関連PRを拾い、建物パネルから GitHub で開ける |
| CSV 書き出し | 取得済みのコミット一覧を、日時・リポジトリ・SHA・メッセージ・ブランチ・報酬対象で CSV に保存（Excel で開ける UTF-8 BOM 付き） |
| 公開用スナップショット | 村のようすを、トークン・ローカルパス・非公開リポジトリ名を含まない JSON に保存。`docs/viewer.html` に読み込ませると静的なページとして村を表示できる |
| デモモード | 実データに触れず、サンプルの村とゴールドで UI を試せる |
| ゲームバランス | 「標準」と「大量AI活動」を切り替え。後者はレベルしきい値が 4 倍で、ゴールド・装飾・履歴はそのままにレベルだけ再計算する |
| 低負荷モード | アニメーションを止め、フレームレートを抑える |
| クリック透過 | 村の上をクリックしても下のアプリが操作できる（設定で切替） |

### AIエージェントをローカルイベントで連携する

設定パネルでの登録に加えて、データフォルダの `agent-events.jsonl` に 1 行 1 JSON を追記すると、約 2 秒以内に村人へ反映されます。ソケットや認証なしで、外部ツールから状態を送れます。

設定パネルの「AI ツール連携」から、対応ツールの検出・設定の確認（差分プレビュー）・設定／解除・接続テストまでを UI で行えます。設定ファイルは書き換える前に `*.commit-village.bak` へバックアップされ、解除しても既存の設定は残ります。

- **Claude Code**: `~/.claude/settings.json` に 6 種類のフック（SessionStart / UserPromptSubmit / PreToolUse / PostToolUse / Stop / SessionEnd）を追加。ブリッジはデータフォルダの `integrations/hook-bridge.ps1` に自動で書き出されます。
- **OpenCode**: プラグインフォルダ（`~/.config/opencode/plugin/`）へ `commit-village.js` を配置。カスタムデータフォルダを使っている場合は手動設定です。
- **DSH**: 自動設定には未対応です。`integrations/dsh/hooks.json` を `dsh-hooks-claude-code` プラグインで読み込ませてください。
- **接続テスト**: テストイベントを 1 件送り、村に反映されるかその場で確認できます。

- **Claude Code / DSH**: `integrations/dsh/hooks.json` のフック設定（DSH は Claude Code 互換フックのプラグインが必要）
- **OpenCode**: `integrations/opencode/commit-village.js` をプラグインフォルダへコピー
- **その他**: `integrations/agent-event.ps1` を任意のタイミングで呼ぶ

導入手順・制約・セキュリティの詳細は **[integrations/README.md](integrations/README.md)** にまとめています。

```powershell
# 同梱のエミッタ（データフォルダは COMMIT_VILLAGE_DATA_DIR、なければ %APPDATA%\dev.tonbiattack.commit-village）
.\integrations\agent-event.ps1 -Agent Claude -Status working -Repository tonbiattack/commit-village
```

形式は次のとおりです。

```json
{"id":"一意なID","agent":"Claude","repository":"owner/name","status":"working","at":1700000000}
```

- `status` は `working` / `idle` / `resting`。それ以外の値は受け付けず、村人には「不明」と表示されます。
- `id` が同じイベントは二重に適用されません。処理済みの行はファイルから消えます。
- `working` のまま 15 分イベントが届かないエージェントは自動で `idle` になります。
- `agent` が未登録なら村人を新規作成し、`repository` は既存リポジトリにだけ割り当てます。
- 外部に公開するポートはありません。ファイルはローカルのプレーンテキストです。

### ローカルGitを監視する

設定パネルの「ローカルGit」でフォルダを登録すると、そのフォルダの新しいコミットが数秒以内に村へ反映されます。push前のコミットも対象です。

- 監視は `git log` / `git rev-parse` の読み取りだけで、ファイルを変更しません。約2秒間隔で確認します。
- 反映したいリポジトリを選んで割り当ててください。割り当てなしのフォルダは記録だけで、ゴールドやレベルには影響しません。
- 同じコミットは SHA で一度しか数えません。push 後に GitHub 同期が同じコミットを取得しても二重付与されません。
- worktree はフォルダごとに登録します。WSL のリポジトリは Windows から見えるパス（例: `\\wsl$\Ubuntu\home\me\repo`）を指定します。
- 履歴の書き換え（rebase / amend / force push）では、前回確認より後に作られたコミットだけを新規として扱います。
- 監視を止めている間に進んだコミットは、再開後の確認でまとめて反映されます。

## 動作環境

- Windows 10 / 11（64-bit）
- WebView2 ランタイム（Windows 11 は標準搭載、Windows 10 は Microsoft Edge の更新で導入済みのことが多い）
- インターネット接続（同期時のみ）

## セットアップ

1. [Releases](https://github.com/tonbiattack/commit-village/releases) から `*_x64-setup.exe` をダウンロードして実行します。
2. インストール後は **スタートメニューの「Commit Village」** から起動します（デスクトップ右下に村が現れます）。初回は設定パネルが開きます。
3. GitHub の Personal Access Token を貼り付けます（Fine-grained PAT 推奨）。
4. 2 回目以降はスタートメニュー、またはトレイアイコンから起動できます。終了はトレイメニューの「終了」。

### GitHub トークンの権限

Commit Village は **読み取りだけ** で動きます。書き込み権限は不要です。

| 見たい範囲 | Fine-grained PAT | Classic PAT |
| --- | --- | --- |
| 公開リポジトリのみ | リポジトリを選択し、**Contents: Read** / **Pull requests: Read** / **Issues: Read**（Metadata: Read は自動付与） | スコープなし（`read:user` は任意） |
| プライベートも含む | 上記に加えて対象リポジトリを選択 | `repo`（**書き込み権限を含む**） |

使用する API と必要権限:

| API | 用途 | Fine-grained |
| --- | --- | --- |
| `GET /user` | ログイン名・アバター | Metadata: Read |
| `GET /user/repos` | リポジトリ一覧 | Metadata: Read |
| `GET /repos/{owner}/{repo}` | 既定ブランチ・言語 | Metadata: Read |
| `GET /repos/{owner}/{repo}/branches` | ブランチ一覧 | Contents: Read |
| `GET /repos/{owner}/{repo}/commits` | コミット | Contents: Read |
| `GET /repos/{owner}/{repo}/pulls` | マージ済み PR | Pull requests: Read |
| `GET /repos/{owner}/{repo}/pulls/{number}/commits` | PR 内コミット | Pull requests: Read + Contents: Read |
| `GET /repos/{owner}/{repo}/issues` | クローズ済み Issue | Issues: Read |
| `GET /repos/{owner}/{repo}/releases` | リリース | Contents: Read |

- 認証済みリクエストの上限は **5,000 回/時**。同期はリポジトリ数・ブランチ数・ページ数を設定で制限します。
- Classic PAT では `X-OAuth-Scopes` を読んで書き込み権限（`repo` など）を検出し、設定パネルに警告を出します。
- Fine-grained PAT はスコープを返さないため、付与内容は GitHub の設定画面で確認してください。設定パネルの「権限を再チェック」で `/user` への疎通と種類を再確認できます。
- 権限不足のときは 403/404 のエラーメッセージに必要な権限を表示します。

トークンは Windows Credential Manager に保存され、DB には保存されません。
「接続を解除」で即座に消せます。

## 使い方

- **ストリップをドラッグ** — 画面下端の好きな位置へ移動
- **建物をクリック** — そのリポジトリの記録（レベル、累計コミット、しきい値、公開範囲）を表示
- **右クリック** — 設定パネルを開く
- **トレイアイコン** — 左クリックで活動量パネル、右クリックで表示／隠す、今すぐ同期、クリック操作の切替、終了
- **`Esc`** — パネルを閉じる
- **過去の取り込み** — 設定パネルの「過去の取り込み」で期間を選んで実行。途中経過は進捗バーに表示され、レート制限に当たった場合はエラーで止まる
- **村人図鑑** — 設定パネルの「村人図鑑」に、条件を満たした村人が並ぶ。解放済みの村人は村の中を歩き、クリックすると名前が見られる

## スクリーンショット

| 設定パネル | 建物の記録 |
| --- | --- |
| ![設定パネル](docs/screenshots/panel.png) | ![建物の記録](docs/screenshots/building.png) |

![実績と進捗](docs/screenshots/achievements.png)

成長段階の比較（上: 昼、下: 夜）。Lv1〜10 を同じ画角で並べています。

![成長段階（昼）](docs/screenshots/house-tiers-day.png)

![成長段階（夜）](docs/screenshots/house-tiers-night.png)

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
pnpm exec vite --open /growth.html  # 家の成長段階を並べた確認用シート（?phase=night で夜）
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

- `cargo test` — 報酬計算、配置の保存と復元、しきい値、オフライン上限、イベント重複排除、レベルアップ、同期、土地購入の価格階段と上限、レート制限、DB マイグレーション、実績・連続ログイン・装飾ボーナス、履歴スナップショット、景観設定の検証、AIエージェントの登録・検証、ローカルイベントの解析・重複排除・タイムアウト、日次スナップショット・画像デコード、転生の境界と名声ボーナス、施設強化の費用・上限・残高、村の作成・改名・削除・リポジトリ割り当て、過去の取り込みの期間・重複排除・進捗、レア村人の解放条件・抽選の決定性・永続化、村人の活動量の減衰と上限、クエストの期間境界と報酬の二重受領防止、ローカルGitの新規コミット検出・重複排除・未割り当て時の非報酬・リモートURLの解析とフォルダ探索、通知の重複抑止、実績カタログの一意性と拡張項目、建物の進化の Lv ゲート・二重選択・生産レート反映、季節の収集の1日1回制限、エージェントの作業時間の集計と上限、公開用スナップショットの匿名化と合計値、AIエージェントのトークン利用量の読み取り・上限・集計
- `cargo test` — バックアップの作成・世代管理、CSV のエスケープと書き出し、クエスト、進化、土地、季節、通知、連携など
- `pnpm test` — 数値・時間・ラベルのフォーマット、成長スパークライン、景観の解決（時間帯・季節・天候）、段階と転生、村人の演出ルール（状態・活動量・完了時の演出）、共有用の絵葉書と説明文
- `pnpm test:integrations` / `pwsh -File integrations/tests/adapters.ps1` — AI エージェント連携アダプターのイベント形式・フック変換

実 GitHub への同期は、トークンを環境変数に入れて手動で確認できます（通常のテストでは実行されません）。

```powershell
$env:COMMIT_VILLAGE_LIVE_TOKEN = (gh auth token)
cargo test --manifest-path src-tauri\Cargo.toml live_github -- --ignored --nocapture
```

## バックアップと復元

村のデータは SQLite 1ファイルです。設定の「データ」から自動バックアップを有効にすると、
起動時と日付が変わったタイミングで `backups/` に1日1回のコピーを作り、直近7世代だけ残します。

- 保存先: 既定はデータフォルダ内の `backups/`。設定から任意のフォルダに変更できます
- 手動: 「今すぐバックアップ」で、その日のコピーを上書きして保存します
- 復元: アプリを終了し、`%APPDATA%\dev.tonbiattack.commit-village\commit-village.db` を
  バックアップファイルで置き換えてから起動します（置き換え前に現在のDBも退避してください）

## プライバシー

- GitHub API へ送るのは認証トークンと通常の GET リクエストのみ
- 取得したデータはローカルの SQLite（`%APPDATA%\dev.tonbiattack.commit-village\commit-village.db`）に保存
- トークンは OS の資格情報ストアに保存
- テレメトリ・クラッシュレポートの送信はありません

## アンインストール

1. 設定パネルの「ローカルデータを削除」を実行
2. Windows の「アプリと機能」から Commit Village を削除
3. 残っている場合は `%APPDATA%\dev.tonbiattack.commit-village` を削除

## コントリビュート

Issue・Pull Request を歓迎します。開発の流れは [CONTRIBUTING.md](CONTRIBUTING.md) を参照してください。

- バグ報告・機能要望は [Issues](https://github.com/tonbiattack/commit-village/issues) へ
- 大きめの変更は、先に Issue で方針を相談してください
- テスト（`cargo test` / `pnpm test`）と `cargo clippy --all-targets -- -D warnings` を通してから PR を送ってください
- コミットメッセージは Conventional Commits（`feat:`, `fix:`, `docs:` …）に従います

## ロードマップ

実装済みの機能と今後の候補は [Issues](https://github.com/tonbiattack/commit-village/issues?q=is%3Aissue) で管理しています。
初期リリース（v0.1.0）では、村の成長・ステージ発展・レア建造物・配置カスタマイズ・昼夜と季節・成長の記録・
AI エージェントの村人表示までを実装しました。

## ライセンス

[MIT](LICENSE) — Copyright (c) 2026 tonbiattack

建物・村人・背景・エフェクトはすべて PixiJS の図形描画で生成しており、外部の画像素材やフォントファイルは同梱していません。文字は OS のシステムフォント（Segoe UI / Yu Gothic UI など）を使用します。



