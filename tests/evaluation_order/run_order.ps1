param(
    [ValidateSet('gcc', 'clang')][string]$Compiler = 'gcc',
    [ValidateSet('c99', 'c11', 'c17', 'c23')][string]$Standard = 'c11',
    [ValidateSet('O0', 'O2')][string]$Opt = 'O2',
    [string]$FixturePath = "$PSScriptRoot/order.cyt",
    [string]$OraclePath = "$PSScriptRoot/order_oracles.csv",
    [string]$CompilerExecutable = '',
    [string]$RecordDirectory = '',
    [Alias('TimeoutMilliseconds')][ValidateRange(100, 60000)][int]$NonterminationTimeoutMilliseconds = 1500,
    [ValidateRange(100, 60000)][int]$ProcessTimeoutMilliseconds = 10000
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# Contract: extend the Cytlus functions, C driver --list, entry map and this fixed
# CSV together. Updating the oracle requires reviewing and updating its LF hash.
# Run one configuration per invocation; the caller owns any serial matrix.
$OrderDirectory = $PSScriptRoot
$OrderRoot = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$OrderUtf8 = [Text.UTF8Encoding]::new($false, $true)

function Get-OrderCaseTimeoutMilliseconds(
    [ValidateSet('ok', 'trap', 'timeout')][string]$Status,
    [ValidateRange(100, 60000)][int]$NonterminationTimeoutMilliseconds,
    [ValidateRange(100, 60000)][int]$ProcessTimeoutMilliseconds
) {
    # Expected nontermination needs a short observation window. Returning and
    # trapping processes need time to exit, including host crash-report handling.
    if ($Status -ceq 'timeout') { return $NonterminationTimeoutMilliseconds }
    $ProcessTimeoutMilliseconds
}

function Assert-OrderObservation($Result, $Oracle, [string]$Mode = 'trace', $TraceResult = $null) {
    if (-not $Result.Started -or $Result.StartError -or
        (-not $Result.TimedOut -and $Result.ExitCode -eq -1)) {
        throw "order command boundary failure: $($Oracle.id)"
    }
    if ($Mode -cnotin @('trace', 'original')) { throw 'order observation mode invalid' }
    $State = if ($Result.TimedOut) { 'timeout' } elseif ($Result.ExitCode -eq 0) { 'ok' } else { 'trap' }
    if ($State -cne $Oracle.status) {
        throw "order status mismatch: $Mode/$($Oracle.id) expected=$($Oracle.status) actual=$State exit=$($Result.ExitCode)"
    }
    if ($Mode -ceq 'original' -and $State -ceq 'timeout') {
        # An original-C timeout is supporting evidence, never an independent pass.
        if ($null -eq $TraceResult) { throw 'original timeout requires paired trace evidence' }
        Assert-OrderObservation $TraceResult $Oracle 'trace'
    }
    $ExpectedTrace = if ($Mode -ceq 'trace') { $Oracle.trace } elseif ($State -ceq 'ok') { '@C' } else { '@' }
    if ($State -ceq 'timeout' -and
        ([string]::IsNullOrEmpty($Oracle.entry) -or -not $Oracle.trace.EndsWith($Oracle.entry) -or $Oracle.trace -ceq '@')) {
        throw 'timeout oracle requires a generated-function entry marker'
    }
    if ($Result.StderrText -cne $ExpectedTrace) {
        throw "order trace mismatch: $Mode/$($Oracle.id) expected=[$ExpectedTrace] actual=[$($Result.StderrText)]"
    }
    $ExpectedStdout = if ($State -ceq 'ok') { $Oracle.expected + "`n" } else { '' }
    # Only platform newline encoding is normalized; no trimming or substring match.
    if ($Result.StdoutText.Replace("`r`n", "`n") -cne $ExpectedStdout) {
        throw "order stdout mismatch: $Mode/$($Oracle.id) expected=[$ExpectedStdout] actual=[$($Result.StdoutText)]"
    }
}

function Read-OrderOracles([string]$Path) {
    $CanonicalPath = Join-Path $OrderDirectory 'order_oracles.csv'
    $CanonicalText = [IO.File]::ReadAllText($CanonicalPath).Replace("`r`n", "`n")
    $Hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($CanonicalText)))
    if ($Hash -cne '022CFC959DA50C37171A015638CFD841C18F9BF5095C29E2E9C083A9BCF234BD') {
        throw 'order oracle canonical contract changed; review its fixed hash'
    }
    $Rows = @(Import-Csv -LiteralPath $Path)
    if ($Rows.Count -eq 0) { throw 'order oracle is empty' }
    $Columns = @($Rows[0].PSObject.Properties.Name)
    if (($Columns -join ',') -cne 'id,status,expected,trace,entry') { throw 'order oracle columns invalid' }
    $Ids = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($Row in $Rows) {
        if ($Row.id -cnotmatch '^[a-z][a-z0-9-]*$' -or -not $Ids.Add($Row.id)) { throw 'order oracle id invalid or duplicate' }
        if ($Row.status -cnotin @('ok', 'trap', 'timeout') -or $Row.trace -cnotmatch '^@[A-Z]+$') { throw 'order oracle status or trace invalid' }
        if ($Row.status -ceq 'ok') {
            if ($Row.expected -cnotmatch '^-?(0|[1-9][0-9]*)$' -or -not $Row.trace.EndsWith('C') -or $Row.entry) { throw 'order oracle success invalid' }
        } elseif ($Row.expected -cne '' -or $Row.trace.Contains('C')) { throw 'order oracle stop invalid' }
        if ($Row.status -ceq 'timeout') {
            if ($Row.entry -cnotmatch '^[A-Z]$' -or -not $Row.trace.EndsWith($Row.entry)) { throw 'order oracle timeout entry invalid' }
        } elseif ($Row.entry) { throw 'order oracle unexpected entry' }
    }
    $Canonical = @(ConvertFrom-Csv $CanonicalText)
    if ((($Rows | ConvertTo-Csv) -join "`n") -cne
        (($Canonical | ConvertTo-Csv) -join "`n")) {
        throw 'order oracle differs from fixed expectations'
    }
    $Rows
}

function Get-OrderEntries {
    # Explicit list: missing, renamed, or duplicate generated definitions must fail.
    [ordered]@{
        order_left = 'L'
        order_right = 'R'
        order_finish = 'F'
        order_boom = 'B'
        order_spin = 'S'
        order_other_boom = 'T'
        eo_left = 'L'
        eo_right = 'R'
        eo_float_left = 'A'
        eo_float_right = 'B'
        eo_double_left = 'D'
        eo_double_right = 'E'
        eo_box = 'P'
        eo_array = 'X'
        eo_three = 'F'
        eo_mix = 'M'
        eo_build = 'K'
        eo_arrays = 'Y'
        eo_identity = 'I'
        ag_first = 'A'
        ag_second = 'B'
        ag_index = 'I'
        ag_identity = 'D'
        ag_array = 'X'
        ag_take = 'K'
        ag_return = 'R'
        ag_boom = 'T'
        ag_spin = 'S'
        rd_first = 'A'
        rd_second = 'B'
        rd_value = 'V'
        rd_choose = 'Q'
        rd_make = 'M'
        rd_boom = 'T'
        rd_spin = 'S'
        pl_first = 'A'
        pl_second = 'B'
        pl_value = 'V'
        pl_choose = 'Q'
        pl_pair = 'P'
        pl_make = 'M'
        pl_boom = 'T'
        pl_spin = 'S'
        cf_left = 'L'
        cf_right = 'R'
        cf_yes = 'Y'
        cf_no = 'N'
        cf_pair = 'P'
        cf_less = 'Q'
        cf_index = 'I'
        cf_limit = 'H'
        cf_step = 'B'
        cf_after = 'A'
        cf_boom = 'T'
        cf_spin = 'S'
        cf_dynamic = 'D'
        cf_recursive = 'E'
    }
}

function Get-OrderInsertionPlan([string]$Generated) {
    $Entries = Get-OrderEntries
    foreach ($Entry in $Entries.GetEnumerator()) {
        # Anchor at a full definition line, excluding prototypes and call sites.
        $Pattern = '(?m)^((?:static )?\w+ ' + [regex]::Escape($Entry.Key) + '\([^;{}\r\n]*\) \{)(?=\r?$)'
        [pscustomobject][ordered]@{
            function = $Entry.Key; marker = $Entry.Value; pattern = $Pattern
            expected = 1; actual = [regex]::Matches($Generated, $Pattern).Count
        }
    }
}

function Add-OrderEntryTrace([string]$Generated, $Plan) {
    if (@($Plan).Count -eq 0) { throw 'order insertion plan empty' }
    foreach ($Insertion in $Plan) {
        # Recompute against this text so a stale or fabricated plan cannot pass.
        $Actual = [regex]::Matches($Generated, $Insertion.pattern).Count
        if ($Insertion.actual -ne 1 -or $Actual -ne 1 -or $Insertion.expected -ne 1) {
            throw "order insertion count mismatch: $($Insertion.function) expected=1 actual=$Actual recorded=$($Insertion.actual)"
        }
    }
    $Result = $Generated
    foreach ($Insertion in $Plan) {
        $Replacement = '$1' + "`n    order_trace('$($Insertion.marker)');"
        $Result = [regex]::Replace($Result, $Insertion.pattern, $Replacement)
    }
    $Result
}

function Get-OrderFunction([string]$Generated, [string]$Name) {
    $Pattern = '(?ms)^(?:static )?\w+ ' + [regex]::Escape($Name) + '\([^;{}\r\n]*\) \{\r?\n.*?^\}'
    $Matches = [regex]::Matches($Generated, $Pattern)
    if ($Matches.Count -ne 1) { throw "order function boundary mismatch: $Name" }
    $Matches[0].Value
}

function Assert-OrderStructure([string]$Generated) {
    # A runtime timeout cannot establish protection from C11's loop-termination
    # assumption: old while(flag) may happen to spin in a particular compiler.
    $Loops = [ordered]@{ cf_spin = 1; cf_dynamic = 1; cf_toggle = 1; cf_finite = 1;
        cf_nested_loops = 2; cf_loop_trap = 1; cf_loop_spin = 1; cf_loop_short = 1;
        cf_for_sequence = 1; cf_for_false = 1; cf_for_return = 1; cf_for_update_trap = 1;
        cf_for_condition_trap = 1; cf_for_condition_spin = 1 }
    foreach ($Loop in $Loops.GetEnumerator()) {
        $Body = Get-OrderFunction $Generated $Loop.Key
        $All = [regex]::Matches($Body, '\bwhile\s*\(').Count
        $Protected = [regex]::Matches($Body, '(?m)^([ ]*)while \(1\) \{\r?\n\1    if \(!\([^\r\n]+\)\) \{\r?\n\1        break;\r?\n\1    \}').Count
        if ($All -ne $Loop.Value -or $Protected -ne $Loop.Value) {
            throw "order protected while mismatch: $($Loop.Key) expected=$($Loop.Value) all=$All protected=$Protected"
        }
    }
    foreach ($Name in @('cf_spin', 'cf_dynamic')) {
        $Body = Get-OrderFunction $Generated $Name
        if ($Body -cnotmatch 'if \(!\(flag\)\)' -or [regex]::Matches($Body, '\bflag\b').Count -ne 2) {
            throw "order dynamic guard mismatch: $Name"
        }
    }
    $Recursive = Get-OrderFunction $Generated 'cf_recursive'
    $Capture = [regex]::Match($Recursive, 'return (cytlus_temp\d+) = cf_index\(n\)')
    if (-not $Capture.Success -or
        [regex]::Matches($Recursive, '(?m)^    i32 ' + $Capture.Groups[1].Value + ';\r?$').Count -ne 1 -or
        ($Recursive -replace '^[^\n]*\n', '') -cmatch '\bstatic\b') {
        throw 'order recursive capture storage mismatch: activation-local automatic storage required'
    }
}

function Assert-OrderCapturedResult($Result) {
    if (-not $Result.Started -or $Result.StartError -or
        -not (Test-Path -LiteralPath $Result.StdoutPath) -or -not (Test-Path -LiteralPath $Result.StderrPath)) {
        throw "order command boundary failure: $($Result.Name) error=$($Result.StartError)"
    }
    if ([IO.File]::ReadAllText($Result.StdoutPath) -cne $Result.StdoutText -or
        [IO.File]::ReadAllText($Result.StderrPath) -cne $Result.StderrText) {
        throw "order command log content mismatch: $($Result.Name)"
    }
}

# Dot-sourcing exposes the same contract functions used by the executable runner.
if ($MyInvocation.InvocationName -eq '.') { return }
[Console]::OutputEncoding = $OrderUtf8
Import-Module ([WildcardPattern]::Escape("$OrderDirectory/../test_support/CapturedCommand.psm1")) -Force
Import-Module ([WildcardPattern]::Escape("$OrderDirectory/../test_support/CargoArtifact.psm1")) -Force
$Logs = if ($RecordDirectory) { [IO.Path]::GetFullPath($RecordDirectory) } else {
    Join-Path $OrderRoot "target/test-logs/evaluation-order/run-$Compiler-$Standard-$Opt-$([DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ'))-$PID"
}
# Fresh output locations prevent old generated sources/binaries from passing.
if ((Test-Path -LiteralPath $Logs) -and @(Get-ChildItem -LiteralPath $Logs -Force).Count) { throw "order record directory must be empty: $Logs" }
$null = New-Item -ItemType Directory -Force $Logs
$Commands = [Collections.Generic.List[object]]::new()
$Observations = [Collections.Generic.List[object]]::new()
$Record = [ordered]@{
    schema = 2; outcome = 'failed'; compiler = $Compiler; standard = $Standard; optimization = $Opt
    timeoutMilliseconds = $NonterminationTimeoutMilliseconds; processTimeoutMilliseconds = $ProcessTimeoutMilliseconds
    logs = $Logs; inputs = @(); binaries = @(); sources = @(); insertions = @(); cases = @(); failure = $null
}
function Write-OrderJson([string]$Path, $Value) {
    [IO.File]::WriteAllText($Path, ($Value | ConvertTo-Json -Depth 20) + "`n", $OrderUtf8)
}
function Get-OrderArtifact([string]$Path) {
    [pscustomobject]@{ path = $Path; sha256 = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash; bytes = (Get-Item -LiteralPath $Path).Length }
}
function Invoke-OrderCommand([string]$Name, [string]$File, [string[]]$Arguments, [int]$Timeout = 60000) {
    $Result = Invoke-CapturedCommand -Name $Name -FilePath $File -ArgumentList $Arguments -WorkingDirectory $OrderRoot -LogDirectory $Logs -TimeoutMilliseconds $Timeout
    $Command = [ordered]@{ name = $Name; executable = $File; arguments = $Arguments; workingDirectory = $OrderRoot; timeoutMilliseconds = $Timeout; result = $Result }
    $Commands.Add($Command)
    Write-OrderJson (Join-Path $Logs "$Name.command.json") $Command
    Assert-OrderCapturedResult $Result
    $Result
}
function Assert-OrderCommandSuccess($Result) {
    if ($Result.TimedOut -or $Result.ExitCode -ne 0) { throw "order command failed: $($Result.Name) timeout=$($Result.TimedOut) exit=$($Result.ExitCode)" }
}
try {
    foreach ($InputFile in @(
        @{ path = $FixturePath; name = 'source.cyt' },
        @{ path = $OraclePath; name = 'oracle.csv' },
        @{ path = "$OrderDirectory/order_harness.c"; name = 'harness.c' },
        @{ path = "$OrderDirectory/../test_support/compiler_family.c.in"; name = 'compiler_family.c.in' },
        @{ path = $PSCommandPath; name = 'runner.ps1' },
        @{ path = "$OrderDirectory/../test_support/CapturedCommand.psm1"; name = 'CapturedCommand.psm1' },
        @{ path = "$OrderDirectory/../test_support/CargoArtifact.psm1"; name = 'CargoArtifact.psm1' }
    )) {
        $SourcePath = (Resolve-Path -LiteralPath $InputFile.path).Path
        $Copy = Join-Path $Logs $InputFile.name
        [IO.File]::Copy($SourcePath, $Copy)
        $Record.inputs += [pscustomobject]@{ original = $SourcePath; artifact = (Get-OrderArtifact $Copy) }
    }
    $Cases = @(Read-OrderOracles (Join-Path $Logs 'oracle.csv'))
    $CompilerCommand = if ($CompilerExecutable) { $CompilerExecutable } else { $Compiler }
    $Suffix = if ($IsWindows) { '.exe' } else { '' }
    Assert-OrderCommandSuccess (Invoke-OrderCommand 'compiler-version' $CompilerCommand @('--version'))
    $Family = Invoke-OrderCommand 'compiler-family' $CompilerCommand @('-E', '-P', '-x', 'c', (Join-Path $Logs 'compiler_family.c.in'))
    Assert-OrderCommandSuccess $Family
    $Observed = $Family.StdoutText.Trim()
    if ($Observed -cne $Compiler.ToLowerInvariant()) { throw "compiler family mismatch: expected $Compiler, observed $Observed" }
    $Build = Invoke-OrderCommand 'cargo-build' 'cargo' @('build', '--quiet', '--bin', 'cytlusc', '--message-format=json-render-diagnostics') 180000
    Assert-OrderCommandSuccess $Build
    $Cytlusc = Get-CytlusCargoExecutable $Build.StdoutText
    $Record.cytlusc = Get-OrderArtifact $Cytlusc
    $Generation = Invoke-OrderCommand 'generate' $Cytlusc @((Join-Path $Logs 'source.cyt'))
    Assert-OrderCommandSuccess $Generation
    $Generated = $Generation.StdoutText
    if ([string]::IsNullOrWhiteSpace($Generated)) { throw 'order generated C empty' }
    $OriginalPath = Join-Path $Logs 'generated-original.c'
    [IO.File]::WriteAllText($OriginalPath, $Generated, $OrderUtf8)
    $Record.generated = Get-OrderArtifact $OriginalPath
    Assert-OrderStructure $Generated
    $Record.structure = 'protected loops, original dynamic guards and automatic recursive capture verified'
    $Plan = @(Get-OrderInsertionPlan $Generated)
    $Record.insertions = $Plan
    Write-OrderJson (Join-Path $Logs 'insertions.json') $Plan
    $Instrumented = Add-OrderEntryTrace $Generated $Plan
    $InstrumentedPath = Join-Path $Logs 'generated-trace.c'
    [IO.File]::WriteAllText($InstrumentedPath, $Instrumented, $OrderUtf8)
    $Record.instrumented = Get-OrderArtifact $InstrumentedPath
    $Sections = [IO.File]::ReadAllText((Join-Path $Logs 'harness.c')).Split('/* CYTLUS_ORDER_MAIN */')
    if ($Sections.Count -ne 2) { throw 'order harness split invalid' }
    $TraceResults = @{}
    foreach ($Mode in @('trace', 'original')) {
        $CPath = Join-Path $Logs "order-$Mode.c"
        $Body = if ($Mode -ceq 'trace') { $Instrumented } else { $Generated }
        [IO.File]::WriteAllText($CPath, $Sections[0] + $Body + $Sections[1], $OrderUtf8)
        $Record.sources += [pscustomobject]@{ mode = $Mode; artifact = (Get-OrderArtifact $CPath) }
        $Exe = Join-Path $Logs "order-$Mode$Suffix"
        # Generated C itself is unmodified in original mode; only a C driver is appended.
        Assert-OrderCommandSuccess (Invoke-OrderCommand "build-$Mode" $CompilerCommand @("-std=$Standard", "-$Opt", '-pedantic-errors', '-Werror=parentheses', $CPath, '-o', $Exe))
        $Record.binaries += [pscustomobject]@{ mode = $Mode; artifact = (Get-OrderArtifact $Exe) }
        $Listing = Invoke-OrderCommand "list-$Mode" $Exe @('--list')
        Assert-OrderCommandSuccess $Listing
        if ($Listing.StderrText -cne '' -or $Listing.StdoutText.Replace("`r`n", "`n") -cne (($Cases.id -join "`n") + "`n")) { throw 'order driver/oracle case list mismatch' }
        foreach ($Case in $Cases) {
            $Deadline = Get-OrderCaseTimeoutMilliseconds $Case.status $NonterminationTimeoutMilliseconds $ProcessTimeoutMilliseconds
            $Result = Invoke-OrderCommand "$Mode-$($Case.id)" $Exe @($Case.id) $Deadline
            $Observation = [ordered]@{ mode = $Mode; id = $Case.id; expected = $Case; passed = $false; result = $Result }
            $Observations.Add($Observation)
            $Paired = if ($Mode -ceq 'original') { $TraceResults[$Case.id] } else { $null }
            Assert-OrderObservation $Result $Case $Mode $Paired
            $Observation.passed = $true
            if ($Mode -ceq 'trace') { $TraceResults[$Case.id] = $Result }
        }
    }
    $Record.outcome = 'passed'
} catch {
    $Record.failure = $_.Exception.Message
    [Console]::Error.WriteLine("FAIL order: $($Record.failure) logs=$Logs")
} finally {
    $Record.cases = @($Observations.ToArray())
    $Record.commands = @($Commands.ToArray())
    Write-OrderJson (Join-Path $Logs 'record.json') $Record
}
if ($Record.outcome -cne 'passed') { exit 1 }
Write-Output "PASS order $Compiler $Standard $Opt cases=$($Cases.Count) processes=$($Observations.Count) logs=$Logs"
