[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$CredentialsCsv,

    [Parameter(Mandatory = $true)]
    [string]$PackagePath,

    [Parameter(Mandatory = $true)]
    [string]$ServerUrl,

    [Parameter(Mandatory = $true)]
    [ValidatePattern('^[A-Fa-f0-9 ]{40,59}$')]
    [string]$ExpectedSignerThumbprint,

    [string]$TaskName = "SchoolAssetIntelligenceScanner",

    [switch]$AllowInsecureLan,

    [switch]$RemoveCredentialCsv
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path -LiteralPath $CredentialsCsv)) {
    throw "Credential CSV not found: $CredentialsCsv"
}
if (-not (Test-Path -LiteralPath $PackagePath -PathType Leaf)) {
    throw "Scanner executable not found: $PackagePath"
}
$uri = $null
if (-not [Uri]::TryCreate($ServerUrl, [UriKind]::Absolute, [ref]$uri) -or $uri.Scheme -notin @("https", "http")) {
    throw "ServerUrl must be an absolute HTTPS URL (or HTTP only with -AllowInsecureLan)."
}
if ($uri.Scheme -ne "https" -and -not $AllowInsecureLan) {
    throw "HTTP is disabled by default. Use -AllowInsecureLan only on a trusted isolated LAN."
}
$expectedThumbprint = ($ExpectedSignerThumbprint -replace '\s', '').ToUpperInvariant()
$signature = Get-AuthenticodeSignature -LiteralPath $PackagePath
if ($signature.Status -ne [Management.Automation.SignatureStatus]::Valid -or -not $signature.SignerCertificate) {
    throw "Scanner package does not have a valid Authenticode signature."
}
$actualThumbprint = ($signature.SignerCertificate.Thumbprint -replace '\s', '').ToUpperInvariant()
if ($actualThumbprint -ne $expectedThumbprint) {
    throw "Scanner package signer does not match ExpectedSignerThumbprint."
}
$runnerSource = Join-Path $PSScriptRoot "Run-SaiScanner.ps1"
if (-not (Test-Path -LiteralPath $runnerSource)) {
    throw "Scheduled-task runner script not found: $runnerSource"
}

$devices = Import-Csv -LiteralPath $CredentialsCsv
if ($devices.Count -eq 0) {
    throw "Credential CSV contains no devices."
}
$requiredColumns = @("ComputerName", "AgentToken")
foreach ($column in $requiredColumns) {
    if ($devices[0].PSObject.Properties.Name -notcontains $column) {
        throw "Credential CSV is missing required column: $column"
    }
}

$results = foreach ($device in $devices) {
    $session = $null
    try {
        if ([string]::IsNullOrWhiteSpace($device.ComputerName) -or [string]::IsNullOrWhiteSpace($device.AgentToken)) {
            throw "ComputerName or AgentToken is empty."
        }

        $session = New-PSSession -ComputerName $device.ComputerName -ErrorAction Stop
        $remotePaths = Invoke-Command -Session $session -ScriptBlock {
            $incomingDirectory = Join-Path $env:ProgramData "SchoolAssetIntelligence"
            New-Item -ItemType Directory -Force -Path $incomingDirectory | Out-Null
            [pscustomobject]@{
                Package = Join-Path $incomingDirectory ("incoming-" + [Guid]::NewGuid().ToString("N") + ".exe")
                Runner = Join-Path $incomingDirectory "Run-SaiScanner.ps1"
            }
        }
        $remotePackage = $remotePaths.Package
        $remoteRunner = $remotePaths.Runner
        Copy-Item -LiteralPath $PackagePath -Destination $remotePackage -ToSession $session -Force
        Copy-Item -LiteralPath $runnerSource -Destination $remoteRunner -ToSession $session -Force

        $message = Invoke-Command -Session $session -ArgumentList @(
            $remotePackage,
            $remoteRunner,
            $ServerUrl,
            $TaskName,
            $expectedThumbprint,
            [bool]$AllowInsecureLan,
            [string]$device.AgentToken
        ) -ScriptBlock {
            param($Package, $Runner, $ApiUrl, $ScheduledTaskName, $ApprovedThumbprint, $PermitHttp, $OneTimeToken)
            $ErrorActionPreference = "Stop"

            $remoteSignature = Get-AuthenticodeSignature -LiteralPath $Package
            if ($remoteSignature.Status -ne [Management.Automation.SignatureStatus]::Valid -or -not $remoteSignature.SignerCertificate) {
                throw "Transferred scanner package does not have a valid Authenticode signature."
            }
            $remoteThumbprint = ($remoteSignature.SignerCertificate.Thumbprint -replace '\s', '').ToUpperInvariant()
            if ($remoteThumbprint -ne $ApprovedThumbprint) {
                throw "Transferred scanner package signer does not match the approved publisher thumbprint."
            }

            $installDirectory = Join-Path $env:ProgramFiles "SchoolAssetIntelligence"
            $dataDirectory = Join-Path $env:ProgramData "SchoolAssetIntelligence"
            $executable = Join-Path $installDirectory "sai-scanner.exe"
            $runnerPath = Join-Path $installDirectory "Run-SaiScanner.ps1"
            $tokenFile = Join-Path $dataDirectory "agent-token.dpapi"
            $queueFile = Join-Path $dataDirectory "queue.sqlite"
            $configPath = Join-Path $dataDirectory "scanner-config.json"
            $existingTasks = @($ScheduledTaskName, "$ScheduledTaskName-ScheduledScan") | Where-Object {
                Get-ScheduledTask -TaskName $_ -ErrorAction SilentlyContinue
            }
            if ((Test-Path -LiteralPath $executable) -or $existingTasks.Count -gt 0) {
                throw "A canonical scanner installation already exists. Use Update-SaiScanner.ps1 for upgrades; bulk deployment is for fresh installations only."
            }

            New-Item -ItemType Directory -Force -Path $installDirectory, $dataDirectory | Out-Null
            Copy-Item -LiteralPath $Package -Destination $executable -Force
            Copy-Item -LiteralPath $Runner -Destination $runnerPath -Force
            Remove-Item -LiteralPath $Package -Force -ErrorAction SilentlyContinue
            Remove-Item -LiteralPath $Runner -Force -ErrorAction SilentlyContinue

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

            [Environment]::SetEnvironmentVariable("SAI_SERVER_URL", $ApiUrl, "Machine")
            [Environment]::SetEnvironmentVariable("SAI_AGENT_TOKEN_FILE", $tokenFile, "Machine")
            [Environment]::SetEnvironmentVariable("SAI_AGENT_QUEUE_PATH", $queueFile, "Machine")
            [Environment]::SetEnvironmentVariable("SAI_AGENT_TOKEN", $null, "Machine")
            $env:SAI_SERVER_URL = $ApiUrl
            $env:SAI_AGENT_TOKEN_FILE = $tokenFile
            $env:SAI_AGENT_QUEUE_PATH = $queueFile
            $env:SAI_AGENT_TOKEN = $null

            if ($PermitHttp) {
                [Environment]::SetEnvironmentVariable("SAI_ALLOW_INSECURE_LAN", "true", "Machine")
                $env:SAI_ALLOW_INSECURE_LAN = "true"
            } else {
                [Environment]::SetEnvironmentVariable("SAI_ALLOW_INSECURE_LAN", $null, "Machine")
                $env:SAI_ALLOW_INSECURE_LAN = $null
            }

            $scannerConfig = [ordered]@{
                server_url = $ApiUrl
                token_file = $tokenFile
                queue_file = $queueFile
                allow_insecure_lan = [bool]$PermitHttp
            }
            $scannerConfig | ConvertTo-Json -Compress | Set-Content -LiteralPath $configPath -Encoding UTF8

            $OneTimeToken | & $executable provision-stdin
            if ($LASTEXITCODE -ne 0) {
                throw "DPAPI token provisioning failed with exit code $LASTEXITCODE"
            }

            # Quiesce the retired task before opening its queue read-only.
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
                    Write-Output "Imported legacy outbox from $legacyQueue; original database retained."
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
            Register-ScheduledTask -TaskName $ScheduledTaskName -Action $checkInAction -Trigger $checkInTrigger -Principal $taskPrincipal -Settings $settings -Force | Out-Null
            $scanTaskName = "$ScheduledTaskName-ScheduledScan"
            $scanAction = New-ScheduledTaskAction -Execute $powershell -Argument ($arguments + ' -Command scan')
            $scanTrigger = New-ScheduledTaskTrigger -Once -At (Get-Date).AddMinutes(2) -RepetitionInterval (New-TimeSpan -Hours 6) -RepetitionDuration (New-TimeSpan -Days 3650)
            Register-ScheduledTask -TaskName $scanTaskName -Action $scanAction -Trigger $scanTrigger -Principal $taskPrincipal -Settings $settings -Force | Out-Null
            Start-ScheduledTask -TaskName $ScheduledTaskName
            Start-ScheduledTask -TaskName $scanTaskName

            "Installed; batch check-in every 15 minutes and standalone scan every six hours."
        }

        [pscustomobject]@{ ComputerName = $device.ComputerName; Status = "Installed"; Message = [string]$message }
    } catch {
        [pscustomobject]@{ ComputerName = $device.ComputerName; Status = "Failed"; Message = $_.Exception.Message }
    } finally {
        if ($session) {
            Remove-PSSession -Session $session -ErrorAction SilentlyContinue
        }
    }
}

$results | Format-Table -AutoSize
$failed = @($results | Where-Object { $_.Status -ne "Installed" })
if ($RemoveCredentialCsv -and $failed.Count -eq 0) {
    Remove-Item -LiteralPath $CredentialsCsv -Force
    Write-Host "Credential CSV securely removed from this path after successful deployment."
} elseif ($failed.Count -gt 0) {
    Write-Warning "Some devices failed. Keep the credential CSV securely for retry, then remove it after deployment."
}

if ($failed.Count -gt 0) {
    throw "$($failed.Count) device(s) failed scanner deployment."
}
