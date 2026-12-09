#!/usr/bin/env pwsh
# Compares every E2E case between a baseline cytlusc and the current one: exit code, timeout and stdout must match.
# Usage: pwsh -NoProfile -File tests/e2e/compare_baseline.ps1 -BaselineExe <old cytlusc> -CurrentExe target/debug/cytlusc.exe -LogDirectory <empty dir>
param(
    [Parameter(Mandatory)][string]$BaselineExe,
    [Parameter(Mandatory)][string]$CurrentExe,
    [Parameter(Mandatory)][string]$LogDirectory
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$Root = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$BaselineExe = [IO.Path]::GetFullPath($BaselineExe, $Root)
$CurrentExe = [IO.Path]::GetFullPath($CurrentExe, $Root)
$LogDirectory = [IO.Path]::GetFullPath($LogDirectory, $Root)
foreach ($exe in @($BaselineExe, $CurrentExe)) { if (-not [IO.File]::Exists($exe)) { throw "missing compiler: $exe" } }
Import-Module ([WildcardPattern]::Escape("$Root/tests/test_support/CapturedCommand.psm1")) -Force
$Utf8 = [Text.UTF8Encoding]::new($false)
$null = [IO.Directory]::CreateDirectory($LogDirectory)
$Cases = @(Get-ChildItem -LiteralPath "$Root/tests/e2e/cases" -File -Filter '*.cyt' | Sort-Object Name)
$Configs = @(@{ Compiler = 'gcc'; Opt = 'O0' }, @{ Compiler = 'clang'; Opt = 'O2' })
$Rows = [Collections.Generic.List[object]]::new()
$Mismatches = 0

function Invoke-Side($Label, $Exe, $Case, $Config, $Dir) {
    $t = Invoke-CapturedCommand -Name "$Label-transpile" -FilePath $Exe -ArgumentList @($Case.FullName) `
        -WorkingDirectory $Root -LogDirectory $Dir
    if ($t.ExitCode -ne 0 -or $t.StderrText.Length -ne 0) { return [ordered]@{ stage = 'transpile'; exit = $t.ExitCode } }
    $c = "$Dir/$Label.c"
    [IO.File]::WriteAllText($c, $t.StdoutText, $Utf8)
    $exe = "$Dir/$Label.exe"
    $arguments = @($c, '-o', $exe, '-std=c11', "-$($Config.Opt)", '-Werror=implicit-function-declaration',
        '-Werror=unused-function', '-Werror=parentheses')
    $sidecar = [IO.Path]::ChangeExtension($Case.FullName, '.c')
    if (Test-Path -LiteralPath $sidecar -PathType Leaf) { $arguments += $sidecar }
    $b = Invoke-CapturedCommand -Name "$Label-compile" -FilePath $Config.Compiler -ArgumentList $arguments `
        -WorkingDirectory $Root -LogDirectory $Dir
    if ($b.ExitCode -ne 0) { return [ordered]@{ stage = 'compile'; exit = $b.ExitCode } }
    $r = Invoke-CapturedCommand -Name "$Label-run" -FilePath $exe -ArgumentList @() `
        -WorkingDirectory $Root -LogDirectory $Dir -TimeoutMilliseconds 5000
    if (-not $r.Started -or $r.StartError) {
        return [ordered]@{ stage = 'run-error'; exit = $r.ExitCode; error = $r.StartError }
    }
    [ordered]@{ stage = 'run'; exit = $r.ExitCode; timed_out = [bool]$r.TimedOut
        stdout = $r.StdoutText.Replace("`r`n", "`n") }
}

foreach ($config in $Configs) {
    foreach ($case in $Cases) {
        $dir = Join-Path $LogDirectory "$($config.Compiler)-c11-$($config.Opt)/$($case.BaseName)"
        $null = [IO.Directory]::CreateDirectory($dir)
        $base = Invoke-Side 'baseline' $BaselineExe $case $config $dir
        $current = Invoke-Side 'current' $CurrentExe $case $config $dir
        $same = ($base | ConvertTo-Json -Compress) -ceq ($current | ConvertTo-Json -Compress)
        $ran = $base.stage -eq 'run' -and $current.stage -eq 'run'
        if (-not ($same -and $ran)) { $Mismatches++ }
        $label = "$($config.Compiler)-c11-$($config.Opt)/$($case.BaseName)"
        Write-Host ("{0} {1} exit={2} stdout_bytes={3}" -f $(if ($same -and $ran) { 'SAME' } else { 'DIFF' }), $label,
            $current.exit, $(if ($current.Contains('stdout')) { $current.stdout.Length } else { '-' }))
        $Rows.Add([ordered]@{ case = $label; same = $same; ran = $ran; baseline = $base; current = $current })
    }
}
[ordered]@{ baseline = $BaselineExe; current = $CurrentExe; cases = $Cases.Count; configs = $Configs.Count
    mismatches = $Mismatches; rows = $Rows } | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath "$LogDirectory/compare.json" -Encoding utf8
$total = $Cases.Count * $Configs.Count
if ($Cases.Count -eq 0 -or $Rows.Count -ne $total) { Write-Host "FAIL row count $($Rows.Count) != $total"; exit 1 }
$empty = @($Rows | Where-Object { $_.ran -and $_.current.stdout.Length -eq 0 }).Count
Write-Host "compared $total (cases $($Cases.Count) x configs $($Configs.Count)), empty-stdout rows $empty, mismatches $Mismatches"
if ($Mismatches -ne 0) { exit 1 }
