#!/usr/bin/env pwsh
# E2Eテストランナー
# Cytlusコード → C生成 → gcc/clangコンパイル → 実行 → 終了コードで正誤判定
#
# 使い方: pwsh tests/e2e/run_e2e.ps1 [-Compiler gcc|clang|msvc] [-Std c11] [-Filter 25_*] [-Opt O0|O2]
# msvc は -Std c11 -Opt O0 の x64 だけ。cl が使えなければ Visual Studio の x64 開発者環境を取り込む。
#
# テストファイルの先頭行に `// expect: <exit_code>` または `// expect: trap` を記述すること
#
# 標準検証では -Filter で C23 の予約名に関わるケースを選び、CI では全ケースを 4 規格で実行する。
#
# -Opt の既定は最適化なし。符号付きオーバーフローの未定義動作は最適化器が
# 「オーバーフローしない」前提で分岐を消したときにこそ表面化するため、
# -O0 だけでは検査の有無が最適化設定に依存していないことを確かめられない。

param(
    [ValidateSet("gcc", "clang", "msvc")]
    [string]$Compiler = "gcc",

    [ValidateSet("c99", "c11", "c17", "c23")]
    [string]$Std = "c11",
    [string]$Filter = "*",

    [ValidateSet("O0", "O2")]
    [string]$Opt = "O0"
)

$ErrorActionPreference = "Stop"
$Compiler = $Compiler.ToLowerInvariant()
$Std = $Std.ToLowerInvariant()
$Opt = $Opt.ToUpperInvariant()
$Utf8NoBom = [System.Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding = $Utf8NoBom
$TestDir = $PSScriptRoot
$ProjectRoot = [IO.Path]::GetFullPath("$TestDir/../..")
$CytlusFiles = Get-ChildItem -LiteralPath "$TestDir/cases" -File -Filter "$Filter.cyt" | Sort-Object Name
$CaptureModule = "$TestDir/../test_support/CapturedCommand.psm1"
Import-Module ([WildcardPattern]::Escape($CaptureModule)) -Force
Import-Module ([WildcardPattern]::Escape("$TestDir/../test_support/CargoArtifact.psm1")) -Force

if ($Compiler -eq "msvc" -and ($Std -ne "c11" -or $Opt -ne "O0")) {
    Write-Host "ERROR: msvc は -Std c11 -Opt O0 だけに対応します" -ForegroundColor Red
    exit 1
}

if ($CytlusFiles.Count -eq 0) {
    # 絞り込みが空振りすると 0 件成功になり、レーンが緑のまま何も検証しなくなる
    Write-Host "ERROR: -Filter '$Filter' に一致するケースがありません" -ForegroundColor Red
    exit 1
}

$RunId = "{0}-{1}-{2}-{3}-{4}" -f $Compiler, $Std, $Opt, ([DateTime]::UtcNow.ToString("yyyyMMddTHHmmssfffZ")), $PID
$LogDirectory = Join-Path $ProjectRoot "target/test-logs/e2e/$RunId"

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

# ビルド
Write-Host "=== Cytlus E2E テスト ===" -ForegroundColor Cyan
Write-Host "コンパイラ: $Compiler (-std=$Std, -$Opt)"
Write-Host ""

$buildResult = Invoke-CapturedCommand `
    -Name "cargo-build" `
    -FilePath "cargo" `
    -ArgumentList @("build", "--quiet", "--message-format=json-render-diagnostics") `
    -WorkingDirectory $ProjectRoot `
    -LogDirectory $LogDirectory
if ($buildResult.ExitCode -ne 0) {
    Write-Host "ERROR: cargo build に失敗しました" -ForegroundColor Red
    Write-CapturedCommandFailure -Result $buildResult
    exit 1
}

$CytlusExe = Get-CytlusCargoExecutable $buildResult.StdoutText
$CompilerCommand = $Compiler
$familyArguments = @("-E", "-P", "-x", "c", "$ProjectRoot/tests/test_support/compiler_family.c.in")
if ($Compiler -eq "msvc") {
    Import-Module ([WildcardPattern]::Escape("$ProjectRoot/tests/test_support/MsvcEnvironment.psm1")) -Force
    $CompilerCommand = Initialize-MsvcEnvironment
    if (-not $CompilerCommand) {
        Write-Host "ERROR: MSVC x64 build tools were not found." -ForegroundColor Red
        exit 2
    }
    $familyArguments = @("/nologo", "/EP", "/Tc", "$ProjectRoot/tests/test_support/compiler_family.c.in")
}
$family = Invoke-CapturedCommand -Name "compiler-family" -FilePath $CompilerCommand `
    -ArgumentList $familyArguments `
    -WorkingDirectory $ProjectRoot -LogDirectory $LogDirectory
if (-not $family.Started -or $family.StartError -or $family.TimedOut -or $family.ExitCode -ne 0) {
    Write-Host "ERROR: $Compiler family probe failed" -ForegroundColor Red
    Write-CapturedCommandFailure -Result $family
    exit 1
}
$observed = $family.StdoutText.Trim()
if ($observed -cne $Compiler) {
    Write-Host "ERROR: compiler family mismatch: expected $Compiler, observed $observed" -ForegroundColor Red
    exit 1
}
$TmpRoot = "$TestDir/tmp"
$null = [System.IO.Directory]::CreateDirectory($TmpRoot)
# run ごとの固有ディレクトリにすると、gcc と clang を並行実行しても互いの生成物を踏まない。
$TmpDir = Join-Path $TmpRoot $RunId
$null = [System.IO.Directory]::CreateDirectory($TmpDir)

$Passed = 0
$Failed = 0
$Skipped = 0
$Errors = @()

try {
foreach ($file in $CytlusFiles) {
    $testName = $file.BaseName
    [string]$header = Get-Content -LiteralPath $file.FullName -TotalCount 1

    # 期待する終了コードを取得
    # expect metadataが無いcaseは実行結果を照合できない。SKIPを成功へ読み替えると
    # metadataを書き忘れたcaseが検証されないままgateを通るため、失敗として数える。
    #
    # `// expect: trap` は「非0で終了すること」だけを求める。範囲検査の失敗は abort() で
    # 停止するが、その終了状態の具体的な値は環境依存であり、値まで固定すると環境ごとに
    # 別のテストになる。
    $expected = 0
    $expectTrap = $header -match '^[ \t]*// expect: trap[ \t]*$'
    $expectNumber = $header -match '^[ \t]*// expect: ([0-9]+)[ \t]*$' -and
        [int]::TryParse($Matches[1], [ref]$expected)
    if (-not ($expectTrap -or $expectNumber)) {
        Write-Host "  SKIP  $testName (先頭行の // expect: N または // expect: trap が不正です)" -ForegroundColor Yellow
        $Skipped++
        $Errors += "$testName : 先頭行に有効な期待値が無いため未検証"
        continue
    }

    # Step 1: Cytlus → C
    $cFile = "$TmpDir/$testName-$Compiler-$Std.c"
    $transpileResult = Invoke-CapturedCommand `
        -Name "$testName-transpile" `
        -FilePath $CytlusExe `
        -ArgumentList @($file.FullName) `
        -WorkingDirectory $ProjectRoot `
        -LogDirectory $LogDirectory
    # 受理は「終了コード 0」だけでなく「診断が 1 件も出ていない」ことまで求める
    if ($transpileResult.ExitCode -ne 0 -or $transpileResult.StderrText.Length -ne 0) {
        if ($transpileResult.ExitCode -ne 0) {
            Write-Host "  FAIL  $testName (トランスパイル失敗)" -ForegroundColor Red
            $Errors += "$testName : トランスパイル失敗"
        } else {
            Write-Host "  FAIL  $testName (成功時に診断が出力されました)" -ForegroundColor Red
            $Errors += "$testName : 成功時の標準エラー出力が空ではない"
        }
        Write-CapturedCommandFailure -Result $transpileResult
        $Failed++
        continue
    }
    [System.IO.File]::WriteAllText($cFile, $transpileResult.StdoutText, $Utf8NoBom)

    # Step 2: C → 実行可能ファイル
    $exeFile = "$TmpDir/$testName-$Compiler-$Std.exe"
    # 暗黙の関数宣言は「プロトタイプ未出力」の回帰そのものなので、警告ではなくエラーにする
    # 括弧警告もエラーにする。ビット演算子と比較の優先順位がCと異なるため、生成Cが括弧を欠くと値が変わる
    $compilerArguments = @(
        $cFile,
        "-o", $exeFile,
        "-std=$Std",
        "-$Opt",
        # C99以降の標準Cを検証する。GNU拡張の空structや空初期化子を通さない。
        "-pedantic-errors",
        "-Werror=implicit-function-declaration",
        "-Werror=unused-function",
        "-Werror=parentheses",
        "-Werror=unused-label"
    )
    $sidecar = [System.IO.Path]::ChangeExtension($file.FullName, ".c")
    if ($Compiler -eq "msvc") {
        # cl は既定で作業ディレクトリへ .obj を出すので、/Fo でケースごとの一時ディレクトリへ分け、他のケースの生成物と混ざらないようにする
        $objDir = "$TmpDir/$testName-obj"
        $null = [System.IO.Directory]::CreateDirectory($objDir)
        # C4101（未使用ローカル）は意味を変えず、gcc・clang でも未使用変数は検査していないので外す
        $compilerArguments = @("/nologo", "/std:c11", "/W3", "/WX", "/wd4101", "/utf-8", "/Od",
            "/Fe$exeFile", "/Fo$objDir/", $cFile)
    }
    if (Test-Path -LiteralPath $sidecar -PathType Leaf) {
        $compilerArguments += $sidecar
    }
    if ($Std -eq "c23") {
        # glibc 2.42 以前でも C23 固有名の未改名を検出できるよう、標準と同じ宣言を先に置く。
        $compilerArguments += @("-include", "$TestDir/c23_reserved_name_probe.h")
    }
    $compileResult = Invoke-CapturedCommand `
        -Name "$testName-$Compiler-$Std-compile" `
        -FilePath $CompilerCommand `
        -ArgumentList $compilerArguments `
        -WorkingDirectory $ProjectRoot `
        -LogDirectory $LogDirectory
    # /WX が効かない設定でも警告を見逃さないよう、MSVC は終了値によらず出力の警告を調べる
    $warnings = @([regex]::Matches($compileResult.StdoutText + $compileResult.StderrText, 'warning (C\d+)') |
        ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique)
    if ($compileResult.ExitCode -ne 0 -or ($Compiler -eq "msvc" -and $warnings.Count -gt 0)) {
        $reason = if ($Compiler -eq "msvc" -and $warnings.Count -gt 0) {
            "$Compiler 警告 $($warnings -join ', ')"
        } else {
            "$Compiler コンパイル失敗"
        }
        Write-Host "  FAIL  $testName ($reason)" -ForegroundColor Red
        Write-CapturedCommandFailure -Result $compileResult
        $Failed++
        $Errors += "$testName : $reason"
        continue
    }

    # Step 3: 実行して終了コードをチェック
    $programResult = Invoke-CapturedCommand `
        -Name "$testName-program" `
        -FilePath $exeFile `
        -ArgumentList @() `
        -WorkingDirectory $ProjectRoot `
        -LogDirectory $LogDirectory `
        -TimeoutMilliseconds 5000
    $actual = $programResult.ExitCode

    if ($programResult.TimedOut) {
        Write-Host "  FAIL  $testName (実行が5秒でタイムアウト)" -ForegroundColor Red
        Write-CapturedCommandFailure -Result $programResult
        $Failed++
        $Errors += "$testName : 実行が5秒でタイムアウト"
        continue
    }

    if (-not $programResult.Started -or $null -ne $programResult.StartError) {
        Write-Host "  FAIL  $testName (プログラム実行失敗)" -ForegroundColor Red
        Write-CapturedCommandFailure -Result $programResult
        $Failed++
        $Errors += "$testName : プログラム実行失敗"
        continue
    }

    if ($expectTrap) {
        if ($actual -ne 0) {
            Write-Host "  PASS  $testName (trap, exit=$actual)" -ForegroundColor Green
            $Passed++
        } else {
            Write-Host "  FAIL  $testName (期待=trap（非0終了）, 実際=0)" -ForegroundColor Red
            Write-CapturedCommandFailure -Result $programResult
            $Failed++
            $Errors += "$testName : 期待=trap（非0終了）, 実際=0"
        }
    } elseif ($actual -eq $expected) {
        Write-Host "  PASS  $testName (exit=$actual)" -ForegroundColor Green
        $Passed++
    } else {
        Write-Host "  FAIL  $testName (期待=$expected, 実際=$actual)" -ForegroundColor Red
        Write-CapturedCommandFailure -Result $programResult
        $Failed++
        $Errors += "$testName : 期待=$expected, 実際=$actual"
    }
}

# サマリー
Write-Host ""
Write-Host "=== 結果 ===" -ForegroundColor Cyan
Write-Host "合計: $($Passed + $Failed + $Skipped)  PASS: $Passed  FAIL: $Failed  SKIP: $Skipped"

if ($Failed -gt 0 -or $Skipped -gt 0) {
    Write-Host ""
    Write-Host "--- 失敗したテスト ---" -ForegroundColor Red
    foreach ($err in $Errors) {
        Write-Host "  $err" -ForegroundColor Red
    }
    exit 1
} else {
    Write-Host "全テストパス！" -ForegroundColor Green
    exit 0
}
} finally {
    Remove-Item -LiteralPath $TmpDir -Recurse -Force -ErrorAction SilentlyContinue
}
