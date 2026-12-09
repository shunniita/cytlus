#!/usr/bin/env pwsh
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$runId = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ') + "-$PID"
$logs = Join-Path $root "target/test-logs/builtin-bounds/matrix-$runId"
$null = [IO.Directory]::CreateDirectory($logs)
Import-Module "$root/tests/test_support/CargoArtifact.psm1" -Force
Import-Module "$root/tests/test_support/CapturedCommand.psm1" -Force

$cases = [ordered]@{
    'builtin-bounds-select' = @{
        Generic = 'introduction.cyt'; Concrete = 'matrix/select_concrete.cyt'; Exit = 42
    }
    'builtin-bounds-copy' = @{
        Generic = 'matrix/copy.cyt'; Concrete = 'matrix/copy_concrete.cyt'; Exit = 42
    }
    'builtin-bounds-observe' = @{
        Generic = 'matrix/observe.cyt'; Concrete = 'matrix/observe_concrete.cyt'; Exit = 42
    }
    'builtin-bounds-defer' = @{
        Generic = 'matrix/defer.cyt'; Concrete = 'matrix/defer_concrete.cyt'; Exit = 42
    }
    'builtin-bounds-mixed' = @{
        Generic = 'mixed.cyt'; Concrete = 'matrix/mixed_concrete.cyt'; Exit = 42
    }
    'builtin-bounds-integers' = @{
        Generic = 'matrix/integers.cyt'; Concrete = 'matrix/integers_concrete.cyt'; Exit = 42
    }
    'builtin-bounds-equality' = @{
        Generic = 'matrix/equality.cyt'; Concrete = 'matrix/equality_concrete.cyt'; Exit = 42
    }
    'builtin-bounds-floats' = @{
        Generic = 'matrix/floats.cyt'; Concrete = 'matrix/floats_concrete.cyt'; Exit = 42
    }
    'builtin-bounds-order' = @{
        Generic = 'matrix/order.cyt'; Concrete = 'matrix/order_concrete.cyt'
        Driver = 'matrix/order_driver.c'; Arguments = @('0', '0'); Exit = 42; Stdout = 'LR'
    }
    'builtin-bounds-propagate' = @{
        Generic = 'matrix/order.cyt'; Concrete = 'matrix/order_concrete.cyt'
        Driver = 'matrix/order_driver.c'; Arguments = @('1', '0'); Exit = 17; Stdout = 'L'
    }
    'builtin-bounds-trap' = @{
        Generic = 'matrix/order.cyt'; Concrete = 'matrix/order_concrete.cyt'
        Driver = 'matrix/order_driver.c'; Arguments = @('2', '1'); Exit = 43; Stdout = 'L'
    }
}
$warnings = @('-pedantic-errors', '-Werror=implicit-function-declaration', '-Werror=unused-function',
    '-Werror=parentheses', '-Werror=unused-label', '-Wall', '-Wextra', '-Werror')

function Invoke-MatrixCommand {
    param(
        [string]$Name,
        [string]$FilePath,
        [string[]]$Arguments,
        [string]$Directory,
        [int]$ExpectedExit = 0,
        [switch]$AllowStderr
    )
    $result = Invoke-CapturedCommand -Name $Name -FilePath $FilePath -ArgumentList $Arguments `
        -WorkingDirectory $root -LogDirectory $Directory -TimeoutMilliseconds 120000
    [ordered]@{
        step = $Name
        executable = $FilePath
        arguments = $Arguments
        expected_exit = $ExpectedExit
        exit = $result.ExitCode
        stdout = $result.StdoutPath
        stderr = $result.StderrPath
    } | ConvertTo-Json -Compress | Add-Content -LiteralPath (Join-Path $logs 'commands.jsonl')
    if ($result.ExitCode -ne $ExpectedExit -or $result.StartError -or $result.TimedOut -or
        (!$AllowStderr -and $result.StderrText.Length -ne 0)) {
        throw "$Name failed (expected exit $ExpectedExit, got $($result.ExitCode)); stdout=$($result.StdoutPath); stderr=$($result.StderrPath)"
    }
    return $result
}

$cargo = (Get-Command cargo -CommandType Application | Select-Object -First 1).Source
$build = Invoke-MatrixCommand 'cargo' $cargo @('build', '--message-format=json-render-diagnostics') $logs -AllowStderr
$cytlusc = Get-CytlusCargoExecutable $build.StdoutText
Get-FileHash -LiteralPath $cytlusc -Algorithm SHA256 | ConvertTo-Json |
    Set-Content -LiteralPath (Join-Path $logs 'compiler.json')

$probe = Join-Path $logs 'c23.c'
[IO.File]::WriteAllText($probe, "static_assert(1);`nint main(void) { return 0; }`n")
$tools = [ordered]@{}
foreach ($compiler in @('gcc', 'clang')) {
    $tool = (Get-Command $compiler -CommandType Application | Select-Object -First 1).Source
    $null = Invoke-MatrixCommand "$compiler-version" $tool @('--version') $logs
    $null = Invoke-MatrixCommand "$compiler-c23" $tool `
        (@('-std=c23') + $warnings + @('-c', $probe, '-o', "$logs/$compiler-c23.o")) $logs
    $tools[$compiler] = $tool
}

$passed = 0
foreach ($id in $cases.Keys) {
    $case = $cases[$id]
    $expectedStdout = [string]$case['Stdout']
    $runArguments = @(if ($case.ContainsKey('Arguments')) { $case.Arguments })
    $driver = @(if ($case['Driver']) { "$PSScriptRoot/$($case.Driver)" })
    foreach ($variant in @('Generic', 'Concrete')) {
        $casePassed = 0
        foreach ($profile in @('hosted', 'freestanding')) {
            $dir = Join-Path $logs "$id-$variant-$profile"
            $arguments = @(if ($profile -eq 'freestanding') { '--freestanding' }) + @("$PSScriptRoot/$($case[$variant])")
            $driverFlags = @(if ($driver.Count -gt 0 -and $profile -eq 'hosted') { '-DBUILTIN_BOUNDS_HOSTED' })
            $generated = Invoke-MatrixCommand 'generate' $cytlusc $arguments $dir
            if (!$generated.StdoutText) { throw "empty C output for $id-$variant-$profile" }
            $source = Join-Path $dir 'generated.c'
            [IO.File]::WriteAllText($source, $generated.StdoutText)

            foreach ($compiler in $tools.Keys) {
                $tool = $tools[$compiler]
                foreach ($standard in @('c99', 'c11', 'c17', 'c23')) {
                    foreach ($opt in @('O0', 'O2')) {
                        $lane = "$compiler-$standard-$opt"
                        $flags = @("-std=$standard", "-$opt") + $warnings
                        $exe = Join-Path $dir "$lane.exe"
                        $inputs = @($source)
                        if ($profile -eq 'freestanding') {
                            $object = Join-Path $dir "$lane.o"
                            $null = Invoke-MatrixCommand "$lane-compile" $tool `
                                ($flags + @('-ffreestanding', '-fno-builtin', '-c', $source, '-o', $object)) $dir
                            $inputs = @($object, "$root/tests/traits/matrix/handler.c")
                        }
                        $null = Invoke-MatrixCommand "$lane-link" $tool `
                            ($flags + $driverFlags + $inputs + $driver + @('-o', $exe)) $dir
                        $ran = Invoke-MatrixCommand "$lane-run" $exe $runArguments $dir -ExpectedExit $case.Exit
                        if ($ran.StdoutText -cne $expectedStdout) {
                            throw "$lane expected stdout '$expectedStdout'; stdout=$($ran.StdoutPath)"
                        }
                        $casePassed++
                        Write-Output "PASS $id-$variant-$profile-$lane exit=$($case.Exit)"
                    }
                }
            }
        }
        if ($casePassed -ne 32) { throw "$id-$variant passed $casePassed of 32 configurations" }
        $passed += $casePassed
    }
}
Write-Output "PASS $passed builtin-bounds executions ($($cases.Count) case pairs); logs=$logs"
