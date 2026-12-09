#!/usr/bin/env pwsh
#requires -Version 7.0
param(
    [ValidateSet('All', 'gcc', 'clang')][string]$Compiler = 'All',
    [ValidateSet('All', 'c99', 'c11', 'c17', 'c23')][string]$Standard = 'All',
    [ValidateSet('All', 'O0', 'O2')][string]$Optimization = 'All',
    [ValidateSet('All', 'hosted', 'freestanding')][string]$Profile = 'All',
    [switch]$Probe,
    [switch]$LibraryOnly,
    [string]$SuiteDirectory = $PSScriptRoot,
    [string]$SuiteName = 'tagged-unions',
    [string]$SourceName = 'tagged_unions.cyt',
    [string[]]$ModuleInputs = @('library.cyt'),
    [int]$CaseCount = 44,
    [string]$RejectionScript = '',
    [string[]]$RejectionInputs = @(),
    [string]$RecordDirectory = ''
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$TaggedCaseCount = 44

function Get-TaggedLanes {
    param(
        [ValidateSet('All', 'gcc', 'clang')][string]$Compiler = 'All',
        [ValidateSet('All', 'c99', 'c11', 'c17', 'c23')][string]$Standard = 'All',
        [ValidateSet('All', 'O0', 'O2')][string]$Optimization = 'All',
        [ValidateSet('All', 'hosted', 'freestanding')][string]$Profile = 'All'
    )
    $compilers = if ($Compiler -eq 'All') { @('gcc', 'clang') } else { @($Compiler.ToLowerInvariant()) }
    $standards = if ($Standard -eq 'All') { @('c99', 'c11', 'c17', 'c23') } else { @($Standard.ToLowerInvariant()) }
    $opts = if ($Optimization -eq 'All') { @('O0', 'O2') } else { @($Optimization.ToUpperInvariant()) }
    $profiles = if ($Profile -eq 'All') { @('hosted', 'freestanding') } else { @($Profile.ToLowerInvariant()) }
    foreach ($cc in $compilers) { foreach ($std in $standards) { foreach ($opt in $opts) { foreach ($mode in $profiles) {
        [pscustomobject]@{ Name = "$cc-$std-$opt-$mode"; Compiler = $cc; Standard = $std; Optimization = $opt; Profile = $mode }
    } } } }
}

function Read-TaggedDecimal([string]$Text) {
    if ($Text -cnotmatch '^-?[0-9]+$') { throw "invalid decimal integer: $Text" }
    $number = [Numerics.BigInteger]::Parse($Text, [Globalization.CultureInfo]::InvariantCulture)
    if ($number -lt [int32]::MinValue -or $number -gt [int32]::MaxValue) { throw "integer outside i32 range: $Text" }
    return $number.ToString([Globalization.CultureInfo]::InvariantCulture)
}

function Read-TaggedOracle([string]$Path, [int]$ExpectedCount = $TaggedCaseCount) {
    $header = 'id,function,value,expect,trace'
    $utf8 = [Text.UTF8Encoding]::new($false, $true)
    $lines = [IO.File]::ReadAllLines($Path, $utf8)
    if ($lines.Count -eq 0 -or $lines[0] -cne $header) { throw "oracle header must be $header" }
    Add-Type -AssemblyName Microsoft.VisualBasic
    $parser = [Microsoft.VisualBasic.FileIO.TextFieldParser]::new($Path, $utf8)
    $parser.SetDelimiters(','); $parser.TrimWhiteSpace = $false; $parser.HasFieldsEnclosedInQuotes = $true
    $rows = [Collections.Generic.List[object]]::new()
    $ids = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    try {
        $null = $parser.ReadFields()
        while (-not $parser.EndOfData) {
            $fields = $parser.ReadFields()
            if ($fields.Count -ne 5) { throw 'oracle row must have exactly five fields' }
            if ($fields[0] -cnotmatch '^[A-Za-z0-9_]+$' -or -not $ids.Add($fields[0])) { throw 'invalid or duplicate case id' }
            if ($fields[1] -cnotmatch '^[A-Za-z_][A-Za-z0-9_]*$') { throw 'invalid function name' }
            $value = Read-TaggedDecimal $fields[2]
            $expected = if ($fields[3] -cin @('trap', 'stop')) { $fields[3] } else { Read-TaggedDecimal $fields[3] }
            $trace = if ($fields[4].Length) { @($fields[4].Split(';') | ForEach-Object { Read-TaggedDecimal $_ }) -join ';' } else { '' }
            $rows.Add([pscustomobject]@{ id = $fields[0]; function = $fields[1]; value = $value; expect = $expected; trace = $trace })
        }
    } finally { $parser.Dispose() }
    if ($rows.Count -ne $ExpectedCount -or $ExpectedCount -le 0) { throw "expected $ExpectedCount oracle rows, got $($rows.Count)" }
    return $rows.ToArray()
}

function Get-TaggedResultFailure($Result, $Case, [string]$Profile) {
    try {
        $expected = if ($Case.trace.Length) { $Case.trace.Replace(';', [string][char]10) + [char]10 } else { '' }
        $code = 0
        switch -CaseSensitive ($Case.expect) {
            'trap' {
                if ($Profile -eq 'hosted') { $expected += "CYTLUS_ABORT$([char]10)"; $code = 43 }
                else { $expected += "CYTLUS_TRAP_HANDLER$([char]10)"; $code = 42 }
            }
            'stop' { $expected += "C_STOP$([char]10)"; $code = 44 }
            default { $expected += "$($Case.expect)$([char]10)" }
        }
        if ($Result.Started -ne $true -or $Result.StartError) { return 'start' }
        if ($Result.TimedOut) { return 'timeout' }
        if ($Result.ExitCode -ne $code) { return 'exit' }
        if ($Result.StdoutText.Replace("$([char]13)$([char]10)", [string][char]10) -cne $expected) { return 'stdout' }
        if ($Result.StderrText.Length -ne 0) { return 'stderr' }
        return $null
    } catch { return 'invalid result' }
}

function Test-TaggedResult($Result, $Case, [string]$Profile) {
    return $null -eq (Get-TaggedResultFailure $Result $Case $Profile)
}

function Assert-TaggedCoverage($Records, $Lanes, $Cases, [switch]$RequireLogs) {
    if (@($Lanes).Count -eq 0 -or @($Records).Count -lt @($Lanes).Count) { throw 'missing matrix lane' }
    $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($lane in $Lanes) {
        $matching = @($Records | Where-Object name -CEQ $lane.Name)
        if ($matching.Count -ne 1 -or -not $seen.Add($lane.Name)) { throw "missing or duplicate lane: $($lane.Name)" }
        $record = $matching[0]
        if (@($record.cases).Count -ne @($Cases).Count -or @($Cases).Count -eq 0) { throw "missing cases: $($lane.Name)" }
        foreach ($case in $Cases) {
            $observed = @($record.cases | Where-Object id -CEQ $case.id)
            if ($observed.Count -ne 1) { throw "missing or duplicate case: $($case.id)" }
            $item = $observed[0]
            if ($item.passed -isnot [bool] -or -not $item.passed -or -not (Test-TaggedResult $item.result $case $lane.Profile)) {
                throw "failed observation: $($lane.Name)/$($case.id)"
            }
            if ($RequireLogs) {
                $result = $item.result
                if (-not [IO.File]::Exists($result.StdoutPath) -or -not [IO.File]::Exists($result.StderrPath) -or
                    [IO.File]::ReadAllText($result.StdoutPath) -cne $result.StdoutText -or
                    [IO.File]::ReadAllText($result.StderrPath) -cne $result.StderrText -or
                    -not [IO.File]::Exists((Join-Path (Split-Path $result.StdoutPath) 'run.command.json'))) {
                    throw "missing or inconsistent command logs: $($lane.Name)/$($case.id)"
                }
            }
        }
    }
    if (@($Records).Count -ne @($Lanes).Count) { throw 'unexpected matrix lane' }
}

function Assert-TaggedInputs($Hashes) {
    foreach ($path in $Hashes.Keys) {
        if (-not [IO.File]::Exists($path) -or (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -cne $Hashes[$path]) {
            throw "input changed during execution: $path"
        }
    }
}

function Invoke-TaggedCommand([string]$Name, [string]$Executable, [string[]]$Arguments, [string]$Directory, [int]$Timeout = 120000) {
    $result = Invoke-CapturedCommand -Name $Name -FilePath $Executable -ArgumentList $Arguments -WorkingDirectory $TuRoot -LogDirectory $Directory -TimeoutMilliseconds $Timeout
    @{ executable = $Executable; arguments = $Arguments; working_directory = $TuRoot; timeout_ms = $Timeout; result = $result } |
        ConvertTo-Json -Depth 7 | Set-Content -LiteralPath "$Directory/$Name.command.json" -Encoding utf8
    return $result
}

function Assert-TaggedCompleted($Result) {
    if (-not $Result.Started -or $Result.StartError -or $Result.TimedOut -or $Result.ExitCode -ne 0) {
        throw "command failed: $($Result.Name) started=$($Result.Started) timeout=$($Result.TimedOut) exit=$($Result.ExitCode); see captured logs"
    }
}

function Assert-TaggedCompilerFamily([string]$Compiler, [string]$Executable, [string]$Directory) {
    $family = Invoke-TaggedCommand "$Compiler-family" $Executable @('-E', '-P', '-x', 'c', "$TuRoot/tests/test_support/compiler_family.c.in") $Directory
    Assert-TaggedCompleted $family
    $observed = $family.StdoutText.Trim()
    if ($observed -cne $Compiler) { throw "compiler family mismatch: expected $Compiler, observed $observed" }
}

if ($LibraryOnly) { return }
$TuRoot = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$SuiteDirectory = [IO.Path]::GetFullPath($SuiteDirectory, $PWD.ProviderPath)
$TuLog = if ($RecordDirectory) { [IO.Path]::GetFullPath($RecordDirectory, $PWD.ProviderPath) } else {
    Join-Path $TuRoot "target/test-logs/$SuiteName/matrix-$([DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ'))-$([guid]::NewGuid().ToString('N'))"
}
if ([IO.Directory]::Exists($TuLog) -and @(Get-ChildItem -LiteralPath $TuLog -Force).Count) { throw "record directory must be empty: $TuLog" }
$null = [IO.Directory]::CreateDirectory($TuLog)
$records = [Collections.Generic.List[object]]::new()
$suffix = if ($IsWindows) { '.exe' } else { '' }
$summary = [ordered]@{ failed = 1; complete = $false; probe = [bool]$Probe; records = $records; error = 'run incomplete' }
try {
    Import-Module ([WildcardPattern]::Escape("$TuRoot/tests/test_support/CapturedCommand.psm1")) -Force
    Import-Module ([WildcardPattern]::Escape("$TuRoot/tests/test_support/CargoArtifact.psm1")) -Force
    $lanes = @(Get-TaggedLanes $Compiler $Standard $Optimization $Profile)
    if (-not $Probe -and $lanes.Count -ne 32) { throw 'a subset requires -Probe and cannot qualify the full matrix' }
    $inputs = @('Cargo.toml', 'Cargo.lock', 'tests/freestanding/handler.c', 'tests/references/record.c',
        'tests/test_support/CapturedCommand.psm1', 'tests/test_support/CargoArtifact.psm1', 'tests/test_support/compiler_family.c.in', 'tests/e2e/c23_reserved_name_probe.h',
        'tests/tagged_unions/run_matrix.ps1', 'tests/tagged_unions/driver.c')
    $inputs += @(Get-ChildItem -LiteralPath "$TuRoot/src" -Recurse -File | ForEach-Object { [IO.Path]::GetRelativePath($TuRoot, $_.FullName).Replace('\', '/') })
    $inputs += @(@('cases.csv', 'driver.c', 'run_matrix.ps1', $SourceName) + $ModuleInputs | ForEach-Object {
        [IO.Path]::GetRelativePath($TuRoot, (Join-Path $SuiteDirectory $_)).Replace('\', '/')
    })
    $inputs += $RejectionInputs
    if ($RejectionScript) { $inputs += $RejectionScript }
    $hashes = [ordered]@{}
    $inputHashes = [ordered]@{}
    foreach ($path in ($inputs | Sort-Object -Unique)) {
        $hashes[$path] = (Get-FileHash -LiteralPath "$TuRoot/$path" -Algorithm SHA256).Hash
        $inputHashes["$TuRoot/$path"] = $hashes[$path]
    }
    $inputHashes | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$TuLog/immutable-inputs.json" -Encoding utf8
    $hashes | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$TuLog/input-hashes.json" -Encoding utf8
    $cases = @(Read-TaggedOracle "$SuiteDirectory/cases.csv" $CaseCount)
    $build = Invoke-TaggedCommand 'cargo-build' 'cargo' @('build', '--locked', '--offline', '--message-format=json-render-diagnostics') $TuLog
    Assert-TaggedCompleted $build
    Assert-TaggedInputs $inputHashes
    $cytlusc = Get-CytlusCargoExecutable $build.StdoutText
    $hashes['cytlusc'] = (Get-FileHash -LiteralPath $cytlusc -Algorithm SHA256).Hash
    $inputHashes[$cytlusc] = $hashes.cytlusc
    $revision = Invoke-TaggedCommand 'revision' 'git' @('rev-parse', 'HEAD') $TuLog
    Assert-TaggedCompleted $revision
    $status = Invoke-TaggedCommand 'worktree-status' 'git' @('status', '--porcelain', '--untracked-files=all') $TuLog
    Assert-TaggedCompleted $status
    $hashes['revision'] = $revision.StdoutText.Trim()
    $compilers = @{}
    foreach ($cc in @($lanes.Compiler | Select-Object -Unique)) {
        $path = (Get-Command $cc -CommandType Application | Select-Object -First 1).Source
        $inputHashes[$path] = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash
        $version = Invoke-TaggedCommand "$cc-version" $path @('--version') $TuLog
        Assert-TaggedCompleted $version
        Assert-TaggedCompilerFamily $cc $path $TuLog
        $compilers[$cc] = $path
    }
    $hashes['toolchains'] = $compilers
    $inputHashes | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$TuLog/immutable-inputs.json" -Encoding utf8
    $hashes | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$TuLog/input-hashes.json" -Encoding utf8
    foreach ($mode in @($lanes.Profile | Select-Object -Unique)) {
        $arguments = if ($mode -eq 'hosted') { @("$SuiteDirectory/$SourceName") } else { @('--freestanding', "$SuiteDirectory/$SourceName") }
        $generated = Invoke-TaggedCommand "transpile-$mode" $cytlusc $arguments "$TuLog/generated"
        Assert-TaggedCompleted $generated
        if ($generated.StderrText.Length) { throw "$mode transpilation emitted diagnostics" }
        [IO.File]::WriteAllText("$TuLog/generated/$mode.c", $generated.StdoutText, [Text.UTF8Encoding]::new($false))
        $hashes["generated:$mode"] = (Get-FileHash -LiteralPath "$TuLog/generated/$mode.c" -Algorithm SHA256).Hash
        $inputHashes["$TuLog/generated/$mode.c"] = $hashes["generated:$mode"]
    }
    $hashes | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$TuLog/input-hashes.json" -Encoding utf8
    $inputHashes | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$TuLog/immutable-inputs.json" -Encoding utf8
    $null = [IO.Directory]::CreateDirectory("$TuLog/executables")
    foreach ($lane in $lanes) {
        $observations = [Collections.Generic.List[object]]::new()
        $record = [pscustomobject]@{ name = $lane.Name; cases = $observations }
        $records.Add($record)
        $executable = "$TuLog/executables/$($lane.Name)$suffix"
        try {
            $flags = @("-std=$($lane.Standard)", "-$($lane.Optimization)", '-Wall', '-Wextra', '-Werror', '-pedantic-errors', '-Werror=unused-function')
            if ($lane.Standard -eq 'c23') { $flags += @('-include', "$TuRoot/tests/e2e/c23_reserved_name_probe.h") }
            $cc = $compilers[$lane.Compiler]
            if ($lane.Profile -eq 'hosted') {
                $result = Invoke-TaggedCommand 'build' $cc ($flags + @("$TuLog/generated/hosted.c", "$SuiteDirectory/driver.c", "$TuRoot/tests/references/record.c", '-o', $executable)) "$TuLog/build/$($lane.Name)"
            } else {
                $object = "$TuLog/executables/$($lane.Name).o"
                $result = Invoke-TaggedCommand 'compile' $cc ($flags + @('-ffreestanding', '-fno-builtin', '-c', "$TuLog/generated/freestanding.c", '-o', $object)) "$TuLog/build/$($lane.Name)"
                Assert-TaggedCompleted $result
                $inputHashes[$object] = (Get-FileHash -LiteralPath $object -Algorithm SHA256).Hash
                $result = Invoke-TaggedCommand 'link' $cc ($flags + @($object, "$SuiteDirectory/driver.c", "$TuRoot/tests/freestanding/handler.c", '-o', $executable)) "$TuLog/build/$($lane.Name)"
            }
            Assert-TaggedCompleted $result
            $record | Add-Member -NotePropertyName executable -NotePropertyValue $executable
            $record | Add-Member -NotePropertyName sha256 -NotePropertyValue (Get-FileHash -LiteralPath $executable -Algorithm SHA256).Hash
            $inputHashes[$executable] = $record.sha256
            foreach ($case in $cases) {
                $result = Invoke-TaggedCommand 'run' $executable @($case.function, $case.value) "$TuLog/observations/$($lane.Name)/$($case.id)" 5000
                $observations.Add([pscustomobject]@{ id = $case.id; passed = [bool](Test-TaggedResult $result $case $lane.Profile);
                    failure = Get-TaggedResultFailure $result $case $lane.Profile; result = $result })
            }
        } catch { $record | Add-Member -NotePropertyName error -NotePropertyValue $_.Exception.Message }
        $summary | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath "$TuLog/summary.json" -Encoding utf8
        $inputHashes | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$TuLog/immutable-inputs.json" -Encoding utf8
        $failed = @($observations | Where-Object passed -NE $true).Count
        Write-Host "$($lane.Name) observations=$($observations.Count)/$($cases.Count) failed=$failed logs=$TuLog"
    }
    Assert-TaggedCoverage $records.ToArray() $lanes $cases -RequireLogs
    if ($RejectionScript) {
        $rejections = Invoke-TaggedCommand 'rejections' 'python3' @('-B', "$TuRoot/$RejectionScript", $cytlusc, "$TuLog/rejections") $TuLog
        Assert-TaggedCompleted $rejections
        $summary['rejections'] = $rejections
    }
    Assert-TaggedInputs $inputHashes
    $summary.failed = 0; $summary.complete = -not $Probe; $summary.error = $null
} catch { $summary.error = $_.Exception.Message }
$summary | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath "$TuLog/summary.json" -Encoding utf8
if ($summary.failed) { Write-Host "FAIL ${SuiteName}: $($summary.error); logs=$TuLog"; exit 1 }
$kind = if ($Probe) { 'probe' } else { 'matrix' }
Write-Host "PASS $SuiteName $kind lanes=$($lanes.Count) cases=$($cases.Count) observations=$($lanes.Count * $cases.Count) logs=$TuLog"
exit 0
