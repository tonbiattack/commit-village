# Smoke tests for the PowerShell adapters. Run from the repository root:
#   pwsh -NoProfile -File integrations/tests/adapters.ps1
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$data = Join-Path ([System.IO.Path]::GetTempPath()) ("cv-adapters-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $data -Force | Out-Null

function Assert($condition, $message) {
    if (-not $condition) { throw "assertion failed: $message" }
}

try {
    $line = & (Join-Path $root "integrations/agent-event.ps1") -Agent "DSH" -Status working -Repository "acme/village" -SessionId "s1" -DataDir $data
    $event = $line | ConvertFrom-Json
    Assert ($event.agent -eq "DSH") "agent"
    Assert ($event.status -eq "working") "status"
    Assert ($event.repository -eq "acme/village") "repository"
    Assert ($event.at -gt 1600000000) "timestamp"
    Assert ($event.id -match "^DSH::s1::working::") "id shape"

    & (Join-Path $root "integrations/agent-event.ps1") -Agent "Codex" -Status resting -DataDir $data | Out-Null
    $events = Get-Content (Join-Path $data "agent-events.jsonl") | ForEach-Object { $_ | ConvertFrom-Json }
    Assert ($events.Count -eq 2) "two lines appended"
    Assert ($events[1].status -eq "resting") "second status"
    Assert (-not $events[1].PSObject.Properties["repository"]) "repository omitted when empty"

    $payloadFile = Join-Path $data "payload.json"
    $json = @{ hook_event_name = "Stop"; session_id = "abc"; cwd = $root } | ConvertTo-Json -Compress
    [System.IO.File]::WriteAllText($payloadFile, $json, (New-Object System.Text.UTF8Encoding($false)))
    cmd /c "type `"$payloadFile`" | powershell -NoProfile -File `"$root\integrations\hook-bridge.ps1`" -Agent DSH -DataDir `"$data`""
    $hook = Get-Content (Join-Path $data "agent-events.jsonl") | Select-Object -Last 1 | ConvertFrom-Json
    Assert ($hook.status -eq "idle") "Stop -> idle"
    Assert ($hook.agent -eq "DSH") "hook agent"
    Assert ($hook.repository -eq "tonbiattack/commit-village") "repository from cwd"
    $json = @{ hook_event_name = "Unknown" } | ConvertTo-Json -Compress
    [System.IO.File]::WriteAllText($payloadFile, $json, (New-Object System.Text.UTF8Encoding($false)))
    cmd /c "type `"$payloadFile`" | powershell -NoProfile -File `"$root\integrations\hook-bridge.ps1`" -Agent DSH -DataDir `"$data`"" | Out-Null
    Assert ((Get-Content (Join-Path $data "agent-events.jsonl")).Count -eq 3) "unknown hook is ignored"

    Write-Output "adapters.ps1: all assertions passed"
}
finally {
    Remove-Item -Recurse -Force $data -ErrorAction SilentlyContinue
}




