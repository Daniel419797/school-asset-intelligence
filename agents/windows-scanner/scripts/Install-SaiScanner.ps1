[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$PackageSource,

    [Parameter(Mandatory = $true)]
    [string]$ServerUrl,

    [string]$TaskName = "SchoolAssetIntelligenceScanner",

    [switch]$AllowInsecureLan
)

$ErrorActionPreference = "Stop"

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw "Run this installer from an elevated PowerShell session."
}

$installDirectory = Join-Path $env:ProgramFiles "SchoolAssetIntelligence"
$dataDirectory = Join-Path $env:ProgramData "SchoolAssetIntelligence"
$executable = Join-Path $installDirectory "sai-scanner.exe"
$runnerSource = Join-Path $PSScriptRoot "Run-SaiScanner.ps1"
$runnerPath = Join-Path $installDirectory "Run-SaiScanner.ps1"
$configPath = Join-Path $dataDirectory "scanner-config.json"
$tokenFile = Join-Path $dataDirectory "agent-token.dpapi"
$queueFile = Join-Path $dataDirectory "queue.sqlite"

New-Item -ItemType Directory -Force -Path $installDirectory, $dataDirectory | Out-Null

if ($PackageSource -match '^https://') {
    Invoke-WebRequest -Uri $PackageSource -OutFile $executable
} else {
    Copy-Item -LiteralPath $PackageSource -Destination $executable -Force
}

if (-not (Test-Path -LiteralPath $executable)) {
    throw "Scanner executable was not copied to $executable"
}
if (-not (Test-Path -LiteralPath $runnerSource)) {
    throw "Scheduled-task runner script was not found: $runnerSource"
}
Copy-Item -LiteralPath $runnerSource -Destination $runnerPath -Force

# Protect the data directory so only SYSTEM and local administrators can read
# the machine-scoped DPAPI token and the local discovery outbox.
$acl = New-Object System.Security.AccessControl.DirectorySecurity
$acl.SetAccessRuleProtection($true, $false)
$inheritance = [System.Security.AccessControl.InheritanceFlags]::ContainerInherit -bor [System.Security.AccessControl.InheritanceFlags]::ObjectInherit
$propagation = [System.Security.AccessControl.PropagationFlags]::None
$allow = [System.Security.AccessControl.AccessControlType]::Allow
$systemAccount = New-Object System.Security.Principal.NTAccount("NT AUTHORITY", "SYSTEM")
$adminAccount = New-Object System.Security.Principal.NTAccount("BUILTIN", "Administrators")
$acl.AddAccessRule((New-Object System.Security.AccessControl.FileSystemAccessRule($systemAccount, "FullControl", $inheritance, $propagation, $allow)))
$acl.AddAccessRule((New-Object System.Security.AccessControl.FileSystemAccessRule($adminAccount, "FullControl", $inheritance, $propagation, $allow)))
Set-Acl -LiteralPath $dataDirectory -AclObject $acl

[Environment]::SetEnvironmentVariable("SAI_SERVER_URL", $ServerUrl, "Machine")
$env:SAI_SERVER_URL = $ServerUrl
[Environment]::SetEnvironmentVariable("SAI_AGENT_TOKEN_FILE", $tokenFile, "Machine")
$env:SAI_AGENT_TOKEN_FILE = $tokenFile
[Environment]::SetEnvironmentVariable("SAI_AGENT_QUEUE_PATH", $queueFile, "Machine")
$env:SAI_AGENT_QUEUE_PATH = $queueFile
[Environment]::SetEnvironmentVariable("SAI_AGENT_TOKEN", $null, "Machine")
$env:SAI_AGENT_TOKEN = $null
if ($AllowInsecureLan) {
    [Environment]::SetEnvironmentVariable("SAI_ALLOW_INSECURE_LAN", "true", "Machine")
    $env:SAI_ALLOW_INSECURE_LAN = "true"
} else {
    [Environment]::SetEnvironmentVariable("SAI_ALLOW_INSECURE_LAN", $null, "Machine")
    $env:SAI_ALLOW_INSECURE_LAN = $null
}

$scannerConfig = [ordered]@{
    server_url = $ServerUrl
    token_file = $tokenFile
    queue_file = $queueFile
    allow_insecure_lan = [bool]$AllowInsecureLan
}
$scannerConfig | ConvertTo-Json -Compress | Set-Content -LiteralPath $configPath -Encoding UTF8

Write-Host "Provisioning the scanner credential. The token input is hidden."
& $executable provision
if ($LASTEXITCODE -ne 0) {
    throw "Token provisioning failed with exit code $LASTEXITCODE"
}

$powershell = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
$arguments = '-NoProfile -ExecutionPolicy Bypass -File "' + $runnerPath + '"'
$taskPrincipal = New-ScheduledTaskPrincipal -UserId "SYSTEM" -LogonType ServiceAccount -RunLevel Highest
$settings = New-ScheduledTaskSettingsSet -StartWhenAvailable -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Minutes 15) -MultipleInstances IgnoreNew
$checkInAction = New-ScheduledTaskAction -Execute $powershell -Argument ($arguments + ' -Command check-in')
$checkInTrigger = New-ScheduledTaskTrigger -Once -At (Get-Date).AddMinutes(1) -RepetitionInterval (New-TimeSpan -Minutes 15) -RepetitionDuration (New-TimeSpan -Days 3650)
Register-ScheduledTask -TaskName $TaskName -Action $checkInAction -Trigger $checkInTrigger -Principal $taskPrincipal -Settings $settings -Force | Out-Null
$scanTaskName = "$TaskName-ScheduledScan"
$scanAction = New-ScheduledTaskAction -Execute $powershell -Argument ($arguments + ' -Command scan')
$scanTrigger = New-ScheduledTaskTrigger -Once -At (Get-Date).AddMinutes(2) -RepetitionInterval (New-TimeSpan -Hours 6) -RepetitionDuration (New-TimeSpan -Days 3650)
Register-ScheduledTask -TaskName $scanTaskName -Action $scanAction -Trigger $scanTrigger -Principal $taskPrincipal -Settings $settings -Force | Out-Null
Start-ScheduledTask -TaskName $TaskName
Start-ScheduledTask -TaskName $scanTaskName

Write-Host "Scanner installed. Batch check-in runs every 15 minutes; standalone inventory collection runs every six hours."
Write-Host "Agent token is machine-protected by Windows DPAPI and stored in $tokenFile."
