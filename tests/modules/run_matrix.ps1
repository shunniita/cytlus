#!/usr/bin/env pwsh
# gcc/clang x c99/c11/c17/c23 x O0/O2 の16構成で、expectとflat版または基準compilerとの一致を検証する。
# 使い方: pwsh -NoProfile -File tests/modules/run_matrix.ps1 [-NegativeControl | -BaselineCompiler <path>]
param(
    [switch]$NegativeControl,
    [string]$BaselineCompiler
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$ProjectRoot = [System.IO.Path]::GetFullPath("$PSScriptRoot/../..")
$RunId = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ') + "-$PID"
$Runner = if ($BaselineCompiler) { 'reach-baseline' } else { 'modules' }
$Reference = if ($BaselineCompiler) { 'baseline' } else { 'flat' }
$LogDirectory = Join-Path $ProjectRoot "target/test-logs/$Runner/$RunId"
$null = [System.IO.Directory]::CreateDirectory($LogDirectory)
$Utf8 = [System.Text.UTF8Encoding]::new($false)
Import-Module ([WildcardPattern]::Escape("$ProjectRoot/tests/test_support/CapturedCommand.psm1")) -Force
Import-Module ([WildcardPattern]::Escape("$ProjectRoot/tests/test_support/CargoArtifact.psm1")) -Force
$suffix = if ($IsWindows) { '.exe' } else { '' }
$Probe = "$ProjectRoot/tests/e2e/c23_reserved_name_probe.h"
$FamilyProbe = "$ProjectRoot/tests/test_support/compiler_family.c.in"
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
    } | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath "$Dir/$Name.command.json" -Encoding utf8
    return $result
}

function Test-Completed($Result) {
    $Result.Started -and -not $Result.StartError -and -not $Result.TimedOut -and $Result.ExitCode -eq 0
}

function Test-Started($Result) {
    $Result.Started -and -not $Result.StartError -and -not $Result.TimedOut
}

function Add-Observation($Name, $Passed, $Detail) {
    $Summary.Add([ordered]@{ name = $Name; passed = [bool]$Passed; detail = $Detail })
    if ($Passed) {
        Write-Host "PASS $Name"
    } else {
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

function Write-Text($Path, $Text) {
    $null = [System.IO.Directory]::CreateDirectory((Split-Path $Path -Parent))
    [System.IO.File]::WriteAllText($Path, $Text, $Utf8)
}

function Write-InputHashes {
    # 更新失敗で直前の記録を切り詰めないよう、同じdirectoryの一時fileから置換する。
    $path = "$LogDirectory/input-hashes.json"
    try {
        Write-Text "$path.tmp" ($hashes | ConvertTo-Json)
        [System.IO.File]::Move("$path.tmp", $path, $true)
    } catch {
        Stop-Run "cannot persist input hashes: $($_.Exception.Message)"
    }
}

function Get-ExpectedExit([string]$Path) {
    $directives = [regex]::Matches([IO.File]::ReadAllText($Path), '(?m)^[\t ]*//[\t ]*expect\b[^\r\n]*')
    if ($directives.Count -ne 1) { Stop-Run "$Path requires exactly one // expect: directive" }
    $match = [regex]::Match($directives[0].Value, '^[\t ]*//[\t ]*expect:[\t ]*(trap|[0-9]+)[\t ]*$')
    if (-not $match.Success) { Stop-Run "invalid // expect: directive in $Path" }
    $value = $match.Groups[1].Value
    if ($value -ceq 'trap') { return $value }
    $number = 0
    if (-not [int]::TryParse($value, [ref]$number)) { Stop-Run "invalid // expect: exit code in $Path" }
    return $number.ToString([Globalization.CultureInfo]::InvariantCulture)
}

function Test-ExpectedExit([int]$Actual, [string]$Expected) {
    # E2Eと同じくtrapは非0終了。相互の終了コード・stdout一致も別途要求する。
    if ($Expected -ceq 'trap') { return $Actual -ne 0 }
    return $Actual -eq [int]$Expected
}

if ($BaselineCompiler -and $NegativeControl) { Stop-Run 'BaselineCompiler and NegativeControl cannot be combined' }
if ($BaselineCompiler) { $BaselineCompiler = (Resolve-Path -LiteralPath $BaselineCompiler).Path }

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

$casesDir = "$PSScriptRoot/cases"
$caseDirs = @(Get-ChildItem -LiteralPath $casesDir -Directory | Sort-Object Name)
if ($caseDirs.Count -eq 0) { Stop-Run "no cases found under $casesDir" }
# 入力ファイルのSHA256ハッシュ記録
$hashes = [ordered]@{
    revision = $rev.StdoutText.Trim()
    cytlusc = (Get-FileHash -LiteralPath $CytlusExe -Algorithm SHA256).Hash
    'tests/modules/run_matrix.ps1' = (Get-FileHash -LiteralPath "$PSScriptRoot/run_matrix.ps1" -Algorithm SHA256).Hash
    'tests/e2e/c23_reserved_name_probe.h' = (Get-FileHash -LiteralPath $Probe -Algorithm SHA256).Hash
    'tests/test_support/compiler_family.c.in' = (Get-FileHash -LiteralPath $FamilyProbe -Algorithm SHA256).Hash
    'tests/test_support/CapturedCommand.psm1' = (Get-FileHash -LiteralPath "$ProjectRoot/tests/test_support/CapturedCommand.psm1" -Algorithm SHA256).Hash
    'tests/test_support/CargoArtifact.psm1' = (Get-FileHash -LiteralPath "$ProjectRoot/tests/test_support/CargoArtifact.psm1" -Algorithm SHA256).Hash
}
if ($BaselineCompiler) {
    $hashes['baseline_revision_required'] = '9077957'
    $hashes['baseline_compiler_path'] = $BaselineCompiler
    $hashes['baseline_compiler_sha256'] = (Get-FileHash -LiteralPath $BaselineCompiler -Algorithm SHA256).Hash
}

foreach ($case in $caseDirs) {
    $files = Get-ChildItem -LiteralPath $case.FullName -File | Sort-Object Name
    foreach ($f in $files) {
        $rel = "tests/modules/cases/$($case.Name)/$($f.Name)"
        $hashes[$rel] = (Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash
    }
}

Write-InputHashes

foreach ($compiler in $Compilers.Keys) {
    $family = Invoke-Logged "$compiler-family" $Compilers[$compiler] @('-E', '-P', '-x', 'c', $FamilyProbe) $LogDirectory
    if (-not (Test-Completed $family)) { Stop-Run "$compiler family probe failed" }
    $observed = $family.StdoutText.Trim()
    if ($observed -cne $compiler) { Stop-Run "compiler family mismatch: expected $compiler, observed $observed" }
}

if ($NegativeControl -and $caseDirs.Name -notcontains 'same_named_decls') {
    Stop-Run 'NegativeControl requires same_named_decls'
}

$ExpectedByCase = @{}
foreach ($case in $caseDirs) {
    $mainCyt = Join-Path $case.FullName 'main.cyt'
    $flatCyt = Join-Path $case.FullName 'flat.cyt'
    if (-not (Test-Path -LiteralPath $mainCyt)) { Stop-Run "missing main.cyt in $($case.FullName)" }
    if (-not (Test-Path -LiteralPath $flatCyt)) { Stop-Run "missing flat.cyt in $($case.FullName)" }
    $mainExpected = Get-ExpectedExit $mainCyt
    $flatExpected = Get-ExpectedExit $flatCyt
    if ($mainExpected -cne $flatExpected) { Stop-Run "expect mismatch in $($case.FullName): main=$mainExpected flat=$flatExpected" }
    # BaselineCompilerにも同じmain.cytを渡すため、両側でこの期待値を使う。
    $ExpectedByCase[$case.Name] = $mainExpected
}

# トランスパイルフェーズ
$transpileDir = "$LogDirectory/transpile"
$null = [System.IO.Directory]::CreateDirectory($transpileDir)

foreach ($case in $caseDirs) {
    $cName = $case.Name
    $mainCyt = Join-Path $case.FullName 'main.cyt'
    $flatCyt = Join-Path $case.FullName 'flat.cyt'
    # main.cyt のトランスパイル
    $tMain = Invoke-Logged "transpile-$cName-main" $CytlusExe @($mainCyt) "$transpileDir/$cName"
    $okMain = (Test-Completed $tMain) -and ($tMain.StderrText.Length -eq 0)
    Add-Observation "transpile-$cName-main" $okMain "exit=$($tMain.ExitCode) stderr_len=$($tMain.StderrText.Length)"
    if (-not $okMain) { Write-Summary; exit 1 }

    $mainOutC = "$LogDirectory/generated/$cName/main_generated.c"
    Write-Text $mainOutC $tMain.StdoutText
    $hashes["generated:tests/modules/cases/$cName/main_generated.c"] = (Get-FileHash -LiteralPath $mainOutC -Algorithm SHA256).Hash
    Write-InputHashes

    $referenceCompiler = if ($BaselineCompiler) { $BaselineCompiler } else { $CytlusExe }
    $referenceInput = if ($BaselineCompiler) { $mainCyt } else { $flatCyt }
    $tFlat = Invoke-Logged "transpile-$cName-$Reference" $referenceCompiler @($referenceInput) "$transpileDir/$cName"
    $okFlat = (Test-Completed $tFlat) -and ($tFlat.StderrText.Length -eq 0)
    Add-Observation "transpile-$cName-$Reference" $okFlat "exit=$($tFlat.ExitCode) stderr_len=$($tFlat.StderrText.Length)"
    if (-not $okFlat) { Write-Summary; exit 1 }

    $flatOutC = "$LogDirectory/generated/$cName/${Reference}_generated.c"
    $flatContent = $tFlat.StdoutText
    if ($NegativeControl -and ($cName -eq 'same_named_decls')) {
        # 意図的にflatの出力を壊してNegativeControlの検出力を確かめる
        $flatContent = $flatContent.Replace("make_item_a(5, 7)", "make_item_a(6, 7)")
        if ($flatContent -ceq $tFlat.StdoutText) { Stop-Run 'NegativeControl replacement did not change same_named_decls output' }
    }
    Write-Text $flatOutC $flatContent
    $hashes["generated:tests/modules/cases/$cName/${Reference}_generated.c"] = (Get-FileHash -LiteralPath $flatOutC -Algorithm SHA256).Hash
    Write-InputHashes
}

# マトリクス実行フェーズ (gcc/clang x c99/c11/c17/c23 x O0/O2 = 16構成)
$Standards = @('c99', 'c11', 'c17', 'c23')
$Optimizations = @('O0', 'O2')

foreach ($compiler in $Compilers.Keys) {
    $compilerPath = $Compilers[$compiler]
    foreach ($std in $Standards) {
        foreach ($opt in $Optimizations) {
            $config = "$compiler-$std-$opt"
            $configDir = "$LogDirectory/$config"
            $common = @("-std=$std", "-$opt", '-Wall', '-Wextra', '-Werror', '-Werror=implicit-function-declaration',
                '-Werror=unused-function', '-Werror=parentheses', "-I$LogDirectory")
            if ($std -eq 'c23') { $common += @('-include', $Probe) }

            foreach ($case in $caseDirs) {
                $cName = $case.Name
                $caseBuildDir = "$configDir/$cName"
                $mainC = "$LogDirectory/generated/$cName/main_generated.c"
                $flatC = "$LogDirectory/generated/$cName/${Reference}_generated.c"

                # 通常レーンでは未使用externの実装を渡さず、基準比較では両側へ同じ実装を渡す。
                $sidecars = @(Get-ChildItem -LiteralPath $case.FullName -Filter '*.c' |
                    Where-Object { $BaselineCompiler -or $_.Name -ne 'baseline_stubs.c' } | Sort-Object Name)
                $sidecarArgs = @($sidecars | ForEach-Object { $_.FullName })

                $mainExe = "$caseBuildDir/main$suffix"
                $flatExe = "$caseBuildDir/$Reference$suffix"

                # 1. main ビルド
                $cMain = Invoke-Logged "$cName-main-compile" $compilerPath (@($mainC, '-o', $mainExe) + $sidecarArgs + $common) $caseBuildDir
                if (-not (Test-Completed $cMain)) {
                    Add-Observation "$config/$cName" $false "main compile exit=$($cMain.ExitCode)"
                    continue
                }

                $cFlat = Invoke-Logged "$cName-$Reference-compile" $compilerPath (@($flatC, '-o', $flatExe) + $sidecarArgs + $common) $caseBuildDir
                if (-not (Test-Completed $cFlat)) {
                    Add-Observation "$config/$cName" $false "$Reference compile exit=$($cFlat.ExitCode)"
                    continue
                }

                # 3. main 実行
                $rMain = Invoke-Logged "$cName-main-run" $mainExe @() $caseBuildDir 5000
                if (-not (Test-Started $rMain)) {
                    Add-Observation "$config/$cName" $false "main run failed to start or timed out"
                    continue
                }

                $rFlat = Invoke-Logged "$cName-$Reference-run" $flatExe @() $caseBuildDir 5000
                if (-not (Test-Started $rFlat)) {
                    Add-Observation "$config/$cName" $false "$Reference run failed to start or timed out"
                    continue
                }

                # 5. 比較
                $exitMatch = ($rMain.ExitCode -eq $rFlat.ExitCode)
                $outMain = $rMain.StdoutText.Replace("`r`n", "`n")
                $outFlat = $rFlat.StdoutText.Replace("`r`n", "`n")
                $stdoutMatch = ($outMain -ceq $outFlat)
                $expected = $ExpectedByCase[$cName]
                $mainExpected = Test-ExpectedExit $rMain.ExitCode $expected
                $flatExpected = Test-ExpectedExit $rFlat.ExitCode $expected

                $matched = if ($NegativeControl -and ($cName -eq 'same_named_decls')) {
                    # 改変したflatだけ期待値を免除する。正常なmainはexpectを満たすこと。
                    $mainExpected -and -not ($exitMatch -and $stdoutMatch)
                } else {
                    $mainExpected -and $flatExpected -and $exitMatch -and $stdoutMatch
                }

                $detail = "expect=$expected main_exit=$($rMain.ExitCode) ${Reference}_exit=$($rFlat.ExitCode) main_expect_match=$mainExpected ${Reference}_expect_match=$flatExpected exit_match=$exitMatch stdout_match=$stdoutMatch"
                Add-Observation "$config/$cName" $matched $detail
            }
        }
    }
}

Write-Summary
if ($Failures.Count -gt 0) {
    Write-Host "Completed with $($Failures.Count) failures." -ForegroundColor Red
    exit 1
} else {
    Write-Host "All tests passed successfully! logs: $LogDirectory" -ForegroundColor Green
    exit 0
}
