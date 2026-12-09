#!/usr/bin/env pwsh
param(
    [Parameter(Mandatory)][string]$Artifacts,
    [string]$Python
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$fixtures = Join-Path $PSScriptRoot 'matrix'
$runId = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ') + "-$PID"
$logs = Join-Path $root "target/test-logs/std-core-functions/m-$runId"
$handler = Join-Path $root 'tests/traits/matrix/handler.c'
Import-Module "$root/tests/test_support/CapturedCommand.psm1" -Force

$manifest = Get-Content -Raw -LiteralPath $Artifacts | ConvertFrom-Json -AsHashtable
if ($manifest.format -ne 1) { throw "Invalid artifact manifest: $Artifacts" }
foreach ($kind in @('cli', 'observer')) {
    $artifact = $manifest.artifacts[$kind]
    if ((Get-FileHash -LiteralPath $artifact.path).Hash -ne $artifact.sha256) {
        throw "Invalid $kind artifact: $($artifact.path)"
    }
}
$cli = $manifest.artifacts.cli
$observer = $manifest.artifacts.observer
$null = [IO.Directory]::CreateDirectory($logs)
Copy-Item -LiteralPath $Artifacts -Destination "$logs/artifacts.json"
Write-Output "Logs: $logs"
$cases = Get-Content -Raw -LiteralPath "$fixtures/expected.json" | ConvertFrom-Json -AsHashtable
$warnings = @('-pedantic-errors', '-Werror=implicit-function-declaration', '-Werror=unused-function',
    '-Werror=parentheses', '-Werror=unused-label', '-Wall', '-Wextra', '-Werror')
$lanes = @(
    foreach ($compiler in @('gcc', 'clang')) {
        foreach ($standard in @('c99', 'c11', 'c17', 'c23')) {
            foreach ($opt in @('O0', 'O2')) {
                @{ Compiler = $compiler; Standard = $standard; Opt = $opt }
            }
        }
    }
)

function Invoke-CheckedCommand($Name, $FilePath, [string[]]$Arguments, $Directory, $ExpectedExit = 0) {
    $result = Invoke-CapturedCommand -Name $Name -FilePath $FilePath -ArgumentList $Arguments `
        -WorkingDirectory $root -LogDirectory $Directory -TimeoutMilliseconds 120000
    [ordered]@{
        step = $Name
        argv = @($FilePath) + $Arguments
        cwd = $root
        exit = $result.ExitCode
        timed_out = $result.TimedOut
        start_error = $result.StartError
        stdout = $result.StdoutPath
        stderr = $result.StderrPath
    } | ConvertTo-Json -Compress | Add-Content -LiteralPath "$logs/commands.jsonl"
    if ($result.StartError -or $result.TimedOut -or $result.StderrText) {
        throw "$Name failed or wrote to stderr (exit=$($result.ExitCode), timeout=$($result.TimedOut)); stderr=$($result.StderrPath)"
    }
    if ($null -ne $ExpectedExit -and $result.ExitCode -ne $ExpectedExit) {
        throw "$Name expected exit $ExpectedExit, got $($result.ExitCode); stdout=$($result.StdoutPath)"
    }
    $result
}

function Resolve-MatrixPython {
    $candidates = @(
        if ($Python) {
            @{ Name = $Python; Prefix = @() }
        } else {
            if ($IsWindows -and $env:APPDATA) {
                $uvPython = Join-Path $env:APPDATA 'uv/python/cpython-3.14-windows-x86_64-none/python.exe'
                if ([IO.File]::Exists($uvPython)) { @{ Name = $uvPython; Prefix = @() } }
            }
            @{ Name = 'py'; Prefix = @('-3') }
            @{ Name = 'python3'; Prefix = @() }
            @{ Name = 'python'; Prefix = @() }
        }
    )
    $incompatible = 'sys.version_info < (3, 10)'
    if ($IsWindows) {
        $incompatible += " or sys.implementation.name != 'cpython' or not sysconfig.get_platform().startswith('win')"
    }
    $probeNumber = 0
    foreach ($candidate in $candidates) {
        foreach ($command in Get-Command $candidate.Name -CommandType Application -All -ErrorAction SilentlyContinue) {
            $probeNumber++
            $arguments = $candidate.Prefix + @('-c', "import sys, sysconfig; sys.exit($incompatible)")
            $result = Invoke-CapturedCommand -Name "probe-$probeNumber" -FilePath $command.Source -ArgumentList $arguments `
                -WorkingDirectory $root -LogDirectory "$logs/py" -TimeoutMilliseconds 5000
            if ($result.ExitCode -eq 0 -and !$result.StartError -and !$result.TimedOut -and !$result.StderrText) {
                return @{ Path = $command.Source; Prefix = $candidate.Prefix }
            }
        }
    }
    throw 'No usable Python 3.10 or later was found. Use -Python to specify the interpreter (native CPython on Windows).'
}

function Invoke-CaseMatrix($Id, $Entry, $Profiles, $MergeDriver, $LinkDriver, [switch]$TrapControl) {
    $seen = [Collections.Generic.HashSet[string]]::new()
    foreach ($profile in $Profiles.Keys) {
        $outcome = $Profiles[$profile]
        $dir = Join-Path $logs "$Id/$($profile[0])"
        $arguments = @(if ($profile -eq 'freestanding') { '--freestanding' }) + @($Entry)
        $generated = Invoke-CheckedCommand 'generate' $cli.path $arguments $dir
        if (!$generated.StdoutText) { throw "Empty C output for $Id/$profile" }
        $source = Join-Path $dir 'generated.c'
        [IO.File]::WriteAllText($source, $generated.StdoutText)
        if ($MergeDriver) {
            $source = Join-Path $dir 'with-driver.c'
            $driver = [IO.File]::ReadAllText($MergeDriver)
            [IO.File]::WriteAllText($source, $generated.StdoutText + "`n" + $driver)
        }

        foreach ($lane in $lanes) {
            $compiler = $manifest.tools[$lane.Compiler].path
            $name = "$($lane.Compiler)-$($lane.Standard)-$($lane.Opt)"
            if (!$seen.Add("$profile/$name")) { throw "Duplicate configuration for $Id/$profile/$name" }
            $flags = @("-std=$($lane.Standard)", "-$($lane.Opt)") + $warnings
            $linkInputs = @($source)
            if ($profile -eq 'freestanding') {
                $object = Join-Path $dir "$name.o"
                $null = Invoke-CheckedCommand "$name-compile" $compiler `
                    ($flags + @('-ffreestanding', '-fno-builtin', '-c', $source, '-o', $object)) $dir
                $linkInputs = @($object, $handler)
            }
            if ($LinkDriver) { $linkInputs += $LinkDriver }
            $exe = Join-Path $dir "$name.exe"
            $null = Invoke-CheckedCommand "$name-link" $compiler ($flags + $linkInputs + @('-o', $exe)) $dir
            $run = Invoke-CheckedCommand "$name-run" $exe @() $dir $null
            $matched = $run.ExitCode -eq $outcome.expected_exit -and ($null -eq $outcome.expected_stdout -or
                [string]::Equals($run.StdoutText, $outcome.expected_stdout, [StringComparison]::Ordinal))
            [ordered]@{
                id = $Id
                compiler = $lane.Compiler
                standard = $lane.Standard
                optimization = $lane.Opt
                profile = $profile
                expected_exit = $outcome.expected_exit
                exit = $run.ExitCode
                expected_stdout = $outcome.expected_stdout
                stdout = $run.StdoutText
                matched = $matched
                trap_control = [bool]$TrapControl
            } | ConvertTo-Json -Compress | Add-Content -LiteralPath "$logs/runs.jsonl"
            if ($TrapControl) {
                if ($matched -or $run.ExitCode -ne 43 -or $run.StdoutText) {
                    throw "$Id/$profile/$name must trap with exit 43 and fail the normal expectation; got exit $($run.ExitCode); stdout=$($run.StdoutPath)"
                }
            } elseif (!$matched) {
                throw "$Id/$profile/$name expected exit $($outcome.expected_exit) and stdout '$($outcome.expected_stdout)', got exit $($run.ExitCode); stdout=$($run.StdoutPath)"
            }
        }
    }
    $expectedCount = 16 * $Profiles.Count
    if ($seen.Count -ne $expectedCount) { throw "$Id passed $($seen.Count) of $expectedCount configurations" }
    $status = if ($TrapControl) { 'EXPECTED FAIL' } else { 'PASS' }
    Write-Output "$status $Id ($($seen.Count) configurations)"
}

if (!$cases.Contains('bounds-trap')) { throw 'Missing fixed trap case bounds-trap' }
foreach ($id in $cases.Keys) {
    $case = $cases[$id]
    $trap = $id -ceq 'bounds-trap'
    $profiles = @(if ($trap) { 'freestanding' } else { 'hosted', 'freestanding' })
    if ($case.profiles.Count -ne $profiles.Count) { throw "Wrong profile count for $id" }
    foreach ($profile in $profiles) {
        if (!$case.profiles.Contains($profile)) { throw "Missing profile $id/$profile" }
        if (($case.profiles[$profile].expected_exit -eq 43) -ne $trap) {
            throw "Exit 43 is reserved for the fixed trap case: $id/$profile"
        }
    }
    $mergeDriver = if ($case.Contains('merge_driver')) { Join-Path $fixtures $case.merge_driver }
    $linkDriver = if ($case.Contains('link_driver')) { Join-Path $fixtures $case.link_driver }
    Invoke-CaseMatrix $id (Join-Path $fixtures $case.entry) $case.profiles $mergeDriver $linkDriver
}

$interpreter = Resolve-MatrixPython
$staged = Join-Path $logs 's'
$arguments = $interpreter.Prefix + @('tests/traits/docs.py', '--document', 'docs/STD.md',
    '--compiler', $cli.path, '--diagnostics', $observer.path, '--stage-examples', $staged)
$extraction = Invoke-CheckedCommand 'stage' $interpreter.Path $arguments $logs
$examples = @($extraction.StdoutText | ConvertFrom-Json -AsHashtable)
$intro = @($examples | Where-Object { $_.id -ceq 'std-core-introduction' })
if ($intro.Count -ne 1 -or $intro[0].expected_exit -ne 42) {
    throw 'Expected one std-core-introduction example with exit 42'
}
foreach ($example in $examples) {
    if ($example.expected_exit -eq 43) { throw "Exit 43 is reserved for traps: $($example.id)" }
    $outcome = @{ expected_exit = $example.expected_exit; expected_stdout = $null }
    Invoke-CaseMatrix $example.id (Join-Path $staged $example.entry) @{ hosted = $outcome; freestanding = $outcome }
}

$introEntry = Join-Path $staged $intro[0].entry
$controlDir = Join-Path $logs 'trap'
Copy-Item -LiteralPath (Split-Path -Parent $introEntry) -Destination $controlDir -Recurse
$controlEntry = Join-Path $controlDir (Split-Path -Leaf $introEntry)
$controlSource = [IO.File]::ReadAllText($controlEntry)
$clamp = 'let bounded = std.clamp::<i32>(value, 0, 42);'
if (!$controlSource.Contains($clamp, [StringComparison]::Ordinal)) {
    throw 'Could not locate the introduction clamp call for the trap control'
}
$replacement = "let xs: [i32; 1] = [value];`n    let bounded = std.clamp::<i32>(xs[control_index()], 0, 42);"
$controlSource = $controlSource.Replace($clamp, $replacement) + "`nfn control_index() -> i32 { return 1; }`n"
[IO.File]::WriteAllText($controlEntry, $controlSource)
$normalOutcome = @{ expected_exit = $intro[0].expected_exit; expected_stdout = $null }
Invoke-CaseMatrix -Id 'intro-trap' -Entry $controlEntry -Profiles @{ freestanding = $normalOutcome } -TrapControl
