use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::error::{AppError, AppResult};

/// The bridge script is embedded so the installed app can set up hooks without
/// depending on the repository checkout being present.
const HOOK_BRIDGE: &str = include_str!("../../integrations/hook-bridge.ps1");
const OPENCODE_PLUGIN: &str = include_str!("../../integrations/opencode/commit-village.js");
const MARKER: &str = "hook-bridge.ps1";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentToolView {
    pub id: String,
    pub name: String,
    pub path: String,
    pub detected: bool,
    pub configured: bool,
    /// False when the tool has no safe automatic install (manual only).
    pub supported: bool,
    pub detail: String,
    pub backup: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentToolPreview {
    pub tool: String,
    pub path: String,
    pub before: String,
    pub after: String,
    pub changed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentToolTest {
    pub applied: bool,
    pub message: String,
}

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

/// Mirrors the data-folder resolution in `lib.rs` so views can scan tools
/// without threading the folder through every call site.
pub fn default_data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("COMMIT_VILLAGE_DATA_DIR") {
        if !dir.to_string_lossy().trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return PathBuf::from(appdata).join("dev.tonbiattack.commit-village");
    }
    std::env::temp_dir().join("commit-village")
}

fn claude_path() -> Option<PathBuf> {
    home().map(|dir| dir.join(".claude").join("settings.json"))
}

fn opencode_plugin_path() -> Option<PathBuf> {
    home().map(|dir| {
        dir.join(".config")
            .join("opencode")
            .join("plugin")
            .join("commit-village.js")
    })
}

fn dsh_dir() -> Option<PathBuf> {
    home().map(|dir| dir.join(".dsh"))
}

pub fn scan(data_dir: &Path) -> Vec<AgentToolView> {
    let mut tools = Vec::new();

    if let Some(path) = claude_path() {
        let detected = path.exists() || path.parent().map(Path::exists).unwrap_or(false);
        let configured = path
            .exists()
            .then(|| std::fs::read_to_string(&path).ok())
            .flatten()
            .map(|text| text.contains(MARKER))
            .unwrap_or(false);
        let backup = backup_path(&path).filter(|p| p.exists());
        tools.push(AgentToolView {
            id: "claude".into(),
            name: "Claude Code".into(),
            path: path.to_string_lossy().into_owned(),
            detected,
            configured,
            supported: true,
            detail: if configured {
                "フック設定済み".into()
            } else if detected {
                "設定ファイルあり・未接続".into()
            } else {
                "未検出（Claude Code を一度起動すると作成されます）".into()
            },
            backup: backup.map(|p| p.to_string_lossy().into_owned()),
        });
    }

    if let Some(path) = opencode_plugin_path() {
        let detected = path.parent().map(Path::exists).unwrap_or(false);
        let configured = path.exists();
        let backup = backup_path(&path).filter(|p| p.exists());
        let custom_data = std::env::var("COMMIT_VILLAGE_DATA_DIR")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .is_some();
        tools.push(AgentToolView {
            id: "opencode".into(),
            name: "OpenCode".into(),
            path: path.to_string_lossy().into_owned(),
            detected,
            configured,
            supported: !custom_data,
            detail: if custom_data {
                "カスタムデータフォルダでは手動設定が必要です".into()
            } else if configured {
                "プラグイン導入済み".into()
            } else if detected {
                "プラグインフォルダあり・未導入".into()
            } else {
                "未検出（OpenCode を起動すると作成されます）".into()
            },
            backup: backup.map(|p| p.to_string_lossy().into_owned()),
        });
    }

    if let Some(dir) = dsh_dir() {
        let detected = dir.exists();
        let hooks = dir.join("hooks.json");
        let configured = hooks
            .exists()
            .then(|| std::fs::read_to_string(&hooks).ok())
            .flatten()
            .map(|text| text.contains(MARKER))
            .unwrap_or(false);
        tools.push(AgentToolView {
            id: "dsh".into(),
            name: "DSH".into(),
            path: hooks.to_string_lossy().into_owned(),
            detected,
            configured,
            supported: false,
            detail: "手動設定: dsh-hooks-claude-code プラグインで integrations/dsh/hooks.json を読み込みます"
                .into(),
            backup: None,
        });
    }

    // Keep the "test" path visible even when no tool was detected: the inbox
    // itself always works.
    tools.push(AgentToolView {
        id: "test".into(),
        name: "接続テスト".into(),
        path: data_dir
            .join("agent-events.jsonl")
            .to_string_lossy()
            .into_owned(),
        detected: true,
        configured: false,
        supported: true,
        detail: "イベントを1件送り、村に反映されるか確認します".into(),
        backup: None,
    });
    tools
}

pub fn preview(tool: &str, data_dir: &Path) -> AppResult<AgentToolPreview> {
    match tool {
        "claude" => {
            let path =
                claude_path().ok_or_else(|| AppError::msg("ホームフォルダが見つかりません"))?;
            let before = std::fs::read_to_string(&path).unwrap_or_default();
            let after = with_claude_hooks(&before, data_dir)?;
            Ok(AgentToolPreview {
                tool: tool.into(),
                path: path.to_string_lossy().into_owned(),
                changed: before != after,
                before: if before.trim().is_empty() {
                    "(ファイルなし)".into()
                } else {
                    before
                },
                after,
            })
        }
        "opencode" => {
            let path = opencode_plugin_path()
                .ok_or_else(|| AppError::msg("ホームフォルダが見つかりません"))?;
            Ok(AgentToolPreview {
                tool: tool.into(),
                path: path.to_string_lossy().into_owned(),
                before: if path.exists() {
                    "既存のプラグインを上書きします（backup を作成）".into()
                } else {
                    "(プラグインなし)".into()
                },
                after: format!(
                    "Commit Village プラグイン ({} bytes) を配置",
                    OPENCODE_PLUGIN.len()
                ),
                changed: true,
            })
        }
        _ => Err(AppError::msg("このツールは自動設定に対応していません")),
    }
}

pub fn apply(tool: &str, data_dir: &Path) -> AppResult<AgentToolView> {
    match tool {
        "claude" => {
            let path =
                claude_path().ok_or_else(|| AppError::msg("ホームフォルダが見つかりません"))?;
            let before = std::fs::read_to_string(&path).unwrap_or_default();
            let after = with_claude_hooks(&before, data_dir)?;
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            backup(&path, &before)?;
            std::fs::write(&path, after)?;
            write_bridge(data_dir)?;
        }
        "opencode" => {
            if std::env::var("COMMIT_VILLAGE_DATA_DIR")
                .ok()
                .filter(|value| !value.trim().is_empty())
                .is_some()
            {
                return Err(AppError::msg(
                    "カスタムデータフォルダでは OpenCode を自動設定できません。integrations/README.md の手順を使ってください",
                ));
            }
            let path = opencode_plugin_path()
                .ok_or_else(|| AppError::msg("ホームフォルダが見つかりません"))?;
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let before = std::fs::read_to_string(&path).unwrap_or_default();
            backup(&path, &before)?;
            std::fs::write(&path, OPENCODE_PLUGIN)?;
        }
        _ => return Err(AppError::msg("このツールは自動設定に対応していません")),
    }
    scan(data_dir)
        .into_iter()
        .find(|view| view.id == tool)
        .ok_or_else(|| AppError::msg("ツールが見つかりません"))
}

pub fn revert(tool: &str, data_dir: &Path) -> AppResult<AgentToolView> {
    match tool {
        "claude" => {
            let path =
                claude_path().ok_or_else(|| AppError::msg("ホームフォルダが見つかりません"))?;
            if path.exists() {
                let before = std::fs::read_to_string(&path)?;
                let after = without_claude_hooks(&before)?;
                std::fs::write(&path, after)?;
            }
        }
        "opencode" => {
            let path = opencode_plugin_path()
                .ok_or_else(|| AppError::msg("ホームフォルダが見つかりません"))?;
            if path.exists() {
                std::fs::remove_file(&path)?;
            }
        }
        _ => return Err(AppError::msg("このツールは自動設定に対応していません")),
    }
    scan(data_dir)
        .into_iter()
        .find(|view| view.id == tool)
        .ok_or_else(|| AppError::msg("ツールが見つかりません"))
}

/// Appends one event to the inbox and applies it immediately, so the test
/// button observes the same path a real hook would use.
pub fn test_event(
    conn: &rusqlite::Connection,
    account: &str,
    data_dir: &Path,
    now: i64,
) -> AppResult<AgentToolTest> {
    let id = format!("setup-test-{now}-{}", std::process::id());
    let event = json!({
        "id": id,
        "agent": "接続テスト",
        "status": "idle",
        "at": now,
    });
    std::fs::create_dir_all(data_dir)?;
    let inbox = data_dir.join("agent-events.jsonl");
    let mut line = serde_json::to_string(&event)?;
    line.push('\n');
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&inbox)?;
    file.write_all(line.as_bytes())?;
    let applied = crate::agent_events::poll(conn, account, data_dir, now)? > 0;
    Ok(AgentToolTest {
        applied,
        message: if applied {
            "テストイベントを村に反映しました".into()
        } else {
            "イベントは届きましたが、まだ反映されていません".into()
        },
    })
}

fn write_bridge(data_dir: &Path) -> AppResult<()> {
    let dir = data_dir.join("integrations");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("hook-bridge.ps1"), HOOK_BRIDGE)?;
    Ok(())
}

fn hook_command(data_dir: &Path, event: &str) -> String {
    format!(
        "powershell -NoProfile -ExecutionPolicy Bypass -File \"{}\" {} -Agent \"Claude Code\" -DataDir \"{}\"",
        data_dir.join("integrations").join("hook-bridge.ps1").display(),
        event,
        data_dir.display()
    )
}

fn with_claude_hooks(text: &str, data_dir: &Path) -> AppResult<String> {
    let mut root = parse_root(text)?;
    let object = root
        .as_object_mut()
        .ok_or_else(|| AppError::msg("settings.json の形式が想定と違います"))?;
    let hooks = object
        .entry("hooks")
        .or_insert_with(|| Value::Object(Map::new()));
    let hooks = hooks
        .as_object_mut()
        .ok_or_else(|| AppError::msg("settings.json の hooks がオブジェクトではありません"))?;

    // The bridge path is embedded in the command. When a previous install used
    // another data folder, replace the command instead of adding a duplicate.
    for event in [
        "SessionStart",
        "UserPromptSubmit",
        "PreToolUse",
        "PostToolUse",
        "Stop",
        "SessionEnd",
    ] {
        let entry = hooks
            .entry(event)
            .or_insert_with(|| Value::Array(Vec::new()));
        let Some(list) = entry.as_array_mut() else {
            continue;
        };
        list.retain(|value| !command_mentions_marker(value));
        let command = hook_command(data_dir, event);
        let mut hook = Map::new();
        hook.insert("type".into(), Value::String("command".into()));
        hook.insert("command".into(), Value::String(command));
        let mut matcher = Map::new();
        if matches!(event, "PreToolUse" | "PostToolUse") {
            matcher.insert("matcher".into(), Value::String("*".into()));
        }
        matcher.insert("hooks".into(), Value::Array(vec![Value::Object(hook)]));
        list.push(Value::Object(matcher));
    }
    pretty(&root)
}

fn without_claude_hooks(text: &str) -> AppResult<String> {
    let mut root = parse_root(text)?;
    if let Some(hooks) = root.get_mut("hooks").and_then(Value::as_object_mut) {
        for value in hooks.values_mut() {
            if let Some(list) = value.as_array_mut() {
                list.retain(|entry| !command_mentions_marker(entry));
            }
        }
        hooks.retain(|_, value| {
            value
                .as_array()
                .map(|list| !list.is_empty())
                .unwrap_or(true)
        });
    }
    pretty(&root)
}

fn command_mentions_marker(entry: &Value) -> bool {
    entry
        .get("hooks")
        .and_then(Value::as_array)
        .map(|hooks| {
            hooks.iter().any(|hook| {
                hook.get("command")
                    .and_then(Value::as_str)
                    .map(|command| command.contains(MARKER))
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

fn parse_root(text: &str) -> AppResult<Value> {
    if text.trim().is_empty() {
        return Ok(Value::Object(Map::new()));
    }
    let root: Value = serde_json::from_str(text)
        .map_err(|_| AppError::msg("settings.json を JSON として読めませんでした"))?;
    if !root.is_object() {
        return Err(AppError::msg(
            "settings.json のルートがオブジェクトではありません",
        ));
    }
    Ok(root)
}

fn pretty(value: &Value) -> AppResult<String> {
    let mut text = serde_json::to_string_pretty(value)?;
    text.push('\n');
    Ok(text)
}

fn backup_path(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    Some(path.with_file_name(format!("{name}.commit-village.bak")))
}

fn backup(path: &Path, contents: &str) -> AppResult<()> {
    if let Some(backup) = backup_path(path) {
        if !backup.exists() {
            std::fs::write(backup, contents)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_hooks_are_added_without_losing_existing_settings() {
        let before = r#"{
  "theme": "dark",
  "hooks": { "Stop": [ { "hooks": [ { "type": "command", "command": "existing.ps1" } ] } ] }
}"#;
        let after = with_claude_hooks(before, Path::new("C:/data")).unwrap();
        assert!(after.contains("\"theme\": \"dark\""));
        assert!(after.contains("existing.ps1"));
        assert!(after.contains(MARKER));
        assert_eq!(after.matches(MARKER).count(), 6);
        // Idempotent: applying twice does not duplicate entries.
        let twice = with_claude_hooks(&after, Path::new("C:/data")).unwrap();
        assert_eq!(twice, after);
    }

    #[test]
    fn revert_removes_only_our_hooks() {
        let before =
            r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"existing.ps1"}]}]}}"#;
        let applied = with_claude_hooks(before, Path::new("C:/data")).unwrap();
        let reverted = without_claude_hooks(&applied).unwrap();
        assert!(reverted.contains("existing.ps1"));
        assert!(!reverted.contains(MARKER));
    }

    #[test]
    fn claude_apply_creates_settings_when_missing() {
        let after = with_claude_hooks("", Path::new("C:/data")).unwrap();
        assert!(after.contains("\"hooks\""));
        assert!(after.contains(MARKER));
        let reverted = without_claude_hooks(&after).unwrap();
        assert!(!reverted.contains(MARKER));
    }
}
