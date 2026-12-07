[CmdletBinding(SupportsShouldProcess = $true, ConfirmImpact = "High")]
param(
    [Parameter(Mandatory = $true)]
    [ValidateScript({ Test-Path -LiteralPath $_ -PathType Leaf })]
    [string]$CandidateExecutable,

    [Parameter(Mandatory = $true)]
    [ValidatePattern('^[A-Fa-f0-9 ]{40,59}$')]
    [string]$ExpectedSignerThumbprint,

    [string]$TaskName = "SchoolAssetIntelligenceScanner",

    [ValidateRange(5, 300)]
    [int]$StopTimeoutSeconds = 45
)

$ErrorActionPreference = "Stop"
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw "Run the scanner updater from an elevated PowerShell session."
}

$installDirectory = Join-Path $env:ProgramFiles "SchoolAssetIntelligence"
$dataDirectory = Join-Path $env:ProgramData "SchoolAssetIntelligence"
$installedExecutable = Join-Path $installDirectory "sai-scanner.exe"
$runnerPath = Join-Path $installDirectory "Run-SaiScanner.ps1"
$configPath = Join-Path $dataDirectory "scanner-config.json"
$taskNames = @($TaskName, "$TaskName-ScheduledScan")

foreach ($path in @($installedExecutable, $runnerPath, $configPath)) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        throw "Required installed scanner file was not found: $path"
    }
}
foreach ($name in $taskNames) {
    if (-not (Get-ScheduledTask -TaskName $name -ErrorAction SilentlyContinue)) {
        throw "Required scanner scheduled task '$name' is not registered."
    }
}

$expectedThumbprint = ($ExpectedSignerThumbprint -replace '\s', '').ToUpperInvariant()
function Assert-ApprovedSignature {
    param([Parameter(Mandatory = $true)][string]$Path)
    $signature = Get-AuthenticodeSignature -LiteralPath $Path
    if ($signature.Status -ne [Management.Automation.SignatureStatus]::Valid) {
        throw "Authenticode validation failed for '$Path' (status: $($signature.Status))."
    }
    if (-not $signature.SignerCertificate) {
        throw "Signed executable '$Path' has no signer certificate."
    }
    $actual = ($signature.SignerCertificate.Thumbprint -replace '\s', '').ToUpperInvariant()
    if ($actual -ne $expectedThumbprint) {
        throw "Signer for '$Path' does not match the configured SAI publisher thumbprint."
    }
}
function Get-ScannerVersion {
    param([Parameter(Mandatory = $true)][string]$Path)
    $output = & $Path version 2>&1
    if ($LASTEXITCODE -ne 0) { throw "Could not read scanner version from '$Path'." }
    $match = [regex]::Match(($output | Out-String).Trim(), '^sai-scanner ([0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)?)$')
    if (-not $match.Success) { throw "Scanner '$Path' returned an invalid version string." }
    $parsed = [version]::MinValue
    $numericVersion = ($match.Groups[1].Value -split '-', 2)[0]
    if (-not [version]::TryParse($numericVersion, [ref]$parsed)) { throw "Scanner '$Path' returned an unparseable version." }
    return $parsed
}

Assert-ApprovedSignature -Path $CandidateExecutable
$currentVersion = Get-ScannerVersion -Path $installedExecutable
$candidateVersion = Get-ScannerVersion -Path $CandidateExecutable
if ($candidateVersion -le $currentVersion) {
    throw "Refusing non-forward update: installed $currentVersion, candidate $candidateVersion."
}
$candidateHash = (Get-FileHash -LiteralPath $CandidateExecutable -Algorithm SHA256).Hash
if (-not $PSCmdlet.ShouldProcess("$installedExecutable ($currentVersion)", "Install signed scanner version $candidateVersion")) {
    return
}

$staged = Join-Path $installDirectory ("sai-scanner.exe.staged-" + [guid]::NewGuid().ToString("N"))
$backup = Join-Path $installDirectory ("sai-scanner.exe.rollback-" + [guid]::NewGuid().ToString("N"))
$oldMoved = $false
$newInstalled = $false
try {
    Copy-Item -LiteralPath $CandidateExecutable -Destination $staged
    if ((Get-FileHash -LiteralPath $staged -Algorithm SHA256).Hash -ne $candidateHash) {
        throw "Staged scanner SHA-256 does not match the release candidate."
    }
    Assert-ApprovedSignature -Path $staged
    if ((Get-ScannerVersion -Path $staged) -ne $candidateVersion) {
        throw "Staged scanner version changed during copy."
    }

    foreach ($name in $taskNames) { Stop-ScheduledTask -TaskName $name -ErrorAction Stop }
    $deadline = (Get-Date).AddSeconds($StopTimeoutSeconds)
    do {
        $running = Get-CimInstance Win32_Process -Filter "Name = 'sai-scanner.exe'" |
            Where-Object { $_.ExecutablePath -eq $installedExecutable }
        $states = @($taskNames | ForEach-Object { (Get-ScheduledTask -TaskName $_).State })
        if (-not $running -and ($states -notcontains 'Running')) { break }
        Start-Sleep -Milliseconds 500
    } while ((Get-Date) -lt $deadline)
    $running = Get-CimInstance Win32_Process -Filter "Name = 'sai-scanner.exe'" |
        Where-Object { $_.ExecutablePath -eq $installedExecutable }
    $remainingRunningTasks = @(
        $taskNames | ForEach-Object {
            $task = Get-ScheduledTask -TaskName $_ -ErrorAction Stop
            if ($task.State -eq 'Running') { $_ }
        }
    )
    if ($running) {
        throw "Scanner process did not stop within $StopTimeoutSeconds seconds."
    }
    if ($remainingRunningTasks.Count -gt 0) {
        throw "Scanner scheduled task(s) did not stop within $StopTimeoutSeconds seconds: $($remainingRunningTasks -join ', ')."
    }

    Move-Item -LiteralPath $installedExecutable -Destination $backup
    $oldMoved = $true
    Move-Item -LiteralPath $staged -Destination $installedExecutable
    $newInstalled = $true

    Assert-ApprovedSignature -Path $installedExecutable
    if ((Get-ScannerVersion -Path $installedExecutable) -ne $candidateVersion) {
        throw "Installed scanner version verification failed."
    }
    if ((Get-FileHash -LiteralPath $installedExecutable -Algorithm SHA256).Hash -ne $candidateHash) {
        throw "Installed scanner SHA-256 verification failed."
    }

    # Local queue status is an offline-safe startup/health check; it does not
    # require server reachability or expose the DPAPI-protected token.
    $config = Get-Content -LiteralPath $configPath -Raw | ConvertFrom-Json
    $env:SAI_AGENT_QUEUE_PATH = [string]$config.queue_file
    & $installedExecutable status
    if ($LASTEXITCODE -ne 0) { throw "Updated scanner failed its local queue health check ($LASTEXITCODE)." }

    foreach ($name in $taskNames) { Start-ScheduledTask -TaskName $name -ErrorAction Stop }
    Write-Host "Updated School Asset Intelligence scanner from $currentVersion to $candidateVersion."
    Write-Host "Local queue and DPAPI-protected credentials were preserved."
    Write-Host "Verified rollback executable retained at: $backup"
}
catch {
    $failure = $_
    foreach ($name in $taskNames) { Stop-ScheduledTask -TaskName $name -ErrorAction SilentlyContinue }
    if ($newInstalled -and (Test-Path -LiteralPath $installedExecutable)) {
        Remove-Item -LiteralPath $installedExecutable -Force
    }
    if ($oldMoved -and (Test-Path -LiteralPath $backup)) {
        Move-Item -LiteralPath $backup -Destination $installedExecutable
    }
    if (Test-Path -LiteralPath $installedExecutable) {
        foreach ($name in $taskNames) {
            try { Start-ScheduledTask -TaskName $name -ErrorAction Stop }
            catch { Write-Warning "Could not restart task '$name' after rollback: $_" }
        }
    }
    throw $failure
}
finally {
    if (Test-Path -LiteralPath $staged) { Remove-Item -LiteralPath $staged -Force }
}
