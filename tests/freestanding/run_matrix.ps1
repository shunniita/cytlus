#!/usr/bin/env pwsh
# --freestanding 出力の実compiler検証。1: 全E2E入力の構文検査(8構成)、2: handlerの実行(16構成)、3: 非復帰(16構成)。
# 使い方: pwsh -NoProfile -File tests/freestanding/run_matrix.ps1 [-NegativeControl]
param([switch]$NegativeControl)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$ProjectRoot = [System.IO.Path]::GetFullPath("$PSScriptRoot/../..")
$RunId = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ') + "-$PID"
$LogDirectory = Join-Path $ProjectRoot "target/test-logs/freestanding/$RunId"
$null = [System.IO.Directory]::CreateDirectory($LogDirectory)
$Utf8 = [System.Text.UTF8Encoding]::new($false)
Import-Module "$ProjectRoot/tests/test_support/CapturedCommand.psm1" -Force
Import-Module "$ProjectRoot/tests/test_support/CargoArtifact.psm1" -Force
$suffix = if ($IsWindows) { '.exe' } else { '' }
$Probe = "$ProjectRoot/tests/e2e/c23_reserved_name_probe.h"
$Marker = 'CYTLUS_TRAP_HANDLER'
$Standards = @('c99', 'c11', 'c17', 'c23')
$FreestandingFlags = @('-ffreestanding', '-fno-builtin', '-pedantic-errors',
    '-Werror=implicit-function-declaration', '-Werror=unused-function')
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

function Test-Started($Result) { $Result.Started -and -not $Result.StartError }

function Get-Out($Result) { $Result.StdoutText.Replace("`r`n", "`n") }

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

function Write-Text($Path, $Text) {
    $null = [System.IO.Directory]::CreateDirectory((Split-Path $Path -Parent))
    [System.IO.File]::WriteAllText($Path, $Text, $Utf8)
}

function Get-IncludeLines($Text) {
    @($Text -split "`n" | Where-Object { $_ -match '^\s*#\s*include\b' } | ForEach-Object { $_.Trim() })
}

# Keep this independent of the emitted C. Unexpected or missing includes must fail.
function Get-ExpectedFreestandingIncludes([string]$CaseName) {
    $base = '#include <stdint.h>|#include <stdbool.h>'
    if ($CaseName -ceq '25_remapped_stddef') {
        return "$base|#include <stddef.h>|#include <limits.h>"
    }
    if ($CaseName -cin @(
        '57_float_literals', '58_float_arithmetic', '59_float_division',
        '60_float_positive_zero_trap', '61_float_negative_zero_trap',
        '62_float_left_trap_precedes_right_spin', '63_expression_parentheses',
        'eo_read_order', 'eo_value_order', 'export_calls'
    )) {
        return "$base|#include <float.h>"
    }
    return $base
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
    $Compilers[$compiler] = $path
}

# 入力と生成Cのhash
$hashes = [ordered]@{ revision = $rev.StdoutText.Trim(); cytlusc = (Get-FileHash -LiteralPath $CytlusExe -Algorithm SHA256).Hash }
$trapFailCases = @('trap_fail', 'char_trap_surrogate', 'char_trap_range')
$trapOkCases = @('trap_ok', 'char_trap_ok')
$caseNames = $trapFailCases + $trapOkCases + @('nonreturn_fail', 'nonreturn_control')
foreach ($relative in @('tests/freestanding/run_matrix.ps1', 'tests/freestanding/handler.c',
        'tests/freestanding/returning_handler.c', 'tests/e2e/c23_reserved_name_probe.h',
        'tests/test_support/CapturedCommand.psm1', 'tests/test_support/CargoArtifact.psm1') +
        ($caseNames | ForEach-Object { "tests/freestanding/cases/$_.cyt" })) {
    $hashes[$relative] = (Get-FileHash "$ProjectRoot/$relative" -Algorithm SHA256).Hash
}

# ---- 1. 構文検査 ----
$e2eFiles = @(Get-ChildItem "$ProjectRoot/tests/e2e/cases" -Filter '*.cyt' | Sort-Object Name)
if ($e2eFiles.Count -eq 0) { Stop-Run 'no tests/e2e/cases/*.cyt found' }
$syntaxInputs = [System.Collections.Generic.List[string]]::new()
$skipped = [System.Collections.Generic.List[string]]::new()
$trapDefinition = '(?m)^static void cytlus_trap(?:_[0-9]+)?\(void\) \{'
foreach ($file in $e2eFiles) {
    $name = $file.BaseName
    $dir = "$LogDirectory/syntax/$name"
    $hashes["tests/e2e/cases/$($file.Name)"] = (Get-FileHash $file.FullName -Algorithm SHA256).Hash
    $hosted = Invoke-Logged 'transpile-hosted' $CytlusExe @($file.FullName) $dir
    if ((Test-Started $hosted) -and -not $hosted.TimedOut -and $hosted.ExitCode -eq 1 -and
        $hosted.StdoutText.Length -eq 0 -and $hosted.StderrText.StartsWith('error: ', [StringComparison]::Ordinal)) {
        $skipped.Add($name)
        continue
    }
    if (-not (Test-Completed $hosted) -or $hosted.StderrText.Length -ne 0 -or [string]::IsNullOrWhiteSpace($hosted.StdoutText)) {
        Stop-Run "hosted transpilation failed for $name (exit=$($hosted.ExitCode)); see $dir/transpile-hosted.command.json"
    }
    $free = Invoke-Logged 'transpile-freestanding' $CytlusExe @('--freestanding', $file.FullName) $dir
    $freeOk = (Test-Completed $free) -and $free.StderrText.Length -eq 0
    $includes = if ($freeOk) { Get-IncludeLines $free.StdoutText } else { @() }
    $hostedTrap = $hosted.StdoutText -cmatch $trapDefinition
    $freeDecl = $freeOk -and $free.StdoutText -cmatch '(?m)^void cytlus_trap_handler\(void\);\r?$'
    $freeEntry = $freeOk -and $free.StdoutText -cmatch $trapDefinition
    $shape = $freeOk -and (($includes -join '|') -ceq (Get-ExpectedFreestandingIncludes $name)) -and ($freeDecl -eq $hostedTrap) -and ($freeEntry -eq $hostedTrap)
    Add-Observation "syntax-shape/$name" $shape "freestanding_ok=$freeOk includes=[$($includes -join ',')] hosted_trap=$hostedTrap handler_decl=$freeDecl trap_entry=$freeEntry"
    if (-not $freeOk) { continue }
    Write-Text "$dir/generated.c" $free.StdoutText
    $hashes["generated:tests/e2e/cases/$($file.Name)"] = (Get-FileHash "$dir/generated.c" -Algorithm SHA256).Hash
    $syntaxInputs.Add($name)
}
$hashes['syntax_skipped_hosted_failures'] = @($skipped)
Write-Summary
foreach ($compiler in $Compilers.Keys) {
    foreach ($std in $Standards) {
        $config = "$compiler-$std"
        $args0 = @("-std=$std") + $FreestandingFlags + @('-c')
        if ($std -eq 'c23') { $args0 += @('-include', $Probe) }
        foreach ($name in $syntaxInputs) {
            $dir = "$LogDirectory/syntax/$name"
            $c = Invoke-Logged "$config-compile" $Compilers[$compiler] (@("$dir/generated.c", '-o', "$dir/$config.o") + $args0) $dir 120000
            Add-Observation "syntax/$config/$name" (Test-Completed $c) "compile exit=$($c.ExitCode)"
        }
        Write-Summary
    }
}

# ---- 2/3. 実行 ----
$gen = "$LogDirectory/generated"
foreach ($case in $caseNames) {
    foreach ($mode in @('freestanding', 'hosted')) {
        if ($mode -eq 'hosted' -and $case -cnotin $trapFailCases) { continue }
        $flagArgs = @(if ($mode -eq 'freestanding') { '--freestanding' })
        $t = Invoke-Logged "transpile-$mode-$case" $CytlusExe ($flagArgs + @("$ProjectRoot/tests/freestanding/cases/$case.cyt")) "$LogDirectory/transpile"
        $ok = (Test-Completed $t) -and $t.StderrText.Length -eq 0
        Add-Observation "transpile-$mode/$case" $ok "exit=$($t.ExitCode)"
        if (-not $ok) { Write-Summary; exit 1 }
        Write-Text "$gen/${mode}_$case.c" $t.StdoutText
        $hashes["generated:${mode}_$case"] = (Get-FileHash "$gen/${mode}_$case.c" -Algorithm SHA256).Hash
    }
}
$recordOnly = "$gen/record_only.c"
Write-Text $recordOnly "#include <stdint.h>`n#include <stdio.h>`nvoid record(int32_t v) { printf(`"%d\n`", (int)v); fflush(stdout); }`n"

$negativeHandler = $null
if ($NegativeControl) {
    $original = [System.IO.File]::ReadAllText("$ProjectRoot/tests/freestanding/handler.c")
    $stripped = $original.Replace('printf("CYTLUS_TRAP_HANDLER\n");', '')
    if ($stripped -ceq $original) { Stop-Run 'negative control: marker removal did not apply to handler.c' }
    $negativeHandler = "$LogDirectory/negative-control/handler_no_marker.c"
    Write-Text $negativeHandler $stripped
}
$hashes | ConvertTo-Json -Depth 4 | Set-Content "$LogDirectory/input-hashes.json" -Encoding utf8

# 生成Cをfreestanding flagsで、Cのhandler側を通常でcompileし、通常のdriverでlinkして返す。
function Build-Exe($Compiler, $Std, $Opt, $Dir, $Label, $GeneratedC, $HandlerC, [bool]$FreestandingTu) {
    $common = @("-std=$Std", "-$Opt")
    if ($Std -eq 'c23') { $common += @('-include', $Probe) }
    $tuFlags = if ($FreestandingTu) { $FreestandingFlags } else { @() }
    $tu = Invoke-Logged "$Label-tu" $Compilers[$Compiler] (@($GeneratedC, '-o', "$Dir/$Label-tu.o") + $common + $tuFlags + @('-c')) $Dir 120000
    if (-not (Test-Completed $tu)) { return $null }
    $h = Invoke-Logged "$Label-handler" $Compilers[$Compiler] (@($HandlerC, '-o', "$Dir/$Label-handler.o") + $common + @('-c')) $Dir 120000
    if (-not (Test-Completed $h)) { return $null }
    $exe = "$Dir/$Label$suffix"
    $l = Invoke-Logged "$Label-link" $Compilers[$Compiler] @("$Dir/$Label-tu.o", "$Dir/$Label-handler.o", '-o', $exe) $Dir 120000
    if (-not (Test-Completed $l)) { return $null }
    return $exe
}

$runCount = 0
foreach ($compiler in $Compilers.Keys) {
    foreach ($std in $Standards) {
        foreach ($opt in @('O0', 'O2')) {
            $config = "$compiler-$std-$opt"
            $dir = "$LogDirectory/$config"
            $handler = "$ProjectRoot/tests/freestanding/handler.c"
            $returning = "$ProjectRoot/tests/freestanding/returning_handler.c"

            foreach ($case in $trapFailCases) {
                $label = if ($case -ceq 'trap_fail') { 'trap-fail' } else { "$case-trap-fail" }
                # hostedの実行: abortで非0終了、stderrは比較しない
                $hostedExe = Build-Exe $compiler $std $opt $dir "hosted-$case" "$gen/hosted_$case.c" $recordOnly $false
                $hostedOut = $null
                if ($hostedExe) {
                    $hr = Invoke-Logged "hosted-$case-run" $hostedExe @() $dir 5000
                    if ((Test-Started $hr) -and -not $hr.TimedOut -and $hr.ExitCode -ne 0 -and (Get-Out $hr) -ceq "10`n20`n") { $hostedOut = Get-Out $hr }
                }

                # 2: 失敗するcase(handler: 42 + 印1回 + hostedと同じ失敗前の記録)
                $variants = @(@{ label = $label; handler = $handler; control = $false })
                if ($NegativeControl) { $variants += @{ label = "negative-$label"; handler = $negativeHandler; control = $true } }
                foreach ($v in $variants) {
                    $exe = if ($null -ne $hostedOut) { Build-Exe $compiler $std $opt $dir $v.label "$gen/freestanding_$case.c" $v.handler $true } else { $null }
                    $r = if ($exe) { Invoke-Logged "$($v.label)-run" $exe @() $dir 5000 } else { $null }
                    $out = if ($r) { Get-Out $r } else { '' }
                    $markers = ([regex]::Matches($out, [regex]::Escape($Marker))).Count
                    $check = $r -and (Test-Started $r) -and -not $r.TimedOut -and $r.ExitCode -eq 42 -and $markers -eq 1 -and $out -ceq ($hostedOut + "$Marker`n")
                    $detail = "hosted_built=$($null -ne $hostedOut) exit=$(if ($r) { $r.ExitCode }) markers=$markers"
                    if ($v.control) {
                        # 印を欠く以外は一致している(exit 42・hostedと同じ記録)ときだけ、検査が正しく失敗したとみなす
                        $onlyMarkerMissing = $r -and (Test-Started $r) -and $r.ExitCode -eq 42 -and $out -ceq $hostedOut
                        Add-Observation "$config/$($v.label)" (-not $check -and $onlyMarkerMissing) "control must fail the check: $detail"
                    } else {
                        Add-Observation "$config/$($v.label)" $check $detail
                    }
                }
            }

            foreach ($okCase in $trapOkCases) {
                $label = if ($okCase -ceq 'trap_ok') { 'trap-ok' } else { "$okCase" }
                # 2: 失敗しないcase(handlerなし)
                $exe = Build-Exe $compiler $std $opt $dir $label "$gen/freestanding_$okCase.c" $handler $true
                $r = if ($exe) { Invoke-Logged "$label-run" $exe @() $dir 5000 } else { $null }
                $ok = $r -and (Test-Started $r) -and -not $r.TimedOut -and $r.ExitCode -eq 0 -and (Get-Out $r) -ceq "10`n20`n30`n"
                Add-Observation "$config/$label" $ok "exit=$(if ($r) { $r.ExitCode })"
            }

            # 3: 戻るhandlerは2000msでTimedOut、出力は"1"と印だけ
            $exe = Build-Exe $compiler $std $opt $dir 'nonreturn' "$gen/freestanding_nonreturn_fail.c" $returning $true
            $r = if ($exe) { Invoke-Logged 'nonreturn-run' $exe @() $dir 2000 } else { $null }
            $ok = $r -and (Test-Started $r) -and $r.TimedOut -and (Get-Out $r) -ceq "1`n$Marker`n"
            Add-Observation "$config/nonreturn" $ok "timed_out=$(if ($r) { $r.TimedOut })"

            # 3: 対照
            $exe = Build-Exe $compiler $std $opt $dir 'nonreturn-control' "$gen/freestanding_nonreturn_control.c" $returning $true
            $r = if ($exe) { Invoke-Logged 'nonreturn-control-run' $exe @() $dir 2000 } else { $null }
            $ok = $r -and (Test-Started $r) -and -not $r.TimedOut -and $r.ExitCode -eq 0 -and (Get-Out $r) -ceq "1`n2`n3`n"
            Add-Observation "$config/nonreturn-control" $ok "exit=$(if ($r) { $r.ExitCode })"
            Write-Summary
        }
    }
}

Write-Summary
$syntaxCount = @($Summary | Where-Object { $_.name -like 'syntax/*' }).Count
$runExpected = 16 * ($trapFailCases.Count * $(if ($NegativeControl) { 2 } else { 1 }) + $trapOkCases.Count + 2)
$runObserved = @($Summary | Where-Object { $_.name -match '^(gcc|clang)-c\d+-O\d/' }).Count
if ($syntaxInputs.Count -eq 0 -or $syntaxCount -ne $syntaxInputs.Count * 8) { $Failures.Add("expected $($syntaxInputs.Count * 8) syntax observations, got $syntaxCount") }
if ($runObserved -ne $runExpected) { $Failures.Add("expected $runExpected run observations, got $runObserved") }
Write-Summary
if ($Failures.Count -ne 0) { Write-Host "FAILED: $($Failures.Count); logs: $LogDirectory" -ForegroundColor Red; exit 1 }
Write-Host "PASS freestanding matrix: syntax $syntaxCount ($($syntaxInputs.Count) inputs x 8, skipped $($skipped.Count)), run $runObserved; logs: $LogDirectory"
