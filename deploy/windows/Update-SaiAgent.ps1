[CmdletBinding(SupportsShouldProcess = $true, ConfirmImpact = "High")]
param(
    [Parameter(Mandatory = $true)]
    [ValidateScript({ Test-Path -LiteralPath $_ -PathType Leaf })]
    [string]$CandidateExecutable,

    [Parameter(Mandatory = $true)]
    [ValidatePattern('^[A-Fa-f0-9]{40}$')]
    [string]$ExpectedSignerThumbprint,

    [ValidateRange(5, 300)]
    [int]$StopTimeoutSeconds = 45
)

$ErrorActionPreference = "Stop"
$taskName = "School Asset Intelligence Discovery"
$installRoot = Join-Path $env:ProgramData "SchoolAssetIntelligence\Agent"
$installedExecutable = Join-Path $installRoot "sai-agent.exe"

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw "Run the updater from an elevated PowerShell session."
}
if (-not (Test-Path -LiteralPath $installedExecutable -PathType Leaf)) {
    throw "The installed SAI agent was not found at $installedExecutable."
}
if (-not (Get-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue)) {
    throw "The SAI scheduled task '$taskName' is not registered."
}

$expectedThumbprint = $ExpectedSignerThumbprint.Replace(" ", "").ToUpperInvariant()

function Assert-ApprovedSignature {
    param([Parameter(Mandatory = $true)][string]$Path)

    $signature = Get-AuthenticodeSignature -LiteralPath $Path
    if ($signature.Status -ne [Management.Automation.SignatureStatus]::Valid) {
        throw "Authenticode validation failed for '$Path' (status: $($signature.Status))."
    }
    if (-not $signature.SignerCertificate) {
        throw "The signed executable '$Path' has no signer certificate."
    }
    $actualThumbprint = $signature.SignerCertificate.Thumbprint.Replace(" ", "").ToUpperInvariant()
    if ($actualThumbprint -ne $expectedThumbprint) {
        throw "The signer for '$Path' is not the configured SAI publisher."
    }
}

function Get-AgentFileVersion {
    param([string]$Path)
    $raw = (Get-Item -LiteralPath $Path).VersionInfo.ProductVersion
    if ([string]::IsNullOrWhiteSpace($raw)) {
        $raw = (Get-Item -LiteralPath $Path).VersionInfo.FileVersion
    }
    $parsed = [version]::MinValue
    if (-not [version]::TryParse($raw, [ref]$parsed)) {
        throw "Executable '$Path' does not expose a parseable product/file version."
    }
    return $parsed
}

Assert-ApprovedSignature -Path $CandidateExecutable
$currentVersion = Get-AgentFileVersion -Path $installedExecutable
$candidateVersion = Get-AgentFileVersion -Path $CandidateExecutable
if ($candidateVersion -le $currentVersion) {
    throw "Refusing non-forward update: installed $currentVersion, candidate $candidateVersion."
}

if (-not $PSCmdlet.ShouldProcess("$installedExecutable ($currentVersion)", "Install signed agent version $candidateVersion")) {
    return
}

$stagedExecutable = Join-Path $installRoot ("sai-agent.exe.staged-" + [guid]::NewGuid().ToString("N"))
$backupExecutable = Join-Path $installRoot ("sai-agent.exe.rollback-" + [guid]::NewGuid().ToString("N"))
$replacementInstalled = $false

try {
    Copy-Item -LiteralPath $CandidateExecutable -Destination $stagedExecutable
    Assert-ApprovedSignature -Path $stagedExecutable
    if ((Get-AgentFileVersion -Path $stagedExecutable) -ne $candidateVersion) {
        throw "Staged executable version changed during copy."
    }

    Stop-ScheduledTask -TaskName $taskName
    $deadline = (Get-Date).AddSeconds($StopTimeoutSeconds)
    do {
        $task = Get-ScheduledTask -TaskName $taskName
        $runningAgent = Get-CimInstance Win32_Process -Filter "Name = 'sai-agent.exe'" |
            Where-Object { $_.ExecutablePath -eq $installedExecutable }
        if ($task.State -ne "Running" -and -not $runningAgent) {
            break
        }
        Start-Sleep -Milliseconds 500
    } while ((Get-Date) -lt $deadline)

    $runningAgent = Get-CimInstance Win32_Process -Filter "Name = 'sai-agent.exe'" |
        Where-Object { $_.ExecutablePath -eq $installedExecutable }
    if ($runningAgent) {
        throw "The running agent did not stop within $StopTimeoutSeconds seconds."
    }

    Move-Item -LiteralPath $installedExecutable -Destination $backupExecutable
    Move-Item -LiteralPath $stagedExecutable -Destination $installedExecutable
    $replacementInstalled = $true
    Assert-ApprovedSignature -Path $installedExecutable
    if ((Get-AgentFileVersion -Path $installedExecutable) -ne $candidateVersion) {
        throw "Installed executable version verification failed."
    }

    Start-ScheduledTask -TaskName $taskName
    Write-Host "Updated SAI agent from $currentVersion to $candidateVersion."
    Write-Host "The local SQLite queue and DPAPI-protected configuration were preserved."
    Write-Host "Rollback copy retained at: $backupExecutable"
}
catch {
    $failure = $_
    if ($replacementInstalled -and (Test-Path -LiteralPath $installedExecutable)) {
        Remove-Item -LiteralPath $installedExecutable -Force
    }
    if (Test-Path -LiteralPath $backupExecutable) {
        Move-Item -LiteralPath $backupExecutable -Destination $installedExecutable
    }
    if (Test-Path -LiteralPath $installedExecutable) {
        try { Start-ScheduledTask -TaskName $taskName } catch { Write-Warning "Could not restart the previous agent: $_" }
    }
    throw $failure
}
finally {
    if (Test-Path -LiteralPath $stagedExecutable) {
        Remove-Item -LiteralPath $stagedExecutable -Force
    }
}
