# AI エージェント連携

Commit Village は、AI コーディングエージェントの「作業中 / 待機 / 休憩」を村人として表示できます。
このフォルダには、そのための小さなアダプター（連携スクリプト）が入っています。

## 仕組み

```
エージェント (Claude Code / DSH / OpenCode ...)
        │  フック or プラグイン
        ▼
integrations/agent-event.ps1  ── 1 行の JSON を追記 ──▶  %APPDATA%\dev.tonbiattack.commit-village\agent-events.jsonl
                                                              │  アプリが約 2 秒ごとに読む
                                                              ▼
                                                        村人として表示・保存
```

- イベントは**ローカルのファイルに 1 行ずつ追記するだけ**です。ネットワーク送信もトークンも不要です。
- アプリは読んだファイルを削除します。書き込みは追記なので、同時に複数のエージェントが書いても行が混ざりません。
- 同じ `agent` + `instance`（セッション）のイベントは同じ村人を更新します（`id` で重複を排除）。`instance` が違えば同じ名前でも別の村人になるため、並列セッションも見分けられます。
- `instance` が無い古いイベントは名前で1人の村人に対応します。初めて `instance` 付きイベントが届くと、その村人を引き継ぎます。
- 新しいイベントを受信していない村人は「未接続」、15 分以上届いていない村人は「応答なし」として薄く表示し、作業中には見せません。

## イベント形式

```json
{"id":"Claude Code::s-123::working::1765000000::ab12cd34","agent":"Claude Code","status":"working","instance":"s-123","repository":"owner/repo","at":1765000000}
```

| フィールド | 必須 | 内容 |
| --- | --- | --- |
| `id` | はい | イベントの一意な ID。重複排除に使う |
| `agent` | はい | 村人として表示する名前（例: `Claude Code`, `DSH`, `OpenCode`） |
| `status` | はい | `working` / `idle` / `resting` |
| `repository` | いいえ | `owner/repo`。一致する建物のそばに村人が現れる。省略時は村の中央 |
| `instance` | いいえ | セッションID（`session` / `sessionId` も可）。同じ名前の並列セッションを別々の村人として表示する |
| `at` | いいえ | Unix 秒。省略時はアプリの現在時刻。古い時刻のイベントは新しい状態を上書きしない |

## 使い方

### 1. 汎用（どのツールからでも）

```powershell
# 作業開始
pwsh -NoProfile -File integrations/agent-event.ps1 -Agent "MyBot" -Status working -Repository "owner/repo"

# 待機・休憩
pwsh -NoProfile -File integrations/agent-event.ps1 -Agent "MyBot" -Status idle
```

`-Status` は `working` / `idle` / `resting` のみです。`-SessionId` を分けると並列セッションを別の村人として扱えます。

### 2. Claude Code（フック）

`.claude/settings.json`（または `~/.claude/settings.json`）の `hooks` に
[`dsh/hooks.json`](dsh/hooks.json) の内容をマージしてください。
`$CLAUDE_PROJECT_DIR` が使えない環境では、`integrations/hook-bridge.ps1` の絶対パスに置き換えます。

`hook-bridge.ps1` は stdin の JSON から `session_id` と `cwd` だけを読み、
`cwd` の `origin` リモートから `owner/repo` を判定します。ペイロード全体は保存しません。

| フック | 状態 |
| --- | --- |
| `SessionStart` / `UserPromptSubmit` / `PreToolUse` / `PostToolUse` | `working` |
| `Stop` / `SubagentStop` / `Notification` | `idle` |
| `SessionEnd` | `resting` |

### 3. DeepSeek Harness（DSH）

DSH は Claude Code 互換のフックを**プラグイン**で提供しています（`dsh-hooks-claude-code`）。
このリポジトリには同梱していないため、次のどちらかが必要です。

- そのプラグインを有効にし、`hooks.json` に上の Claude Code 用の設定を書く（推奨）
- プラグインが無い場合は、DSH のターン開始・終了に合わせて `agent-event.ps1` を呼ぶラッパーを自分で用意する

**プラグイン無しでは DSH のフックは発火しません。** その場合は「自動連携できない」という制約を
理解したうえで、手動またはラッパー経由で使ってください。

### 4. OpenCode（プラグイン）

[`opencode/commit-village.js`](opencode/commit-village.js) を OpenCode のプラグインフォルダにコピーします。

```powershell
Copy-Item integrations\opencode\commit-village.js "$env:USERPROFILE\.config\opencode\plugin\commit-village.js"
```

OpenCode を再起動すると、`session.created` / `tool.execute.before` で `working`、
`session.idle` で `idle`、`session.error` / `session.deleted` で `resting` を送ります。
リポジトリはカレントディレクトリの `origin` から判定します。

### 5. その他のツール

Copilot CLI・Cursor・Aider などは汎用の `agent-event.ps1` を呼ぶだけで連携できます。
フック機構が無いツールは、シェルのプロンプト表示時（`PROMPT_COMMAND` など）に
`agent-event.ps1` を呼ぶのが簡単です。

## 並列セッション・異常終了・重複

- **並列**: `-SessionId`（Claude Code / DSH は自動で `session_id`）ごとに別の村人になります。
- **異常終了**: 終了フックが来なかった場合、`working` は 15 分で `idle` に戻ります。
  即座に `resting` にしたい場合は、ラッパーの `finally` で `resting` を送ってください。
- **重複**: 同じ `id` のイベントは 1 回だけ適用されます。再送しても二重になりません。
- **上限**: 1 回のポーリングで適用するのは最新 500 件までです。大量に書きすぎないでください。

## セキュリティ

- 書き込み先はローカルの `%APPDATA%\dev.tonbiattack.commit-village\agent-events.jsonl` のみです。
- フックのペイロードから使うのは `session_id` / `cwd` / フック名だけです。プロンプトや会話は保存しません。
- `repository` は `cwd` の `git remote get-url origin` から作ります。リモート URL に認証情報が含まれていても、
  `owner/repo` 以外は捨てます。

## テスト

```powershell
node --test integrations/opencode/commit-village.test.mjs   # OpenCode プラグイン
pwsh -File integrations/tests/adapters.ps1                  # PowerShell アダプター
```

## 制約

- 対応するのは「状態の通知」だけです。会話内容やトークン数は扱いません。
- DSH はフックプラグインが無いと自動連携できません（上記）。
- イベントファイルを直接編集する場合、1 行 1 JSON・UTF-8（BOM 無し）を守ってください。
- アプリが起動していない間のイベントは、次回起動時にまとめて処理されます（最新 500 件）。

## トークン利用量（任意）

対応アダプターが入出力トークン数を取得できる場合だけ、`-Tokens` で 1 ターン分の合計を渡せます。
保存されるのは数値だけで、プロンプト・応答・ファイル内容は書きません。未対応のツールは今まで通り動きます。

```powershell
pwsh -NoProfile -File integrations/agent-event.ps1 -Agent "MyBot" -Status working -Tokens 1240
```

`agent-events.jsonl` に直接書く場合は、`tokens` に数値、または
`{"input":1200,"output":300,"cacheRead":400}` のような内訳を書けます（合計されます）。
値は 1 イベントあたり 1,000 万までに丸め、負値や文字列は無視します。
村人は受け取った量に応じて金色の光を出し、「活動量」パネルに今日・今週の合計が出ます。
演出は設定の「トークン演出」で切れます。
