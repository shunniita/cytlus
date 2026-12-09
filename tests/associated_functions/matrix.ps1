#!/usr/bin/env pwsh
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$runId = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ') + "-$PID"
$logs = Join-Path $root "target/test-logs/associated-functions/matrix-$runId"
$null = [IO.Directory]::CreateDirectory($logs)
Import-Module "$root/tests/test_support/CargoArtifact.psm1" -Force
Import-Module "$root/tests/test_support/CapturedCommand.psm1" -Force

$expectedIds = @('associated-introduction', 'associated-import', 'associated-trait-self', 'associated-enum')
$expectedExit = 42
$warnings = @('-pedantic-errors', '-Werror=implicit-function-declaration', '-Werror=unused-function',
    '-Werror=parentheses', '-Werror=unused-label', '-Wall', '-Wextra', '-Werror')
$document = Join-Path $root 'docs/TRAITS.md'
$docsCheck = Join-Path $root 'tests/traits/docs.py'
$handler = Join-Path $root 'tests/traits/matrix/handler.c'
$fixtures = Join-Path $logs 'examples'

function Invoke-MatrixCommand {
    param(
        [string]$Name,
        [string]$FilePath,
        [string[]]$Arguments,
        [string]$Directory,
        [int]$ExpectedExit = 0,
        [switch]$AllowStderr
    )
    $result = Invoke-CapturedCommand -Name $Name -FilePath $FilePath -ArgumentList $Arguments `
        -WorkingDirectory $root -LogDirectory $Directory -TimeoutMilliseconds 120000
    [ordered]@{
        step = $Name
        executable = $FilePath
        arguments = $Arguments
        working_directory = $root
        expected_exit = $ExpectedExit
        exit = $result.ExitCode
        stdout = $result.StdoutPath
        stderr = $result.StderrPath
    } | ConvertTo-Json -Compress | Add-Content -LiteralPath (Join-Path $logs 'commands.jsonl')
    if ($result.ExitCode -ne $ExpectedExit -or $result.StartError -or $result.TimedOut -or
        (!$AllowStderr -and $result.StderrText.Length -ne 0)) {
        throw "$Name failed (expected exit $ExpectedExit, got $($result.ExitCode)); stderr=$($result.StderrPath)"
    }
    return $result
}

$PSVersionTable.PSVersion.ToString() | Set-Content -LiteralPath (Join-Path $logs 'pwsh-version.txt')
$python = (Get-Command python3 -CommandType Application | Select-Object -First 1).Source
$null = Invoke-MatrixCommand 'python-version' $python @('--version') $logs
$staged = Invoke-MatrixCommand 'stage-examples' $python `
    @($docsCheck, '--document', $document, '--stage-examples', $fixtures) $logs
$cases = @($staged.StdoutText | ConvertFrom-Json)
if ($cases.Count -ne $expectedIds.Count -or
    @(Compare-Object $expectedIds @($cases.id) -CaseSensitive).Count -ne 0) {
    throw "Expected these associated examples: $($expectedIds -join ', '); see $($staged.StdoutPath)"
}
foreach ($case in $cases) {
    if ($case.expected_exit -ne $expectedExit) {
        throw "$($case.id) states exit $($case.expected_exit); expected $expectedExit"
    }
}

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
$inputs = @($PSCommandPath, $document, $docsCheck, $handler, $cytlusc) +
    @(Get-ChildItem -LiteralPath $fixtures -File -Recurse | ForEach-Object FullName)
Get-FileHash -LiteralPath $inputs -Algorithm SHA256 | ConvertTo-Json |
    Set-Content -LiteralPath (Join-Path $logs 'input-hashes.json')

$passed = 0
foreach ($case in $cases) {
    $id = $case.id
    $entry = Join-Path $fixtures $case.entry
    $casePassed = 0
    foreach ($profile in @('hosted', 'freestanding')) {
        $dir = Join-Path $logs "$id-$profile"
        $arguments = @(if ($profile -eq 'freestanding') { '--freestanding' }) + @($entry)
        $generated = Invoke-MatrixCommand 'generate' $cytlusc $arguments $dir
        if (!$generated.StdoutText) { throw "empty C output for $id-$profile" }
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
                    $null = Invoke-MatrixCommand "$lane-link" $tool ($flags + $linkInputs + @('-o', $exe)) $dir
                    $null = Invoke-MatrixCommand "$lane-run" $exe @() $dir -ExpectedExit $case.expected_exit
                    $casePassed++
                    Write-Output "PASS $id-$profile-$lane exit=$($case.expected_exit)"
                }
            }
        }
    }
    if ($casePassed -ne 32) { throw "$id passed $casePassed of 32 configurations" }
    $passed += $casePassed
}
Write-Output "PASS $passed associated-functions executions ($($cases.Count) cases); logs=$logs"
