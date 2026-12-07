[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$PackageSource,

    [Parameter(Mandatory = $true)]
    [string]$ServerUrl,

    [Parameter(Mandatory = $true)]
    [ValidatePattern('^[A-Fa-f0-9 ]{40,59}$')]
    [string]$ExpectedSignerThumbprint,

    [string]$TaskName = "SchoolAssetIntelligenceScanner",

    [switch]$AllowInsecureLan
)

$ErrorActionPreference = "Stop"

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw "Run this installer from an elevated PowerShell session."
}

$uri = $null
if (-not [Uri]::TryCreate($ServerUrl, [UriKind]::Absolute, [ref]$uri) -or $uri.Scheme -notin @("https", "http")) {
    throw "ServerUrl must be an absolute HTTPS URL (or HTTP only with -AllowInsecureLan)."
}
if ($uri.Scheme -ne "https" -and -not $AllowInsecureLan) {
    throw "HTTP is disabled by default. Use -AllowInsecureLan only on a trusted isolated LAN."
}
$expectedThumbprint = ($ExpectedSignerThumbprint -replace '\s', '').ToUpperInvariant()
$runnerSource = Join-Path $PSScriptRoot "Run-SaiScanner.ps1"
if (-not (Test-Path -LiteralPath $runnerSource)) {
    throw "Scheduled-task runner script was not found: $runnerSource"
}

$installDirectory = Join-Path $env:ProgramFiles "SchoolAssetIntelligence"
$dataDirectory = Join-Path $env:ProgramData "SchoolAssetIntelligence"
$executable = Join-Path $installDirectory "sai-scanner.exe"
$stagedExecutable = Join-Path $env:TEMP ("sai-scanner-" + [guid]::NewGuid().ToString("N") + ".exe")
$runnerPath = Join-Path $installDirectory "Run-SaiScanner.ps1"
$configPath = Join-Path $dataDirectory "scanner-config.json"
$tokenFile = Join-Path $dataDirectory "agent-token.dpapi"
$queueFile = Join-Path $dataDirectory "queue.sqlite"
$existingTasks = @($TaskName, "$TaskName-ScheduledScan") | Where-Object {
    Get-ScheduledTask -TaskName $_ -ErrorAction SilentlyContinue
}
if ((Test-Path -LiteralPath $executable) -or $existingTasks.Count -gt 0) {
    throw "A canonical scanner installation already exists. Use Update-SaiScanner.ps1 for upgrades; this installer is for fresh installations only."
}

try {
    if ($PackageSource -match '^https://') {
        Invoke-WebRequest -Uri $PackageSource -OutFile $stagedExecutable
    } else {
        Copy-Item -LiteralPath $PackageSource -Destination $stagedExecutable
    }
    if (-not (Test-Path -LiteralPath $stagedExecutable -PathType Leaf)) {
        throw "Scanner package was not staged."
    }
    $signature = Get-AuthenticodeSignature -LiteralPath $stagedExecutable
    if ($signature.Status -ne [Management.Automation.SignatureStatus]::Valid -or -not $signature.SignerCertificate) {
        throw "Scanner package does not have a valid Authenticode signature."
    }
    $actualThumbprint = ($signature.SignerCertificate.Thumbprint -replace '\s', '').ToUpperInvariant()
    if ($actualThumbprint -ne $expectedThumbprint) {
        throw "Scanner package signer does not match ExpectedSignerThumbprint."
    }

    New-Item -ItemType Directory -Force -Path $installDirectory, $dataDirectory | Out-Null
    Move-Item -LiteralPath $stagedExecutable -Destination $executable -Force
    Copy-Item -LiteralPath $runnerSource -Destination $runnerPath -Force
} finally {
    if (Test-Path -LiteralPath $stagedExecutable) {
        Remove-Item -LiteralPath $stagedExecutable -Force
    }
}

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

# Stop the retired scanner before reading its SQLite outbox. Import is
# transactional and the source database is deliberately retained for rollback.
$legacyTaskName = "School Asset Intelligence Discovery"
$legacyTask = Get-ScheduledTask -TaskName $legacyTaskName -ErrorAction SilentlyContinue
if ($legacyTask) {
    Stop-ScheduledTask -TaskName $legacyTaskName -ErrorAction SilentlyContinue
    $deadline = (Get-Date).AddSeconds(45)
    do {
        Start-Sleep -Milliseconds 500
        $legacyTask = Get-ScheduledTask -TaskName $legacyTaskName -ErrorAction SilentlyContinue
    } while ($legacyTask -and $legacyTask.State -eq "Running" -and (Get-Date) -lt $deadline)
    if ($legacyTask -and $legacyTask.State -eq "Running") {
        throw "Legacy scanner task did not stop; refusing to migrate a live SQLite queue."
    }
}
$legacyQueueCandidates = @(
    (Join-Path $env:ProgramData "SchoolAssetIntelligence\Agent\agent-state.db"),
    (Join-Path $env:ProgramData "SchoolAssetIntelligence\agent.db")
)
foreach ($legacyQueue in $legacyQueueCandidates) {
    if ((Test-Path -LiteralPath $legacyQueue -PathType Leaf) -and ($legacyQueue -ne $queueFile)) {
        & $executable import-legacy $legacyQueue
        if ($LASTEXITCODE -ne 0) {
            throw "Legacy outbox migration failed for '$legacyQueue'. The original database has been preserved."
        }
        Write-Host "Imported legacy outbox from $legacyQueue; original database retained."
    }
}
if ($legacyTask) {
    Unregister-ScheduledTask -TaskName $legacyTaskName -Confirm:$false -ErrorAction SilentlyContinue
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
