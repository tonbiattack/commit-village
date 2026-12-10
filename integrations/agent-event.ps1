<#
.SYNOPSIS
  Writes one Commit Village agent event to the local inbox.

.DESCRIPTION
  Commit Village watches `%APPDATA%\dev.tonbiattack.commit-village\agent-events.jsonl`
  and turns each line into a villager. This script is the smallest possible
  adapter: it appends a single JSON object and lets the app do the rest.
  Nothing leaves the machine.

.EXAMPLE
  .\agent-event.ps1 -Agent "DSH" -Status working
  .\agent-event.ps1 -Agent "Claude Code" -Status idle -Repository "owner/repo"
  .\agent-event.ps1 -Agent "Codex" -Status resting -DataDir "D:\village-data"
  .\agent-event.ps1 -Agent "DSH" -Status working -Tokens 1240
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Agent,
    [Parameter(Mandatory = $true)]
    [ValidateSet("working", "idle", "resting")]
    [string]$Status,
    [string]$Repository,
    [string]$SessionId = "default",
    # Optional token count for this turn. Only the number is written; prompts
    # and responses must never be passed to this script.
    [ValidateRange(0, 10000000)][int]$Tokens = 0,
    [string]$DataDir = ""
)

$ErrorActionPreference = "Stop"

if ([string]::IsNullOrWhiteSpace($DataDir)) {
    $DataDir = Join-Path $env:APPDATA "dev.tonbiattack.commit-village"
}
if (-not (Test-Path $DataDir)) {
    New-Item -ItemType Directory -Path $DataDir -Force | Out-Null
}

$at = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
$id = "$Agent::$SessionId::$Status::$at::$([Guid]::NewGuid().ToString('N').Substring(0, 8))"
$event = [pscustomobject]@{
    id     = $id
    agent  = $Agent
    status = $Status
    at     = $at
}
if (-not [string]::IsNullOrWhiteSpace($Repository)) {
    $event | Add-Member -NotePropertyName "repository" -NotePropertyValue $Repository
}
if ($Tokens -gt 0) {
    $event | Add-Member -NotePropertyName "tokens" -NotePropertyValue $Tokens
}

$line = ConvertTo-Json -InputObject $event -Compress
$path = Join-Path $DataDir "agent-events.jsonl"
# AppendFile uses FileShare.ReadWrite, so a poll that truncates the file
# between writes does not fail the adapter.
[System.IO.File]::AppendAllText($path, $line + "`n", (New-Object System.Text.UTF8Encoding($false)))
Write-Output $line

