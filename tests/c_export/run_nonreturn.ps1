#!/usr/bin/env pwsh
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$ProjectRoot = [System.IO.Path]::GetFullPath("$PSScriptRoot/../..")
$RunId = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ') + "-$PID"
$LogDirectory = Join-Path $ProjectRoot "target/test-logs/c-export-nonreturn/$RunId"
$null = [System.IO.Directory]::CreateDirectory($LogDirectory)
$Utf8 = [System.Text.UTF8Encoding]::new($false)
Import-Module "$ProjectRoot/tests/test_support/CapturedCommand.psm1" -Force
Import-Module "$ProjectRoot/tests/test_support/CargoArtifact.psm1" -Force

function Invoke-ProbeCommand {
    param([string]$Name, [string]$FilePath, [string[]]$Arguments, [int]$Timeout = 0)
    $result = Invoke-CapturedCommand -Name $Name -FilePath $FilePath -ArgumentList $Arguments `
        -WorkingDirectory $ProjectRoot -LogDirectory $LogDirectory -TimeoutMilliseconds $Timeout
    [ordered]@{
        executable = $FilePath; arguments = $Arguments; working_directory = $ProjectRoot
        timeout_ms = $Timeout; result = $result
    } | ConvertTo-Json -Depth 6 | Set-Content "$LogDirectory/$Name.command.json" -Encoding utf8
    return $result
}

function Assert-Completed {
    param($Result)
    if (-not $Result.Started -or $Result.StartError -or $Result.TimedOut -or $Result.ExitCode -ne 0) {
        throw "Command failed: $($Result.Name); see $LogDirectory"
    }
}

$inputs = @('tests/c_export/nonreturn.cyt', 'tests/c_export/nonreturn.c',
    'tests/c_export/run_nonreturn.ps1', 'tests/test_support/CapturedCommand.psm1', 'tests/test_support/CargoArtifact.psm1',
    'tests/e2e/c23_reserved_name_probe.h', 'Cargo.toml', 'Cargo.lock')
$hashes = [ordered]@{}
foreach ($relative in $inputs) {
    $source = Join-Path $ProjectRoot $relative
    $destination = Join-Path $LogDirectory "inputs/$relative"
    $null = [System.IO.Directory]::CreateDirectory((Split-Path $destination -Parent))
    Copy-Item -LiteralPath $source -Destination $destination
    $hashes[$relative] = (Get-FileHash -LiteralPath $destination -Algorithm SHA256).Hash
}
$hashes | ConvertTo-Json | Set-Content "$LogDirectory/input-hashes.json" -Encoding utf8
Assert-Completed (Invoke-ProbeCommand 'revision' 'git' @('rev-parse', 'HEAD'))
Assert-Completed (Invoke-ProbeCommand 'cargo-version' 'cargo' @('--version'))
Assert-Completed (Invoke-ProbeCommand 'rustc-version' 'rustc' @('--version'))
$PSVersionTable | ConvertTo-Json | Set-Content "$LogDirectory/powershell-version.json" -Encoding utf8
$build = Invoke-ProbeCommand 'build' 'cargo' @('build', '--quiet', '--message-format=json-render-diagnostics')
Assert-Completed $build
$suffix = if ($IsWindows) { '.exe' } else { '' }
$CytlusExe = Get-CytlusCargoExecutable $build.StdoutText
$generated = Join-Path $LogDirectory 'nonreturn.generated.c'
$transpile = Invoke-ProbeCommand 'transpile' $CytlusExe @("$LogDirectory/inputs/tests/c_export/nonreturn.cyt")
Assert-Completed $transpile
if ($transpile.StderrText.Length -ne 0) { throw 'Successful transpilation emitted diagnostics.' }
[System.IO.File]::WriteAllText($generated, $transpile.StdoutText, $Utf8)
$hashes['cytlusc'] = (Get-FileHash -LiteralPath $CytlusExe -Algorithm SHA256).Hash
$hashes['generated'] = (Get-FileHash $generated -Algorithm SHA256).Hash
$hashes | ConvertTo-Json | Set-Content "$LogDirectory/input-hashes.json" -Encoding utf8
$observations = @()
foreach ($compiler in @('gcc', 'clang')) {
    $compilerPath = (Get-Command $compiler -CommandType Application | Select-Object -First 1).Source
    Assert-Completed (Invoke-ProbeCommand "$compiler-version" $compilerPath @('--version'))
    foreach ($standard in @('c99', 'c11', 'c17', 'c23')) {
        foreach ($optimization in @('O0', 'O2')) {
            foreach ($control in @($false, $true)) {
                $variant = if ($control) { 'finite-control' } else { 'original' }
                $name = "$compiler-$standard-$optimization-$variant"
                $binary = Join-Path $LogDirectory "$name$suffix"
                $arguments = @($generated, '-o', $binary, "-std=$standard", "-$optimization",
                    '-Werror=implicit-function-declaration', '-Werror=unused-function', '-Werror=parentheses',
                    "$LogDirectory/inputs/tests/c_export/nonreturn.c")
                if ($standard -eq 'c23') {
                    $arguments += @('-include', "$LogDirectory/inputs/tests/e2e/c23_reserved_name_probe.h")
                }
                if ($control) { $arguments += '-DCYTLUS_FINITE_CONTROL' }
                Assert-Completed (Invoke-ProbeCommand "$name-compile" $compilerPath $arguments)
                $run = Invoke-ProbeCommand "$name-run" $binary @() 2000
                $trace = $run.StdoutText.Replace("`r`n", "`n")
                $valid = $run.Started -and -not $run.StartError -and $run.StderrText.Length -eq 0
                if ($control) {
                    $valid = $valid -and -not $run.TimedOut -and $run.ExitCode -eq 0 -and $trace -ceq "BEFORE`nENTRY`nAFTER`n"
                } else {
                    $valid = $valid -and $run.TimedOut -and $trace -ceq "BEFORE`nENTRY`n"
                }
                $observations += [ordered]@{
                    configuration = $name; expected = $variant; passed = $valid
                    binary_sha256 = (Get-FileHash $binary -Algorithm SHA256).Hash
                    generated_sha256 = (Get-FileHash $generated -Algorithm SHA256).Hash
                    run = $run
                }
                $observations | ConvertTo-Json -Depth 6 | Set-Content "$LogDirectory/observations.json" -Encoding utf8
                if (-not $valid) { throw "Nonreturn contract failed: $name; see $LogDirectory" }
                Write-Host "PASS $name"
            }
        }
    }
}
if ($observations.Count -ne 32) { throw 'Expected all 32 original/control observations.' }
Write-Host "PASS nonreturn: 32/32; logs: $LogDirectory"
