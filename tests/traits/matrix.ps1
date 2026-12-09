#!/usr/bin/env pwsh
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
Set-StrictMode -Version Latest

$root = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$fixtures = Join-Path $PSScriptRoot 'matrix'
$runId = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ') + "-$PID"
$logs = Join-Path $root "target/test-logs/traits/matrix-$runId"
$null = [IO.Directory]::CreateDirectory($logs)
Import-Module "$root/tests/test_support/CargoArtifact.psm1" -Force

$cases = [ordered]@{
    'introduction.cyt' = 42
    'cross_module/main.cyt' = 42
    'move.cyt' = 17
    'impl_calls_trait.cyt' = 21
    'impl_main.cyt' = 23
    'references.cyt' = 42
}
$warnings = @('-pedantic-errors', '-Werror=implicit-function-declaration', '-Werror=unused-function',
    '-Werror=parentheses', '-Werror=unused-label', '-Wall', '-Wextra', '-Werror')
$passed = 0

Push-Location $root
try {
    $build = & cargo build --message-format=json-render-diagnostics
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
    $cytlusc = Get-CytlusCargoExecutable ($build -join "`n")

    foreach ($case in $cases.Keys) {
        $caseName = ($case -replace '\.cyt$', '') -replace '/', '-'
        foreach ($profile in @('hosted', 'freestanding')) {
            $dir = Join-Path $logs "$caseName-$profile"
            $null = [IO.Directory]::CreateDirectory($dir)
            $generated = Join-Path $dir 'generated.c'
            $arguments = @(if ($profile -eq 'freestanding') { '--freestanding' }) + @("$fixtures/$case")
            $c = & $cytlusc @arguments
            if ($LASTEXITCODE -ne 0 -or !$c) { throw "cytlusc failed for $caseName-$profile" }
            [IO.File]::WriteAllLines($generated, [string[]]$c)

            foreach ($compiler in @('gcc', 'clang')) {
                foreach ($standard in @('c99', 'c11', 'c17', 'c23')) {
                    foreach ($opt in @('O0', 'O2')) {
                        $lane = "$compiler-$standard-$opt"
                        $flags = @("-std=$standard", "-$opt") + $warnings
                        $exe = Join-Path $dir "$lane.exe"
                        $inputFile = $generated
                        if ($profile -eq 'freestanding') {
                            $inputFile = Join-Path $dir "$lane.o"
                            & $compiler @flags -ffreestanding -fno-builtin -c $generated -o $inputFile
                            if ($LASTEXITCODE -ne 0) { throw "compile failed for $dir/$lane" }
                        }
                        & $compiler @flags $inputFile "$fixtures/handler.c" -o $exe
                        if ($LASTEXITCODE -ne 0) { throw "build failed for $dir/$lane" }
                        & $exe
                        if ($LASTEXITCODE -ne $cases[$case]) {
                            throw "wrong exit for $dir/$lane (expected $($cases[$case]), got $LASTEXITCODE)"
                        }
                        $passed++
                        Write-Output "PASS $caseName-$profile-$lane exit=$LASTEXITCODE"
                    }
                }
            }
        }
    }
    Write-Output "PASS $passed trait executions; logs=$logs"
} finally {
    Pop-Location
}
