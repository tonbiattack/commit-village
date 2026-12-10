# Compatibility wrapper.
#
# The supported adapters live in integrations/: this file simply forwards to
# integrations/agent-event.ps1 so existing commands keep working.
# See integrations/README.md for Claude Code / DSH / OpenCode setups.
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
& (Join-Path $root "integrations/agent-event.ps1") @args
exit $LASTEXITCODE
