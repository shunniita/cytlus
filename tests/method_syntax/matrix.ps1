#!/usr/bin/env pwsh
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$fixtures = Join-Path $PSScriptRoot 'matrix'
$runId = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ') + "-$PID"
$logs = Join-Path $root "target/test-logs/method-syntax/matrix-$runId"
$null = [IO.Directory]::CreateDirectory($logs)
Import-Module "$root/tests/test_support/CargoArtifact.psm1" -Force
Import-Module "$root/tests/test_support/CapturedCommand.psm1" -Force

$cases = [ordered]@{
    introduction = @{ Entry = 'introduction.cyt'; Exit = 42 }
    type_impl = @{ Entry = 'type_impl.cyt'; Exit = 42 }
    reborrow = @{ Entry = 'reborrow.cyt'; Exit = 42 }
    generic_selection = @{ Entry = 'generic_selection.cyt'; Exit = 42 }
    module_names = @{ Entry = 'module_names/main.cyt'; Exit = 42 }
    deferred_index = @{ Entry = 'deferred_index.cyt'; Exit = 42 }
    indexed_option = @{ Entry = 'indexed_option.cyt'; Exit = 42 }
}
$warnings = @('-pedantic-errors', '-Werror=implicit-function-declaration', '-Werror=unused-function',
    '-Werror=parentheses', '-Werror=unused-label', '-Wall', '-Wextra', '-Werror')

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

$cargo = (Get-Command cargo -CommandType Application | Select-Object -First 1).Source
$build = Invoke-MatrixCommand 'cargo' $cargo @('build', '--message-format=json-render-diagnostics') $logs -AllowStderr
$cytlusc = Get-CytlusCargoExecutable $build.StdoutText
Get-FileHash -LiteralPath $cytlusc -Algorithm SHA256 | ConvertTo-Json |
    Set-Content -LiteralPath (Join-Path $logs 'compiler.json')

$passed = 0
foreach ($id in $cases.Keys) {
    $case = $cases[$id]
    $casePassed = 0
    foreach ($profile in @('hosted', 'freestanding')) {
        $dir = Join-Path $logs "$id-$profile"
        $arguments = @(if ($profile -eq 'freestanding') { '--freestanding' }) + @("$fixtures/$($case.Entry)")
        $generated = Invoke-MatrixCommand 'generate' $cytlusc $arguments $dir
        if (!$generated.StdoutText) { throw "empty C output for $id-$profile" }
        $source = Join-Path $dir 'generated.c'
        [IO.File]::WriteAllText($source, $generated.StdoutText)

        foreach ($compiler in @('gcc', 'clang')) {
            $tool = (Get-Command $compiler -CommandType Application | Select-Object -First 1).Source
            foreach ($standard in @('c99', 'c11', 'c17', 'c23')) {
                foreach ($opt in @('O0', 'O2')) {
                    $lane = "$compiler-$standard-$opt"
                    $flags = @("-std=$standard", "-$opt") + $warnings
                    $exe = Join-Path $dir "$lane.exe"
                    $inputFile = $source
                    if ($profile -eq 'freestanding') {
                        $inputFile = Join-Path $dir "$lane.o"
                        $null = Invoke-MatrixCommand "$lane-compile" $tool `
                            ($flags + @('-ffreestanding', '-fno-builtin', '-c', $source, '-o', $inputFile)) $dir
                    }
                    $null = Invoke-MatrixCommand "$lane-link" $tool `
                        ($flags + @($inputFile, "$root/tests/traits/matrix/handler.c", '-o', $exe)) $dir
                    $null = Invoke-MatrixCommand "$lane-run" $exe @() $dir -ExpectedExit $case.Exit
                    $casePassed++
                    Write-Output "PASS $id-$profile-$lane exit=$($case.Exit)"
                }
            }
        }
    }
    if ($casePassed -ne 32) { throw "$id passed $casePassed of 32 configurations" }
    $passed += $casePassed
}
Write-Output "PASS $passed method-syntax executions ($($cases.Count) cases); logs=$logs"
