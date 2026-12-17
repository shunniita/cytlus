param(
    [switch]$LibraryOnly
)

function Get-CompactSummaryProperty {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [AllowNull()]
        [object]$Summary,

        [Parameter(Mandatory)]
        [string]$Name
    )

    # Property lookup goes through PSObject so that a hashtable, a bare string, or any other
    # non-result object reports a missing property instead of throwing under StrictMode.
    try {
        if ($null -eq $Summary) {
            return $null
        }

        $property = $Summary.PSObject.Properties[$Name]
        if ($null -eq $property) {
            return $null
        }

        return $property.Value
    } catch {
        return $null
    }
}

function ConvertFrom-CargoTestOutput {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [AllowEmptyString()]
        [string]$Text
    )

    $unparsedResult = [pscustomobject][ordered]@{
        Parsed  = $false
        Kind    = 'Cargo'
        Passed  = 0
        Failed  = 0
        Ignored = 0
    }

    if ([string]::IsNullOrEmpty($Text)) {
        return $unparsedResult
    }

    # Anchored to the whole canonical line, tail included, so a truncated or extended variant is
    # rejected outright rather than read as far as it happens to look familiar.
    $candidatePattern = '^\s*test result:'
    $summaryPattern = '^\s*test result:\s+(?<status>ok|FAILED)\.\s+(?<passed>\d+)\s+passed;\s+(?<failed>\d+)\s+failed;\s+(?<ignored>\d+)\s+ignored;\s+\d+\s+measured;\s+\d+\s+filtered out;\s+finished in\s+\S+\s*$'

    [long]$passed = 0
    [long]$failed = 0
    [long]$ignored = 0
    $summaryLineCount = 0

    foreach ($line in ($Text -split '\r?\n')) {
        if ($line -notmatch $candidatePattern) {
            continue
        }

        # A line that announces a test result but cannot be read in full would silently drop a
        # whole test binary from the totals, so it invalidates the summary instead.
        $summaryMatch = [regex]::Match($line, $summaryPattern)
        if (-not $summaryMatch.Success) {
            return $unparsedResult
        }

        [int]$linePassed = 0
        [int]$lineFailed = 0
        [int]$lineIgnored = 0
        if (-not [int]::TryParse($summaryMatch.Groups['passed'].Value, [ref]$linePassed) -or
            -not [int]::TryParse($summaryMatch.Groups['failed'].Value, [ref]$lineFailed) -or
            -not [int]::TryParse($summaryMatch.Groups['ignored'].Value, [ref]$lineIgnored)) {
            return $unparsedResult
        }

        # A status that disagrees with its own failure count means one of the two is wrong, and
        # neither reading may be turned into a successful step.
        $lineStatus = $summaryMatch.Groups['status'].Value
        if (($lineStatus -eq 'ok' -and $lineFailed -gt 0) -or ($lineStatus -eq 'FAILED' -and $lineFailed -eq 0)) {
            return $unparsedResult
        }

        $summaryLineCount++
        $passed += [long]$linePassed
        $failed += [long]$lineFailed
        $ignored += [long]$lineIgnored
    }

    if ($summaryLineCount -eq 0) {
        return $unparsedResult
    }

    foreach ($total in @($passed, $failed, $ignored)) {
        if ($total -gt [int]::MaxValue) {
            return $unparsedResult
        }
    }

    [pscustomobject][ordered]@{
        Parsed  = $true
        Kind    = 'Cargo'
        Passed  = [int]$passed
        Failed  = [int]$failed
        Ignored = [int]$ignored
    }
}

function ConvertFrom-CaseRunnerOutput {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [AllowEmptyString()]
        [string]$Text
    )

    $unparsedResult = [pscustomobject][ordered]@{
        Parsed  = $false
        Kind    = 'Case'
        Total   = 0
        Passed  = 0
        Failed  = 0
        Skipped = 0
    }

    if ([string]::IsNullOrEmpty($Text)) {
        return $unparsedResult
    }

    $candidatePattern = '^\s*合計:'
    $summaryPattern = '^\s*合計:\s*(?<total>\d+)\s+PASS:\s*(?<passed>\d+)\s+FAIL:\s*(?<failed>\d+)\s+SKIP:\s*(?<skipped>\d+)\s*$'

    $summaryMatch = $null
    foreach ($line in ($Text -split '\r?\n')) {
        if ($line -notmatch $candidatePattern) {
            continue
        }

        # Two totals in one stream give no way to tell which run the step is being judged on.
        if ($null -ne $summaryMatch) {
            return $unparsedResult
        }

        $lineMatch = [regex]::Match($line, $summaryPattern)
        if (-not $lineMatch.Success) {
            return $unparsedResult
        }

        $summaryMatch = $lineMatch
    }

    if ($null -eq $summaryMatch) {
        return $unparsedResult
    }

    [int]$total = 0
    [int]$passed = 0
    [int]$failed = 0
    [int]$skipped = 0
    if (-not [int]::TryParse($summaryMatch.Groups['total'].Value, [ref]$total) -or
        -not [int]::TryParse($summaryMatch.Groups['passed'].Value, [ref]$passed) -or
        -not [int]::TryParse($summaryMatch.Groups['failed'].Value, [ref]$failed) -or
        -not [int]::TryParse($summaryMatch.Groups['skipped'].Value, [ref]$skipped)) {
        return $unparsedResult
    }

    if (([long]$passed + [long]$failed + [long]$skipped) -ne [long]$total) {
        return $unparsedResult
    }

    [pscustomobject][ordered]@{
        Parsed  = $true
        Kind    = 'Case'
        Total   = $total
        Passed  = $passed
        Failed  = $failed
        Skipped = $skipped
    }
}

function Test-CompactStepSucceeded {
    [CmdletBinding()]
    [OutputType([bool])]
    param(
        [Parameter(Mandatory)]
        [int]$ExitCode,

        [Parameter(Mandatory)]
        [AllowNull()]
        [object]$Summary
    )

    try {
        if ($ExitCode -ne 0) {
            return $false
        }

        $parsed = Get-CompactSummaryProperty -Summary $Summary -Name 'Parsed'
        if ($parsed -isnot [bool] -or -not $parsed) {
            return $false
        }

        $kind = Get-CompactSummaryProperty -Summary $Summary -Name 'Kind'
        $countNames = switch ($kind) {
            'Cargo' { @('Passed', 'Failed', 'Ignored') }
            'Case' { @('Total', 'Passed', 'Failed', 'Skipped') }
            default { $null }
        }

        if ($null -eq $countNames) {
            return $false
        }

        $counts = @{}
        foreach ($name in $countNames) {
            $value = Get-CompactSummaryProperty -Summary $Summary -Name $name
            if (($value -isnot [int]) -and ($value -isnot [long])) {
                return $false
            }

            if ($value -lt 0) {
                return $false
            }

            $counts[$name] = [long]$value
        }

        if ($counts['Failed'] -gt 0) {
            return $false
        }

        # Cargo ignored tests are a deliberate exclusion, but a snapshot or E2E skip means a case
        # that was supposed to run did not, which the existing runners already treat as a failure.
        if ($kind -eq 'Case' -and ($counts['Skipped'] -gt 0 -or $counts['Total'] -eq 0)) {
            return $false
        }

        # Re-checked here because a summary can reach this gate without having come from the parser.
        if ($kind -eq 'Case' -and ($counts['Passed'] + $counts['Failed'] + $counts['Skipped']) -ne $counts['Total']) {
            return $false
        }

        return $true
    } catch {
        return $false
    }
}

function Format-CompactDuration {
    [CmdletBinding()]
    [OutputType([string])]
    param(
        [Parameter(Mandatory)]
        [long]$DurationMs
    )

    '{0:0.0}s' -f ($DurationMs / 1000.0)
}

function Format-CompactSummaryCounts {
    [CmdletBinding()]
    [OutputType([string])]
    param(
        [Parameter(Mandatory)]
        [object]$Summary
    )

    if ($Summary.Kind -eq 'Cargo') {
        return 'passed={0} failed={1} ignored={2}' -f $Summary.Passed, $Summary.Failed, $Summary.Ignored
    }

    'total={0} passed={1} failed={2} skipped={3}' -f $Summary.Total, $Summary.Passed, $Summary.Failed, $Summary.Skipped
}

function Write-CompactCapturedStream {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [string]$Label,

        [Parameter(Mandatory)]
        [AllowEmptyString()]
        [string]$Text
    )

    Write-Host "--- $Label ---"
    if ($Text.Length -eq 0) {
        Write-Host '(empty)'
        return
    }

    # Written through the console stream so the replay stays byte-for-byte what the step produced.
    [Console]::Out.Write($Text)
    if (-not ($Text.EndsWith("`r") -or $Text.EndsWith("`n"))) {
        [Console]::Out.WriteLine()
    }
}

function Write-CompactStepSuccess {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [string]$Name,

        [Parameter(Mandatory)]
        [object]$Summary,

        [Parameter(Mandatory)]
        [int]$ExitCode,

        [Parameter(Mandatory)]
        [long]$DurationMs
    )

    Write-Host ('{0,-10} ok  {1}  exit={2}  {3}' -f $Name, (Format-CompactSummaryCounts -Summary $Summary), $ExitCode, (Format-CompactDuration -DurationMs $DurationMs))
}

function Write-CompactStepFailure {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [string]$Name,

        [Parameter(Mandatory)]
        [object]$Result,

        [Parameter(Mandatory)]
        [AllowNull()]
        [object]$Summary
    )

    Write-Host ''
    Write-Host ('step: {0}' -f $Name)
    Write-Host ('exit code: {0}' -f $Result.ExitCode)

    if ($Result.ExitCode -eq 0) {
        $reason = if ($null -eq $Summary -or -not $Summary.Parsed) {
            'no readable summary was found in its output'
        } else {
            'its summary reports failures or skips'
        }

        Write-Host ('reporting contract failure: the step exited zero but {0}' -f $reason)
    }

    Write-Host ('stdout log: {0}' -f $Result.StdoutPath)
    Write-Host ('stderr log: {0}' -f $Result.StderrPath)
    Write-CompactCapturedStream -Label 'stdout' -Text $Result.StdoutText
    Write-CompactCapturedStream -Label 'stderr' -Text $Result.StderrText
}

function Resolve-CompactCommandPath {
    [CmdletBinding()]
    [OutputType([string])]
    param(
        [Parameter(Mandatory)]
        [string]$Name
    )

    # An unresolved name is handed to the capture boundary unchanged so a missing tool surfaces as a
    # normal step failure with a log path rather than as an exception out of step construction.
    $command = Get-Command -Name $Name -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($null -eq $command) {
        return $Name
    }

    $command.Source
}

# MSVC の段は Windows で Visual Studio の C++ ビルドツールがあるときだけ回せる。
# 無い環境で失敗にすると Linux・macOS で標準検証が常に赤くなるので、理由を返して not-run と表示する。
function Get-CompactMsvcUnavailableReason {
    if (-not $IsWindows) { return 'Windows 以外の環境' }
    if (Get-Command cl -ErrorAction SilentlyContinue) { return $null }
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
    if ((Test-Path -LiteralPath $vswhere) -and
        (& $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath)) {
        return $null
    }
    'MSVC が見つからない'
}

function Get-CompactValidationSteps {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [string]$RepositoryRoot,

        [Parameter(Mandatory)]
        [string]$LogDirectory
    )

    $pwshPath = Resolve-CompactCommandPath -Name 'pwsh'
    $cargoPath = Resolve-CompactCommandPath -Name 'cargo'
    $snapshotRunnerPath = Join-Path $RepositoryRoot 'tests/snapshot/run_snapshot.ps1'
    $e2eRunnerPath = Join-Path $RepositoryRoot 'tests/e2e/run_e2e.ps1'
    $interopRunnerPath = Join-Path $RepositoryRoot 'tests/c_interop/run_acceptance.ps1'
    $scalarTypesRunnerPath = Join-Path $RepositoryRoot 'tests/c_scalar_types/run_boundary.ps1'
    $floatBoundaryRunnerPath = Join-Path $RepositoryRoot 'tests/c_float_boundary/run_boundary.ps1'
    $buffersRunnerPath = Join-Path $RepositoryRoot 'tests/c_buffers_and_strings/run_boundary.ps1'
    $callbacksRunnerPath = Join-Path $RepositoryRoot 'tests/c_callbacks/run_runtime.ps1'
    $arithRunnerPath = Join-Path $RepositoryRoot 'tests/arith/run_arith.ps1'
    $msvcUnavailableReason = Get-CompactMsvcUnavailableReason

    @(
        [pscustomobject]@{
            Name         = 'rust'
            FilePath     = $cargoPath
            ArgumentList = @('test', '--all-targets', '--no-fail-fast')
            SummaryKind  = 'Cargo'
        }
        [pscustomobject]@{
            Name         = 'snapshot'
            FilePath     = $pwshPath
            ArgumentList = @('-NoProfile', '-File', $snapshotRunnerPath)
            SummaryKind  = 'Case'
        }
        [pscustomobject]@{
            Name         = 'arith'
            FilePath     = $pwshPath
            ArgumentList = @('-NoProfile', '-File', $arithRunnerPath)
            SummaryKind  = 'Case'
        }
        [pscustomobject]@{
            Name         = 'gcc-e2e'
            FilePath     = $pwshPath
            ArgumentList = @('-NoProfile', '-File', $e2eRunnerPath, '-Compiler', 'gcc')
            SummaryKind  = 'Case'
        }
        [pscustomobject]@{
            Name         = 'clang-e2e'
            FilePath     = $pwshPath
            ArgumentList = @('-NoProfile', '-File', $e2eRunnerPath, '-Compiler', 'clang')
            SummaryKind  = 'Case'
        }
        [pscustomobject]@{
            Name         = 'gcc-e2e-o2'
            FilePath     = $pwshPath
            ArgumentList = @('-NoProfile', '-File', $e2eRunnerPath, '-Compiler', 'gcc', '-Opt', 'O2')
            SummaryKind  = 'Case'
        }
        [pscustomobject]@{
            Name         = 'clang-e2e-o2'
            FilePath     = $pwshPath
            ArgumentList = @('-NoProfile', '-File', $e2eRunnerPath, '-Compiler', 'clang', '-Opt', 'O2')
            SummaryKind  = 'Case'
        }

        # C23 だけをローカルへ置く。memalignment は C23 が追加した名前なので、上の C11 lane は
        # 改名の退行を見られない。gets は host の libc が全版で宣言するため c99/c17 を足しても
        # 判別が増えず、実行時間だけが伸びる。
        [pscustomobject]@{
            Name         = 'gcc-e2e-c23'
            FilePath     = $pwshPath
            ArgumentList = @('-NoProfile', '-File', $e2eRunnerPath, '-Compiler', 'gcc', '-Std', 'c23', '-Filter', '25_*')
            SummaryKind  = 'Case'
        }
        [pscustomobject]@{
            Name         = 'clang-e2e-c23'
            FilePath     = $pwshPath
            ArgumentList = @('-NoProfile', '-File', $e2eRunnerPath, '-Compiler', 'clang', '-Std', 'c23', '-Filter', '25_*')
            SummaryKind  = 'Case'
        }

        # 検証入口から呼ばないと、ハーネス自身の契約が壊れても CI まで気づけない。
        [pscustomobject]@{
            Name         = 'contract'
            FilePath     = $pwshPath
            ArgumentList = @('-NoProfile', '-File', (Join-Path $RepositoryRoot 'tests/test_output_contract.ps1'))
            SummaryKind  = 'Case'
        }
        [pscustomobject]@{
            Name = 'order-contract'; FilePath = $pwshPath
            ArgumentList = @('-NoProfile', '-File', (Join-Path $RepositoryRoot 'tests/evaluation_order/test_matrix.ps1'))
            SummaryKind = 'Case'
        }
        [pscustomobject]@{
            Name = 'order'; FilePath = $pwshPath; TimeoutMilliseconds = 1260000
            ArgumentList = @('-NoProfile', '-File', (Join-Path $RepositoryRoot 'tests/evaluation_order/run_matrix.ps1'), '-Standards', 'c11')
            SummaryKind = 'Case'
        }
        [pscustomobject]@{
            Name = 'float'; FilePath = $pwshPath
            ArgumentList = @('-NoProfile','-File',(Join-Path $RepositoryRoot 'tests/float/run_float.ps1'))
            SummaryKind = 'Case'; TimeoutMilliseconds = 600000
        }
        [pscustomobject]@{
            Name = 'float-release'; FilePath = $pwshPath; TimeoutMilliseconds = 240000
            ArgumentList = @('-NoProfile','-File',(Join-Path $RepositoryRoot 'tests/float/test_release.ps1'),
                '-CandidateLog', (Join-Path $LogDirectory 'float.stdout.log'))
            SummaryKind = 'Case'
        }
        [pscustomobject]@{
            Name = 'compile-time-functions'; FilePath = $pwshPath; TimeoutMilliseconds = 240000
            ArgumentList = @('-NoProfile', '-File', (Join-Path $RepositoryRoot 'tests/compile_time_functions/run_matrix.ps1'))
            SummaryKind = 'Case'
        }
        [pscustomobject]@{
            Name = 'hosted-entry'; FilePath = $pwshPath
            ArgumentList = @('-NoProfile', '-File', (Join-Path $RepositoryRoot 'tests/hosted_entry/run.ps1'), '-Compact')
            SummaryKind = 'Case'
        }
        [pscustomobject]@{
            Name         = 'c-interop'
            FilePath     = $pwshPath
            ArgumentList = @('-NoProfile', '-File', $interopRunnerPath, '-Compiler', 'gcc,clang', '-Std', 'c11', '-Opt', 'O0,O2')
            SummaryKind  = 'Case'
        }
        [pscustomobject]@{
            Name         = 'c-scalar-types'
            FilePath     = $pwshPath
            ArgumentList = @('-NoProfile', '-File', $scalarTypesRunnerPath, '-Compiler', 'gcc,clang', '-Std', 'c11', '-Opt', 'O0,O2')
            SummaryKind  = 'Case'
        }
        [pscustomobject]@{
            Name         = 'c-float-boundary'
            FilePath     = $pwshPath
            ArgumentList = @('-NoProfile', '-File', $floatBoundaryRunnerPath, '-Compiler', 'gcc,clang', '-Std', 'c11', '-Opt', 'O0,O2')
            SummaryKind  = 'Case'
        }
        [pscustomobject]@{
            Name         = 'c-buffers-and-strings'
            FilePath     = $pwshPath
            ArgumentList = @('-NoProfile', '-File', $buffersRunnerPath, '-Compiler', 'gcc,clang', '-Std', 'c11', '-Opt', 'O0,O2')
            SummaryKind  = 'Case'
        }
        [pscustomobject]@{
            Name         = 'c-callbacks'
            FilePath     = $pwshPath
            ArgumentList = @('-NoProfile', '-File', $callbacksRunnerPath, '-Compiler', 'gcc,clang', '-Std', 'c11', '-Opt', 'O0,O2', '-Profile', 'hosted,freestanding')
            SummaryKind  = 'Case'
        }
        [pscustomobject]@{
            Name         = 'msvc-e2e'
            FilePath     = $pwshPath
            ArgumentList = @('-NoProfile', '-File', $e2eRunnerPath, '-Compiler', 'msvc')
            SummaryKind  = 'Case'
            NotRunReason = $msvcUnavailableReason
        }
        [pscustomobject]@{
            Name = 'msvc-arith'; FilePath = $pwshPath; TimeoutMilliseconds = 1800000
            ArgumentList = @('-NoProfile', '-File', $arithRunnerPath, '-Compiler', 'msvc')
            SummaryKind = 'Case'
            NotRunReason = $msvcUnavailableReason
        }
        [pscustomobject]@{
            Name = 'msvc-float'; FilePath = $pwshPath; TimeoutMilliseconds = 1800000
            ArgumentList = @('-NoProfile', '-File', (Join-Path $RepositoryRoot 'tests/float/run_float.ps1'), '-Compiler', 'msvc')
            SummaryKind = 'Case'
            NotRunReason = $msvcUnavailableReason
        }
        [pscustomobject]@{
            Name         = 'msvc-c-interop'
            FilePath     = $pwshPath
            ArgumentList = @('-NoProfile', '-File', $interopRunnerPath, '-Compiler', 'msvc')
            SummaryKind  = 'Case'
            NotRunReason = $msvcUnavailableReason
        }
        [pscustomobject]@{
            Name         = 'msvc-c-scalar-types'
            FilePath     = $pwshPath
            ArgumentList = @('-NoProfile', '-File', $scalarTypesRunnerPath, '-Compiler', 'msvc', '-Std', 'c11', '-Opt', 'O0')
            SummaryKind  = 'Case'
            NotRunReason = $msvcUnavailableReason
        }
        [pscustomobject]@{
            Name         = 'msvc-c-float-boundary'
            FilePath     = $pwshPath
            ArgumentList = @('-NoProfile', '-File', $floatBoundaryRunnerPath, '-Compiler', 'msvc', '-Std', 'c11', '-Opt', 'O0,O2')
            SummaryKind  = 'Case'
            NotRunReason = $msvcUnavailableReason
        }
        [pscustomobject]@{
            Name         = 'msvc-c-buffers-and-strings'
            FilePath     = $pwshPath
            ArgumentList = @('-NoProfile', '-File', $buffersRunnerPath, '-Compiler', 'msvc', '-Std', 'c11', '-Opt', 'O0')
            SummaryKind  = 'Case'
            NotRunReason = $msvcUnavailableReason
        }
        [pscustomobject]@{
            Name         = 'msvc-c-callbacks'
            FilePath     = $pwshPath
            ArgumentList = @('-NoProfile', '-File', $callbacksRunnerPath, '-Compiler', 'msvc', '-Std', 'c11', '-Opt', 'O0', '-Profile', 'hosted,freestanding')
            SummaryKind  = 'Case'
            NotRunReason = $msvcUnavailableReason
        }
        [pscustomobject]@{
            Name         = 'io-print'
            FilePath     = Resolve-CompactCommandPath -Name 'python3'
            ArgumentList = @('-B', (Join-Path $RepositoryRoot 'tests/io_print/run.py'), 'suite',
                             '--evidence-dir', (Join-Path $LogDirectory 'io-print'))
            SummaryKind  = 'Case'
            TimeoutMilliseconds = 1800000
        }
        [pscustomobject]@{
            Name         = 'io-printf'
            FilePath     = Resolve-CompactCommandPath -Name 'python3'
            ArgumentList = @('-B', (Join-Path $RepositoryRoot 'tests/io_printf/suite.py'),
                             '--evidence-dir', (Join-Path $LogDirectory 'io-printf'))
            SummaryKind  = 'Case'
            TimeoutMilliseconds = 1800000
        }
        [pscustomobject]@{
            Name         = 'io-input'
            FilePath     = Resolve-CompactCommandPath -Name 'python3'
            ArgumentList = @('-B', (Join-Path $RepositoryRoot 'tests/io_input/suite.py'),
                             '--evidence-dir', (Join-Path $LogDirectory 'io-input'))
            SummaryKind  = 'Case'
            TimeoutMilliseconds = 1800000
        }
    )
}

function Invoke-CompactValidation {
    [CmdletBinding()]
    [OutputType([bool])]
    param(
        [Parameter(Mandatory)]
        [AllowEmptyCollection()]
        [object[]]$Steps,

        [Parameter(Mandatory)]
        [string]$WorkingDirectory,

        [Parameter(Mandatory)]
        [string]$LogDirectory
    )

    # Imported here rather than at dot-source time so that library consumers stay side effect free.
    Import-Module ([WildcardPattern]::Escape((Join-Path $PSScriptRoot 'test_support/CapturedCommand.psm1'))) -Force

    $allSucceeded = $true

    foreach ($step in $Steps) {
        # not-run は合格に数えないが、実行できない環境の都合なので全体の失敗にもしない
        if ($step.PSObject.Properties['NotRunReason'] -and $step.NotRunReason) {
            Write-Host ('{0,-10} not-run ({1})' -f $step.Name, $step.NotRunReason)
            continue
        }
        $captureOptions = @{}
        if ($step.PSObject.Properties['TimeoutMilliseconds']) { $captureOptions.TimeoutMilliseconds = $step.TimeoutMilliseconds }
        $result = Invoke-CapturedCommand @captureOptions `
            -Name $step.Name `
            -FilePath $step.FilePath `
            -ArgumentList $step.ArgumentList `
            -WorkingDirectory $WorkingDirectory `
            -LogDirectory $LogDirectory

        $summary = if ($step.SummaryKind -eq 'Cargo') {
            ConvertFrom-CargoTestOutput -Text $result.StdoutText
        } else {
            ConvertFrom-CaseRunnerOutput -Text $result.StdoutText
        }

        if (Test-CompactStepSucceeded -ExitCode $result.ExitCode -Summary $summary) {
            Write-CompactStepSuccess -Name $step.Name -Summary $summary -ExitCode $result.ExitCode -DurationMs $result.DurationMs
            continue
        }

        # Every remaining step still runs, because one broken step is not a reason to stop
        # collecting evidence about the others.
        $allSucceeded = $false
        Write-CompactStepFailure -Name $step.Name -Result $result -Summary $summary
    }

    Write-Host ('logs: {0}' -f $LogDirectory)

    $allSucceeded
}

# Dot-sourcing runs in the caller's scope, so the preference and StrictMode changes the direct
# execution path needs stay behind this return instead of leaking into a library consumer.
if ($LibraryOnly) {
    return
}

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)

$repositoryRoot = Split-Path -Parent $PSScriptRoot
$runId = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ') + '-' + [guid]::NewGuid().ToString('N')
$compactLogDirectory = Join-Path $repositoryRoot "target/test-logs/$runId"

try {
    $null = [System.IO.Directory]::CreateDirectory($compactLogDirectory)
} catch {
    Write-Error ('検証ログの出力先を作成できない: {0}: {1}' -f $compactLogDirectory, $_.Exception.Message) -ErrorAction Continue
    exit 1
}

$compactSucceeded = Invoke-CompactValidation `
    -Steps (Get-CompactValidationSteps -RepositoryRoot $repositoryRoot -LogDirectory $compactLogDirectory) `
    -WorkingDirectory $repositoryRoot `
    -LogDirectory $compactLogDirectory

if ($compactSucceeded) {
    exit 0
}

exit 1
