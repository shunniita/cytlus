#!/usr/bin/env pwsh
#requires -Version 7.0
param()

$ExpectedCaseCount = 28
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$ProjectRoot = [System.IO.Path]::GetFullPath("$PSScriptRoot/../..")
$RunId = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ') + "-$PID"
$LogDirectory = Join-Path $ProjectRoot "target/test-logs/moves/$RunId"
$null = [System.IO.Directory]::CreateDirectory($LogDirectory)
$Utf8 = [System.Text.UTF8Encoding]::new($false)
$suffix = if ($IsWindows) { '.exe' } else { '' }
$Probe = "$ProjectRoot/tests/e2e/c23_reserved_name_probe.h"
$Handler = "$ProjectRoot/tests/freestanding/handler.c"
$Marker = 'CYTLUS_TRAP_HANDLER'
$Summary = [System.Collections.Generic.List[object]]::new()
$Failures = [System.Collections.Generic.List[string]]::new()
$Compilers = [ordered]@{}

function Invoke-Logged {
    param([string]$Name, [string]$FilePath, [string[]]$Arguments, [string]$Dir, [int]$Timeout = 120000)
    $null = [System.IO.Directory]::CreateDirectory($Dir)
    $result = Invoke-CapturedCommand -Name $Name -FilePath $FilePath -ArgumentList $Arguments `
        -WorkingDirectory $ProjectRoot -LogDirectory $Dir -TimeoutMilliseconds $Timeout
    [ordered]@{
        executable = $FilePath; arguments = $Arguments; working_directory = $ProjectRoot
        timeout_ms = $Timeout; result = $result
    } | ConvertTo-Json -Depth 6 | Set-Content "$Dir/$Name.command.json" -Encoding utf8
    return $result
}

function Test-Started($Result) { $Result.Started -and -not $Result.StartError }
function Test-Completed($Result) {
    (Test-Started $Result) -and -not $Result.TimedOut -and $Result.ExitCode -eq 0
}

function Add-Observation($Name, $Passed, $Detail) {
    $Summary.Add([ordered]@{ name = $Name; passed = [bool]$Passed; detail = $Detail })
    if ($Passed) { Write-Host "PASS $Name" } else {
        Write-Host "FAIL $Name : $Detail" -ForegroundColor Red
        $Failures.Add($Name)
    }
}

function Write-Summary {
    [ordered]@{ run_id = $RunId; failed = $Failures.Count; observations = $Summary } |
        ConvertTo-Json -Depth 6 | Set-Content "$LogDirectory/summary.json" -Encoding utf8
}

function Read-Decimal($Text, [System.Numerics.BigInteger]$Minimum, [System.Numerics.BigInteger]$Maximum, $Label) {
    if ($Text -cnotmatch '^-?[0-9]+$') { throw "$Label must be a decimal integer" }
    $number = [System.Numerics.BigInteger]::Parse($Text, [System.Globalization.CultureInfo]::InvariantCulture)
    if ($number -lt $Minimum -or $number -gt $Maximum) { throw "$Label is outside [$Minimum, $Maximum]" }
    return $number.ToString([System.Globalization.CultureInfo]::InvariantCulture)
}

function Read-Cases {
    $path = "$PSScriptRoot/cases.csv"
    $header = 'id,function,value,expect,trace'
    $lines = [System.IO.File]::ReadAllLines($path, $Utf8)
    if ($lines.Count -eq 0 -or $lines[0] -cne $header) {
        throw "cases.csv header must be exactly $header"
    }
    Add-Type -AssemblyName Microsoft.VisualBasic
    $parser = [Microsoft.VisualBasic.FileIO.TextFieldParser]::new($path, $Utf8)
    $parser.SetDelimiters(',')
    $parser.HasFieldsEnclosedInQuotes = $true
    $parser.TrimWhiteSpace = $false
    $cases = [System.Collections.Generic.List[object]]::new()
    $ids = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::Ordinal)
    try {
        if (($parser.ReadFields() -join ',') -cne $header) { throw "cases.csv header must be exactly $header" }
        while (-not $parser.EndOfData) {
            $fields = $parser.ReadFields()
            if ($fields.Count -ne 5) { throw 'each cases.csv row must have exactly five fields' }
            $row = [ordered]@{}
            $columns = $header.Split(',')
            for ($i = 0; $i -lt $columns.Count; $i++) { $row[$columns[$i]] = $fields[$i] }
            if ($row.id -cnotmatch '^[A-Za-z0-9_]+$' -or -not $ids.Add($row.id)) { throw "invalid or duplicate id: $($row.id)" }
            if ($row.function -cnotmatch '^[A-Za-z_][A-Za-z0-9_]*$') { throw "invalid function: $($row.id)" }
            $row.value = Read-Decimal $row.value ([int32]::MinValue) ([int32]::MaxValue) "$($row.id).value"
            if ($row.expect -cnotin @('trap', 'stop')) {
                $row.expect = Read-Decimal $row.expect ([int32]::MinValue) ([int32]::MaxValue) "$($row.id).expect"
            }
            $trace = @(if ($row.trace.Length -ne 0) { $row.trace.Split(';') })
            $row.trace = (@($trace | ForEach-Object {
                Read-Decimal $_ ([int32]::MinValue) ([int32]::MaxValue) "$($row.id).trace"
            }) -join "`n")
            if ($trace.Count -gt 0) { $row.trace += "`n" }
            $cases.Add([pscustomobject]$row)
        }
    } finally { $parser.Dispose() }
    if ($cases.Count -eq 0) { throw 'cases.csv must contain at least one row' }
    return $cases.ToArray()
}

function Build-Executables($Compiler, $Std, $Opt, $Dir) {
    $common = @("-std=$Std", "-$Opt", '-Wall', '-Wextra', '-Werror', '-pedantic-errors',
        '-Werror=implicit-function-declaration', '-Werror=unused-function')
    if ($Std -eq 'c23') { $common += @('-include', $Probe) }
    $executables = [ordered]@{ hosted = $null; freestanding = $null }
    $hostedExe = "$Dir/hosted$suffix"
    $hosted = Invoke-Logged 'build-hosted' $Compilers[$Compiler] ($common + @(
        "$LogDirectory/generated/hosted.c", "$PSScriptRoot/harness.c", "$PSScriptRoot/record.c", '-o', $hostedExe)) $Dir
    if (Test-Completed $hosted) { $executables.hosted = $hostedExe }
    $freeObject = "$Dir/freestanding.o"
    $free = Invoke-Logged 'compile-freestanding' $Compilers[$Compiler] ($common + @(
        '-ffreestanding', '-fno-builtin', '-c', "$LogDirectory/generated/freestanding.c", '-o', $freeObject)) $Dir
    if (Test-Completed $free) {
        $exe = "$Dir/freestanding$suffix"
        $link = Invoke-Logged 'build-freestanding' $Compilers[$Compiler] ($common + @(
            $freeObject, "$PSScriptRoot/harness.c", $Handler, '-o', $exe)) $Dir
        if (Test-Completed $link) { $executables.freestanding = $exe }
    }
    return $executables
}

function Run-Case($Config, $Profile, $Case, $Executable) {
    $name = "$Config/$Profile/$($Case.id)"
    if (-not $Executable) { Add-Observation $name $false 'compile or link failed'; return }
    $result = Invoke-Logged 'run' $Executable @($Case.function, $Case.value) "$LogDirectory/observations/$name" 5000
    $output = $result.StdoutText.Replace("`r`n", "`n")
    $expected = $Case.trace
    $expectedExit = 0
    if ($Case.expect -ceq 'stop') {
        $expected += "C_STOP`n"
        $expectedExit = 44
    } elseif ($Case.expect -ceq 'trap') {
        if ($Profile -eq 'hosted') {
            $expected += "CYTLUS_ABORT`n"
            $expectedExit = 43
        } else {
            $expected += "$Marker`n"
            $expectedExit = 42
        }
    } else { $expected += "$($Case.expect)`n" }
    $ok = (Test-Started $result) -and -not $result.TimedOut -and $result.ExitCode -eq $expectedExit -and
        $output -ceq $expected -and $result.StderrText.Length -eq 0
    Add-Observation $name $ok "exit=$($result.ExitCode) timed_out=$($result.TimedOut) stdout_match=$($output -ceq $expected) stderr_empty=$($result.StderrText.Length -eq 0)"
}

try {
    Import-Module "$ProjectRoot/tests/test_support/CapturedCommand.psm1" -Force
    Import-Module "$ProjectRoot/tests/test_support/CargoArtifact.psm1" -Force
    $Cases = @(Read-Cases)
    if ($Cases.Count -ne $ExpectedCaseCount) { throw "expected $ExpectedCaseCount cases, got $($Cases.Count)" }
    Add-Observation 'cases-csv' $true "$($Cases.Count) valid rows"
    $exports = @([regex]::Matches([System.IO.File]::ReadAllText("$PSScriptRoot/moves.cyt"), '#\[export\]\s+fn\s+(\w+)') | ForEach-Object { $_.Groups[1].Value } | Sort-Object)
    $registered = @([regex]::Matches([System.IO.File]::ReadAllText("$PSScriptRoot/harness.c"), '\{ "(\w+)", \1 \}') | ForEach-Object { $_.Groups[1].Value } | Sort-Object)
    $caseFunctions = @($Cases.function | Sort-Object -Unique)
    if (($exports -join ',') -cne ($registered -join ',') -or ($exports -join ',') -cne ($caseFunctions -join ',')) {
        throw 'Cytlus exports, harness registrations and CSV function sets differ'
    }
    $Cases | ConvertTo-Json -Depth 4 | Set-Content "$LogDirectory/cases.json" -Encoding utf8
    Add-Observation 'function-sets' $true "$($exports.Count) scalar entrypoints"
    [ordered]@{ path = $env:PATH; powershell = $PSVersionTable.PSVersion.ToString();
        powershell_executable = (Get-Process -Id $PID).Path; os = [System.Runtime.InteropServices.RuntimeInformation]::OSDescription } |
        ConvertTo-Json | Set-Content "$LogDirectory/environment.json" -Encoding utf8
    $build = Invoke-Logged 'cargo-build' 'cargo' @('build', '--quiet', '--message-format=json-render-diagnostics') $LogDirectory
    if (-not (Test-Completed $build)) { throw 'cargo build failed' }
    $CytlusExe = Get-CytlusCargoExecutable $build.StdoutText
    $revision = Invoke-Logged 'revision' 'git' @('rev-parse', 'HEAD') $LogDirectory
    if (-not (Test-Completed $revision)) { throw 'git rev-parse failed' }
    $status = Invoke-Logged 'worktree-status' 'git' @('status', '--porcelain', '--untracked-files=all') $LogDirectory
    if (-not (Test-Completed $status)) { throw 'git status failed' }
    foreach ($compiler in @('gcc', 'clang')) {
        $path = (Get-Command $compiler -CommandType Application | Select-Object -First 1).Source
        $version = Invoke-Logged "$compiler-version" $path @('--version') $LogDirectory
        if (-not (Test-Completed $version)) { throw "$compiler --version failed" }
        $Compilers[$compiler] = $path
    }
    $hashes = [ordered]@{ revision = $revision.StdoutText.Trim(); cytlusc = (Get-FileHash -LiteralPath $CytlusExe -Algorithm SHA256).Hash }
    foreach ($compiler in $Compilers.Keys) {
        $hashes["compiler:$compiler"] = (Get-FileHash $Compilers[$compiler] -Algorithm SHA256).Hash
    }
    foreach ($file in Get-ChildItem $PSScriptRoot -Recurse -File | Sort-Object FullName) {
        $relative = $file.FullName.Substring($ProjectRoot.Length + 1).Replace('\', '/')
        $hashes[$relative] = (Get-FileHash $file.FullName -Algorithm SHA256).Hash
    }
    foreach ($relative in @('tests/freestanding/handler.c',
            'tests/test_support/CapturedCommand.psm1', 'tests/test_support/CargoArtifact.psm1', 'tests/e2e/c23_reserved_name_probe.h')) {
        $hashes[$relative] = (Get-FileHash "$ProjectRoot/$relative" -Algorithm SHA256).Hash
    }
    $hashes | ConvertTo-Json -Depth 4 | Set-Content "$LogDirectory/input-hashes.json" -Encoding utf8
    foreach ($profile in @('hosted', 'freestanding')) {
        $arguments = if ($profile -eq 'hosted') { @("$PSScriptRoot/moves.cyt") } else { @('--freestanding', "$PSScriptRoot/moves.cyt") }
        $transpile = Invoke-Logged "transpile-$profile" $CytlusExe $arguments "$LogDirectory/generated"
        $ok = (Test-Completed $transpile) -and $transpile.StderrText.Length -eq 0
        Add-Observation "transpile/$profile" $ok "exit=$($transpile.ExitCode) stderr_empty=$($transpile.StderrText.Length -eq 0)"
        if (-not $ok) { throw "$profile transpilation failed" }
        $generated = "$LogDirectory/generated/$profile.c"
        [System.IO.File]::WriteAllText($generated, $transpile.StdoutText, $Utf8)
        $hashes["generated:$profile"] = (Get-FileHash $generated -Algorithm SHA256).Hash
        $hashes | ConvertTo-Json -Depth 4 | Set-Content "$LogDirectory/input-hashes.json" -Encoding utf8
    }
    foreach ($compiler in $Compilers.Keys) {
        foreach ($std in @('c99', 'c11', 'c17', 'c23')) {
            foreach ($opt in @('O0', 'O2')) {
                $config = "$compiler-$std-$opt"
                $executables = Build-Executables $compiler $std $opt "$LogDirectory/$config"
                foreach ($profile in @('hosted', 'freestanding')) {
                    foreach ($case in $Cases) { Run-Case $config $profile $case $executables[$profile] }
                }
                Write-Summary
            }
        }
    }
    $counts = [ordered]@{}
    foreach ($profile in @('hosted', 'freestanding')) {
        $counts[$profile] = @($Summary | Where-Object { $_.name -match "^(gcc|clang)-c\d+-O[02]/$profile/" }).Count
        $expectedCount = $ExpectedCaseCount * 16
        Add-Observation "matrix-count/$profile" ($counts[$profile] -eq $expectedCount) "expected $expectedCount, got $($counts[$profile])"
    }
} catch {
    Add-Observation 'setup' $false $_.Exception.Message
}
Write-Summary
if ($Failures.Count -ne 0) { Write-Host "FAILED: $($Failures.Count); logs: $LogDirectory" -ForegroundColor Red; exit 1 }
Write-Host "PASS moves matrix: hosted $($counts.hosted), freestanding $($counts.freestanding); logs: $LogDirectory"
