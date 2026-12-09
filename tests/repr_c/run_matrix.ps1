#!/usr/bin/env pwsh
# gcc/clang x c99/c11/c17/c23 x O0/O2 の16構成で repr(C) の layout probe と往復 case を実行する。
# 使い方: pwsh -NoProfile -File tests/repr_c/run_matrix.ps1 [-NegativeControl]
param([switch]$NegativeControl)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$ProjectRoot = [System.IO.Path]::GetFullPath("$PSScriptRoot/../..")
$RunId = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ') + "-$PID"
$LogDirectory = Join-Path $ProjectRoot "target/test-logs/repr-c/$RunId"
$null = [System.IO.Directory]::CreateDirectory($LogDirectory)
$Utf8 = [System.Text.UTF8Encoding]::new($false)
Import-Module "$ProjectRoot/tests/test_support/CapturedCommand.psm1" -Force
Import-Module "$ProjectRoot/tests/test_support/CargoArtifact.psm1" -Force
$suffix = if ($IsWindows) { '.exe' } else { '' }
$PwshExe = (Get-Process -Id $PID).Path
$Probe = "$ProjectRoot/tests/e2e/c23_reserved_name_probe.h"
$Summary = [System.Collections.Generic.List[object]]::new()
$Failures = [System.Collections.Generic.List[string]]::new()

function Invoke-Logged {
    param([string]$Name, [string]$FilePath, [string[]]$Arguments, [string]$Dir, [int]$Timeout = 0)
    $null = [System.IO.Directory]::CreateDirectory($Dir)
    $result = Invoke-CapturedCommand -Name $Name -FilePath $FilePath -ArgumentList $Arguments `
        -WorkingDirectory $ProjectRoot -LogDirectory $Dir -TimeoutMilliseconds $Timeout
    [ordered]@{
        executable = $FilePath; arguments = $Arguments; working_directory = $ProjectRoot
        timeout_ms = $Timeout; result = $result
    } | ConvertTo-Json -Depth 6 | Set-Content "$Dir/$Name.command.json" -Encoding utf8
    return $result
}

function Test-Completed($Result) {
    $Result.Started -and -not $Result.StartError -and -not $Result.TimedOut -and $Result.ExitCode -eq 0
}

function Add-Observation($Name, $Passed, $Detail) {
    $Summary.Add([ordered]@{ name = $Name; passed = [bool]$Passed; detail = $Detail })
    if ($Passed) { Write-Host "PASS $Name" } else { Write-Host "FAIL $Name : $Detail" -ForegroundColor Red; $Failures.Add($Name) }
}

function Write-Summary {
    [ordered]@{ run_id = $RunId; failed = $Failures.Count; observations = $Summary } |
        ConvertTo-Json -Depth 6 | Set-Content "$LogDirectory/summary.json" -Encoding utf8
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

# 入力と生成Cのhash。run_e2e.ps1 は一時directoryを消すので、往復caseはここでも変換して残す。
$layoutC = "$LogDirectory/layout_generated.c"
$hashes = [ordered]@{ revision = $rev.StdoutText.Trim(); cytlusc = (Get-FileHash -LiteralPath $CytlusExe -Algorithm SHA256).Hash }
$sources = @('tests/repr_c/layout.cyt') +
    (Get-ChildItem "$ProjectRoot/tests/e2e/cases" -Filter 'repr_c_*.cyt' | Sort-Object Name |
        ForEach-Object { "tests/e2e/cases/$($_.Name)" })
if ($sources.Count -lt 2) { Stop-Run 'no tests/e2e/cases/repr_c_*.cyt found' }
$sidecars = $sources[1..($sources.Count - 1)] | ForEach-Object { [System.IO.Path]::ChangeExtension($_, '.c') }
foreach ($relative in @('tests/repr_c/layout.c', 'tests/repr_c/run_matrix.ps1',
        'tests/test_support/CapturedCommand.psm1', 'tests/test_support/CargoArtifact.psm1',
        'tests/e2e/run_e2e.ps1', 'tests/e2e/c23_reserved_name_probe.h') + $sources + $sidecars) {
    $hashes[$relative] = (Get-FileHash "$ProjectRoot/$relative" -Algorithm SHA256).Hash
}
foreach ($relative in $sources) {
    $name = [System.IO.Path]::GetFileNameWithoutExtension($relative)
    $out = if ($relative -like '*layout.cyt') { $layoutC } else { "$LogDirectory/generated/${name}_generated.c" }
    $null = [System.IO.Directory]::CreateDirectory((Split-Path $out -Parent))
    $t = Invoke-Logged "transpile-$name" $CytlusExe @("$ProjectRoot/$relative") "$LogDirectory/transpile"
    $ok = (Test-Completed $t) -and $t.StderrText.Length -eq 0
    Add-Observation "transpile-$name" $ok "exit=$($t.ExitCode)"
    if (-not $ok) { Write-Summary; exit 1 }
    [System.IO.File]::WriteAllText($out, $t.StdoutText, $Utf8)
    $hashes["generated:$relative"] = (Get-FileHash $out -Algorithm SHA256).Hash
}
$hashes | ConvertTo-Json | Set-Content "$LogDirectory/input-hashes.json" -Encoding utf8

$negativeC = $null
if ($NegativeControl) {
    $swappedFieldDiagnostics = @(
        'layout mismatch: sizeof(PadU8U64) == sizeof(struct M_PadU8U64)',
        'layout mismatch: offsetof(PadU8U64, a) == offsetof(struct M_PadU8U64, a)',
        'layout mismatch: offsetof(PadU8U64, b) == offsetof(struct M_PadU8U64, b)'
    )
    $negDir = "$LogDirectory/negative-control"
    $null = [System.IO.Directory]::CreateDirectory($negDir)
    $original = [System.IO.File]::ReadAllText("$ProjectRoot/tests/repr_c/layout.c")
    $swapped = $original.Replace('struct M_PadU8U64 { uint8_t a; uint64_t b; };',
                                 'struct M_PadU8U64 { uint64_t b; uint8_t a; };')
    if ($swapped -ceq $original) { Stop-Run 'negative control: field swap did not apply to layout.c' }
    $negativeC = "$negDir/layout_swapped.c"
    [System.IO.File]::WriteAllText($negativeC, $swapped, $Utf8)
}

foreach ($compiler in @('gcc', 'clang')) {
    $compilerPath = (Get-Command $compiler -CommandType Application | Select-Object -First 1).Source
    $null = Invoke-Logged "$compiler-version" $compilerPath @('--version') $LogDirectory
    foreach ($std in @('c99', 'c11', 'c17', 'c23')) {
        foreach ($opt in @('O0', 'O2')) {
            $config = "$compiler-$std-$opt"
            $dir = "$LogDirectory/$config"
            $common = @("-std=$std", "-$opt", '-Werror=implicit-function-declaration',
                '-Werror=unused-function', '-Werror=parentheses', "-I$LogDirectory")
            if ($std -eq 'c23') { $common += @('-include', $Probe) }

            # layout probe (本体と、-NegativeControl では写しのfield順を入れ替えた複製)
            $variants = @(@{ label = 'layout'; src = "$ProjectRoot/tests/repr_c/layout.c"; dir = $dir; control = $false })
            if ($NegativeControl) {
                $variants += @{ label = "negative-$config"; src = $negativeC; dir = "$LogDirectory/negative-control/$config"; control = $true }
            }
            foreach ($v in $variants) {
                $exe = "$($v.dir)/$($v.label)$suffix"
                $c = Invoke-Logged "$($v.label)-compile" $compilerPath (@($v.src, '-o', $exe) + $common) $v.dir
                if (-not (Test-Completed $c)) { Add-Observation "$config/$($v.label)" $false "compile exit=$($c.ExitCode)"; continue }
                $r = Invoke-Logged "$($v.label)-run" $exe @() $v.dir 5000
                $started = $r.Started -and -not $r.StartError -and -not $r.TimedOut
                $diagnostic = $r.StderrText.TrimEnd()
                $ok = if ($v.control) {
                    $started -and $r.ExitCode -ne 0 -and $swappedFieldDiagnostics -ccontains $diagnostic
                } else { $started -and $r.ExitCode -eq 0 }
                Add-Observation "$config/$($v.label)" $ok "run exit=$($r.ExitCode) stderr=$diagnostic"
            }

            # 往復case
            $e2e = Invoke-Logged 'roundtrip-e2e' $PwshExe @('-NoProfile', '-File', "$ProjectRoot/tests/e2e/run_e2e.ps1",
                '-Compiler', $compiler, '-Std', $std, '-Opt', $opt, '-Filter', 'repr_c_*') $dir 300000
            Add-Observation "$config/roundtrip" (Test-Completed $e2e) "run_e2e exit=$($e2e.ExitCode)"
            Write-Summary
        }
    }
}
Write-Summary
$expected = 16 * ($(if ($NegativeControl) { 3 } else { 2 }))
$count = @($Summary | Where-Object { $_.name -like '*/*' }).Count
if ($count -ne $expected) { $Failures.Add("expected $expected config observations, got $count"); Write-Summary }
if ($Failures.Count -ne 0) { Write-Host "FAILED: $($Failures.Count); logs: $LogDirectory" -ForegroundColor Red; exit 1 }
Write-Host "PASS repr-c matrix: 16/16; logs: $LogDirectory"
