[CmdletBinding()]
param()

$ErrorActionPreference = "Stop"
$taskName = "School Asset Intelligence Discovery"
$installRoot = Join-Path $env:ProgramData "SchoolAssetIntelligence\Agent"

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw "Run this uninstaller from an elevated PowerShell session."
}

Unregister-ScheduledTask -TaskName $taskName -Confirm:$false -ErrorAction SilentlyContinue
if (Test-Path -LiteralPath $installRoot) {
    Remove-Item -LiteralPath $installRoot -Recurse -Force
}
Write-Host "Removed the local SAI agent and its queue. Revoke its server enrollment separately."
