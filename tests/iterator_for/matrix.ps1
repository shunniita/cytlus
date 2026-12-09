#!/usr/bin/env pwsh
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$runId = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ') + "-$PID"
$logs = Join-Path $root "target/test-logs/iterator-for/matrix-$runId"
$null = [IO.Directory]::CreateDirectory($logs)
Import-Module "$root/tests/test_support/CargoArtifact.psm1" -Force
Import-Module "$root/tests/test_support/CapturedCommand.psm1" -Force

$cases = @(
    @{ Id = 'iterator-for-introduction'; Entry = 'introduction.cyt'; Exit = 42; Stdout = ''; Lanes = 32 }
    @{ Id = 'receiver-lifetime'; Entry = 'matrix/receiver-lifetime.cyt'; Exit = 42; Stdout = 'NNNNNNMNNN'; Lanes = 32; Record = $true }
    @{ Id = 'fixed-place'; Entry = 'matrix/fixed-place.cyt'; Exit = 42; Stdout = 'ABNNNN'; Lanes = 32; Record = $true }
    @{ Id = 'cleanup'; Entry = 'matrix/cleanup.cyt'; Exit = 42; Stdout = 'NFIONCIONBIOENDNLNDN'; Lanes = 32; Record = $true }
    @{ Id = 'body-returns'; Entry = 'matrix/body-returns.cyt'; Exit = 42; Stdout = 'NRIONQIEO'; Lanes = 32; Record = $true }
    @{ Id = 'generic-literal'; Entry = 'matrix/generic-literal.cyt'; Exit = 42; Stdout = 'NNNSNN'; Lanes = 32; Record = $true; LiteralBodies = 2 }
    @{ Id = 'header-propagation'; Entry = 'matrix/header-propagation.cyt'; Exit = 42; Stdout = 'ABEOABNINO'; Lanes = 32; Record = $true }
    @{ Id = 'header-trap'; Entry = 'matrix/header-trap.cyt'; Exit = 43; Stdout = 'A'; Lanes = 16; Record = $true; Trap = $true }
    @{ Id = 'body-trap'; Entry = 'matrix/body-trap.cyt'; Exit = 43; Stdout = 'NB'; Lanes = 16; Record = $true; Trap = $true }
)
$handler = Join-Path $root 'tests/traits/matrix/handler.c'
$record = Join-Path $PSScriptRoot 'matrix/record.c'
$warnings = @('-pedantic-errors', '-Werror=implicit-function-declaration', '-Werror=unused-function',
    '-Werror=parentheses', '-Werror=unused-label', '-Wall', '-Wextra', '-Werror')

function Invoke-MatrixCommand {
    param(
        [string]$Name,
        [string]$FilePath,
        [string[]]$Arguments,
        [string]$Directory,
        [int]$ExpectedExit = 0,
        [string]$ExpectedStdout,
        [switch]$AllowStderr
    )
    $result = Invoke-CapturedCommand -Name $Name -FilePath $FilePath -ArgumentList $Arguments `
        -WorkingDirectory $root -LogDirectory $Directory -TimeoutMilliseconds 120000
    $checksStdout = $PSBoundParameters.ContainsKey('ExpectedStdout')
    [ordered]@{
        step = $Name
        executable = $FilePath
        arguments = $Arguments
        working_directory = $root
        expected_exit = $ExpectedExit
        exit = $result.ExitCode
        expected_stdout = if ($checksStdout) { $ExpectedStdout }
        expected_stderr = if (!$AllowStderr) { '' }
        stdout = $result.StdoutPath
        stderr = $result.StderrPath
        timed_out = $result.TimedOut
        start_error = $result.StartError
    } | ConvertTo-Json -Compress | Add-Content -LiteralPath "$logs/commands.jsonl"
    if ($result.ExitCode -ne $ExpectedExit -or $result.StartError -or $result.TimedOut -or
        (!$AllowStderr -and $result.StderrText.Length -ne 0) -or
        ($checksStdout -and $result.StdoutText -cne $ExpectedStdout)) {
        throw "$Name failed (expected exit $ExpectedExit, got $($result.ExitCode)); stdout=$($result.StdoutPath); stderr=$($result.StderrPath)"
    }
    return $result
}

$PSVersionTable.PSVersion.ToString() | Set-Content -LiteralPath "$logs/pwsh-version.txt"
$cargo = (Get-Command cargo -CommandType Application | Select-Object -First 1).Source
$null = Invoke-MatrixCommand 'cargo-version' $cargo @('--version') $logs
$build = Invoke-MatrixCommand 'cargo-build' $cargo @('build', '--message-format=json-render-diagnostics') $logs -AllowStderr
$cytlusc = Get-CytlusCargoExecutable $build.StdoutText
$tools = [ordered]@{}
foreach ($compiler in @('gcc', 'clang')) {
    $tool = (Get-Command $compiler -CommandType Application | Select-Object -First 1).Source
    $null = Invoke-MatrixCommand "$compiler-version" $tool @('--version') $logs
    $tools[$compiler] = $tool
}
$inputs = @($PSCommandPath, $handler, $record, $cytlusc) + @(foreach ($case in $cases) {
    Join-Path $PSScriptRoot $case.Entry
})
Get-FileHash -LiteralPath $inputs -Algorithm SHA256 | ConvertTo-Json |
    Set-Content -LiteralPath "$logs/input-hashes.json"
ConvertTo-Json -InputObject $cases | Set-Content -LiteralPath "$logs/cases.json"

$passed = 0
foreach ($case in $cases) {
    $entry = Join-Path $PSScriptRoot $case.Entry
    $casePassed = 0
    $profiles = if ($case['Trap']) { 'freestanding' } else { 'hosted', 'freestanding' }
    foreach ($profile in $profiles) {
        $dir = Join-Path $logs "$($case.Id)-$profile"
        $arguments = @(if ($profile -eq 'freestanding') { '--freestanding' }) + @($entry)
        $generated = Invoke-MatrixCommand 'generate' $cytlusc $arguments $dir
        if (!$generated.StdoutText) { throw "empty C output for $($case.Id)-$profile" }
        if ($case['LiteralBodies']) {
            $directCall = '(?m)^[ \t]*cytlus_closure_temp_(?<body>\d+)_\d+ = (?<next>cytlus_impl_fn_\d+)\(cytlus_closure_temp_\k<body>_\d+\);\r?$'
            $calls = [regex]::Matches($generated.StdoutText, $directCall)
            $bodies = @($calls | ForEach-Object { $_.Groups['body'].Value } | Sort-Object -Unique)
            $targets = @($calls | ForEach-Object { $_.Groups['next'].Value } | Sort-Object -Unique)
            if ($calls.Count -ne $case.LiteralBodies -or $bodies.Count -ne $case.LiteralBodies -or $targets.Count -ne 1) {
                throw "expected one direct call to the same next per literal body; C=$($generated.StdoutPath)"
            }
        }
        $source = Join-Path $dir 'generated.c'
        [IO.File]::WriteAllText($source, $generated.StdoutText)

        foreach ($compiler in $tools.Keys) {
            $tool = $tools[$compiler]
            foreach ($standard in @('c99', 'c11', 'c17', 'c23')) {
                foreach ($opt in @('O0', 'O2')) {
                    $lane = "$compiler-$standard-$opt"
                    $flags = @("-std=$standard", "-$opt") + $warnings
                    $exe = Join-Path $dir "$lane.exe"
                    $linkInputs = @($source)
                    if ($profile -eq 'freestanding') {
                        $object = Join-Path $dir "$lane.o"
                        $null = Invoke-MatrixCommand "$lane-compile" $tool `
                            ($flags + @('-ffreestanding', '-fno-builtin', '-c', $source, '-o', $object)) $dir
                        $linkInputs = @($object, $handler)
                    }
                    if ($case['Record']) { $linkInputs += $record }
                    $null = Invoke-MatrixCommand "$lane-link" $tool ($flags + $linkInputs + @('-o', $exe)) $dir
                    $null = Invoke-MatrixCommand "$lane-run" $exe @() $dir `
                        -ExpectedExit $case.Exit -ExpectedStdout $case.Stdout
                    $casePassed++
                    Write-Output "PASS $($case.Id)-$profile-$lane exit=$($case.Exit)"
                }
            }
        }
    }
    if ($casePassed -ne $case.Lanes) { throw "$($case.Id) passed $casePassed of $($case.Lanes) configurations" }
    $passed += $casePassed
}
Write-Output "PASS $passed iterator-for executions ($($cases.Count) cases); logs=$logs"
