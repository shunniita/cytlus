param([Parameter(Mandatory)][string]$ProbeRoot)

$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath((Join-Path $ProbeRoot 'e2e[probe]'))
$cases = Join-Path $root 'tests/e2e/cases'
$support = Join-Path $root 'tests/test_support'
$null = New-Item -ItemType Directory -Path $cases, $support
$runner = Join-Path $root 'tests/e2e/run_e2e.ps1'
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'run_e2e.ps1') -Destination $runner
Copy-Item -LiteralPath "$PSScriptRoot/../test_support/CargoArtifact.psm1" -Destination $support
Copy-Item -LiteralPath "$PSScriptRoot/../test_support/compiler_family.c.in" -Destination $support

# 期待値の読み取りを検証するため、プログラムの終了値をケース名ごとに固定する。
@'
function Invoke-CapturedCommand($Name, $FilePath) {
    $stdout = ''
    if ($Name -in 'baseline-run', 'current-run') {
        return @{ ExitCode = -1; Started = $false; StartError = 'permission denied'; TimedOut = $false; StdoutText = ''; StderrText = 'permission denied' }
    }
    if ($Name -eq 'cargo-build') {
        $stdout = '{"reason":"compiler-artifact","target":{"name":"cytlusc","kind":["bin"]},"executable":"custom output/cytlusc"}'
    } elseif ($Name -eq 'compiler-family') {
        $stdout = 'gcc'
    } elseif ($Name -in 'baseline-transpile', 'current-transpile') {
        $stdout = 'int main(void) { return 42; }'
    } elseif ($Name -like '*-transpile' -and $FilePath -cne 'custom output/cytlusc') {
        throw 'E2E must use the executable reported by Cargo'
    }
    $code = switch -Wildcard ($Name) {
        'trap-program' { 7; break }
        '*-program' { 42 }
        default { 0 }
    }
    return @{ ExitCode = $code; StdoutText = $stdout; StderrText = ''; Started = $true; TimedOut = $false; StartError = $null }
}
'@ | Set-Content -LiteralPath (Join-Path $support 'CapturedCommand.psm1') -Encoding utf8

$inputs = @{
    number   = "  // expect: 42`t`n// expect: trap"
    trap     = "// expect: trap`n// expect: 42"
    body     = "// comment`n// expect: 42"
    suffix   = '// expect: 42oops'
    trapJunk = '// expect: trapping'
    tooLarge = '// expect: 99999999999999999999'
    empty    = ''
}
foreach ($case in $inputs.GetEnumerator()) {
    [IO.File]::WriteAllText((Join-Path $cases "$($case.Key).cyt"), $case.Value)
}

$output = & (Get-Process -Id $PID).Path -NoProfile -File $runner 2>&1
if ($LASTEXITCODE -ne 1 -or $output -notcontains '合計: 7  PASS: 2  FAIL: 0  SKIP: 5') {
    throw "Unexpected E2E oracle results (exit $LASTEXITCODE): $output"
}

[IO.File]::WriteAllText((Join-Path $cases 'wrong.cyt'), '// expect: 43')
$output = & (Get-Process -Id $PID).Path -NoProfile -File $runner -Filter wrong 2>&1
if ($LASTEXITCODE -ne 1 -or $output -notcontains '合計: 1  PASS: 0  FAIL: 1  SKIP: 0') {
    throw "Expected exit 43 to reject actual exit 42: $output"
}

$output = & (Get-Process -Id $PID).Path -NoProfile -File $runner -Filter number -Compiler ClAnG 2>&1
if ($LASTEXITCODE -ne 1 -or $output -notcontains 'ERROR: compiler family mismatch: expected clang, observed gcc') {
    throw "Expected the Clang lane to reject a GCC frontend: $output"
}

$compare = Join-Path $root 'tests/e2e/compare_baseline.ps1'
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'compare_baseline.ps1') -Destination $compare
$comparisonLogs = Join-Path $root 'comparison[1]'
$siblingDirectory = Join-Path $root 'comparison1'
$null = [IO.Directory]::CreateDirectory($siblingDirectory)
$siblingRecord = Join-Path $siblingDirectory 'compare.json'
[IO.File]::WriteAllText($siblingRecord, 'previous comparison')
$output = & (Get-Process -Id $PID).Path -NoProfile -File $compare -BaselineExe $runner -CurrentExe $runner -LogDirectory $comparisonLogs 2>&1
if ($LASTEXITCODE -ne 1 -or -not (Test-Path -LiteralPath "$comparisonLogs/compare.json")) {
    throw "Expected unstartable programs to fail comparison and record the result: $output"
}
$record = Get-Content -LiteralPath "$comparisonLogs/compare.json" -Raw | ConvertFrom-Json
if ($record.rows.Count -eq 0 -or $record.mismatches -ne $record.rows.Count -or @($record.rows | Where-Object ran).Count -ne 0) {
    throw "Expected a launch failure for every comparison: $output"
}
if ([IO.File]::ReadAllText($siblingRecord) -cne 'previous comparison') { throw 'Overwrote the neighboring comparison' }
