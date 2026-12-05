[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$CredentialsCsv,

    [Parameter(Mandatory = $true)]
    [string]$PackagePath,

    [Parameter(Mandatory = $true)]
    [string]$ServerUrl,

    [string]$TaskName = "SchoolAssetIntelligenceScanner",

    [switch]$AllowInsecureLan,

    [switch]$RemoveCredentialCsv
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path -LiteralPath $CredentialsCsv)) {
    throw "Credential CSV not found: $CredentialsCsv"
}
if (-not (Test-Path -LiteralPath $PackagePath)) {
    throw "Scanner executable not found: $PackagePath"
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
        $remotePackage = Invoke-Command -Session $session -ScriptBlock {
            $incomingDirectory = Join-Path $env:ProgramData "SchoolAssetIntelligence"
            New-Item -ItemType Directory -Force -Path $incomingDirectory | Out-Null
            Join-Path $incomingDirectory ("incoming-" + [Guid]::NewGuid().ToString("N") + ".exe")
        }
        Copy-Item -LiteralPath $PackagePath -Destination $remotePackage -ToSession $session -Force

        $message = Invoke-Command -Session $session -ArgumentList @(
            $remotePackage,
            $ServerUrl,
            $TaskName,
            [bool]$AllowInsecureLan,
            [string]$device.AgentToken
        ) -ScriptBlock {
            param($Package, $ApiUrl, $ScheduledTaskName, $PermitHttp, $OneTimeToken)
            $ErrorActionPreference = "Stop"

            $installDirectory = Join-Path $env:ProgramFiles "SchoolAssetIntelligence"
            $dataDirectory = Join-Path $env:ProgramData "SchoolAssetIntelligence"
            $executable = Join-Path $installDirectory "sai-scanner.exe"
            $tokenFile = Join-Path $dataDirectory "agent-token.dpapi"
            $queueFile = Join-Path $dataDirectory "queue.sqlite"

            New-Item -ItemType Directory -Force -Path $installDirectory, $dataDirectory | Out-Null
            Copy-Item -LiteralPath $Package -Destination $executable -Force
            Remove-Item -LiteralPath $Package -Force -ErrorAction SilentlyContinue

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

            $OneTimeToken | & $executable provision-stdin
            if ($LASTEXITCODE -ne 0) {
                throw "DPAPI token provisioning failed with exit code $LASTEXITCODE"
            }

            $action = New-ScheduledTaskAction -Execute $executable -Argument "scan"
            $trigger = New-ScheduledTaskTrigger -Once -At (Get-Date).AddMinutes(1) -RepetitionInterval (New-TimeSpan -Hours 6) -RepetitionDuration (New-TimeSpan -Days 3650)
            $taskPrincipal = New-ScheduledTaskPrincipal -UserId "SYSTEM" -LogonType ServiceAccount -RunLevel Highest
            $settings = New-ScheduledTaskSettingsSet -StartWhenAvailable -ExecutionTimeLimit (New-TimeSpan -Minutes 15) -MultipleInstances IgnoreNew
            Register-ScheduledTask -TaskName $ScheduledTaskName -Action $action -Trigger $trigger -Principal $taskPrincipal -Settings $settings -Force | Out-Null
            Start-ScheduledTask -TaskName $ScheduledTaskName

            "Installed; scheduled scan every six hours."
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
