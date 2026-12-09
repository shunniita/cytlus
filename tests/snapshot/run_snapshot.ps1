#!/usr/bin/env pwsh
# スナップショットテストランナー
# Cytlusコード → C生成 → 期待出力(.c)と比較
#
# 使い方:
#   pwsh tests/snapshot/run_snapshot.ps1           # テスト実行
#   pwsh tests/snapshot/run_snapshot.ps1 --update  # 期待出力を現在の出力で更新
#
# テストケースはE2Eテストと同じ cases/ ディレクトリを共有します。
# 期待出力は tests/snapshot/expected/<testname>.c に保存されます。

param(
    [switch]$Update
)

$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false, $true)
$ScriptDir = $PSScriptRoot
$ProjectRoot = [IO.Path]::GetFullPath("$ScriptDir/../..")
$CasesDir = "$ScriptDir/../e2e/cases"
$ExpectedDir = "$ScriptDir/expected"
$CapturedCommandModule = "$ScriptDir/../test_support/CapturedCommand.psm1"
$RunId = [DateTime]::UtcNow.ToString("yyyyMMddTHHmmssfffZ") + "-" + [Guid]::NewGuid().ToString("N")
$LogDirectory = "$ProjectRoot/target/test-logs/snapshot/$RunId"
$CytlusFiles = @(Get-ChildItem -LiteralPath $CasesDir -File -Filter "*.cyt" | Sort-Object Name)
if ($CytlusFiles.Count -eq 0) {
    Write-Host "ERROR: $CasesDir に .cyt テストケースがありません" -ForegroundColor Red
    exit 1
}

Import-Module ([WildcardPattern]::Escape($CapturedCommandModule)) -Force
Import-Module ([WildcardPattern]::Escape("$ScriptDir/../test_support/CargoArtifact.psm1")) -Force

function Write-CapturedFailure {
    param(
        [Parameter(Mandatory)]
        [pscustomobject]$Result
    )

    Write-Host "    終了コード: $($Result.ExitCode)" -ForegroundColor Red
    Write-Host "    stdout log: $($Result.StdoutPath)" -ForegroundColor Red
    Write-Host "    stderr log: $($Result.StderrPath)" -ForegroundColor Red
    Write-Host "    --- stdout ---" -ForegroundColor DarkGray
    if ($Result.StdoutText.Length -gt 0) {
        [Console]::Out.Write($Result.StdoutText)
        if (-not ($Result.StdoutText.EndsWith("`r") -or $Result.StdoutText.EndsWith("`n"))) {
            [Console]::Out.WriteLine()
        }
    }
    Write-Host "    --- stderr ---" -ForegroundColor DarkGray
    if ($Result.StderrText.Length -gt 0) {
        [Console]::Out.Write($Result.StderrText)
        if (-not ($Result.StderrText.EndsWith("`r") -or $Result.StderrText.EndsWith("`n"))) {
            [Console]::Out.WriteLine()
        }
    }
}

# ビルド
Write-Host "=== Cytlus スナップショットテスト ===" -ForegroundColor Cyan
if ($Update) {
    Write-Host "モード: 期待出力の更新" -ForegroundColor Yellow
} else {
    Write-Host "モード: テスト実行"
}
Write-Host ""

$buildResult = Invoke-CapturedCommand `
    -Name "snapshot-build" `
    -FilePath "cargo" `
    -ArgumentList @("build", "--quiet", "--message-format=json-render-diagnostics") `
    -WorkingDirectory $ProjectRoot `
    -LogDirectory $LogDirectory
if ($buildResult.ExitCode -ne 0) {
    Write-Host "ERROR: cargo build に失敗しました" -ForegroundColor Red
    Write-CapturedFailure -Result $buildResult
    exit 1
}

$CytlusExe = Get-CytlusCargoExecutable $buildResult.StdoutText
$Passed = 0
$Failed = 0
$Skipped = 0
$updates = [System.Collections.Generic.List[object]]::new()
$Errors = @()

foreach ($file in $CytlusFiles) {
    $testName = $file.BaseName
    $expectedFile = "$ExpectedDir/$testName.c"

    # Cytlus → C
    $transpileResult = Invoke-CapturedCommand `
        -Name "snapshot-transpile-$testName" `
        -FilePath $CytlusExe `
        -ArgumentList @($file.FullName) `
        -WorkingDirectory $ProjectRoot `
        -LogDirectory $LogDirectory
    if ($transpileResult.ExitCode -ne 0 -or $transpileResult.StderrText.Length -gt 0 -or
        [string]::IsNullOrWhiteSpace($transpileResult.StdoutText)) {
        Write-Host "  FAIL  $testName (正常なC出力が得られませんでした)" -ForegroundColor Red
        Write-CapturedFailure -Result $transpileResult
        $Failed++
        $Errors += "$testName : 正常なC出力が得られませんでした"
        continue
    }

    $actualText = (($transpileResult.StdoutText -split "`r?`n") -join "`n").TrimEnd()

    if ($Update) {
        # 生成に失敗したケースがあるとき、期待Cの一部だけが書き換わるのを防ぐ。
        $updates.Add(@{ Path = $expectedFile; Name = $testName; Text = $actualText })
    } else {
        # テストモード: 期待出力と比較
        # 期待出力が無いfixtureは何も検証していない。SKIPを成功へ読み替えると
        # 新しいcaseの期待出力を用意し忘れてもgateが緑になるため、失敗として数える。
        if (!(Test-Path -LiteralPath $expectedFile -PathType Leaf)) {
            Write-Host "  SKIP  $testName (期待出力 $testName.c がありません。--update で生成してください)" -ForegroundColor Yellow
            $Skipped++
            $Errors += "$testName : 期待出力が未生成のため未検証"
            continue
        }

        $expectedText = [IO.File]::ReadAllText($expectedFile).TrimEnd()

        if ([string]::Equals($actualText, $expectedText, [StringComparison]::Ordinal)) {
            Write-Host "  PASS  $testName" -ForegroundColor Green
            $Passed++
        } else {
            Write-Host "  FAIL  $testName (出力が期待と異なります)" -ForegroundColor Red
            $Failed++
            $Errors += "$testName : 出力の不一致"

            # diff を表示
            $actualLines = $actualText -split "`n"
            $expectedLines = $expectedText -split "`n"
            $maxLines = [Math]::Max($actualLines.Count, $expectedLines.Count)
            for ($i = 0; $i -lt $maxLines; $i++) {
                $aLine = if ($i -lt $actualLines.Count) { $actualLines[$i] } else { "" }
                $eLine = if ($i -lt $expectedLines.Count) { $expectedLines[$i] } else { "" }
                if (![string]::Equals($aLine, $eLine, [StringComparison]::Ordinal)) {
                    Write-Host "    行$($i+1):" -ForegroundColor DarkGray
                    Write-Host "      期待: $eLine" -ForegroundColor DarkGreen
                    Write-Host "      実際: $aLine" -ForegroundColor DarkRed
                }
            }
        }
    }
}

# サマリー
Write-Host ""
Write-Host "=== 結果 ===" -ForegroundColor Cyan
if (!$Update) {
    Write-Host "合計: $($Passed + $Failed + $Skipped)  PASS: $Passed  FAIL: $Failed  SKIP: $Skipped"
}
if ($Failed -gt 0 -or $Skipped -gt 0) {
    Write-Host ""
    Write-Host "--- 失敗したテスト ---" -ForegroundColor Red
    foreach ($err in $Errors) {
        Write-Host "  $err" -ForegroundColor Red
    }
    exit 1
}
if ($Update) {
    New-Item -ItemType Directory -Force -Path $ExpectedDir | Out-Null
    foreach ($item in $updates) {
        ($item.Text + "`n") | Set-Content -LiteralPath $item.Path -NoNewline -Encoding utf8NoBOM
        Write-Host "  UPDATE  $($item.Name)" -ForegroundColor Yellow
    }
    Write-Host "更新: $($updates.Count) ファイル"
} else {
    Write-Host "全テストパス！" -ForegroundColor Green
}
