[CmdletBinding()]
param(
    [ValidateSet("check-in", "scan")]
    [string]$Command = "check-in"
)

$ErrorActionPreference = "Stop"

$configPath = Join-Path $env:ProgramData "SchoolAssetIntelligence\scanner-config.json"
if (-not (Test-Path -LiteralPath $configPath)) {
    throw "Scanner configuration not found: $configPath"
}

$config = Get-Content -LiteralPath $configPath -Raw | ConvertFrom-Json
$env:SAI_SERVER_URL = [string]$config.server_url
$env:SAI_AGENT_TOKEN_FILE = [string]$config.token_file
$env:SAI_AGENT_QUEUE_PATH = [string]$config.queue_file
$env:SAI_AGENT_TOKEN = $null
if ($config.allow_insecure_lan -eq $true) {
    $env:SAI_ALLOW_INSECURE_LAN = "true"
} else {
    $env:SAI_ALLOW_INSECURE_LAN = $null
}

$scanner = Join-Path $PSScriptRoot "sai-scanner.exe"
& $scanner $Command
exit $LASTEXITCODE
