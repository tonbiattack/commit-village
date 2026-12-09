# Sends one agent-state event to Commit Village.
#
# The app watches <data dir>\agent-events.jsonl and applies each line within a
# couple of seconds, so an AI tool can show "working" without any IPC.
#
#   .\scripts\agent-event.ps1 -Agent Claude -Status working
#   .\scripts\agent-event.ps1 -Agent Claude -Status resting -Repository owner/name
#
# Stop sending "working" when the task ends, or the app will put the agent to
# rest automatically after 15 minutes without events.
param(
    [Parameter(Mandatory = $true)][string]$Agent,
    [ValidateSet("working", "idle", "resting", "作業中", "待機", "休憩中")]
    [string]$Status = "working",
    [string]$Repository = "",
    [string]$Id = "",
    [string]$DataDir = ""
)

$ErrorActionPreference = "Stop"

if (-not $DataDir) {
    $DataDir = if ($env:COMMIT_VILLAGE_DATA_DIR) {
        $env:COMMIT_VILLAGE_DATA_DIR
    } else {
        Join-Path $env:APPDATA "dev.tonbiattack.commit-village"
    }
}
if (-not (Test-Path $DataDir)) {
    New-Item -ItemType Directory -Path $DataDir -Force | Out-Null
}
if (-not $Id) {
    $Id = [guid]::NewGuid().ToString()
}

$event = [ordered]@{
    id     = $Id
    agent  = $Agent
    status = $Status
    at     = [int][DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
}
if ($Repository) {
    $event.repository = $Repository
}

$line = ConvertTo-Json -InputObject $event -Compress
$path = Join-Path $DataDir "agent-events.jsonl"
Add-Content -Path $path -Value $line -Encoding utf8
Write-Output "sent: $line"
