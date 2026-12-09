param([Parameter(Mandatory)][string]$ProbeRoot)

$ErrorActionPreference = 'Stop'
$root = Join-Path $ProbeRoot 'arith[probe]'
$suite = Join-Path $root 'tests/arith'
$support = Join-Path $root 'tests/test_support'
$null = [IO.Directory]::CreateDirectory($suite)
$null = [IO.Directory]::CreateDirectory($support)
$null = [IO.Directory]::CreateDirectory("$root/target")
Copy-Item -LiteralPath "$PSScriptRoot/run_arith.ps1" -Destination $suite
Copy-Item -LiteralPath "$PSScriptRoot/../test_support/compiler_family.c.in" -Destination $support
@'
function Invoke-CapturedCommand($Name, $FilePath, $ArgumentList, $WorkingDirectory) {
    if ($Name -eq 'generate') {
        [IO.File]::WriteAllText("$WorkingDirectory/target/arith_harness.c", 'int main(void) { return 0; }')
    } elseif ($FilePath -notin 'gcc','clang' -or $ArgumentList[0] -ne '-E') {
        throw "unexpected command before the compiler family check: $Name"
    }
    return @{ Started = $true; StartError = $null; TimedOut = $false; ExitCode = 0; StdoutText = 'gcc' }
}
'@ | Set-Content -LiteralPath "$support/CapturedCommand.psm1" -Encoding utf8

$output = & (Get-Process -Id $PID).Path -NoProfile -File "$suite/run_arith.ps1" 2>&1
if ($LASTEXITCODE -ne 1 -or $output -notcontains 'ERROR: compiler family mismatch: expected clang, observed gcc') {
    throw "Expected the arithmetic Clang lane to reject a second GCC: $output"
}
