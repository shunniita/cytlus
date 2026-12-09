#!/usr/bin/env pwsh
# 算術harnessランナー
# 136通りのヘルパ（検査付き60 + bitwise非停止32 + 折り返し44）を、生成からコンパイル・実行まで通しで確かめる。
#
# PowerShell上の使い方: ./tests/arith/run_arith.ps1 -Std c11,c23
# MSVC x64: ./tests/arith/run_arith.ps1 -Compiler msvc
#
# 古いartifactで緑になる経路を塞ぐため、次の順で必ず動く。どこかが崩れたらFAILする。
#   1. target/arith_harness.c があれば削除する
#   2. 生成専用のテストを名前指定で実行する（0以外の終了コードならFAIL）
#   3. target/arith_harness.c が存在しなければFAIL（テスト名が変わって0件実行になった
#      場合もここで捕まる。cargo testはフィルタが0件でも終了コード0を返すため）
#   4. 選んだコンパイラを確認し、指定規格版ごとに最適化なし/ありでコンパイルする
#   5. harness --count が0以下ならFAIL（表が空のまま全行成功になる形を塞ぐ）
#   6. コンパイルした構成すべてで、表の各行を個別のプロセスとして実行する

param(
    [ValidateSet("c99", "c11", "c17", "c23")]
    [string[]]$Std = @("c11"),
    [ValidateSet("All", "msvc")]
    [string]$Compiler = "All"
)

$ErrorActionPreference = "Stop"
$Utf8NoBom = [System.Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding = $Utf8NoBom
$TestDir = $PSScriptRoot
$ProjectRoot = [IO.Path]::GetFullPath("$TestDir/../..")
$CaptureModule = "$TestDir/../test_support/CapturedCommand.psm1"
Import-Module ([WildcardPattern]::Escape($CaptureModule)) -Force

if ($Compiler -eq "msvc") {
    if ($Std.Count -ne 1 -or $Std[0] -ne "c11") { throw "MSVC arithmetic verification requires -Std c11." }
    Import-Module ([WildcardPattern]::Escape("$TestDir/../test_support/MsvcEnvironment.psm1")) -Force
    $MsvcExecutable = Initialize-MsvcEnvironment
    if (-not $MsvcExecutable) { throw "MSVC x64 build tools were not found." }
}

$RunId = "{0}-{1}" -f ([DateTime]::UtcNow.ToString("yyyyMMddTHHmmssfffZ")), $PID
$LogDirectory = Join-Path $ProjectRoot "target/test-logs/arith/$RunId"

$ArtifactPath = Join-Path $ProjectRoot "target/arith_harness.c"
$BuildDir = Join-Path $ProjectRoot "target/arith_harness_build"
$ExeSuffix = if ($IsWindows) { ".exe" } else { "" }

function Write-CapturedStream {
    param(
        [Parameter(Mandatory)]
        [string]$Label,

        [Parameter(Mandatory)]
        [AllowEmptyString()]
        [string]$Text
    )

    Write-Host "    --- $Label ---"
    if ($Text.Length -eq 0) {
        Write-Host "    (empty)"
        return
    }

    [Console]::Out.Write($Text)
    if (-not ($Text.EndsWith("`r") -or $Text.EndsWith("`n"))) {
        [Console]::Out.WriteLine()
    }
}

function Write-CapturedCommandFailure {
    param(
        [Parameter(Mandatory)]
        $Result
    )

    Write-Host "    command: $($Result.Name)"
    Write-Host "    exit: $($Result.ExitCode)"
    Write-Host "    stdout log: $($Result.StdoutPath)"
    Write-Host "    stderr log: $($Result.StderrPath)"
    Write-CapturedStream -Label "stdout" -Text $Result.StdoutText
    Write-CapturedStream -Label "stderr" -Text $Result.StderrText
}

Write-Host "=== Cytlus 算術 harness テスト ===" -ForegroundColor Cyan
Write-Host ""

# 手順1: 古いCが検査を通って緑になる経路を閉じる
if (Test-Path -LiteralPath $ArtifactPath) {
    Remove-Item -LiteralPath $ArtifactPath -Force
}

# 手順2: 生成専用のテストを名前指定で実行する
$genResult = Invoke-CapturedCommand `
    -Name "generate" `
    -FilePath "cargo" `
    -ArgumentList @("test", "--lib", "codegen::tests::emit_arith_harness", "--", "--exact") `
    -WorkingDirectory $ProjectRoot `
    -LogDirectory $LogDirectory
if ($genResult.ExitCode -ne 0) {
    Write-Host "ERROR: harness生成テストが失敗しました" -ForegroundColor Red
    Write-CapturedCommandFailure -Result $genResult
    exit 1
}

# 手順3: 生成物が存在しなければ落とす。テスト名の変更で0件実行になった場合もここで捕まる
if (-not (Test-Path -LiteralPath $ArtifactPath)) {
    Write-Host "ERROR: $ArtifactPath が生成されていません（テスト名が0件にマッチした可能性があります）" -ForegroundColor Red
    exit 1
}

$Configs = @(
    [pscustomobject]@{ Compiler = "gcc"; Opt = "-O0" },
    [pscustomobject]@{ Compiler = "gcc"; Opt = "-O2" },
    [pscustomobject]@{ Compiler = "clang"; Opt = "-O0" },
    [pscustomobject]@{ Compiler = "clang"; Opt = "-O2" }
)

if ($Compiler -eq "msvc") {
    $Configs = @(
        [pscustomobject]@{ Compiler = "msvc"; Opt = "/Od" },
        [pscustomobject]@{ Compiler = "msvc"; Opt = "/O2" }
    )
}

foreach ($familyName in $Configs.Compiler | Where-Object { $_ -ne "msvc" } | Select-Object -Unique) {
    $family = Invoke-CapturedCommand -Name "$familyName-family" -FilePath $familyName `
        -ArgumentList @("-E", "-P", "-x", "c", "$ProjectRoot/tests/test_support/compiler_family.c.in") `
        -WorkingDirectory $ProjectRoot -LogDirectory $LogDirectory
    if (-not $family.Started -or $family.StartError -or $family.TimedOut -or $family.ExitCode -ne 0) {
        Write-Host "ERROR: $familyName family probe failed" -ForegroundColor Red
        Write-CapturedCommandFailure -Result $family
        exit 1
    }
    $observed = $family.StdoutText.Trim()
    if ($observed -cne $familyName) {
        Write-Host "ERROR: compiler family mismatch: expected $familyName, observed $observed" -ForegroundColor Red
        exit 1
    }
}

# 手順4: 前回のビルド成果物を消してから、選んだ構成でコンパイルする
if (Test-Path -LiteralPath $BuildDir) {
    Remove-Item -LiteralPath $BuildDir -Recurse -Force
}
$null = New-Item -ItemType Directory -Path $BuildDir -Force

$Binaries = [System.Collections.Generic.List[object]]::new()
$CompileFailed = $false
foreach ($standard in $Std) {
foreach ($config in $Configs) {
    $label = "$($config.Compiler)-$standard-$($config.Opt.TrimStart('-', '/'))"
    $exePath = Join-Path $BuildDir "harness_$label$ExeSuffix"
    $executable = $config.Compiler
    $arguments = @($ArtifactPath, "-o", $exePath, "-std=$standard", $config.Opt, "-Wall", "-Wextra", "-Werror")
    if ($config.Compiler -eq "msvc") {
        $executable = $MsvcExecutable
        $optimization = if ($config.Opt -eq "/Od") { "O0" } else { "O2" }
        $arguments = Get-MsvcC11Arguments $optimization $ArtifactPath $exePath
    }
    $compileResult = Invoke-CapturedCommand `
        -Name "compile-$label" `
        -FilePath $executable `
        -ArgumentList $arguments `
        -WorkingDirectory $ProjectRoot `
        -LogDirectory $LogDirectory
    if ($compileResult.ExitCode -ne 0) {
        Write-Host "FAIL  コンパイル: $label" -ForegroundColor Red
        Write-CapturedCommandFailure -Result $compileResult
        $CompileFailed = $true
        continue
    }
    Write-Host "PASS  コンパイル: $label" -ForegroundColor Green
    $null = $Binaries.Add([pscustomobject]@{ Label = $label; Path = $exePath })
}

}

if ($CompileFailed) {
    Write-Host ""
    Write-Host "ERROR: コンパイルに失敗した組があります" -ForegroundColor Red
    exit 1
}

# 手順5: --count が0以下なら、表が空のまま全行成功になる形なのでFAIL
$countResult = Invoke-CapturedCommand `
    -Name "count" `
    -FilePath $Binaries[0].Path `
    -ArgumentList @("--count") `
    -WorkingDirectory $ProjectRoot `
    -LogDirectory $LogDirectory
$rowCount = 0
if ($countResult.ExitCode -ne 0 -or -not [int]::TryParse($countResult.StdoutText.Trim(), [ref]$rowCount) -or $rowCount -le 0) {
    Write-Host "ERROR: --count が正の整数を返しませんでした" -ForegroundColor Red
    Write-CapturedCommandFailure -Result $countResult
    exit 1
}
Write-Host ""
Write-Host "行数: $rowCount"
Write-Host ""

# 手順6: 全構成で各行を個別のプロセスとして実行する
$Passed = 0
$Failed = 0
$Errors = @()

try {
foreach ($binary in $Binaries) {
    for ($row = 0; $row -lt $rowCount; $row++) {
        $caseName = "row$row-$($binary.Label)"
        $rowResult = Invoke-CapturedCommand `
            -Name $caseName `
            -FilePath $binary.Path `
            -ArgumentList @("$row") `
            -WorkingDirectory $ProjectRoot `
            -LogDirectory $LogDirectory
        if ($rowResult.Started -and -not $rowResult.StartError -and -not $rowResult.TimedOut -and $rowResult.ExitCode -eq 0) {
            $Passed++
        } else {
            Write-Host "  FAIL  行 $row ($($binary.Label)) 終了コード=$($rowResult.ExitCode)" -ForegroundColor Red
            Write-CapturedCommandFailure -Result $rowResult
            $Failed++
            $Errors += "行 $row ($($binary.Label)) : 終了コード=$($rowResult.ExitCode)"
        }
    }
}

Write-Host ""
Write-Host "=== 結果 ===" -ForegroundColor Cyan
Write-Host "合計: $($Passed + $Failed)  PASS: $Passed  FAIL: $Failed  SKIP: 0"

if ($Failed -gt 0) {
    Write-Host ""
    Write-Host "--- 失敗した行 ---" -ForegroundColor Red
    foreach ($err in $Errors) {
        Write-Host "  $err" -ForegroundColor Red
    }
    exit 1
} else {
    Write-Host "全行パス！" -ForegroundColor Green
    exit 0
}
} finally {
    Remove-Item -LiteralPath $BuildDir -Recurse -Force -ErrorAction SilentlyContinue
}
