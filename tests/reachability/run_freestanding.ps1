#!/usr/bin/env pwsh
param()

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$ProjectRoot = [System.IO.Path]::GetFullPath("$PSScriptRoot/../..")
$RunId = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ') + "-$PID"
$LogDirectory = Join-Path $ProjectRoot "target/test-logs/reach-freestanding/$RunId"
$null = [System.IO.Directory]::CreateDirectory($LogDirectory)
$Utf8 = [System.Text.UTF8Encoding]::new($false)
Import-Module ([WildcardPattern]::Escape("$ProjectRoot/tests/test_support/CapturedCommand.psm1")) -Force
Import-Module ([WildcardPattern]::Escape("$ProjectRoot/tests/test_support/CargoArtifact.psm1")) -Force
$suffix = if ($IsWindows) { '.exe' } else { '' }
$Probe = "$ProjectRoot/tests/e2e/c23_reserved_name_probe.h"
$FamilyProbe = "$ProjectRoot/tests/test_support/compiler_family.c.in"
$Handler = "$ProjectRoot/tests/freestanding/handler.c"
$Summary = [System.Collections.Generic.List[object]]::new()
$Failures = [System.Collections.Generic.List[string]]::new()

function Invoke-Logged {
    param([string]$Name, [string]$FilePath, [string[]]$Arguments, [string]$Dir, [int]$Timeout = 120000)
    $null = [System.IO.Directory]::CreateDirectory($Dir)
    $result = Invoke-CapturedCommand -Name $Name -FilePath $FilePath -ArgumentList $Arguments `
        -WorkingDirectory $ProjectRoot -LogDirectory $Dir -TimeoutMilliseconds $Timeout
    [ordered]@{
        executable = $FilePath; arguments = $Arguments; working_directory = $ProjectRoot
        timeout_ms = $Timeout; result = $result
    } | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath "$Dir/$Name.command.json" -Encoding utf8
    return $result
}

function Test-Started($Result) {
    $Result.Started -and -not $Result.StartError -and -not $Result.TimedOut
}

function Test-Completed($Result) { (Test-Started $Result) -and $Result.ExitCode -eq 0 }

function Add-Observation($Name, $Passed, $Detail) {
    $Summary.Add([ordered]@{ name = $Name; passed = [bool]$Passed; detail = $Detail })
    if ($Passed) { Write-Host "PASS $Name" } else {
        Write-Host "FAIL $Name : $Detail" -ForegroundColor Red
        $Failures.Add($Name)
    }
}

function Write-Summary {
    [ordered]@{ run_id = $RunId; failed = $Failures.Count; observations = $Summary } |
        ConvertTo-Json -Depth 6 | Set-Content -LiteralPath "$LogDirectory/summary.json" -Encoding utf8
}

function Stop-Run($Message) {
    Add-Observation 'setup' $false $Message
    Write-Summary
    exit 1
}

$build = Invoke-Logged 'cargo-build' 'cargo' @('build', '--quiet', '--message-format=json-render-diagnostics') $LogDirectory
if (-not (Test-Completed $build)) { Stop-Run "cargo build failed; see $LogDirectory" }
try { $CytlusExe = Get-CytlusCargoExecutable $build.StdoutText } catch { Stop-Run $_.Exception.Message }
$rev = Invoke-Logged 'revision' 'git' @('rev-parse', 'HEAD') $LogDirectory
if (-not (Test-Completed $rev)) { Stop-Run 'git rev-parse failed' }
$status = Invoke-Logged 'worktree-status' 'git' @('status', '--porcelain', '--untracked-files=all') $LogDirectory
if (-not (Test-Completed $status)) { Stop-Run 'git status failed' }
$Compilers = [ordered]@{}
foreach ($compiler in @('gcc', 'clang')) {
    $path = (Get-Command $compiler -CommandType Application | Select-Object -First 1).Source
    $v = Invoke-Logged "$compiler-version" $path @('--version') $LogDirectory
    if (-not (Test-Completed $v)) { Stop-Run "$compiler --version failed" }
    $family = Invoke-Logged "$compiler-family" $path @('-E', '-P', '-x', 'c', $FamilyProbe) $LogDirectory
    if (-not (Test-Completed $family)) { Stop-Run "$compiler family probe failed" }
    $observed = $family.StdoutText.Trim()
    if ($observed -cne $compiler) { Stop-Run "compiler family mismatch: expected $compiler, observed $observed" }
    $Compilers[$compiler] = $path
}

$hashes = [ordered]@{ revision = $rev.StdoutText.Trim(); cytlusc = (Get-FileHash -LiteralPath $CytlusExe -Algorithm SHA256).Hash }
foreach ($relative in @('tests/reachability/run_freestanding.ps1', 'tests/freestanding/handler.c',
        'tests/test_support/CapturedCommand.psm1', 'tests/test_support/CargoArtifact.psm1',
        'tests/test_support/compiler_family.c.in', 'tests/e2e/c23_reserved_name_probe.h')) {
    $hashes[$relative] = (Get-FileHash -LiteralPath "$ProjectRoot/$relative" -Algorithm SHA256).Hash
}
$caseNames = @('unused_check', 'kept_check')
foreach ($case in $caseNames) {
    $caseDir = "$PSScriptRoot/freestanding/$case"
    foreach ($file in Get-ChildItem -LiteralPath $caseDir -File | Sort-Object Name) {
        $hashes["tests/reachability/freestanding/$case/$($file.Name)"] = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
    }
    $t = Invoke-Logged "transpile-$case" $CytlusExe @('--freestanding', "$caseDir/main.cyt") "$LogDirectory/generated"
    $ok = (Test-Completed $t) -and $t.StderrText.Length -eq 0
    Add-Observation "transpile/$case" $ok "exit=$($t.ExitCode)"
    if (-not $ok) { Write-Summary; exit 1 }
    $generated = "$LogDirectory/generated/$case.c"
    [System.IO.File]::WriteAllText($generated, $t.StdoutText, $Utf8)
    $hashes["generated:$case"] = (Get-FileHash -LiteralPath $generated -Algorithm SHA256).Hash
}
$hashes | ConvertTo-Json | Set-Content -LiteralPath "$LogDirectory/input-hashes.json" -Encoding utf8

function Build-Exe($Compiler, $Std, $Opt, $Case, $Dir) {
    $common = @("-std=$Std", "-$Opt", '-Wall', '-Wextra', '-Werror', '-pedantic-errors',
        '-Werror=implicit-function-declaration', '-Werror=unused-function')
    if ($Std -eq 'c23') { $common += @('-include', $Probe) }
    $tu = Invoke-Logged 'compile-generated' $Compilers[$Compiler] (@("$LogDirectory/generated/$Case.c",
        '-o', "$Dir/generated.o", '-c', '-ffreestanding', '-fno-builtin') + $common) $Dir
    if (-not (Test-Completed $tu)) { return $null }
    $sidecar = Invoke-Logged 'compile-sidecar' $Compilers[$Compiler] (@("$PSScriptRoot/freestanding/$Case/sidecar.c",
        '-o', "$Dir/sidecar.o", '-c') + $common) $Dir
    if (-not (Test-Completed $sidecar)) { return $null }
    $objects = @("$Dir/generated.o", "$Dir/sidecar.o")
    # 未到達の検査しかないcaseにはhandlerを一切渡さず、link依存の消失を確かめる。
    if ($Case -eq 'kept_check') {
        $h = Invoke-Logged 'compile-handler' $Compilers[$Compiler] (@($Handler, '-o', "$Dir/handler.o", '-c') + $common) $Dir
        if (-not (Test-Completed $h)) { return $null }
        $objects += "$Dir/handler.o"
    }
    $exe = "$Dir/program$suffix"
    $link = Invoke-Logged 'link' $Compilers[$Compiler] ($objects + @("-$Opt", '-o', $exe)) $Dir
    if (-not (Test-Completed $link)) { return $null }
    return $exe
}

foreach ($compiler in $Compilers.Keys) {
    foreach ($std in @('c99', 'c11', 'c17', 'c23')) {
        foreach ($opt in @('O0', 'O2')) {
            $config = "$compiler-$std-$opt"
            foreach ($case in $caseNames) {
                $dir = "$LogDirectory/$config/$case"
                $exe = Build-Exe $compiler $std $opt $case $dir
                if (-not $exe) {
                    Add-Observation "$config/$case" $false 'compile or link failed'
                    continue
                }
                $r = Invoke-Logged 'run' $exe @() $dir 5000
                $expectedExit = if ($case -eq 'unused_check') { 0 } else { 42 }
                $expectedOut = if ($case -eq 'unused_check') { "7`n" } else { "10`n20`nCYTLUS_TRAP_HANDLER`n" }
                $out = $r.StdoutText.Replace("`r`n", "`n")
                $ok = (Test-Started $r) -and $r.ExitCode -eq $expectedExit -and $out -ceq $expectedOut
                Add-Observation "$config/$case" $ok "exit=$($r.ExitCode) expected_exit=$expectedExit stdout_match=$($out -ceq $expectedOut)"
            }
            Write-Summary
        }
    }
}
$observed = @($Summary | Where-Object { $_.name -match '^(gcc|clang)-c\d+-O\d/' }).Count
if ($observed -ne 32) { Add-Observation 'matrix-count' $false "expected 32 observations, got $observed" }
Write-Summary
if ($Failures.Count -ne 0) { Write-Host "FAILED: $($Failures.Count); logs: $LogDirectory" -ForegroundColor Red; exit 1 }
Write-Host "PASS reachability freestanding matrix: $observed; logs: $LogDirectory"
