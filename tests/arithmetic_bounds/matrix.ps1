#!/usr/bin/env pwsh
param(
    [Parameter(Mandatory)]
    [string]$Compiler,
    [string]$Inventory = "$PSScriptRoot/matrix/inventory.json",
    [string]$Expectations = "$PSScriptRoot/matrix/expectations.json"
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$cytlusc = (Resolve-Path -LiteralPath $Compiler).ProviderPath
$inventoryPath = (Resolve-Path -LiteralPath $Inventory).ProviderPath
$fixtures = Split-Path -Parent $inventoryPath
$groups = Get-Content -Raw -LiteralPath $inventoryPath | ConvertFrom-Json -AsHashtable
$expected = Get-Content -Raw -LiteralPath $Expectations | ConvertFrom-Json -AsHashtable
$ids = @(foreach ($group in $groups.Values) { $group.Cases.Keys })
if (!$ids.Count -or $ids.Count -ne $expected.Count -or
    @($ids | Sort-Object -Unique).Count -ne $ids.Count -or
    @($ids | Where-Object { $_ -cnotmatch '^[a-z0-9-]+$' -or !$expected.Contains($_) }).Count) {
    throw 'Inventory must list each expectation ID exactly once'
}
foreach ($id in $ids) {
    $outcome = $expected[$id]
    if ($outcome.Exit -isnot [ValueType] -or $outcome.Stdout -isnot [string] -or
        $outcome.Stderr -isnot [string]) {
        throw "Missing or invalid exit, stdout or stderr expectation for $id"
    }
}

$runId = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ') + "-$PID"
$logs = Join-Path $root "target/test-logs/arithmetic-bounds/matrix-$runId"
$null = [IO.Directory]::CreateDirectory($logs)
Import-Module "$root/tests/test_support/CapturedCommand.psm1" -Force

Get-FileHash -LiteralPath $cytlusc -Algorithm SHA256 | ConvertTo-Json |
    Set-Content -LiteralPath "$logs/compiler.json"
Copy-Item -LiteralPath $inventoryPath -Destination "$logs/inventory.json"
Copy-Item -LiteralPath $Expectations -Destination "$logs/expectations.json"

$warnings = @('-pedantic-errors', '-Werror=implicit-function-declaration', '-Werror=unused-function',
    '-Werror=parentheses', '-Werror=unused-label', '-Wall', '-Wextra', '-Werror')

function Invoke-MatrixCommand {
    param(
        [string]$Name,
        [string]$FilePath,
        [string[]]$Arguments,
        [string]$Directory,
        [int]$ExpectedExit = 0,
        [string]$ExpectedStderr = '',
        [string]$ExpectedStdout
    )
    $result = Invoke-CapturedCommand -Name $Name -FilePath $FilePath -ArgumentList $Arguments `
        -WorkingDirectory $root -LogDirectory $Directory -TimeoutMilliseconds 120000
    $checksStdout = $PSBoundParameters.ContainsKey('ExpectedStdout')
    [ordered]@{
        step = $Name
        executable = $FilePath
        arguments = $Arguments
        expected_exit = $ExpectedExit
        exit = $result.ExitCode
        expected_stdout = if ($checksStdout) { $ExpectedStdout }
        expected_stderr = $ExpectedStderr
        stdout = $result.StdoutPath
        stderr = $result.StderrPath
        timed_out = $result.TimedOut
        start_error = $result.StartError
    } | ConvertTo-Json -Compress | Add-Content -LiteralPath "$logs/commands.jsonl"
    if ($result.ExitCode -ne $ExpectedExit -or $result.StartError -or $result.TimedOut -or
        $result.StderrText -cne $ExpectedStderr -or ($checksStdout -and $result.StdoutText -cne $ExpectedStdout)) {
        throw "$Name failed (expected exit $ExpectedExit, got $($result.ExitCode)); stdout=$($result.StdoutPath); stderr=$($result.StderrPath)"
    }
    return $result
}

$tools = [ordered]@{}
foreach ($name in @('gcc', 'clang')) {
    $tool = (Get-Command $name -CommandType Application | Select-Object -First 1).Source
    $null = Invoke-MatrixCommand "$name-version" $tool @('--version') $logs
    $tools[$name] = $tool
}

$passed = 0
foreach ($groupName in $groups.Keys) {
    if ($groupName -cnotmatch '^[a-z0-9-]+$') { throw "Invalid fixture group name: $groupName" }
    $group = $groups[$groupName]
    $driver = if ($group['Driver']) {
        (Resolve-Path -LiteralPath (Join-Path $fixtures $group.Driver)).ProviderPath
    }
    foreach ($variant in @('Generic', 'Concrete')) {
        $inputPath = (Resolve-Path -LiteralPath (Join-Path $fixtures $group[$variant])).ProviderPath
        $laneCount = 0
        foreach ($profile in @('hosted', 'freestanding')) {
            $dir = Join-Path $logs "$groupName-$variant-$profile"
            $arguments = @(if ($profile -eq 'freestanding') { '--freestanding' }) + @($inputPath)
            $generated = Invoke-MatrixCommand 'generate' $cytlusc $arguments $dir
            if (!$generated.StdoutText) { throw "empty C output for $groupName-$variant-$profile" }
            $source = Join-Path $dir 'generated.c'
            $cText = $generated.StdoutText
            $linkDriver = @()
            if ($driver) {
                if ($group['DriverInTranslationUnit']) {
                    $cText += "`n" + [IO.File]::ReadAllText($driver)
                } else {
                    $linkDriver = @($driver)
                }
            }
            [IO.File]::WriteAllText($source, $cText)

            foreach ($name in $tools.Keys) {
                $tool = $tools[$name]
                foreach ($standard in @('c99', 'c11', 'c17', 'c23')) {
                    foreach ($opt in @('O0', 'O2')) {
                        $lane = "$name-$standard-$opt"
                        $flags = @("-std=$standard", "-$opt") + $warnings
                        $exe = Join-Path $dir "$lane.exe"
                        $inputs = @($source)
                        if ($profile -eq 'freestanding') {
                            $object = Join-Path $dir "$lane.o"
                            $null = Invoke-MatrixCommand "$lane-compile" $tool `
                                ($flags + @('-ffreestanding', '-fno-builtin', '-c', $source, '-o', $object)) $dir
                            $inputs = @($object, "$root/tests/traits/matrix/handler.c")
                        } elseif ($driver) {
                            $flags += '-DARITHMETIC_BOUNDS_HOSTED'
                        }
                        $null = Invoke-MatrixCommand "$lane-link" $tool ($flags + $inputs + $linkDriver + @('-o', $exe)) $dir
                        foreach ($id in $group.Cases.Keys) {
                            $outcome = $expected[$id]
                            $null = Invoke-MatrixCommand "$lane-$id" $exe @($group.Cases[$id]) $dir `
                                -ExpectedExit $outcome.Exit -ExpectedStdout $outcome.Stdout -ExpectedStderr $outcome.Stderr
                            Write-Output "PASS $id-$variant-$profile-$lane exit=$($outcome.Exit)"
                            $passed++
                        }
                        $laneCount++
                    }
                }
            }
        }
        if ($laneCount -ne 32) { throw "$groupName-$variant passed $laneCount of 32 configurations" }
    }
}
Write-Output "PASS $passed arithmetic-bounds executions ($($ids.Count) case pairs); logs=$logs"
