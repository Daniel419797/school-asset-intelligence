[CmdletBinding()]
param(
    [string]$TaskName = "SchoolAssetIntelligenceScanner",
    [switch]$PurgeLocalData
)

$ErrorActionPreference = "Stop"
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw "Run this uninstaller from an elevated PowerShell session."
}

$installDirectory = Join-Path $env:ProgramFiles "SchoolAssetIntelligence"
$dataDirectory = Join-Path $env:ProgramData "SchoolAssetIntelligence"

$taskNames = @($TaskName, "$TaskName-ScheduledScan")
foreach ($name in $taskNames) {
    Stop-ScheduledTask -TaskName $name -ErrorAction SilentlyContinue
    Unregister-ScheduledTask -TaskName $name -Confirm:$false -ErrorAction SilentlyContinue
}

# Remove the local machine-protected credential. Revoke the corresponding
# server-side agent in the administrator console as a separate operation.
$tokenFile = Join-Path $dataDirectory "agent-token.dpapi"
$configFile = Join-Path $dataDirectory "scanner-config.json"
Remove-Item -LiteralPath $tokenFile -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath $configFile -Force -ErrorAction SilentlyContinue

if ($PurgeLocalData) {
    Remove-Item -LiteralPath (Join-Path $dataDirectory "queue.sqlite") -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath (Join-Path $dataDirectory "queue.sqlite-wal") -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath (Join-Path $dataDirectory "queue.sqlite-shm") -Force -ErrorAction SilentlyContinue
}

Remove-Item -LiteralPath $installDirectory -Recurse -Force -ErrorAction SilentlyContinue
foreach ($name in @("SAI_SERVER_URL", "SAI_AGENT_TOKEN", "SAI_AGENT_TOKEN_FILE", "SAI_AGENT_QUEUE_PATH", "SAI_ALLOW_INSECURE_LAN")) {
    [Environment]::SetEnvironmentVariable($name, $null, "Machine")
}

Write-Host "Scanner scheduled task and executable removed."
if ($PurgeLocalData) {
    Write-Host "Local observation outbox purged."
} else {
    Write-Host "Local observation outbox preserved at $dataDirectory for review."
}
Write-Warning "Revoke the corresponding agent credential in the School Asset Intelligence administrator console."
