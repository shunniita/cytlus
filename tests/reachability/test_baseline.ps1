param([Parameter(Mandatory)][string]$ProbeRoot)
$ErrorActionPreference = 'Stop'
$root = Join-Path $ProbeRoot 'reach[baseline]'
$suite = Join-Path $root 'tests/reachability'
$support = Join-Path $root 'tests/test_support'
$first = Join-Path $root 'tests/modules/cases/a b'
$second = Join-Path $suite 'inputs/a_b'
$baseline = Join-Path $suite 'baseline'
foreach ($dir in @($support, $first, $second, $baseline)) { $null = [IO.Directory]::CreateDirectory($dir) }
Copy-Item -LiteralPath "$PSScriptRoot/make_baseline.ps1" -Destination $suite
Copy-Item -LiteralPath "$PSScriptRoot/../test_support/CapturedCommand.psm1" -Destination "$support/ActualCapture.psm1"
[IO.File]::WriteAllText("$first/main.cyt", 'first output')
[IO.File]::WriteAllText("$second/main.cyt", 'second output')
[IO.File]::WriteAllText("$first/fail", '')
[IO.File]::WriteAllText("$baseline/a b.hosted.c", 'previous C')
[IO.File]::WriteAllText("$baseline/manifest.json", 'previous manifest')

$mock = @'
Import-Module ([WildcardPattern]::Escape("$PSScriptRoot/ActualCapture.psm1"))
function Invoke-CapturedCommand($Name, $FilePath, $WorkingDirectory, $LogDirectory, $TimeoutMilliseconds) {
    $body = '[Console]::Write([IO.File]::ReadAllText("main.cyt"))'
    if ($Name -ceq 'a b.freestanding' -and [IO.File]::Exists("$WorkingDirectory/fail")) { $body = 'exit 77' }
    ActualCapture\Invoke-CapturedCommand -Name $Name -FilePath $FilePath -ArgumentList @('-NoProfile', '-Command', $body) `
        -WorkingDirectory $WorkingDirectory -LogDirectory $LogDirectory -TimeoutMilliseconds $TimeoutMilliseconds
}
Export-ModuleMember -Function Invoke-CapturedCommand
'@
[IO.File]::WriteAllText("$support/CapturedCommand.psm1", $mock)
$pwsh = (Get-Process -Id $PID).Path
$logs = Join-Path $root 'logs'
$output = & $pwsh -NoProfile -File "$suite/make_baseline.ps1" -BaselineCompiler $pwsh -LogDirectory $logs 2>&1
if ($LASTEXITCODE -ne 1 -or ($output -join "`n") -notmatch 'Unexpected compiler exit code for a b\.freestanding: 77') {
    throw "Expected the second baseline invocation to fail: $output"
}
if ([IO.File]::ReadAllText("$baseline/a b.hosted.c") -cne 'previous C' -or
    [IO.File]::ReadAllText("$baseline/manifest.json") -cne 'previous manifest' -or
    -not [IO.File]::Exists("$logs/a b.freestanding.command.json")) {
    throw 'A later compiler failure must preserve the previous baseline and record the failed command'
}
if ((Get-Content -LiteralPath "$logs/compiler.json" -Raw | ConvertFrom-Json).baseline_revision -cne '9077957') {
    throw 'The default compiler record must identify the historical baseline'
}

[IO.File]::Delete("$first/fail")
$revision = 'a1b2c3d'
$output = & $pwsh -NoProfile -File "$suite/make_baseline.ps1" -BaselineCompiler $pwsh -LogDirectory $logs -BaselineRevision $revision 2>&1
if ($LASTEXITCODE -ne 0) { throw "Expected both baseline cases to succeed: $output" }
$entries = (Get-Content -Raw -LiteralPath "$baseline/manifest.json" | ConvertFrom-Json).entries
if ($entries.Count -ne 4) { throw 'Expected two cases in both profiles' }
if ((Get-Content -LiteralPath "$logs/compiler.json" -Raw | ConvertFrom-Json).baseline_revision -cne $revision) {
    throw 'The compiler record must identify the selected revision'
}
foreach ($entry in $entries) {
    if ($entry.baseline_revision -cne $revision) { throw "Wrong revision for $($entry.stdout_path)" }
    $path = Join-Path $root $entry.stdout_path
    $expected = if ($entry.case -ceq 'a b') { 'first output' } else { 'second output' }
    if ([IO.File]::ReadAllText($path) -cne $expected -or (Get-FileHash -LiteralPath $path).Hash -ne $entry.stdout_sha256) {
        throw "Baseline output or hash belongs to the wrong case: $($entry.stdout_path)"
    }
}
