param(
    [ValidateSet('All', 'NonexistentDrive', 'InvalidUtf8', 'PersistenceSabotage')]
    [string]$AdversarialCase = 'All'
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
# run_compact のステップとして呼ばれると、要約行が既定コードページで壊れて復号に失敗する。
# 他の case runner と同じ固定をここでも行う。
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false, $true)

function Assert-Equal {
    param(
        [Parameter(Mandatory)]
        [AllowNull()]
        [object]$Actual,

        [Parameter(Mandatory)]
        [AllowNull()]
        [object]$Expected,

        [Parameter(Mandatory)]
        [string]$Message
    )

    if ($Actual -ne $Expected) {
        throw "$Message`nExpected: $Expected`nActual:   $Actual"
    }
}

function Assert-True {
    param(
        [Parameter(Mandatory)]
        [bool]$Condition,

        [Parameter(Mandatory)]
        [string]$Message
    )

    if (-not $Condition) {
        throw $Message
    }
}

$repositoryRoot = Split-Path -Parent $PSScriptRoot
$modulePath = Join-Path $PSScriptRoot 'test_support/CapturedCommand.psm1'
Import-Module ([WildcardPattern]::Escape($modulePath)) -Force

$probeRoot = Join-Path $repositoryRoot ('target/test-logs/output-contract-{0}' -f [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $probeRoot -Force

$successProbePath = Join-Path $probeRoot 'success probe.ps1'
$failureProbePath = Join-Path $probeRoot 'failure probe.ps1'
$mustNotStartProbePath = Join-Path $probeRoot 'must not start probe.ps1'
$invalidUtf8ProbePath = Join-Path $probeRoot 'invalid utf8 probe.ps1'
$persistenceSabotageProbePath = Join-Path $probeRoot 'persistence sabotage probe.ps1'
$timeoutProbePath = Join-Path $probeRoot 'timeout probe.ps1'

@'
param([Parameter(Mandatory)][string]$Value)
$utf8 = [System.Text.UTF8Encoding]::new($false)
$stdoutBytes = $utf8.GetBytes("SUCCESS_STDOUT_SENTINEL:日本語😀:$Value  `r`n成功二行目 `r`n")
$stderrBytes = $utf8.GetBytes("SUCCESS_STDERR_SENTINEL:日本語😀  `r`n")
([Console]::OpenStandardOutput()).Write($stdoutBytes, 0, $stdoutBytes.Length)
([Console]::OpenStandardError()).Write($stderrBytes, 0, $stderrBytes.Length)
exit 0
'@ | Set-Content -LiteralPath $successProbePath -Encoding utf8NoBOM

@'
$utf8 = [System.Text.UTF8Encoding]::new($false)
$stdoutBytes = $utf8.GetBytes("FAILURE_STDOUT_SENTINEL:日本語😀  `r`n")
$stderrBytes = $utf8.GetBytes("FAILURE_STDERR_SENTINEL:日本語😀 `r`n追加診断  `r`n")
([Console]::OpenStandardOutput()).Write($stdoutBytes, 0, $stdoutBytes.Length)
([Console]::OpenStandardError()).Write($stderrBytes, 0, $stderrBytes.Length)
exit 7
'@ | Set-Content -LiteralPath $failureProbePath -Encoding utf8NoBOM

@'
param([Parameter(Mandatory)][string]$MarkerPath)
[System.IO.File]::WriteAllText($MarkerPath, 'CHILD_STARTED')
exit 0
'@ | Set-Content -LiteralPath $mustNotStartProbePath -Encoding utf8NoBOM

@'
$invalidUtf8 = [byte[]]@(0xC3, 0x28)
$stderrBytes = [System.Text.UTF8Encoding]::new($false).GetBytes("INVALID_UTF8_STDERR_SENTINEL`r`n")
([Console]::OpenStandardOutput()).Write($invalidUtf8, 0, $invalidUtf8.Length)
([Console]::OpenStandardError()).Write($stderrBytes, 0, $stderrBytes.Length)
exit 0
'@ | Set-Content -LiteralPath $invalidUtf8ProbePath -Encoding utf8NoBOM

@'
param(
    [Parameter(Mandatory)][string]$StdoutLogPath,
    [Parameter(Mandatory)][string]$StartedMarkerPath
)
Remove-Item -LiteralPath $StdoutLogPath -Force
$null = [System.IO.Directory]::CreateDirectory($StdoutLogPath)
[System.IO.File]::WriteAllText($StartedMarkerPath, 'CHILD_STARTED')
$utf8 = [System.Text.UTF8Encoding]::new($false)
$stdoutBytes = $utf8.GetBytes("SABOTAGE_STDOUT_SENTINEL`r`n")
$stderrBytes = $utf8.GetBytes("SABOTAGE_STDERR_SENTINEL`r`n")
([Console]::OpenStandardOutput()).Write($stdoutBytes, 0, $stdoutBytes.Length)
([Console]::OpenStandardError()).Write($stderrBytes, 0, $stderrBytes.Length)
exit 0
'@ | Set-Content -LiteralPath $persistenceSabotageProbePath -Encoding utf8NoBOM

@'
Start-Sleep -Seconds 30
exit 0
'@ | Set-Content -LiteralPath $timeoutProbePath -Encoding utf8NoBOM

$pwshPath = (Get-Command pwsh -CommandType Application | Select-Object -First 1).Source
$argumentWithSpaces = 'argument value with spaces'
$expectedSuccessStdout = "SUCCESS_STDOUT_SENTINEL:日本語😀:$argumentWithSpaces  `r`n成功二行目 `r`n"
$expectedSuccessStderr = "SUCCESS_STDERR_SENTINEL:日本語😀  `r`n"
$expectedFailureStdout = "FAILURE_STDOUT_SENTINEL:日本語😀  `r`n"
$expectedFailureStderr = "FAILURE_STDERR_SENTINEL:日本語😀 `r`n追加診断  `r`n"
$utf8WithoutBom = [System.Text.UTF8Encoding]::new($false)

$successInvocationOutput = @(
    Invoke-CapturedCommand `
        -Name 'success-probe' `
        -FilePath $pwshPath `
        -ArgumentList @('-NoProfile', '-File', $successProbePath, $argumentWithSpaces) `
        -WorkingDirectory $repositoryRoot `
        -LogDirectory $probeRoot
)

Assert-Equal -Actual $successInvocationOutput.Count -Expected 1 -Message 'Success capture must return exactly one result object without leaking child output.'
$successResult = $successInvocationOutput[0]
Assert-Equal -Actual $successResult.Name -Expected 'success-probe' -Message 'Success result must preserve the command name.'
Assert-True -Condition $successResult.Started -Message 'Success result must report that the process started.'
Assert-True -Condition (-not $successResult.TimedOut) -Message 'A completed success must report TimedOut=false.'
Assert-Equal -Actual $successResult.ExitCode -Expected 0 -Message 'Success result must preserve exit code 0.'
Assert-True -Condition ($successResult.DurationMs -ge 0) -Message 'Success result must include a non-negative duration.'
Assert-Equal -Actual $successResult.StartError -Expected $null -Message 'A started command must not report a start error.'
Assert-True -Condition (Test-Path -LiteralPath $successResult.StdoutPath -PathType Leaf) -Message 'Success stdout log must exist.'
Assert-True -Condition (Test-Path -LiteralPath $successResult.StderrPath -PathType Leaf) -Message 'Success stderr log must exist.'
Assert-Equal -Actual $successResult.StdoutText -Expected $expectedSuccessStdout -Message 'Success stdout text must preserve non-ASCII text, trailing spaces, newlines, and an argument containing spaces.'
Assert-Equal -Actual $successResult.StderrText -Expected $expectedSuccessStderr -Message 'Success stderr text must be captured byte-for-byte after decoding.'
Assert-Equal -Actual (Get-Content -Raw -LiteralPath $successResult.StdoutPath) -Expected $expectedSuccessStdout -Message 'Success stdout log must exactly match the expected text.'
Assert-Equal -Actual (Get-Content -Raw -LiteralPath $successResult.StderrPath) -Expected $expectedSuccessStderr -Message 'Success stderr log must exactly match the expected text.'
Assert-Equal -Actual ([Convert]::ToHexString([System.IO.File]::ReadAllBytes($successResult.StdoutPath))) -Expected ([Convert]::ToHexString($utf8WithoutBom.GetBytes($expectedSuccessStdout))) -Message 'Success stdout log must be UTF-8 without a BOM.'
Assert-Equal -Actual ([Convert]::ToHexString([System.IO.File]::ReadAllBytes($successResult.StderrPath))) -Expected ([Convert]::ToHexString($utf8WithoutBom.GetBytes($expectedSuccessStderr))) -Message 'Success stderr log must be UTF-8 without a BOM.'

$failureInvocationOutput = @(
    Invoke-CapturedCommand `
        -Name 'failure-probe' `
        -FilePath $pwshPath `
        -ArgumentList @('-NoProfile', '-File', $failureProbePath) `
        -WorkingDirectory $repositoryRoot `
        -LogDirectory $probeRoot
)

Assert-Equal -Actual $failureInvocationOutput.Count -Expected 1 -Message 'Failure capture must return exactly one structured result object.'
$failureResult = $failureInvocationOutput[0]
Assert-True -Condition $failureResult.Started -Message 'Failure result must report that the process started.'
Assert-True -Condition (-not $failureResult.TimedOut) -Message 'A completed failure must report TimedOut=false.'
Assert-Equal -Actual $failureResult.ExitCode -Expected 7 -Message 'Failure result must preserve the child exit code.'
Assert-True -Condition ($failureResult.DurationMs -ge 0) -Message 'Failure result must include a non-negative duration.'
Assert-Equal -Actual $failureResult.StartError -Expected $null -Message 'A started failing command must not report a start error.'
Assert-True -Condition (Test-Path -LiteralPath $failureResult.StdoutPath -PathType Leaf) -Message 'Failure stdout log must exist.'
Assert-True -Condition (Test-Path -LiteralPath $failureResult.StderrPath -PathType Leaf) -Message 'Failure stderr log must exist.'
Assert-Equal -Actual $failureResult.StdoutText -Expected $expectedFailureStdout -Message 'Failure stdout sentinel, non-ASCII text, trailing spaces, and newline must remain in the result.'
Assert-Equal -Actual $failureResult.StderrText -Expected $expectedFailureStderr -Message 'Failure stderr diagnostics must remain exactly in the result.'
Assert-Equal -Actual (Get-Content -Raw -LiteralPath $failureResult.StdoutPath) -Expected $expectedFailureStdout -Message 'Failure stdout log must exactly match the expected text.'
Assert-Equal -Actual (Get-Content -Raw -LiteralPath $failureResult.StderrPath) -Expected $expectedFailureStderr -Message 'Failure stderr log must exactly match the expected text.'
Assert-Equal -Actual ([Convert]::ToHexString([System.IO.File]::ReadAllBytes($failureResult.StdoutPath))) -Expected ([Convert]::ToHexString($utf8WithoutBom.GetBytes($expectedFailureStdout))) -Message 'Failure stdout log must be UTF-8 without a BOM.'
Assert-Equal -Actual ([Convert]::ToHexString([System.IO.File]::ReadAllBytes($failureResult.StderrPath))) -Expected ([Convert]::ToHexString($utf8WithoutBom.GetBytes($expectedFailureStderr))) -Message 'Failure stderr log must be UTF-8 without a BOM.'

$timeoutInvocationOutput = @(
    Invoke-CapturedCommand `
        -Name 'timeout-probe' `
        -FilePath $pwshPath `
        -ArgumentList @('-NoProfile', '-File', $timeoutProbePath) `
        -WorkingDirectory $repositoryRoot `
        -LogDirectory $probeRoot `
        -TimeoutMilliseconds 100
)

Assert-Equal -Actual $timeoutInvocationOutput.Count -Expected 1 -Message 'A timed-out command must return exactly one structured result.'
$timeoutResult = $timeoutInvocationOutput[0]
Assert-True -Condition $timeoutResult.Started -Message 'A timed-out command must report that it started.'
Assert-True -Condition $timeoutResult.TimedOut -Message 'A command that exceeds its deadline must report TimedOut=true.'
Assert-True -Condition ($timeoutResult.ExitCode -ne 0) -Message 'A timed-out command must report a nonzero exit code.'
Assert-Equal -Actual $timeoutResult.StartError -Expected $null -Message 'A timeout after process start is not a start error.'
Assert-True -Condition ($timeoutResult.DurationMs -lt 5000) -Message 'The timeout probe must be terminated near its deadline.'

$missingExecutablePath = Join-Path $probeRoot 'command-that-does-not-exist.exe'
$startFailureInvocationOutput = @(
    Invoke-CapturedCommand `
        -Name 'start-failure-probe' `
        -FilePath $missingExecutablePath `
        -ArgumentList @() `
        -WorkingDirectory $repositoryRoot `
        -LogDirectory $probeRoot
)

Assert-Equal -Actual $startFailureInvocationOutput.Count -Expected 1 -Message 'A process start failure must return exactly one structured result instead of throwing.'
$startFailureResult = $startFailureInvocationOutput[0]
Assert-Equal -Actual $startFailureResult.Name -Expected 'start-failure-probe' -Message 'A process start failure must preserve the command name.'
Assert-True -Condition (-not $startFailureResult.Started) -Message 'A process start failure must report Started=false.'
Assert-True -Condition ($startFailureResult.ExitCode -ne 0) -Message 'A process start failure must report a nonzero exit code.'
Assert-True -Condition (-not [string]::IsNullOrWhiteSpace($startFailureResult.StartError)) -Message 'A process start failure must include an actionable StartError.'
Assert-True -Condition $startFailureResult.StartError.Contains($missingExecutablePath) -Message 'A process start failure diagnostic must identify the missing executable.'
Assert-Equal -Actual $startFailureResult.StdoutText -Expected '' -Message 'A process start failure must expose an empty stdout channel.'
Assert-True -Condition $startFailureResult.StderrText.Contains($startFailureResult.StartError) -Message 'A process start failure must expose its diagnostic through the stderr failure-display channel.'
Assert-True -Condition (Test-Path -LiteralPath $startFailureResult.StdoutPath -PathType Leaf) -Message 'A process start failure must create its stdout log when the log directory is usable.'
Assert-True -Condition (Test-Path -LiteralPath $startFailureResult.StderrPath -PathType Leaf) -Message 'A process start failure must create its stderr diagnostic log when the log directory is usable.'
Assert-Equal -Actual ([System.IO.File]::ReadAllBytes($startFailureResult.StdoutPath).Length) -Expected 0 -Message 'A process start failure stdout log must remain empty.'
Assert-Equal -Actual (Get-Content -Raw -LiteralPath $startFailureResult.StderrPath) -Expected $startFailureResult.StderrText -Message 'A process start failure stderr log must match the structured diagnostic text.'
Assert-Equal -Actual ([Convert]::ToHexString([System.IO.File]::ReadAllBytes($startFailureResult.StderrPath))) -Expected ([Convert]::ToHexString($utf8WithoutBom.GetBytes($startFailureResult.StderrText))) -Message 'A process start failure stderr log must be UTF-8 without a BOM.'

$autoCreatedLogDirectory = Join-Path $probeRoot 'missing/nested-log-directory'
$autoCreatedInvocationOutput = @(
    Invoke-CapturedCommand `
        -Name 'auto-create-log-directory-probe' `
        -FilePath $pwshPath `
        -ArgumentList @('-NoProfile', '-File', $successProbePath, $argumentWithSpaces) `
        -WorkingDirectory $repositoryRoot `
        -LogDirectory $autoCreatedLogDirectory
)

Assert-Equal -Actual $autoCreatedInvocationOutput.Count -Expected 1 -Message 'A missing log directory must be created without leaking child output.'
$autoCreatedResult = $autoCreatedInvocationOutput[0]
Assert-True -Condition $autoCreatedResult.Started -Message 'A command must start after its missing log directory is created.'
Assert-Equal -Actual $autoCreatedResult.ExitCode -Expected 0 -Message 'Automatic log directory creation must preserve the child exit code.'
Assert-True -Condition (Test-Path -LiteralPath $autoCreatedLogDirectory -PathType Container) -Message 'A missing nested log directory must be created automatically.'
Assert-Equal -Actual (Get-Content -Raw -LiteralPath $autoCreatedResult.StdoutPath) -Expected $expectedSuccessStdout -Message 'Automatic log directory creation must preserve stdout in its log.'
Assert-Equal -Actual (Get-Content -Raw -LiteralPath $autoCreatedResult.StderrPath) -Expected $expectedSuccessStderr -Message 'Automatic log directory creation must preserve stderr in its log.'

$blockingLogParent = Join-Path $probeRoot 'log-parent-is-a-file'
[System.IO.File]::WriteAllText($blockingLogParent, 'not a directory', $utf8WithoutBom)
$uncreatableLogDirectory = Join-Path $blockingLogParent 'nested-log-directory'
$mustNotStartMarker = Join-Path $probeRoot 'must-not-start.marker'
$logPreparationFailureOutput = @(
    Invoke-CapturedCommand `
        -Name 'log-preparation-failure-probe' `
        -FilePath $pwshPath `
        -ArgumentList @('-NoProfile', '-File', $mustNotStartProbePath, $mustNotStartMarker) `
        -WorkingDirectory $repositoryRoot `
        -LogDirectory $uncreatableLogDirectory
)

Assert-Equal -Actual $logPreparationFailureOutput.Count -Expected 1 -Message 'An unusable log path must return exactly one structured result instead of throwing.'
$logPreparationFailureResult = $logPreparationFailureOutput[0]
Assert-Equal -Actual $logPreparationFailureResult.Name -Expected 'log-preparation-failure-probe' -Message 'A log preparation failure must preserve the command name.'
Assert-True -Condition (-not $logPreparationFailureResult.Started) -Message 'A command must not start when its log directory cannot be prepared.'
Assert-True -Condition ($logPreparationFailureResult.ExitCode -ne 0) -Message 'A log preparation failure must report a nonzero exit code.'
Assert-True -Condition ($logPreparationFailureResult.DurationMs -ge 0) -Message 'A log preparation failure must include a non-negative duration.'
Assert-True -Condition (-not [string]::IsNullOrWhiteSpace($logPreparationFailureResult.StartError)) -Message 'A log preparation failure must include an actionable error.'
Assert-True -Condition $logPreparationFailureResult.StartError.Contains($uncreatableLogDirectory) -Message 'A log preparation diagnostic must identify the unusable log directory.'
Assert-Equal -Actual $logPreparationFailureResult.StdoutText -Expected '' -Message 'A command that was not started must expose an empty stdout channel.'
Assert-True -Condition $logPreparationFailureResult.StderrText.Contains($logPreparationFailureResult.StartError) -Message 'A log preparation failure must expose its diagnostic through the stderr failure-display channel.'
Assert-Equal -Actual (Split-Path -Parent $logPreparationFailureResult.StdoutPath) -Expected $uncreatableLogDirectory -Message 'A log preparation failure must return the intended stdout log path.'
Assert-Equal -Actual (Split-Path -Parent $logPreparationFailureResult.StderrPath) -Expected $uncreatableLogDirectory -Message 'A log preparation failure must return the intended stderr log path.'
Assert-True -Condition (-not (Test-Path -LiteralPath $mustNotStartMarker)) -Message 'The child process must not start when log preparation fails.'

# Only Windows has a drive letter that cannot resolve. Elsewhere `Q:\name` is an ordinary relative
# file name, so this probe would create its log directory and start the child instead of failing.
if ($AdversarialCase -eq 'NonexistentDrive' -and -not $IsWindows) {
    throw 'The NonexistentDrive contract case only applies to Windows.'
}

if ($IsWindows -and $AdversarialCase -in @('All', 'NonexistentDrive')) {
    $missingDriveLetter = @('Q', 'Z', 'Y', 'X', 'W', 'V', 'U', 'T', 'S', 'R', 'P', 'O', 'N', 'M', 'L', 'K', 'J', 'I', 'H', 'G', 'F', 'E', 'D') |
        Where-Object { -not [System.IO.Directory]::Exists("${_}:\") } |
        Select-Object -First 1
    Assert-True -Condition (-not [string]::IsNullOrEmpty($missingDriveLetter)) -Message 'The nonexistent-drive contract test requires at least one unused drive letter.'

    $missingDriveLogDirectory = "${missingDriveLetter}:\captured-command-$([guid]::NewGuid().ToString('N'))"
    $missingDriveMarker = Join-Path $probeRoot 'missing-drive-must-not-start.marker'
    $missingDriveOutput = @(
        Invoke-CapturedCommand `
            -Name 'missing-drive-probe' `
            -FilePath $pwshPath `
            -ArgumentList @('-NoProfile', '-File', $mustNotStartProbePath, $missingDriveMarker) `
            -WorkingDirectory $repositoryRoot `
            -LogDirectory $missingDriveLogDirectory
    )

    Assert-Equal -Actual $missingDriveOutput.Count -Expected 1 -Message 'A nonexistent log drive must return one structured result instead of leaking a path-composition exception.'
    $missingDriveResult = $missingDriveOutput[0]
    Assert-True -Condition (-not $missingDriveResult.Started) -Message 'A command must not start when its log drive does not exist.'
    Assert-True -Condition ($missingDriveResult.ExitCode -ne 0) -Message 'A nonexistent log drive must produce a nonzero result.'
    Assert-True -Condition $missingDriveResult.StartError.Contains($missingDriveLogDirectory) -Message 'A nonexistent-drive diagnostic must identify the requested log directory.'
    Assert-True -Condition $missingDriveResult.StderrText.Contains($missingDriveResult.StartError) -Message 'A nonexistent-drive failure must use the structured stderr failure-display channel.'
    Assert-True -Condition (-not (Test-Path -LiteralPath $missingDriveMarker)) -Message 'The child process must not start when path composition or log preparation fails.'
}

if ($AdversarialCase -in @('All', 'InvalidUtf8')) {
    $invalidUtf8LogDirectory = Join-Path $probeRoot 'invalid-utf8-logs'
    $invalidUtf8Output = @(
        Invoke-CapturedCommand `
            -Name 'invalid-utf8-probe' `
            -FilePath $pwshPath `
            -ArgumentList @('-NoProfile', '-File', $invalidUtf8ProbePath) `
            -WorkingDirectory $repositoryRoot `
            -LogDirectory $invalidUtf8LogDirectory
    )

    Assert-Equal -Actual $invalidUtf8Output.Count -Expected 1 -Message 'Invalid UTF-8 must return one structured boundary-failure result instead of leaking a decoder exception.'
    $invalidUtf8Result = $invalidUtf8Output[0]
    Assert-True -Condition $invalidUtf8Result.Started -Message 'Invalid UTF-8 occurs after the child starts and must preserve Started=true.'
    Assert-True -Condition ($invalidUtf8Result.ExitCode -ne 0) -Message 'Invalid UTF-8 must make the capture boundary nonzero even when the child exits zero.'
    Assert-True -Condition (-not [string]::IsNullOrWhiteSpace($invalidUtf8Result.StartError)) -Message 'Invalid UTF-8 must produce a structured boundary error.'
    Assert-True -Condition $invalidUtf8Result.StartError.Contains('stdout') -Message 'The decoder failure must identify the affected stdout channel.'
    Assert-True -Condition $invalidUtf8Result.StderrText.Contains('INVALID_UTF8_STDERR_SENTINEL') -Message 'A stdout decoder failure must preserve independently captured stderr text.'
    Assert-True -Condition $invalidUtf8Result.StderrText.Contains($invalidUtf8Result.StartError) -Message 'A decoder failure must be available through the stderr failure-display channel.'
    Assert-True -Condition (Test-Path -LiteralPath $invalidUtf8Result.StderrPath -PathType Leaf) -Message 'A decoder failure must persist the valid stderr channel when possible.'
    Assert-Equal -Actual (Get-Content -Raw -LiteralPath $invalidUtf8Result.StderrPath) -Expected $invalidUtf8Result.StderrText -Message 'A decoder failure stderr log must match the structured result.'
}

if ($AdversarialCase -in @('All', 'PersistenceSabotage')) {
    $sabotageLogDirectory = Join-Path $probeRoot 'post-start-persistence-logs'
    $sabotagedStdoutPath = Join-Path $sabotageLogDirectory 'post-start-log-sabotage.stdout.log'
    $sabotageStartedMarker = Join-Path $probeRoot 'persistence-sabotage-started.marker'
    $sabotageOutput = @(
        Invoke-CapturedCommand `
            -Name 'post-start-log-sabotage' `
            -FilePath $pwshPath `
            -ArgumentList @('-NoProfile', '-File', $persistenceSabotageProbePath, $sabotagedStdoutPath, $sabotageStartedMarker) `
            -WorkingDirectory $repositoryRoot `
            -LogDirectory $sabotageLogDirectory
    )

    Assert-Equal -Actual $sabotageOutput.Count -Expected 1 -Message 'A post-start log persistence failure must return one structured result instead of throwing.'
    $sabotageResult = $sabotageOutput[0]
    Assert-True -Condition $sabotageResult.Started -Message 'A post-start persistence failure must preserve Started=true.'
    Assert-True -Condition ($sabotageResult.ExitCode -ne 0) -Message 'A post-start persistence failure must make the overall result nonzero.'
    Assert-True -Condition (Test-Path -LiteralPath $sabotageStartedMarker -PathType Leaf) -Message 'The persistence sabotage must prove that the child actually started.'
    Assert-True -Condition $sabotageResult.StdoutText.Contains('SABOTAGE_STDOUT_SENTINEL') -Message 'A persistence failure must retain stdout already captured in memory.'
    Assert-True -Condition $sabotageResult.StderrText.Contains('SABOTAGE_STDERR_SENTINEL') -Message 'A persistence failure must retain stderr already captured in memory.'
    Assert-True -Condition $sabotageResult.StartError.Contains($sabotagedStdoutPath) -Message 'A persistence failure must identify the log path that could not be saved.'
    Assert-True -Condition $sabotageResult.StderrText.Contains($sabotageResult.StartError) -Message 'A persistence failure must use the structured stderr failure-display channel.'
    Assert-True -Condition (-not (Test-Path -LiteralPath $sabotageResult.StdoutPath -PathType Leaf)) -Message 'The result must not imply that a sabotaged stdout log exists as a file.'
    Assert-True -Condition (Test-Path -LiteralPath $sabotageResult.StderrPath -PathType Leaf) -Message 'Failure to persist stdout must not prevent stderr persistence.'
    Assert-Equal -Actual (Get-Content -Raw -LiteralPath $sabotageResult.StderrPath) -Expected $sabotageResult.StderrText -Message 'The surviving stderr log must contain its captured text and persistence diagnostic.'
}

$compactRunnerPath = Join-Path $PSScriptRoot 'run_compact.ps1'
. $compactRunnerPath -LibraryOnly

$cargoSuccessSample = @'
running 2 tests
test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.01s

running 3 tests
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
'@
$cargoSuccessSummary = ConvertFrom-CargoTestOutput -Text $cargoSuccessSample
Assert-True -Condition $cargoSuccessSummary.Parsed -Message 'Cargo success output must be parsed.'
Assert-Equal -Actual $cargoSuccessSummary.Kind -Expected 'Cargo' -Message 'Cargo summary must identify its kind.'
Assert-Equal -Actual $cargoSuccessSummary.Passed -Expected 5 -Message 'Cargo passed counts from multiple test binaries must be summed.'
Assert-Equal -Actual $cargoSuccessSummary.Failed -Expected 0 -Message 'Cargo success sample must report zero failures.'
Assert-Equal -Actual $cargoSuccessSummary.Ignored -Expected 1 -Message 'Cargo ignored counts from multiple test binaries must be summed.'
Assert-True -Condition (Test-CompactStepSucceeded -ExitCode 0 -Summary $cargoSuccessSummary) -Message 'Exit zero plus a parsed failure-free Cargo summary must succeed.'

$cargoFailureSample = @'
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: FAILED. 1 passed; 2 failed; 3 ignored; 0 measured; 0 filtered out; finished in 0.01s
'@
$cargoFailureSummary = ConvertFrom-CargoTestOutput -Text $cargoFailureSample
Assert-True -Condition $cargoFailureSummary.Parsed -Message 'Cargo FAILED output must still be parsed.'
Assert-Equal -Actual $cargoFailureSummary.Passed -Expected 5 -Message 'Cargo failure output must retain all passed counts.'
Assert-Equal -Actual $cargoFailureSummary.Failed -Expected 2 -Message 'Cargo failure counts must be summed.'
Assert-Equal -Actual $cargoFailureSummary.Ignored -Expected 3 -Message 'Cargo failure output must retain ignored counts.'
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 101 -Summary $cargoFailureSummary)) -Message 'A nonzero child exit must fail even when a summary was parsed.'

$caseSuccessSample = '合計: 23  PASS: 23  FAIL: 0  SKIP: 0'
$caseSuccessSummary = ConvertFrom-CaseRunnerOutput -Text $caseSuccessSample
Assert-True -Condition $caseSuccessSummary.Parsed -Message 'Snapshot/E2E success output must be parsed.'
Assert-Equal -Actual $caseSuccessSummary.Kind -Expected 'Case' -Message 'Snapshot/E2E summary must identify its kind.'
Assert-Equal -Actual $caseSuccessSummary.Total -Expected 23 -Message 'Case total must be parsed without a hard-coded expected count.'
Assert-Equal -Actual $caseSuccessSummary.Passed -Expected 23 -Message 'Case passed count must be parsed.'
Assert-Equal -Actual $caseSuccessSummary.Failed -Expected 0 -Message 'Case failed count must be parsed.'
Assert-Equal -Actual $caseSuccessSummary.Skipped -Expected 0 -Message 'Case skipped count must be parsed.'
Assert-True -Condition (Test-CompactStepSucceeded -ExitCode 0 -Summary $caseSuccessSummary) -Message 'Exit zero plus a parsed failure-free case summary must succeed.'

$caseFailureSummary = ConvertFrom-CaseRunnerOutput -Text '合計: 29 PASS: 25 FAIL: 3 SKIP: 1'
Assert-Equal -Actual $caseFailureSummary.Total -Expected 29 -Message 'Case parser must accept counts other than the current suite size.'
Assert-Equal -Actual $caseFailureSummary.Failed -Expected 3 -Message 'Case parser must retain failure counts.'
Assert-Equal -Actual $caseFailureSummary.Skipped -Expected 1 -Message 'Case parser must retain skip counts.'
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 0 -Summary $caseFailureSummary)) -Message 'Reported FAIL or SKIP must fail even when the child exit is zero.'

$unparsedCargoSummary = ConvertFrom-CargoTestOutput -Text 'cargo exited without a test result line'
Assert-True -Condition (-not $unparsedCargoSummary.Parsed) -Message 'Unrecognized Cargo output must be explicitly unparsed.'
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 0 -Summary $unparsedCargoSummary)) -Message 'Exit zero with an unparsed summary must be a reporting contract failure.'

$unparsedCaseSummary = ConvertFrom-CaseRunnerOutput -Text '全テストパス！'
Assert-True -Condition (-not $unparsedCaseSummary.Parsed) -Message 'Unrecognized case-runner output must be explicitly unparsed.'
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 0 -Summary $unparsedCaseSummary)) -Message 'A case runner cannot succeed when its summary is absent.'


$caseFailOnlySummary = ConvertFrom-CaseRunnerOutput -Text '合計: 23 PASS: 22 FAIL: 1 SKIP: 0'
Assert-True -Condition $caseFailOnlySummary.Parsed -Message 'A case summary that reports only failures must still parse.'
Assert-Equal -Actual $caseFailOnlySummary.Failed -Expected 1 -Message 'A FAIL-only case summary must retain its failure count.'
Assert-Equal -Actual $caseFailOnlySummary.Skipped -Expected 0 -Message 'A FAIL-only case summary must report zero skips.'
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 0 -Summary $caseFailOnlySummary)) -Message 'A reported FAIL on its own must fail the step even when the child exit is zero.'

$caseSkipOnlySummary = ConvertFrom-CaseRunnerOutput -Text '合計: 23 PASS: 22 FAIL: 0 SKIP: 1'
Assert-True -Condition $caseSkipOnlySummary.Parsed -Message 'A case summary that reports only skips must still parse.'
Assert-Equal -Actual $caseSkipOnlySummary.Failed -Expected 0 -Message 'A SKIP-only case summary must report zero failures.'
Assert-Equal -Actual $caseSkipOnlySummary.Skipped -Expected 1 -Message 'A SKIP-only case summary must retain its skip count.'
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 0 -Summary $caseSkipOnlySummary)) -Message 'A reported SKIP on its own must fail the step even when the child exit is zero.'

$cargoFailedOnlySummary = ConvertFrom-CargoTestOutput -Text 'test result: FAILED. 1 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s'
Assert-True -Condition $cargoFailedOnlySummary.Parsed -Message 'A cargo FAILED summary without ignored tests must still parse.'
Assert-Equal -Actual $cargoFailedOnlySummary.Failed -Expected 2 -Message 'A FAILED-only cargo summary must retain its failure count.'
Assert-Equal -Actual $cargoFailedOnlySummary.Ignored -Expected 0 -Message 'A FAILED-only cargo summary must report zero ignored tests.'
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 0 -Summary $cargoFailedOnlySummary)) -Message 'A reported cargo failure on its own must fail the step even when the child exit is zero.'

$cargoIgnoredOnlySummary = ConvertFrom-CargoTestOutput -Text 'test result: ok. 1 passed; 0 failed; 4 ignored; 0 measured; 0 filtered out; finished in 0.01s'
Assert-Equal -Actual $cargoIgnoredOnlySummary.Ignored -Expected 4 -Message 'An ignored-only cargo summary must retain its ignored count.'
Assert-True -Condition (Test-CompactStepSucceeded -ExitCode 0 -Summary $cargoIgnoredOnlySummary) -Message 'Cargo ignored tests must never be treated as a step failure.'

Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 1 -Summary $cargoSuccessSummary)) -Message 'A nonzero child exit must fail the step even when its cargo summary reports no failures.'
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 1 -Summary $caseSuccessSummary)) -Message 'A nonzero child exit must fail the step even when its case summary reports no failures.'

$unknownStatusCargoSummary = ConvertFrom-CargoTestOutput -Text 'test result: MAYBE. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s'
Assert-True -Condition (-not $unknownStatusCargoSummary.Parsed) -Message 'An unknown cargo result status must not be accepted as a summary.'
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 0 -Summary $unknownStatusCargoSummary)) -Message 'An unknown cargo result status must fail the step.'

$truncatedCargoSummary = ConvertFrom-CargoTestOutput -Text 'test result: ok. 2 passed; 0 failed'
Assert-True -Condition (-not $truncatedCargoSummary.Parsed) -Message 'A cargo result line without every required count must not be parsed.'

$partiallyReadableCargoSample = @'
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 3 passed
'@
$partiallyReadableCargoSummary = ConvertFrom-CargoTestOutput -Text $partiallyReadableCargoSample
Assert-True -Condition (-not $partiallyReadableCargoSummary.Parsed) -Message 'One unreadable cargo result line must invalidate the whole summary instead of silently dropping a test binary.'

$overflowCargoSummary = ConvertFrom-CargoTestOutput -Text 'test result: ok. 99999999999999999999 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s'
Assert-True -Condition (-not $overflowCargoSummary.Parsed) -Message 'A cargo count beyond the supported range must be unparsed instead of throwing.'

$summationOverflowCargoSample = @'
test result: ok. 2000000000 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 2000000000 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
'@
$summationOverflowCargoSummary = ConvertFrom-CargoTestOutput -Text $summationOverflowCargoSample
Assert-True -Condition (-not $summationOverflowCargoSummary.Parsed) -Message 'A cargo total that cannot be summed safely must be unparsed instead of reported.'

$malformedCaseSummary = ConvertFrom-CaseRunnerOutput -Text '合計: 23  PASS: 23  FAIL: 0'
Assert-True -Condition (-not $malformedCaseSummary.Parsed) -Message 'A case summary line without every required count must not be parsed.'

$inconsistentCaseSummary = ConvertFrom-CaseRunnerOutput -Text '合計: 23 PASS: 20 FAIL: 1 SKIP: 0'
Assert-True -Condition (-not $inconsistentCaseSummary.Parsed) -Message 'A case total that disagrees with PASS plus FAIL plus SKIP must not be parsed.'
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 0 -Summary $inconsistentCaseSummary)) -Message 'An internally inconsistent case summary must fail the step.'

$duplicateCaseSample = @'
合計: 23  PASS: 23  FAIL: 0  SKIP: 0
合計: 23  PASS: 22  FAIL: 1  SKIP: 0
'@
$duplicateCaseSummary = ConvertFrom-CaseRunnerOutput -Text $duplicateCaseSample
Assert-True -Condition (-not $duplicateCaseSummary.Parsed) -Message 'Several case summaries in one stream are ambiguous and must not be parsed.'
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 0 -Summary $duplicateCaseSummary)) -Message 'An ambiguous case summary must fail the step.'

$overflowCaseSummary = ConvertFrom-CaseRunnerOutput -Text '合計: 99999999999999999999 PASS: 99999999999999999999 FAIL: 0 SKIP: 0'
Assert-True -Condition (-not $overflowCaseSummary.Parsed) -Message 'A case count beyond the supported range must be unparsed instead of throwing.'

Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 0 -Summary $null)) -Message 'A null summary must fail the step instead of throwing.'
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 0 -Summary 'ok')) -Message 'A summary that is not a structured result must fail the step instead of throwing.'
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 0 -Summary ([pscustomobject]@{ Parsed = $true }))) -Message 'A summary without a Kind must fail the step.'
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 0 -Summary ([pscustomobject]@{ Parsed = $true; Kind = 'Unknown'; Passed = 1; Failed = 0; Ignored = 0; Skipped = 0 }))) -Message 'An unknown summary Kind must fail the step instead of defaulting to success.'
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 0 -Summary ([pscustomobject]@{ Parsed = $true; Kind = 'Cargo'; Passed = 1 }))) -Message 'A Cargo summary missing required counts must fail the step.'
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 0 -Summary ([pscustomobject]@{ Parsed = $true; Kind = 'Case'; Total = 1; Passed = 1; Failed = 0 }))) -Message 'A Case summary missing its skip count must fail the step.'
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 0 -Summary ([pscustomobject]@{ Parsed = $true; Kind = 'Cargo'; Passed = 1; Failed = '0'; Ignored = 0 }))) -Message 'A count that is not an integer must fail the step instead of being coerced.'
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 0 -Summary ([pscustomobject]@{ Parsed = $true; Kind = 'Cargo'; Passed = -1; Failed = 0; Ignored = 0 }))) -Message 'A negative count must fail the step.'
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 0 -Summary ([pscustomobject]@{ Parsed = 'true'; Kind = 'Case'; Total = 1; Passed = 1; Failed = 0; Skipped = 0 }))) -Message 'A Parsed flag that is not a boolean must fail the step.'
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 0 -Summary @{ Parsed = $true; Kind = 'Case'; Total = 1; Passed = 1; Failed = 0; Skipped = 0 })) -Message 'A hashtable summary must fail the step instead of being trusted as a structured result.'

$trailingJunkCargoSummary = ConvertFrom-CargoTestOutput -Text 'test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s TRAILING_JUNK'
Assert-True -Condition (-not $trailingJunkCargoSummary.Parsed) -Message 'A cargo result line with unexpected trailing text must not be parsed.'

$missingTailCargoSummary = ConvertFrom-CargoTestOutput -Text 'test result: ok. 2 passed; 0 failed; 1 ignored'
Assert-True -Condition (-not $missingTailCargoSummary.Parsed) -Message 'A cargo result line that stops after the ignored count must not be parsed.'

$missingFinishedCargoSummary = ConvertFrom-CargoTestOutput -Text 'test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out'
Assert-True -Condition (-not $missingFinishedCargoSummary.Parsed) -Message 'A cargo result line without its finished-in tail must not be parsed.'

$okWithFailuresCargoSummary = ConvertFrom-CargoTestOutput -Text 'test result: ok. 1 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s'
Assert-True -Condition (-not $okWithFailuresCargoSummary.Parsed) -Message 'A cargo line that reports ok while counting failures is incoherent and must not be parsed.'
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 0 -Summary $okWithFailuresCargoSummary)) -Message 'A cargo line that reports ok while counting failures must not be treated as a successful step.'

$failedWithoutFailuresCargoSummary = ConvertFrom-CargoTestOutput -Text 'test result: FAILED. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s'
Assert-True -Condition (-not $failedWithoutFailuresCargoSummary.Parsed) -Message 'A cargo line that reports FAILED without counting a failure is incoherent and must not be parsed.'
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 0 -Summary $failedWithoutFailuresCargoSummary)) -Message 'A cargo line that reports FAILED without counting a failure must not be treated as a successful step.'

$emptyCaseSummary = ConvertFrom-CaseRunnerOutput -Text '合計: 0 PASS: 0 FAIL: 0 SKIP: 0'
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 0 -Summary $emptyCaseSummary)) -Message 'An empty case suite must fail even with a zero exit code.'

$handCraftedConsistentCaseSummary = [pscustomobject]@{ Parsed = $true; Kind = 'Case'; Total = 23; Passed = 23; Failed = 0; Skipped = 0 }
Assert-True -Condition (Test-CompactStepSucceeded -ExitCode 0 -Summary $handCraftedConsistentCaseSummary) -Message 'A structurally valid and internally consistent case summary must succeed.'

$handCraftedInconsistentCaseSummary = [pscustomobject]@{ Parsed = $true; Kind = 'Case'; Total = 24; Passed = 23; Failed = 0; Skipped = 0 }
Assert-True -Condition (-not (Test-CompactStepSucceeded -ExitCode 0 -Summary $handCraftedInconsistentCaseSummary)) -Message 'A case summary whose total disagrees with its own counts must fail the step even when it never came from the parser.'

$libraryOnlyProbePath = Join-Path $probeRoot 'library only side effect probe.ps1'
@'
param([Parameter(Mandatory)][string]$RunCompactPath)
Set-StrictMode -Off
$ErrorActionPreference = 'SilentlyContinue'
$libraryOutput = @(. $RunCompactPath -LibraryOnly)
$strictModeLeaked = $true
try {
    $null = $undefinedVariableProbe
    $strictModeLeaked = $false
} catch {
    $strictModeLeaked = $true
}
$definedFunctions = @('ConvertFrom-CargoTestOutput', 'ConvertFrom-CaseRunnerOutput', 'Test-CompactStepSucceeded') |
    Where-Object { $null -ne (Get-Command -Name $_ -CommandType Function -ErrorAction SilentlyContinue) }
$orchestrationFunctions = @('Get-CompactValidationSteps', 'Invoke-CompactValidation') |
    Where-Object { $null -ne (Get-Command -Name $_ -CommandType Function -ErrorAction SilentlyContinue) }
Write-Output "LIBRARY_OUTPUT_COUNT=$($libraryOutput.Count)"
Write-Output "ERROR_ACTION_PREFERENCE=$ErrorActionPreference"
Write-Output "STRICT_MODE_LEAKED=$strictModeLeaked"
Write-Output "DEFINED_FUNCTION_COUNT=$(@($definedFunctions).Count)"
Write-Output "ORCHESTRATION_FUNCTION_COUNT=$(@($orchestrationFunctions).Count)"
exit 0
'@ | Set-Content -LiteralPath $libraryOnlyProbePath -Encoding utf8NoBOM

$libraryOnlyProbeOutput = @(
    Invoke-CapturedCommand `
        -Name 'library-only-side-effect-probe' `
        -FilePath $pwshPath `
        -ArgumentList @('-NoProfile', '-File', $libraryOnlyProbePath, $compactRunnerPath) `
        -WorkingDirectory $repositoryRoot `
        -LogDirectory $probeRoot
)

Assert-Equal -Actual $libraryOnlyProbeOutput.Count -Expected 1 -Message 'The library-mode side effect probe must return exactly one structured result.'
$libraryOnlyProbeResult = $libraryOnlyProbeOutput[0]
Assert-Equal -Actual $libraryOnlyProbeResult.ExitCode -Expected 0 -Message 'Dot-sourcing the compact runner in library mode must not make its caller fail.'
Assert-True -Condition $libraryOnlyProbeResult.StdoutText.Contains('DEFINED_FUNCTION_COUNT=3') -Message 'Library mode must define every parser function it advertises.'
Assert-True -Condition $libraryOnlyProbeResult.StdoutText.Contains('LIBRARY_OUTPUT_COUNT=0') -Message 'Library mode must not emit anything onto the caller pipeline.'
Assert-True -Condition $libraryOnlyProbeResult.StdoutText.Contains('ERROR_ACTION_PREFERENCE=SilentlyContinue') -Message 'Library mode must not overwrite the caller ErrorActionPreference.'
Assert-True -Condition $libraryOnlyProbeResult.StdoutText.Contains('STRICT_MODE_LEAKED=False') -Message 'Library mode must not impose its own StrictMode on the caller.'
Assert-Equal -Actual $libraryOnlyProbeResult.StderrText -Expected '' -Message 'Library mode must not write diagnostics to stderr.'
Assert-True -Condition $libraryOnlyProbeResult.StdoutText.Contains('ORCHESTRATION_FUNCTION_COUNT=2') -Message 'Library mode must define the orchestration entry points without running them.'

# The orchestration probes drive the real step loop with stand-in commands so that the compact
# display, the failure replay and the exit propagation are pinned without running the real suite.
$stepProbePath = Join-Path $probeRoot 'orchestration step probe.ps1'
@'
param(
    [Parameter(Mandatory)][string]$OrderPath,
    [Parameter(Mandatory)][string]$Name,
    [Parameter(Mandatory)][AllowEmptyString()][string]$StdoutText,
    [Parameter(Mandatory)][AllowEmptyString()][string]$StderrText,
    [Parameter(Mandatory)][int]$ExitCode
)
Add-Content -LiteralPath $OrderPath -Value $Name -Encoding utf8NoBOM
$utf8 = [System.Text.UTF8Encoding]::new($false)
# A Mandatory [string[]] parameter refuses empty elements, so an empty stream is spelled [NONE].
$stdoutBytes = $utf8.GetBytes($StdoutText.Replace('[NONE]', '').Replace('[NL]', "`n"))
$stderrBytes = $utf8.GetBytes($StderrText.Replace('[NONE]', '').Replace('[NL]', "`n"))
([Console]::OpenStandardOutput()).Write($stdoutBytes, 0, $stdoutBytes.Length)
([Console]::OpenStandardError()).Write($stderrBytes, 0, $stderrBytes.Length)
exit $ExitCode
'@ | Set-Content -LiteralPath $stepProbePath -Encoding utf8NoBOM

$orchestrationProbePath = Join-Path $probeRoot 'orchestration probe.ps1'
@'
param(
    [Parameter(Mandatory)][string]$RunCompactPath,
    [Parameter(Mandatory)][string]$StepProbePath,
    [Parameter(Mandatory)][string]$OrderPath,
    [Parameter(Mandatory)][string]$LogDirectory,
    [Parameter(Mandatory)][ValidateSet('Mixed', 'AllSuccess')][string]$Scenario
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)

. $RunCompactPath -LibraryOnly

$pwshPath = (Get-Command pwsh -CommandType Application | Select-Object -First 1).Source

function New-ProbeStep {
    param(
        [string]$Name,
        [string]$StdoutText,
        [string]$StderrText,
        [int]$ExitCode,
        [string]$SummaryKind
    )

    [pscustomobject]@{
        Name         = $Name
        FilePath     = $pwshPath
        ArgumentList = @(
            '-NoProfile', '-File', $StepProbePath,
            '-OrderPath', $OrderPath,
            '-Name', $Name,
            '-StdoutText', $StdoutText,
            '-StderrText', $StderrText,
            '-ExitCode', "$ExitCode"
        )
        SummaryKind  = $SummaryKind
    }
}

if ($Scenario -eq 'Mixed') {
    $steps = @(
        New-ProbeStep -Name 'probe-first' -StdoutText 'PROBE_FIRST_STDOUT_SENTINEL[NL]合計: 3  PASS: 3  FAIL: 0  SKIP: 0[NL]' -StderrText '[NONE]' -ExitCode 0 -SummaryKind 'Case'
        New-ProbeStep -Name 'probe-broken' -StdoutText 'PROBE_BROKEN_STDOUT_SENTINEL[NL]' -StderrText 'PROBE_BROKEN_STDERR_SENTINEL[NL]' -ExitCode 7 -SummaryKind 'Case'
        New-ProbeStep -Name 'probe-after' -StdoutText 'PROBE_AFTER_STDOUT_SENTINEL[NL]合計: 5  PASS: 5  FAIL: 0  SKIP: 0[NL]' -StderrText '[NONE]' -ExitCode 0 -SummaryKind 'Case'
        New-ProbeStep -Name 'probe-silent' -StdoutText 'PROBE_SILENT_STDOUT_SENTINEL[NL]' -StderrText '[NONE]' -ExitCode 0 -SummaryKind 'Case'
    )
} else {
    $steps = @(
        New-ProbeStep -Name 'probe-cargo' -StdoutText 'PROBE_CARGO_STDOUT_SENTINEL[NL]test result: ok. 4 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 0.01s[NL]' -StderrText '[NONE]' -ExitCode 0 -SummaryKind 'Cargo'
        New-ProbeStep -Name 'probe-one' -StdoutText 'PROBE_ONE_STDOUT_SENTINEL[NL]合計: 3  PASS: 3  FAIL: 0  SKIP: 0[NL]' -StderrText '[NONE]' -ExitCode 0 -SummaryKind 'Case'
        New-ProbeStep -Name 'probe-two' -StdoutText 'PROBE_TWO_STDOUT_SENTINEL[NL]合計: 5  PASS: 5  FAIL: 0  SKIP: 0[NL]' -StderrText '[NONE]' -ExitCode 0 -SummaryKind 'Case'
        New-ProbeStep -Name 'probe-three' -StdoutText 'PROBE_THREE_STDOUT_SENTINEL[NL]合計: 7  PASS: 7  FAIL: 0  SKIP: 0[NL]' -StderrText '[NONE]' -ExitCode 0 -SummaryKind 'Case'
    )
}

$succeeded = Invoke-CompactValidation -Steps $steps -WorkingDirectory (Split-Path -Parent $RunCompactPath) -LogDirectory $LogDirectory
if ($succeeded) { exit 0 } else { exit 1 }
'@ | Set-Content -LiteralPath $orchestrationProbePath -Encoding utf8NoBOM

$mixedOrderPath = Join-Path $probeRoot 'mixed-order.txt'
$mixedLogDirectory = Join-Path $probeRoot 'mixed-orchestration-logs'
$mixedOrchestrationOutput = @(
    Invoke-CapturedCommand `
        -Name 'mixed-orchestration-probe' `
        -FilePath $pwshPath `
        -ArgumentList @('-NoProfile', '-File', $orchestrationProbePath, '-RunCompactPath', $compactRunnerPath, '-StepProbePath', $stepProbePath, '-OrderPath', $mixedOrderPath, '-LogDirectory', $mixedLogDirectory, '-Scenario', 'Mixed') `
        -WorkingDirectory $repositoryRoot `
        -LogDirectory $probeRoot
)

Assert-Equal -Actual $mixedOrchestrationOutput.Count -Expected 1 -Message 'The mixed orchestration probe must return exactly one structured result.'
$mixedOrchestrationResult = $mixedOrchestrationOutput[0]
$mixedStdout = $mixedOrchestrationResult.StdoutText
Assert-True -Condition ($mixedOrchestrationResult.ExitCode -ne 0) -Message 'An orchestration run with a failing step must exit nonzero overall.'

Assert-True -Condition (Test-Path -LiteralPath $mixedOrderPath -PathType Leaf) -Message 'Every orchestration step must record that it ran.'
$mixedOrder = @(Get-Content -LiteralPath $mixedOrderPath | Where-Object { $_.Trim().Length -gt 0 })
Assert-Equal -Actual ($mixedOrder -join ',') -Expected 'probe-first,probe-broken,probe-after,probe-silent' -Message 'Every step must run in the declared order, including the steps that follow a failure.'

Assert-True -Condition (-not $mixedStdout.Contains('PROBE_FIRST_STDOUT_SENTINEL')) -Message 'A successful step must not leak its own stdout to the caller.'
Assert-True -Condition (-not $mixedStdout.Contains('PROBE_AFTER_STDOUT_SENTINEL')) -Message 'A successful step that follows a failure must still be reported compactly.'
Assert-True -Condition $mixedStdout.Contains('PROBE_BROKEN_STDOUT_SENTINEL') -Message 'A failing step must replay its full stdout to the caller.'
Assert-True -Condition $mixedStdout.Contains('PROBE_BROKEN_STDERR_SENTINEL') -Message 'A failing step must replay its full stderr to the caller.'
Assert-True -Condition $mixedStdout.Contains('PROBE_SILENT_STDOUT_SENTINEL') -Message 'A step whose summary cannot be read must replay its captured output.'

$mixedLines = @($mixedStdout -split '\r?\n')
$firstStepLines = @($mixedLines | Where-Object { $_ -like '*probe-first*' })
Assert-Equal -Actual $firstStepLines.Count -Expected 1 -Message 'A successful step must occupy exactly one line of the caller output.'
Assert-True -Condition ($firstStepLines[0] -like '*total=3*passed=3*failed=0*skipped=0*') -Message 'A successful case step must report its counts on its single line.'
Assert-True -Condition ($firstStepLines[0] -like '*exit=0*') -Message 'A successful step must report its exit code on its single line.'
Assert-True -Condition ($firstStepLines[0] -match '\d+\.\d+s') -Message 'A successful step must report its duration on its single line.'

$afterStepLines = @($mixedLines | Where-Object { $_ -like '*probe-after*' })
Assert-Equal -Actual $afterStepLines.Count -Expected 1 -Message 'A successful step after a failure must still occupy exactly one line.'
Assert-True -Condition ($afterStepLines[0] -like '*total=5*passed=5*') -Message 'A successful step after a failure must report its own counts.'

Assert-True -Condition ($mixedStdout -match '(?m)^step: probe-broken\r?$') -Message 'A failing step must be introduced by its name.'
Assert-True -Condition ($mixedStdout -match '(?m)^exit code: 7\r?$') -Message 'A failing step must report the child exit code it actually returned.'
Assert-True -Condition ($mixedStdout -match '(?m)^step: probe-silent\r?$') -Message 'A step that exits zero without a readable summary must be reported as a failure.'
Assert-True -Condition ($mixedStdout -match '(?m)^exit code: 0\r?$') -Message 'A reporting contract failure must show the zero exit code it was given.'
Assert-True -Condition ($mixedStdout -match '(?m)^reporting contract failure: ') -Message 'A step that exits zero without a readable summary must say why it was rejected.'

$brokenStdoutLogPath = Join-Path $mixedLogDirectory 'probe-broken.stdout.log'
$brokenStderrLogPath = Join-Path $mixedLogDirectory 'probe-broken.stderr.log'
Assert-True -Condition $mixedStdout.Contains($brokenStdoutLogPath) -Message 'A failing step must name its stdout log path.'
Assert-True -Condition $mixedStdout.Contains($brokenStderrLogPath) -Message 'A failing step must name its stderr log path.'
Assert-True -Condition $mixedStdout.Contains($mixedLogDirectory) -Message 'The run must tell the caller where the full logs were saved.'

$firstStdoutLogPath = Join-Path $mixedLogDirectory 'probe-first.stdout.log'
Assert-True -Condition (Test-Path -LiteralPath $firstStdoutLogPath -PathType Leaf) -Message 'A successful step must still persist its captured stdout.'
Assert-True -Condition ((Get-Content -Raw -LiteralPath $firstStdoutLogPath).Contains('PROBE_FIRST_STDOUT_SENTINEL')) -Message 'The stdout a successful step kept out of the caller output must survive in its log.'

$successOrderPath = Join-Path $probeRoot 'all-success-order.txt'
$successLogDirectory = Join-Path $probeRoot 'all-success-orchestration-logs'
$selectedTests = Join-Path $probeRoot 'checkout[1]/tests'
$neighborSupport = Join-Path $probeRoot 'checkout1/tests/test_support'
$null = [IO.Directory]::CreateDirectory("$selectedTests/test_support")
$null = [IO.Directory]::CreateDirectory($neighborSupport)
$selectedRunner = Join-Path $selectedTests 'run_compact.ps1'
Copy-Item -LiteralPath $compactRunnerPath -Destination $selectedRunner
Copy-Item -LiteralPath $modulePath -Destination "$selectedTests/test_support/CapturedCommand.psm1"
[IO.File]::WriteAllText("$neighborSupport/CapturedCommand.psm1", "throw 'Unexpected capture module from neighboring checkout'")
$successOrchestrationOutput = @(
    Invoke-CapturedCommand `
        -Name 'all-success-orchestration-probe' `
        -FilePath $pwshPath `
        -ArgumentList @('-NoProfile', '-File', $orchestrationProbePath, '-RunCompactPath', $selectedRunner, '-StepProbePath', $stepProbePath, '-OrderPath', $successOrderPath, '-LogDirectory', $successLogDirectory, '-Scenario', 'AllSuccess') `
        -WorkingDirectory $repositoryRoot `
        -LogDirectory $probeRoot
)

Assert-Equal -Actual $successOrchestrationOutput.Count -Expected 1 -Message 'The all-success orchestration probe must return exactly one structured result.'
$successOrchestrationResult = $successOrchestrationOutput[0]
$successStdout = $successOrchestrationResult.StdoutText
Assert-Equal -Actual $successOrchestrationResult.ExitCode -Expected 0 -Message 'An orchestration run whose steps all succeed must exit zero.'

$successLines = @($successStdout -split '\r?\n' | Where-Object { $_.Trim().Length -gt 0 })
Assert-True -Condition ($successLines.Count -le 10) -Message "A fully successful run must fit in ten lines, but it produced $($successLines.Count)."
Assert-Equal -Actual $successLines.Count -Expected 5 -Message 'A fully successful four-step run must print one line per step plus the log directory line.'

foreach ($leakedSentinel in @('PROBE_CARGO_STDOUT_SENTINEL', 'PROBE_ONE_STDOUT_SENTINEL', 'PROBE_TWO_STDOUT_SENTINEL', 'PROBE_THREE_STDOUT_SENTINEL')) {
    Assert-True -Condition (-not $successStdout.Contains($leakedSentinel)) -Message "A fully successful run must not leak $leakedSentinel to the caller."
}

$cargoStepLines = @($successLines | Where-Object { $_ -like '*probe-cargo*' })
Assert-Equal -Actual $cargoStepLines.Count -Expected 1 -Message 'A successful cargo step must occupy exactly one line.'
Assert-True -Condition ($cargoStepLines[0] -like '*passed=4*failed=0*ignored=2*') -Message 'A successful cargo step must report passed, failed and ignored counts without treating ignored as a failure.'
Assert-True -Condition ($successStdout.Contains($successLogDirectory)) -Message 'A fully successful run must still tell the caller where the logs were saved.'

$successOrder = @(Get-Content -LiteralPath $successOrderPath | Where-Object { $_.Trim().Length -gt 0 })
Assert-Equal -Actual ($successOrder -join ',') -Expected 'probe-cargo,probe-one,probe-two,probe-three' -Message 'A fully successful run must still run every step in the declared order.'

$realSteps = Get-CompactValidationSteps -RepositoryRoot $repositoryRoot -LogDirectory $probeRoot
Assert-Equal -Actual (@($realSteps | ForEach-Object { $_.Name }) -join ',') -Expected 'rust,snapshot,arith,gcc-e2e,clang-e2e,gcc-e2e-o2,clang-e2e-o2,gcc-e2e-c23,clang-e2e-c23,contract,order-contract,order,float,float-release,compile-time-functions,hosted-entry,c-interop,c-scalar-types,c-float-boundary,c-buffers-and-strings,c-callbacks,msvc-e2e,msvc-arith,msvc-float,msvc-c-interop,msvc-c-scalar-types,msvc-c-float-boundary,msvc-c-buffers-and-strings,msvc-c-callbacks,io-print,io-printf,io-input' -Message 'The standard validation set must be exactly these steps, in this order.'
$expectedSummaryKinds = (@('Cargo') + (@('Case') * 31)) -join ','
Assert-Equal -Actual (@($realSteps | ForEach-Object { $_.SummaryKind }) -join ',') -Expected $expectedSummaryKinds -Message 'The standard validation set must read one cargo summary and thirty-one case summaries.'
$msvcRunners = [ordered]@{
    'msvc-e2e' = 'tests/e2e/run_e2e.ps1'
    'msvc-arith' = 'tests/arith/run_arith.ps1'
    'msvc-float' = 'tests/float/run_float.ps1'
    'msvc-c-interop' = 'tests/c_interop/run_acceptance.ps1'
    'msvc-c-scalar-types' = 'tests/c_scalar_types/run_boundary.ps1'
    'msvc-c-float-boundary' = 'tests/c_float_boundary/run_boundary.ps1'
    'msvc-c-buffers-and-strings' = 'tests/c_buffers_and_strings/run_boundary.ps1'
    'msvc-c-callbacks' = 'tests/c_callbacks/run_runtime.ps1'
}
foreach ($step in $realSteps | Where-Object { $msvcRunners.Contains($_.Name) }) {
    $compilerIndex = [Array]::IndexOf($step.ArgumentList, '-Compiler')
    Assert-True -Condition ($compilerIndex -ge 0 -and ($compilerIndex + 1) -lt $step.ArgumentList.Count -and $step.ArgumentList[$compilerIndex + 1] -ceq 'msvc') -Message "$($step.Name) must select MSVC."
    Assert-True -Condition ($step.ArgumentList -contains (Join-Path $repositoryRoot $msvcRunners[$step.Name])) -Message "$($step.Name) must invoke its runner."
    Assert-True -Condition ($null -ne $step.PSObject.Properties['NotRunReason']) -Message "$($step.Name) must report an unavailable toolchain."
}
$interopStep = $realSteps | Where-Object Name -CEQ 'c-interop'
$msvcInteropStep = $realSteps | Where-Object Name -CEQ 'msvc-c-interop'
Assert-Equal -Actual ($interopStep.ArgumentList -join '|') -Expected (@('-NoProfile', '-File', (Join-Path $repositoryRoot 'tests/c_interop/run_acceptance.ps1'), '-Compiler', 'gcc,clang', '-Std', 'c11', '-Opt', 'O0,O2') -join '|') -Message 'The C interop step must run all four gcc and Clang lanes.'
Assert-Equal -Actual $msvcInteropStep.NotRunReason -Expected (Get-CompactMsvcUnavailableReason) -Message 'MSVC C interop must use the standard toolchain availability reason.'
$scalarTypesStep = $realSteps | Where-Object Name -CEQ 'c-scalar-types'
$msvcScalarTypesStep = $realSteps | Where-Object Name -CEQ 'msvc-c-scalar-types'
Assert-Equal -Actual ($scalarTypesStep.ArgumentList -join '|') -Expected (@('-NoProfile', '-File', (Join-Path $repositoryRoot 'tests/c_scalar_types/run_boundary.ps1'), '-Compiler', 'gcc,clang', '-Std', 'c11', '-Opt', 'O0,O2') -join '|') -Message 'The C scalar types step must run all four gcc and Clang lanes.'
Assert-Equal -Actual ($msvcScalarTypesStep.ArgumentList -join '|') -Expected (@('-NoProfile', '-File', (Join-Path $repositoryRoot 'tests/c_scalar_types/run_boundary.ps1'), '-Compiler', 'msvc', '-Std', 'c11', '-Opt', 'O0') -join '|') -Message 'The MSVC C scalar types step must run MSVC C11 O0.'
Assert-Equal -Actual $msvcScalarTypesStep.NotRunReason -Expected (Get-CompactMsvcUnavailableReason) -Message 'MSVC C scalar types must use the standard toolchain availability reason.'
$floatBoundaryStep = $realSteps | Where-Object Name -CEQ 'c-float-boundary'
$msvcFloatBoundaryStep = $realSteps | Where-Object Name -CEQ 'msvc-c-float-boundary'
Assert-Equal -Actual ($floatBoundaryStep.ArgumentList -join '|') -Expected (@('-NoProfile', '-File', (Join-Path $repositoryRoot 'tests/c_float_boundary/run_boundary.ps1'), '-Compiler', 'gcc,clang', '-Std', 'c11', '-Opt', 'O0,O2') -join '|') -Message 'The C float boundary step must run all four gcc and Clang lanes.'
Assert-Equal -Actual ($msvcFloatBoundaryStep.ArgumentList -join '|') -Expected (@('-NoProfile', '-File', (Join-Path $repositoryRoot 'tests/c_float_boundary/run_boundary.ps1'), '-Compiler', 'msvc', '-Std', 'c11', '-Opt', 'O0,O2') -join '|') -Message 'The MSVC C float boundary step must run MSVC C11 O0 and O2.'
Assert-Equal -Actual $msvcFloatBoundaryStep.NotRunReason -Expected (Get-CompactMsvcUnavailableReason) -Message 'MSVC C float boundary must use the standard toolchain availability reason.'
$buffersStep = $realSteps | Where-Object Name -CEQ 'c-buffers-and-strings'
$msvcBuffersStep = $realSteps | Where-Object Name -CEQ 'msvc-c-buffers-and-strings'
Assert-Equal -Actual ($buffersStep.ArgumentList -join '|') -Expected (@('-NoProfile', '-File', (Join-Path $repositoryRoot 'tests/c_buffers_and_strings/run_boundary.ps1'), '-Compiler', 'gcc,clang', '-Std', 'c11', '-Opt', 'O0,O2') -join '|') -Message 'The C buffers and strings step must run all four GCC and Clang C11 lanes.'
Assert-Equal -Actual ($msvcBuffersStep.ArgumentList -join '|') -Expected (@('-NoProfile', '-File', (Join-Path $repositoryRoot 'tests/c_buffers_and_strings/run_boundary.ps1'), '-Compiler', 'msvc', '-Std', 'c11', '-Opt', 'O0') -join '|') -Message 'The MSVC C buffers and strings step must run MSVC C11 O0.'
Assert-Equal -Actual $msvcBuffersStep.NotRunReason -Expected (Get-CompactMsvcUnavailableReason) -Message 'MSVC C buffers and strings must use the standard toolchain availability reason.'
$callbacksStep = $realSteps | Where-Object Name -CEQ 'c-callbacks'
$msvcCallbacksStep = $realSteps | Where-Object Name -CEQ 'msvc-c-callbacks'
Assert-Equal -Actual ($callbacksStep.ArgumentList -join '|') -Expected (@('-NoProfile', '-File', (Join-Path $repositoryRoot 'tests/c_callbacks/run_runtime.ps1'), '-Compiler', 'gcc,clang', '-Std', 'c11', '-Opt', 'O0,O2', '-Profile', 'hosted,freestanding') -join '|') -Message 'The C callbacks step must run GCC and Clang C11 O0/O2 in both profiles.'
Assert-Equal -Actual ($msvcCallbacksStep.ArgumentList -join '|') -Expected (@('-NoProfile', '-File', (Join-Path $repositoryRoot 'tests/c_callbacks/run_runtime.ps1'), '-Compiler', 'msvc', '-Std', 'c11', '-Opt', 'O0', '-Profile', 'hosted,freestanding') -join '|') -Message 'The MSVC C callbacks step must run MSVC C11 O0 in both profiles.'
Assert-Equal -Actual $msvcCallbacksStep.NotRunReason -Expected (Get-CompactMsvcUnavailableReason) -Message 'MSVC C callbacks must use the standard toolchain availability reason.'
$notRunOutput = Invoke-CompactValidation -WorkingDirectory $repositoryRoot -LogDirectory $probeRoot -Steps @(
    [pscustomobject]@{ Name = 'probe-unavailable'; FilePath = 'does-not-exist'; ArgumentList = @(); SummaryKind = 'Case'; NotRunReason = 'probe' }
) 6>&1
Assert-True -Condition (@($notRunOutput | Where-Object { "$_" -like 'probe-unavailable*not-run (probe)*' }).Count -eq 1) -Message 'An unavailable step must be reported as not-run with its reason.'
Assert-True -Condition ($notRunOutput[-1] -eq $true) -Message 'An unavailable step must not fail the run.'
Assert-Equal -Actual (($realSteps[0].ArgumentList) -join ' ') -Expected 'test --all-targets --no-fail-fast' -Message 'The rust step must keep every target and must not stop at the first failing test binary.'
Assert-True -Condition ($realSteps[1].ArgumentList -contains (Join-Path $repositoryRoot 'tests/snapshot/run_snapshot.ps1')) -Message 'The snapshot step must invoke the existing snapshot runner.'
Assert-True -Condition ($realSteps[2].ArgumentList -contains (Join-Path $repositoryRoot 'tests/arith/run_arith.ps1')) -Message 'The third step must invoke the arithmetic harness runner.'
Assert-True -Condition ($realSteps[3].ArgumentList -contains 'gcc') -Message 'The fourth step must run the E2E suite under gcc.'
Assert-True -Condition ($realSteps[4].ArgumentList -contains 'clang') -Message 'The fifth step must run the E2E suite under clang.'
foreach ($optimizedStep in @($realSteps[5], $realSteps[6])) {
    Assert-True -Condition ($optimizedStep.ArgumentList -contains 'O2') -Message 'The optimized E2E lanes must pass -Opt O2 explicitly.'
}
foreach ($standardStep in @($realSteps[7], $realSteps[8])) {
    Assert-True -Condition ($standardStep.ArgumentList -contains 'c23') -Message 'The standard-version lanes must pin -Std c23, the only version that discriminates locally.'
    Assert-True -Condition ($standardStep.ArgumentList -contains '25_*') -Message 'The standard-version lanes must run only the name-safety fixture, not the whole corpus.'
}
Assert-True -Condition ($realSteps[10].ArgumentList -contains (Join-Path $repositoryRoot 'tests/evaluation_order/test_matrix.ps1')) -Message 'The matrix aggregation contracts must run in compact.'
Assert-True -Condition ($realSteps[11].ArgumentList -contains (Join-Path $repositoryRoot 'tests/evaluation_order/run_matrix.ps1')) -Message 'The order step must run the real matrix dispatcher.'
Assert-Equal -Actual ($realSteps[11].ArgumentList[-2..-1] -join ',') -Expected '-Standards,c11' -Message 'Compact must select C11 explicitly.'
$floatLog = Join-Path $probeRoot 'float.stdout.log'
Assert-Equal -Actual $realSteps[13].ArgumentList[-2] -Expected '-CandidateLog' -Message 'The release boundary must use this compact run.'
Assert-Equal -Actual $realSteps[13].ArgumentList[-1] -Expected $floatLog -Message 'The release boundary must read its own float step output.'
'nonconforming float candidate cells=16 calibrations=2 logs=incomplete-candidate' |
    Set-Content -LiteralPath $floatLog -Encoding utf8NoBOM
$releaseStep = $realSteps[13]
Assert-True -Condition ($realSteps[14].ArgumentList -contains (Join-Path $repositoryRoot 'tests/compile_time_functions/run_matrix.ps1')) -Message 'Compile-time functions must run the generated-C matrix.'
Assert-Equal -Actual ($realSteps[15].ArgumentList[-2..-1] -join ',') -Expected ((Join-Path $repositoryRoot 'tests/hosted_entry/run.ps1') + ',-Compact') -Message 'Hosted startup must run the compact compiler and target matrix.'
$failedCandidate = Invoke-CapturedCommand -Name 'release-after-failed-float' -FilePath $releaseStep.FilePath `
    -ArgumentList $releaseStep.ArgumentList -WorkingDirectory $repositoryRoot -LogDirectory $probeRoot
Assert-Equal -Actual $failedCandidate.ExitCode -Expected 1 -Message 'A failed float run must fail the release boundary.'
Assert-True -Condition ($failedCandidate.StderrText.Contains('No unique qualified float candidate')) -Message 'The release boundary must report the failed run without selecting an older candidate.'
foreach ($realStep in $realSteps) {
    Assert-True -Condition ($realStep.ArgumentList -isnot [string]) -Message 'Each step must keep its arguments as a list instead of a composed shell string.'
}
& (Join-Path $PSScriptRoot 'e2e/test_runner.ps1') -ProbeRoot $probeRoot
& (Join-Path $PSScriptRoot 'c_interop/test_runner.ps1') -ProbeRoot $probeRoot
& (Join-Path $PSScriptRoot 'arith/test_runner.ps1') -ProbeRoot $probeRoot
& (Join-Path $PSScriptRoot 'snapshot/test_runner.ps1') -ProbeRoot $probeRoot
& (Join-Path $PSScriptRoot 'reachability/test_baseline.ps1') -ProbeRoot $probeRoot
$windowsOnlyNote = if ($IsWindows) { '' } else { ' (NonexistentDrive is Windows-only and did not run)' }
Write-Output "PASS: CapturedCommand success/failure output contract ($AdversarialCase)$windowsOnlyNote"
# run_compact のステップとして呼ばれるので、他の case runner と同じ形の要約を出す。
Write-Output '合計: 1  PASS: 1  FAIL: 0  SKIP: 0'
