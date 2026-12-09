param([string]$ProbeRoot = "$PSScriptRoot/../../target/test-logs/cia-contract-$([guid]::NewGuid().ToString('N'))")

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$root = [IO.Path]::GetFullPath((Join-Path $ProbeRoot 'cia[probe]'))
$fixture = Join-Path $root 'tests/c_interop'
$scenarios = Join-Path $fixture 'scenarios'
$support = Join-Path $root 'tests/test_support'
$docs = Join-Path $root 'docs'
$runner = Join-Path $fixture 'run_acceptance.ps1'
$table = Join-Path $docs 'C_INTEROP_ACCEPTANCE.md'
$completed = Join-Path $fixture 'completed-specs.txt'
$pwsh = (Get-Process -Id $PID).Path
$null = New-Item -ItemType Directory -Path $scenarios, $support, $docs -Force
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'run_acceptance.ps1') -Destination $runner
foreach ($name in 'CargoArtifact.psm1', 'MsvcEnvironment.psm1', 'compiler_family.c.in') {
    Copy-Item -LiteralPath "$PSScriptRoot/../test_support/$name" -Destination $support
}
Copy-Item -LiteralPath "$PSScriptRoot/../test_support/CapturedCommand.psm1" -Destination (Join-Path $support 'RealCapture.psm1')

# 判定の対照をC処理系の有無に左右されず実行する。ヘッダー生成と起動失敗は実際のプロセスで確かめる
@'
Import-Module ([WildcardPattern]::Escape((Join-Path $PSScriptRoot 'RealCapture.psm1'))) -Force

function Invoke-CapturedCommand($Name, $FilePath, $ArgumentList, $WorkingDirectory, $LogDirectory, $TimeoutMilliseconds) {
    $mode = [IO.File]::ReadAllText((Join-Path $WorkingDirectory 'probe-mode.txt'))
    $mockCompiler = (Get-Process -Id $PID).Path
    $stdout = ''
    $stderr = ''
    $exitCode = 0
    switch ($Name) {
        'cargo-build' {
            $stdout = @{ reason = 'compiler-artifact'; target = @{ name = 'cytlusc'; kind = @('bin') }; executable = $mockCompiler } |
                ConvertTo-Json -Depth 4 -Compress
        }
        'compiler-family' {
            if ($mode -eq 'unavailable') {
                $missing = Join-Path $WorkingDirectory 'no-such-compiler.exe'
                return RealCapture\Invoke-CapturedCommand -Name $Name -FilePath $missing -ArgumentList @() `
                    -WorkingDirectory $WorkingDirectory -LogDirectory $LogDirectory
            }
            $stdout = $FilePath
        }
        'compile-library' {
            if ($mode -eq 'library-warning') { $stderr = 'warning: library diagnostic' }
        }
        'compile-handwritten' {
            if (-not [IO.Directory]::Exists((Join-Path $WorkingDirectory 'tests/c_interop/handwritten'))) {
                throw 'the handwritten header directory is absent'
            }
        }
        'transpile' {
            if ($FilePath -cne $mockCompiler) { throw 'runner did not use the Cargo artifact' }
            $stdout = 'int main(void) { return 42; }'
            if ($mode -eq 'unsupported') { $exitCode = 1; $stderr = 'unsupported syntax' }
        }
        'emit-header' {
            if ($FilePath -cne $mockCompiler -or $ArgumentList.Count -ne 3 -or $ArgumentList[1] -cne '--emit-header') {
                throw 'unexpected header generation command'
            }
            $arguments = @('-NoProfile', '-File', (Join-Path $WorkingDirectory 'emit.ps1'), $ArgumentList[2], $mode)
            return RealCapture\Invoke-CapturedCommand -Name $Name -FilePath $FilePath -ArgumentList $arguments `
                -WorkingDirectory $WorkingDirectory -LogDirectory $LogDirectory
        }
        'compile-export' {
            $generated = Join-Path $LogDirectory 'generated'
            if ($ArgumentList -cnotcontains $generated -or ($ArgumentList | Where-Object { $_ -like '*handwritten*' }) -or
                -not [IO.File]::Exists((Join-Path $generated 'cytlus_exports.h'))) {
                throw 'export must compile with the generated header directory only'
            }
        }
        'compile-without-header' {
            if ($ArgumentList | Where-Object { $_ -match '[/\\](handwritten|generated)$' }) {
                throw 'control must omit all export header directories'
            }
            if ($mode -ne 'bypass') {
                $name = if ($mode -eq 'wrong-diagnostic') { 'other.h' } else { 'cytlus_exports.h' }
                $exitCode = 1
                $stderr = "fatal error: ${name}: No such file or directory"
            }
        }
        'program' {
            if ($TimeoutMilliseconds -ne 5000) { throw 'program must have a five-second timeout' }
            if ($mode -eq 'unstartable') {
                return RealCapture\Invoke-CapturedCommand -Name $Name -FilePath $FilePath -ArgumentList @() `
                    -WorkingDirectory $WorkingDirectory -LogDirectory $LogDirectory -TimeoutMilliseconds $TimeoutMilliseconds
            }
            $stdout = "ready`r`n"
            $exitCode = 42
        }
    }
    $stdoutPath = Join-Path $LogDirectory "$Name.stdout.log"
    $stderrPath = Join-Path $LogDirectory "$Name.stderr.log"
    [IO.Directory]::CreateDirectory($LogDirectory) | Out-Null
    [IO.File]::WriteAllText($stdoutPath, $stdout)
    [IO.File]::WriteAllText($stderrPath, $stderr)
    @{ Name = $Name; ExitCode = $exitCode; Started = $true; TimedOut = $false; StartError = $null
        StdoutPath = $stdoutPath; StderrPath = $stderrPath; StdoutText = $stdout; StderrText = $stderr }
}
Export-ModuleMember -Function Invoke-CapturedCommand
'@ | Set-Content -LiteralPath (Join-Path $support 'CapturedCommand.psm1') -Encoding utf8

@'
param([string]$Output, [string]$Mode)
$ErrorActionPreference = 'Stop'
$directory = [IO.Path]::GetDirectoryName($Output)
if ([IO.Directory]::GetFileSystemEntries($directory).Length -ne 0) { throw 'header output directory is not empty' }
if ($Mode -ne 'omit') { [IO.File]::WriteAllText($Output, 'int cytlus_transform(int value);') }
'@ | Set-Content -LiteralPath (Join-Path $root 'emit.ps1') -Encoding utf8

function Set-Scenario([string]$Name, [string[]]$Metadata) {
    [IO.File]::WriteAllLines((Join-Path $scenarios "$Name.cyt"), $Metadata)
    [IO.File]::WriteAllText((Join-Path $scenarios "$Name.stdout"), "ready`n")
}

function Set-Document([string[]]$Rows) {
    [IO.File]::WriteAllLines($table, (@('## シナリオの状態', '', '| シナリオ | 有効化する仕様 | 状態 |', '|---|---|---|') + $Rows))
}

function Assert-Run([string]$Mode, [int]$Exit, [int]$Pass, [int]$Fail, [string]$Line, [string[]]$Arguments = @()) {
    [IO.File]::WriteAllText((Join-Path $root 'probe-mode.txt'), $Mode)
    $output = & $pwsh -NoProfile -File $runner @Arguments 2>&1
    $summary = "合計: $($Pass + $Fail)  PASS: $Pass  FAIL: $Fail  SKIP: 0"
    if ($LASTEXITCODE -ne $Exit -or $output -cnotcontains $summary -or -not ($output -clike $Line)) {
        throw "Expected exit $Exit, '$summary' and '$Line' (mode $Mode); got exit ${LASTEXITCODE}:`n$($output -join "`n")"
    }
    $output
}

$null = New-Item -ItemType Directory -Path (Join-Path $fixture 'handwritten')
[IO.File]::WriteAllText($completed, '')
$required = '| `probe` | なし | 必須 |'
$pending = '| `probe` | `c-scalar-types` | 保留 |'
Set-Document @($required)
Set-Scenario 'probe' @('// requires:', '// exit: 42')
$null = Assert-Run 'normal' 0 1 0 'PASS required gcc-c11-O0 probe'
$null = Assert-Run 'normal' 0 4 0 'PASS required clang-c11-O2 probe' @('-Compiler', 'gcc,clang', '-Opt', 'O0,O2')
Set-Scenario 'probe' @('// requires:', '// exit: 43')
$null = Assert-Run 'normal' 1 0 1 'FAIL required gcc-c11-O0 probe program: expected exit 43, actual 42'
Set-Scenario 'probe' @('// requires: c-scalar-types', '// exit: 42')
Set-Document @($pending)
$output = Assert-Run 'unsupported' 0 1 0 'PENDING gcc-c11-O0 probe waiting=c-scalar-types'
$directory = ($output -like 'logs: *').Substring(6)
$record = Get-Content -LiteralPath "$directory/scenarios/probe/verdict.json" -Raw | ConvertFrom-Json
if ($record.Verdict -cne 'pending' -or $record.Reason -cne 'transpile: exit 1' -or $record.Commands.Count -ne 1 -or
    $record.Commands[0].ExitCode -ne 1 -or -not (Test-Path -LiteralPath $record.Commands[0].StdoutPath) -or
    [IO.File]::ReadAllText($record.Commands[0].StderrPath) -cne 'unsupported syntax') {
    throw "Missing pending failure evidence in $directory"
}
$null = Assert-Run 'normal' 1 0 1 'FAIL pending-passed gcc-c11-O0 probe *'
$null = Assert-Run 'unstartable' 1 0 1 'FAIL indeterminate gcc-c11-O0 probe program: *'
$null = Assert-Run 'unavailable' 1 0 1 'FAIL indeterminate gcc-c11-O0 probe compiler-family: *'
$null = Assert-Run 'library-warning' 1 0 1 'FAIL indeterminate gcc-c11-O0 probe compile-library: compiler diagnostics'
$null = Assert-Run 'normal' 1 0 0 "ERROR: -Filter 'absent'*" @('-Filter', 'absent')

foreach ($metadata in @(
    @('// requires: c-scalar-types', '// exit: 256'),
    @('// requires: c-scalar-types', '// exit: 42', '// exit: 42'),
    @('// requires: unknown-spec', '// exit: 42')
)) {
    Set-Scenario 'probe' $metadata
    $null = Assert-Run 'normal' 1 0 1 'FAIL indeterminate gcc-c11-O0 probe *'
}
Set-Scenario 'probe' @('// requires: c-scalar-types', '// exit: 42')
[IO.File]::WriteAllLines($completed, @('c-scalar-types', 'c-scalar-types'))
$null = Assert-Run 'normal' 1 0 1 "FAIL indeterminate unknown or duplicate specification 'c-scalar-types'"
[IO.File]::WriteAllText($completed, '')

foreach ($case in @(
    @{ Rows = @(); Reason = 'missing scenario table row' },
    @{ Rows = @($pending, '| `extra` | なし | 必須 |'); Reason = 'extra scenario table row' },
    @{ Rows = @($pending, $pending); Reason = 'duplicate scenario table row' },
    @{ Rows = @('| `probe` | `opaque-handles` | 保留 |'); Reason = 'scenario table mismatch' },
    @{ Rows = @('| `probe` | `c-scalar-types` | 必須 |'); Reason = 'scenario table mismatch' }
)) {
    Set-Document $case.Rows
    $null = Assert-Run 'normal' 1 0 1 "FAIL indeterminate document $($case.Reason)*" @('-Filter', 'absent')
}

Set-Scenario 'export_handwritten' @('// requires:', '// exit: 42', '// link: export', '// header: handwritten', '// retired-by: export-headers')
Set-Scenario 'probe' @('// requires: export-headers', '// exit: 42', '// link: export', '// header: generated')
$retired = '| `export_handwritten` | なし | 退役 |'
Set-Document @('| `export_handwritten` | なし | 必須 |', '| `probe` | `export-headers` | 保留 |')
$null = Assert-Run 'bypass' 1 0 1 'FAIL pending-passed gcc-c11-O0 probe *' @('-Filter', 'probe')

[IO.File]::WriteAllText($completed, 'export-headers')
[IO.Directory]::Delete((Join-Path $fixture 'handwritten'))
Set-Document @($retired, '| `probe` | `export-headers` | 必須 |')
$output = Assert-Run 'normal' 0 1 0 'RETIRED gcc-c11-O0 export_handwritten'
if ($output -cnotcontains 'PASS required gcc-c11-O0 probe') { throw 'Generated header case did not pass' }
$directory = ($output -like 'logs: *').Substring(6)
$record = Get-Content -LiteralPath "$directory/scenarios/probe/verdict.json" -Raw | ConvertFrom-Json
if ($record.Commands[-1].Stage -cne 'compile-without-header' -or $record.Commands[-1].ExitCode -ne 1) {
    throw "Missing generated-header control evidence in $directory"
}
$null = Assert-Run 'omit' 1 0 1 'FAIL required gcc-c11-O0 probe emit-header: cytlus_exports.h was not generated'
$null = Assert-Run 'bypass' 1 0 1 'FAIL required gcc-c11-O0 probe compile-without-header: expected a compile error for missing cytlus_exports.h'
$null = Assert-Run 'wrong-diagnostic' 1 0 1 'FAIL required gcc-c11-O0 probe compile-without-header: expected a compile error for missing cytlus_exports.h'

Write-Output "PASS C interop runner contracts logs=$root"
