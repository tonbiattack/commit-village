<#
.SYNOPSIS
  Bridges Claude Code / DeepSeek Harness hook events to a Commit Village event.

.DESCRIPTION
  Reads the hook payload from stdin, maps the hook name to a villager state and
  appends one line to the inbox. The payload is only used for `session_id`,
  `cwd` and `hook_event_name`; it is never stored or sent anywhere else.

  Hook name -> state:
    SessionStart, UserPromptSubmit, PreToolUse, PostToolUse -> working
    Stop, SubagentStop, Notification                         -> idle
    SessionEnd                                               -> resting

.EXAMPLE
  # dsh hooks.json / Claude Code hooks.json
  pwsh -NoProfile -File integrations/hook-bridge.ps1 SessionStart
#>
[CmdletBinding()]
param(
    [Parameter(Position = 0)][string]$Event = "SessionStart",
    [string]$Agent = "DSH",
    [string]$DataDir = ""
)

$ErrorActionPreference = "SilentlyContinue"

$stdin = [Console]::In.ReadToEnd()
$stdin = $stdin.Trim([char]0xFEFF, [char]0xEF, [char]0xBB, [char]0xBF, [char]0x0A, [char]0x0D, [char]0x20)
$payload = $null
if (-not [string]::IsNullOrWhiteSpace($stdin)) {
    try { $payload = $stdin | ConvertFrom-Json } catch { $payload = $null }
}

$map = @{
    "SessionStart"     = "working"
    "UserPromptSubmit" = "working"
    "PreToolUse"       = "working"
    "PostToolUse"      = "working"
    "Stop"             = "idle"
    "SubagentStop"     = "idle"
    "Notification"     = "idle"
    "SessionEnd"       = "resting"
}
$name = if ($payload -and $payload.hook_event_name) { [string]$payload.hook_event_name } else { $Event }
$status = $map[$name]
if (-not $status) { exit 0 }

if ([string]::IsNullOrWhiteSpace($DataDir)) {
    $DataDir = Join-Path $env:APPDATA "dev.tonbiattack.commit-village"
}

$session = "default"
if ($payload -and $payload.session_id) { $session = [string]$payload.session_id }

$repository = $null
$cwd = $null
if ($payload -and $payload.cwd) { $cwd = [string]$payload.cwd }
if ($cwd -and (Test-Path $cwd)) {
    $remote = & git -C $cwd remote get-url origin 2>$null
    if ($remote -match "github\.com[:/](?<owner>[^/]+)/(?<repo>[^/]+?)(?:\.git)?/?$") {
        $repository = "$($Matches.owner)/$($Matches.repo)"
    }
}

$at = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
$record = [pscustomobject]@{
    id       = "$Agent::$session::$status::$at::$([Guid]::NewGuid().ToString('N').Substring(0, 8))"
    agent    = $Agent
    status   = $status
    at       = $at
    instance = $session
}
if ($repository) { $record | Add-Member -NotePropertyName "repository" -NotePropertyValue $repository }

if (-not (Test-Path $DataDir)) {
    New-Item -ItemType Directory -Path $DataDir -Force | Out-Null
}
$path = Join-Path $DataDir "agent-events.jsonl"
[System.IO.File]::AppendAllText($path, (ConvertTo-Json -InputObject $record -Compress) + "`n", (New-Object System.Text.UTF8Encoding($false)))
exit 0


