param([Parameter(Mandatory)][string]$ProbeRoot)

$ErrorActionPreference = 'Stop'
$root = Join-Path $ProbeRoot 'snapshot[1]'
$cases = Join-Path $root 'tests/e2e/cases'
$expected = Join-Path $root 'tests/snapshot/expected'
$support = Join-Path $root 'tests/test_support'
$neighborSupport = Join-Path $ProbeRoot 'snapshot1/tests/test_support'
$null = New-Item -ItemType Directory -Path $cases, $expected, $support, $neighborSupport
foreach ($name in @('CapturedCommand', 'CargoArtifact')) {
    [IO.File]::WriteAllText("$neighborSupport/$name.psm1", "throw 'Unexpected snapshot module from neighboring checkout'")
}
$runner = Join-Path $root 'tests/snapshot/run_snapshot.ps1'
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'run_snapshot.ps1') -Destination $runner
Copy-Item -LiteralPath "$PSScriptRoot/../test_support/CargoArtifact.psm1" -Destination $support

# 実コンパイラの検証は通常のsnapshotが担う。ここでは生成の成否と出力を固定する。
@'
function Invoke-CapturedCommand($Name, $FilePath, $ArgumentList, $WorkingDirectory, $LogDirectory) {
    if ($WorkingDirectory -cne [IO.Path]::GetFullPath("$PSScriptRoot/../..")) {
        throw "Snapshot command used another checkout: $WorkingDirectory"
    }
    if ($Name -eq 'snapshot-build') {
        return @{ ExitCode = 0; StdoutText = '{"reason":"compiler-artifact","target":{"name":"cytlusc","kind":["bin"]},"executable":"custom output/cytlusc"}' }
    }
    if ($FilePath -cne 'custom output/cytlusc') { throw 'snapshots must use the executable reported by Cargo' }
    $result = @{ ExitCode = 0; StdoutText = "int main(void);`n"; StderrText = ''; StdoutPath = ''; StderrPath = '' }
    switch ($Name) {
        'snapshot-transpile-z_bad'   { $result.ExitCode = 1 }
        'snapshot-transpile-z_empty' { $result.StdoutText = '' }
        'snapshot-transpile-z_diag'  { $result.StderrText = 'unexpected diagnostic' }
    }
    return $result
}
'@ | Set-Content -LiteralPath (Join-Path $support 'CapturedCommand.psm1') -Encoding utf8

function Invoke-SnapshotProbe([int]$ExpectedExit, [string[]]$Options = @()) {
    $output = & (Get-Process -Id $PID).Path -NoProfile -File $runner @Options 2>&1
    if ($LASTEXITCODE -ne $ExpectedExit) {
        throw "snapshot $Options returned $LASTEXITCODE, expected $ExpectedExit. Output: $output"
    }
    return $output -join "`n"
}

$null = Invoke-SnapshotProbe 1
$null = New-Item -ItemType File -Path (Join-Path $cases 'entry.cyt')
$golden = Join-Path $expected 'entry.c'
foreach ($wrongName in @('Main', "ma$([char]0xad)in")) {
    $wrongLine = "int $wrongName(void);"
    [IO.File]::WriteAllText($golden, "$wrongLine`n")
    $diff = Invoke-SnapshotProbe 1
    if (!$diff.Contains("期待: $wrongLine") -or !$diff.Contains('実際: int main(void);')) {
        throw "Missing snapshot diff for $wrongName. Output: $diff"
    }
}

$before = [IO.File]::ReadAllText($golden)
foreach ($stem in @('z_bad', 'z_empty', 'z_diag')) {
    $badCase = New-Item -ItemType File -Path (Join-Path $cases "$stem.cyt")
    $null = Invoke-SnapshotProbe 1 -Options '--update'
    if (![string]::Equals($before, [IO.File]::ReadAllText($golden), [StringComparison]::Ordinal) -or
        (Test-Path -LiteralPath (Join-Path $expected "$stem.c"))) {
        throw "The $stem case changed a snapshot during a failed update."
    }
    Remove-Item -LiteralPath $badCase.FullName
}
$null = Invoke-SnapshotProbe 0 -Options '--update'
if ([IO.File]::ReadAllText($golden) -cne "int main(void);`n") { throw 'Unexpected updated snapshot.' }
$null = Invoke-SnapshotProbe 0
