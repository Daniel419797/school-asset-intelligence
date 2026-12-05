[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidateNotNullOrEmpty()]
    [string]$ServerUrl,
    [Parameter(Mandatory = $true)]
    [ValidateNotNullOrEmpty()]
    [string]$AgentToken,
    [Parameter(Mandatory = $true)]
    [ValidateScript({ Test-Path -LiteralPath $_ -PathType Leaf })]
    [string]$AgentExecutable,
    [ValidateRange(5, 1440)]
    [int]$IntervalMinutes = 15
)

$ErrorActionPreference = "Stop"
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw "Run this installer from an elevated PowerShell session."
}

$installRoot = Join-Path $env:ProgramData "SchoolAssetIntelligence\Agent"
New-Item -ItemType Directory -Path $installRoot -Force | Out-Null
$executablePath = Join-Path $installRoot "sai-agent.exe"
$configPath = Join-Path $installRoot "agent-config.json"
$runnerPath = Join-Path $installRoot "Run-SaiAgent.ps1"
Copy-Item -LiteralPath $AgentExecutable -Destination $executablePath -Force

Add-Type -AssemblyName System.Security
$tokenBytes = [Text.Encoding]::UTF8.GetBytes($AgentToken)
$protectedToken = [Security.Cryptography.ProtectedData]::Protect(
    $tokenBytes,
    $null,
    [Security.Cryptography.DataProtectionScope]::LocalMachine
)
[Array]::Clear($tokenBytes, 0, $tokenBytes.Length)
$config = [ordered]@{
    serverUrl = $ServerUrl.TrimEnd("/")
    agentTokenProtected = [Convert]::ToBase64String($protectedToken)
    stateDatabase = (Join-Path $installRoot "agent-state.db")
}
$config | ConvertTo-Json | Set-Content -LiteralPath $configPath -Encoding UTF8

$runner = @'
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$config = Get-Content -LiteralPath (Join-Path $root "agent-config.json") -Raw | ConvertFrom-Json
$env:SAI_SERVER_URL = [string]$config.serverUrl
Add-Type -AssemblyName System.Security
$protectedToken = [Convert]::FromBase64String([string]$config.agentTokenProtected)
$tokenBytes = [Security.Cryptography.ProtectedData]::Unprotect(
    $protectedToken,
    $null,
    [Security.Cryptography.DataProtectionScope]::LocalMachine
)
$env:SAI_AGENT_TOKEN = [Text.Encoding]::UTF8.GetString($tokenBytes)
[Array]::Clear($tokenBytes, 0, $tokenBytes.Length)
$env:SAI_AGENT_STATE_DB = [string]$config.stateDatabase
& (Join-Path $root "sai-agent.exe")
exit $LASTEXITCODE
'@
$runner | Set-Content -LiteralPath $runnerPath -Encoding UTF8

# The task runs as LocalSystem. Restrict the enrollment token and queue to
# SYSTEM and local Administrators.
& icacls.exe $installRoot /inheritance:r /grant:r "SYSTEM:(OI)(CI)F" "BUILTIN\Administrators:(OI)(CI)F" /T /C | Out-Null
if ($LASTEXITCODE -ne 0) {
    throw "Failed to apply restrictive ACLs to $installRoot."
}

$taskName = "School Asset Intelligence Discovery"
$argument = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "' + $runnerPath + '"'
$action = New-ScheduledTaskAction -Execute "powershell.exe" -Argument $argument -WorkingDirectory $installRoot
$trigger = New-ScheduledTaskTrigger -Once -At (Get-Date).AddMinutes(1) -RepetitionInterval (New-TimeSpan -Minutes $IntervalMinutes) -RepetitionDuration (New-TimeSpan -Days 3650)
$taskPrincipal = New-ScheduledTaskPrincipal -UserId "SYSTEM" -LogonType ServiceAccount -RunLevel Highest
$settings = New-ScheduledTaskSettingsSet -StartWhenAvailable -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Minutes 15) -MultipleInstances IgnoreNew

Register-ScheduledTask -TaskName $taskName -Action $action -Trigger $trigger -Principal $taskPrincipal -Settings $settings -Force | Out-Null
Start-ScheduledTask -TaskName $taskName

Write-Host "Installed scheduled discovery task '$taskName'."
Write-Host "Runs every $IntervalMinutes minute(s); queued batch jobs are claimed on the next check-in, and observations remain queued locally when the server is unavailable."
Write-Host "Revoke this agent from the SAI staff dashboard before retiring this computer."
