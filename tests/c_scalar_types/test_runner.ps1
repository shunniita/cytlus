param([string]$ProbeRoot = "$PSScriptRoot/../../target/test-logs/cst-contract-$([guid]::NewGuid().ToString('N'))")

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$Utf8 = [Text.UTF8Encoding]::new($false, $true)
[Console]::OutputEncoding = $Utf8

$runnerSource = Join-Path $PSScriptRoot 'run_boundary.ps1'
if (-not (Test-Path -LiteralPath $runnerSource)) {
    throw "Boundary runner not found: $runnerSource"
}

# Unit tests via dot-sourcing
. $runnerSource

function Assert-True([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw "Assertion failed: $Message" }
}

function Assert-Throws([scriptblock]$Action, [string]$Pattern, [string]$Message) {
    $threw = $false
    try {
        & $Action
    } catch {
        $threw = $true
        if ($Pattern -and $_.Exception.Message -notmatch $Pattern) {
            throw "$Message (unexpected error: $($_.Exception.Message))"
        }
    }
    if (-not $threw) { throw "Expected exception for: $Message" }
}

function New-ProbeText([hashtable]$Overrides = @{}) {
    $values = [ordered]@{
        CHAR_MIN = '-128'; CHAR_MAX = '127'; CHAR_SIGNED = '1'
        SCHAR_MIN = '-128'; SCHAR_MAX = '127'; UCHAR_MAX = '255'
        SHRT_MIN = '-32768'; SHRT_MAX = '32767'; USHRT_MAX = '65535'
        INT_MIN = '-2147483648'; INT_MAX = '2147483647'; UINT_MAX = '4294967295'
        LONG_MIN = '-2147483648'; LONG_MAX = '2147483647'; ULONG_MAX = '4294967295'
        LLONG_MIN = '-9223372036854775808'; LLONG_MAX = '9223372036854775807'; ULLONG_MAX = '18446744073709551615'
        SIZE_MAX = '18446744073709551615'
    }
    foreach ($k in $Overrides.Keys) { $values[$k] = $Overrides[$k] }
    ($values.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value)" }) -join "`n"
}

$unitDir = Join-Path $ProbeRoot 'unit'
$null = New-Item -ItemType Directory -Path $unitDir -Force

# 1. Case metadata parsing
$casePlain = Join-Path $unitDir 'plain.cyt'
[IO.File]::WriteAllLines($casePlain, @('// exit: 0', '// comment mentioning c_char', '#[export] fn cst_run() -> i32 { 0 }'), $Utf8)
$parsed = Read-BoundaryCase (Get-Item -LiteralPath $casePlain)
Assert-True ($parsed.Exit -eq 0 -and $null -eq $parsed.TrapIf -and -not $parsed.AlwaysTrap -and -not $parsed.UsesCChar) 'plain case metadata'

$caseCond = Join-Path $unitDir 'cond.cyt'
[IO.File]::WriteAllLines($caseCond, @('// exit: 0', '// trap-if: LONG_MAX > INT32_MAX', 'fn f(x: c_char) {}'), $Utf8)
$parsed = Read-BoundaryCase (Get-Item -LiteralPath $caseCond)
Assert-True ($parsed.Exit -eq 0 -and $parsed.TrapIf -ceq 'LONG_MAX > INT32_MAX' -and $parsed.UsesCChar) 'conditional trap + c_char auto-detect'

$caseTrap = Join-Path $unitDir 'always_trap.cyt'
[IO.File]::WriteAllLines($caseTrap, @('// exit: trap', '// c-char: true', '#[export] fn cst_run() -> i32 { 0 }'), $Utf8)
$parsed = Read-BoundaryCase (Get-Item -LiteralPath $caseTrap)
Assert-True ($parsed.AlwaysTrap -and $parsed.UsesCChar) 'always trap + explicit c-char'

$caseExplicitFalse = Join-Path $unitDir 'no_cchar.cyt'
[IO.File]::WriteAllLines($caseExplicitFalse, @('// exit: 0', '// c-char: false', 'fn f(x: c_char) {}'), $Utf8)
$parsed = Read-BoundaryCase (Get-Item -LiteralPath $caseExplicitFalse)
Assert-True (-not $parsed.UsesCChar) 'explicit c-char: false overrides auto-detect'

foreach ($bad in @(
    @{ Name = 'missing_exit'; Lines = @('// trap-if: LONG_MAX > INT32_MAX') },
    @{ Name = 'oob_exit'; Lines = @('// exit: 256') },
    @{ Name = 'neg_exit'; Lines = @('// exit: -1') },
    @{ Name = 'dup_exit'; Lines = @('// exit: 0', '// exit: 1') },
    @{ Name = 'unknown_key'; Lines = @('// exit: 0', '// bogus: 1') },
    @{ Name = 'trap_with_cond'; Lines = @('// exit: trap', '// trap-if: LONG_MAX > INT32_MAX') },
    @{ Name = 'bad_cchar'; Lines = @('// exit: 0', '// c-char: maybe') },
    @{ Name = 'malformed'; Lines = @('// exit 0') }
)) {
    $p = Join-Path $unitDir "$($bad.Name).cyt"
    [IO.File]::WriteAllLines($p, $bad.Lines, $Utf8)
    Assert-Throws { $null = Read-BoundaryCase (Get-Item -LiteralPath $p) } '' "reject invalid case $($bad.Name)"
}

# 2. Probe parsing & condition evaluation
$llp64 = Read-ProbeOutput (New-ProbeText)
$lp64 = Read-ProbeOutput (New-ProbeText @{ LONG_MIN = '-9223372036854775808'; LONG_MAX = '9223372036854775807'; ULONG_MAX = '18446744073709551615' })
$unsignedChar = Read-ProbeOutput (New-ProbeText @{ CHAR_MIN = '0'; CHAR_MAX = '255'; CHAR_SIGNED = '0' })

Assert-True (-not (Test-ProbeCondition 'LONG_MAX > INT32_MAX' $llp64)) 'LLP64: LONG_MAX > INT32_MAX is false'
Assert-True (Test-ProbeCondition 'LONG_MAX > INT32_MAX' $lp64) 'LP64: LONG_MAX > INT32_MAX is true'
Assert-True (Test-ProbeCondition 'ULLONG_MAX > INT64_MAX' $llp64) 'BigInteger comparison ULLONG_MAX > INT64_MAX'
Assert-True (Test-ProbeCondition 'LLONG_MIN < 0 && ULLONG_MAX == UINT64_MAX' $llp64) 'compound && condition'
Assert-True (Test-ProbeCondition 'CHAR_SIGNED == 0 || CHAR_MAX > 127' $unsignedChar) 'compound || condition on unsigned char'
Assert-True (-not (Test-ProbeCondition 'CHAR_SIGNED == 0 || CHAR_MAX > 127' $llp64)) 'compound || false on signed char'
Assert-True (Test-ProbeCondition '!(CHAR_SIGNED == 1)' $unsignedChar) 'negation with parentheses'
Assert-True (Test-ProbeCondition 'always' $llp64) 'always is true'
Assert-True (-not (Test-ProbeCondition 'never' $llp64)) 'never is false'

Assert-Throws { $null = Read-ProbeOutput 'CHAR_MIN=-128' } 'missing' 'reject incomplete probe output'
Assert-Throws { $null = Read-ProbeOutput (New-ProbeText @{ CHAR_MIN = '0'; CHAR_MAX = '255'; CHAR_SIGNED = '1' }) } 'CHAR_SIGNED' 'reject inconsistent CHAR_SIGNED'
Assert-Throws { $null = Test-ProbeCondition 'UNKNOWN_SYM > 0' $llp64 } 'unknown' 'reject unknown symbol'
Assert-Throws { $null = Test-ProbeCondition 'LONG_MAX >' $llp64 } '' 'reject truncated expression'
Assert-Throws { $null = Test-ProbeCondition 'LONG_MAX' $llp64 } '' 'reject bare integer without comparison'

# 3. Expectation resolution
$expLlp64 = Resolve-BoundaryExpectation ([pscustomobject]@{ Exit = 0; TrapIf = 'LONG_MAX > INT32_MAX'; AlwaysTrap = $false }) $llp64
Assert-True (-not $expLlp64.ExpectTrap -and $expLlp64.ExpectedExit -eq 0) 'expect exit 0 on LLP64'
$expLp64 = Resolve-BoundaryExpectation ([pscustomobject]@{ Exit = 0; TrapIf = 'LONG_MAX > INT32_MAX'; AlwaysTrap = $false }) $lp64
Assert-True ($expLp64.ExpectTrap) 'expect trap on LP64'
$expAlways = Resolve-BoundaryExpectation ([pscustomobject]@{ Exit = $null; TrapIf = $null; AlwaysTrap = $true }) $llp64
Assert-True ($expAlways.ExpectTrap) 'expect trap when AlwaysTrap'

# 4. Trap classification (hosted Windows=3, hosted Linux=134, freestanding=marker+42, other crashes=FAIL)
$expectTrap = [pscustomobject]@{ ExpectTrap = $true; ExpectedExit = $null }
$expectZero = [pscustomobject]@{ ExpectTrap = $false; ExpectedExit = 0 }

$r = Test-BoundaryOutcome -Profile 'hosted' -Expectation $expectTrap -ExitCode 3 -StdoutText '' -TimedOut $false -IsWindowsPlatform $true
Assert-True $r.Passed 'hosted Windows SIGABRT (3) passes trap'
foreach ($badExit in @(0, 1, 42, 134, 139, -1073741819)) {
    $r = Test-BoundaryOutcome -Profile 'hosted' -Expectation $expectTrap -ExitCode $badExit -StdoutText '' -TimedOut $false -IsWindowsPlatform $true
    Assert-True (-not $r.Passed) "hosted Windows exit $badExit must fail trap"
}

$r = Test-BoundaryOutcome -Profile 'hosted' -Expectation $expectTrap -ExitCode 134 -StdoutText '' -TimedOut $false -IsWindowsPlatform $false
Assert-True $r.Passed 'hosted Linux SIGABRT (134) passes trap'
foreach ($badExit in @(0, 1, 3, 42, 139)) {
    $r = Test-BoundaryOutcome -Profile 'hosted' -Expectation $expectTrap -ExitCode $badExit -StdoutText '' -TimedOut $false -IsWindowsPlatform $false
    Assert-True (-not $r.Passed) "hosted Linux exit $badExit must fail trap"
}

$r = Test-BoundaryOutcome -Profile 'freestanding' -Expectation $expectTrap -ExitCode 42 -StdoutText "CYTLUS_TRAP_HANDLER`n" -TimedOut $false -IsWindowsPlatform $true
Assert-True $r.Passed 'freestanding marker + 42 (LF) passes trap'
$r = Test-BoundaryOutcome -Profile 'freestanding' -Expectation $expectTrap -ExitCode 42 -StdoutText "CYTLUS_TRAP_HANDLER`r`n" -TimedOut $false -IsWindowsPlatform $true
Assert-True $r.Passed 'freestanding marker + 42 (CRLF) passes trap'
$r = Test-BoundaryOutcome -Profile 'freestanding' -Expectation $expectTrap -ExitCode 42 -StdoutText '' -TimedOut $false -IsWindowsPlatform $true
Assert-True (-not $r.Passed) 'freestanding 42 without marker must fail trap'
$r = Test-BoundaryOutcome -Profile 'freestanding' -Expectation $expectTrap -ExitCode 43 -StdoutText "CYTLUS_TRAP_HANDLER`n" -TimedOut $false -IsWindowsPlatform $true
Assert-True (-not $r.Passed) 'freestanding marker with wrong exit 43 must fail trap'
$r = Test-BoundaryOutcome -Profile 'freestanding' -Expectation $expectTrap -ExitCode 3 -StdoutText '' -TimedOut $false -IsWindowsPlatform $true
Assert-True (-not $r.Passed) 'freestanding abort exit 3 must fail trap'
$r = Test-BoundaryOutcome -Profile 'freestanding' -Expectation $expectTrap -ExitCode 42 -StdoutText "CYTLUS_TRAP_HANDLER`n" -TimedOut $true -IsWindowsPlatform $true
Assert-True (-not $r.Passed) 'timed out process must fail trap'

$r = Test-BoundaryOutcome -Profile 'hosted' -Expectation $expectZero -ExitCode 0 -StdoutText '' -TimedOut $false -IsWindowsPlatform $true
Assert-True $r.Passed 'hosted exit 0 passes normal'
$r = Test-BoundaryOutcome -Profile 'hosted' -Expectation $expectZero -ExitCode 3 -StdoutText '' -TimedOut $false -IsWindowsPlatform $true
Assert-True (-not $r.Passed) 'hosted trap fails normal exit 0'
$r = Test-BoundaryOutcome -Profile 'freestanding' -Expectation ([pscustomobject]@{ ExpectTrap = $false; ExpectedExit = 42 }) -ExitCode 42 -StdoutText "CYTLUS_TRAP_HANDLER`n" -TimedOut $false -IsWindowsPlatform $true
Assert-True (-not $r.Passed) 'freestanding trap marker fails normal exit 42'

# 5. End-to-end runner contract tests with mocked CapturedCommand and MsvcEnvironment
$root = [IO.Path]::GetFullPath((Join-Path $ProbeRoot 'cst[probe]'))
$fixture = Join-Path $root 'tests/c_scalar_types'
$casesDir = Join-Path $fixture 'cases'
$support = Join-Path $root 'tests/test_support'
$runner = Join-Path $fixture 'run_boundary.ps1'
$pwsh = (Get-Process -Id $PID).Path
$null = New-Item -ItemType Directory -Path $casesDir, $support -Force

Copy-Item -LiteralPath $runnerSource -Destination $runner
foreach ($name in 'CargoArtifact.psm1', 'compiler_family.c.in') {
    Copy-Item -LiteralPath "$PSScriptRoot/../test_support/$name" -Destination $support
}
[IO.File]::WriteAllText((Join-Path $fixture 'vendor.c'), 'int main(void) { return 0; }', $Utf8)
[IO.File]::WriteAllText((Join-Path $fixture 'declarations.h'), 'int cst_run(void);', $Utf8)
[IO.File]::WriteAllText((Join-Path $fixture 'probe.c'), 'int main(void) { return 0; }', $Utf8)

@'
function Initialize-MsvcEnvironment {
    $root = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
    $state = [IO.File]::ReadAllText((Join-Path $root 'msvc-state.txt')).Trim()
    if ($state -ceq 'missing') { return $null }
    if ($state -ceq 'broken') { throw 'The x64 MSVC environment failed the C probe' }
    'cl.exe'
}

function Get-MsvcC11Arguments {
    param([ValidateSet('O0', 'O2')][string]$Opt, [string]$Source, [string]$Executable)
    $optimization = if ($Opt -eq 'O0') { '/Od' } else { '/O2' }
    $object = [IO.Path]::ChangeExtension($Executable, '.obj')
    @('/nologo', '/utf-8', '/TC', '/std:c11', $optimization, '/W3', '/WX', '/wd4101', "/Fo$object", "/Fe$Executable", $Source)
}

Export-ModuleMember -Function Initialize-MsvcEnvironment, Get-MsvcC11Arguments
'@ | Set-Content -LiteralPath (Join-Path $support 'MsvcEnvironment.psm1') -Encoding utf8

@'
function Invoke-CapturedCommand($Name, $FilePath, $ArgumentList, $WorkingDirectory, $LogDirectory, $TimeoutMilliseconds) {
    $mode = [IO.File]::ReadAllText((Join-Path $WorkingDirectory 'probe-mode.txt')).Trim()
    $mockCompiler = (Get-Process -Id $PID).Path
    $stdout = ''
    $stderr = ''
    $exitCode = 0
    $argsJoined = $ArgumentList -join ' '
    $isWin = ($env:OS -eq 'Windows_NT')
    $hostedTrapExit = if ($isWin) { 3 } else { 134 }

    switch -Wildcard ($Name) {
        'cargo-build' {
            $stdout = @{ reason = 'compiler-artifact'; target = @{ name = 'cytlusc'; kind = @('bin') }; executable = $mockCompiler } |
                ConvertTo-Json -Depth 4 -Compress
        }
        'compiler-family' {
            $stdout = if ($FilePath -ceq 'cl.exe') { 'msvc' } else { $FilePath }
        }
        'compile-probe*' {
            $charSign = if ($ArgumentList -ccontains '-funsigned-char' -or $ArgumentList -ccontains '/J') { 'unsigned' }
                        elseif ($ArgumentList -ccontains '-fsigned-char') { 'signed' }
                        else { 'default' }
            $exeArg = ($ArgumentList | Where-Object { $_ -like '*.exe' }) | Select-Object -Last 1
            if ($exeArg -like '/Fe*') { $exeArg = $exeArg.Substring(3) }
            if ($exeArg) {
                $null = [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($exeArg))
                [IO.File]::WriteAllText($exeArg, "$charSign|$FilePath")
            }
        }
        'run-probe*' {
            $meta = if (Test-Path -LiteralPath $FilePath) { [IO.File]::ReadAllText($FilePath) } else { 'default|gcc' }
            $parts = $meta.Split('|')
            $charSign = $parts[0]
            $isLp64 = ($mode -ceq 'lp64')
            $longMin = if ($isLp64) { '-9223372036854775808' } else { '-2147483648' }
            $longMax = if ($isLp64) { '9223372036854775807' } else { '2147483647' }
            $ulongMax = if ($isLp64) { '18446744073709551615' } else { '4294967295' }
            $cMin = if ($charSign -ceq 'unsigned') { '0' } else { '-128' }
            $cMax = if ($charSign -ceq 'unsigned') { '255' } else { '127' }
            $cSigned = if ($charSign -ceq 'unsigned') { '0' } else { '1' }
            $stdout = @(
                "CHAR_MIN=$cMin", "CHAR_MAX=$cMax", "CHAR_SIGNED=$cSigned",
                'SCHAR_MIN=-128', 'SCHAR_MAX=127', 'UCHAR_MAX=255',
                'SHRT_MIN=-32768', 'SHRT_MAX=32767', 'USHRT_MAX=65535',
                'INT_MIN=-2147483648', 'INT_MAX=2147483647', 'UINT_MAX=4294967295',
                "LONG_MIN=$longMin", "LONG_MAX=$longMax", "ULONG_MAX=$ulongMax",
                'LLONG_MIN=-9223372036854775808', 'LLONG_MAX=9223372036854775807', 'ULLONG_MAX=18446744073709551615',
                'SIZE_MAX=18446744073709551615'
            ) -join "`n"
        }
        'compile-vendor*' { }
        'transpile-*' {
            if ($FilePath -cne $mockCompiler) { throw 'runner did not use Cargo cytlusc' }
            $isFs = $Name -like '*-freestanding'
            if ($isFs -and ($ArgumentList -cnotcontains '--freestanding')) { throw 'freestanding transpile missing --freestanding' }
            if ((-not $isFs) -and ($ArgumentList -ccontains '--freestanding')) { throw 'hosted transpile must not pass --freestanding' }
            $stdout = 'int cst_run(void) { return 0; }'
        }
        'compile-case-*' {
            $declPath = [IO.Path]::GetFullPath((Join-Path $WorkingDirectory 'tests/c_scalar_types/declarations.h'))
            $isMsvc = ($FilePath -ceq 'cl.exe')
            if ($isMsvc) {
                $fiIdx = [Array]::IndexOf($ArgumentList, '/FI')
                $hasFi = ($fiIdx -ge 0 -and ($fiIdx + 1) -lt $ArgumentList.Count -and $ArgumentList[$fiIdx + 1] -ceq $declPath) -or
                         ($ArgumentList -ccontains "/FI$declPath")
                if (-not $hasFi) { throw "MSVC compile missing /FI declarations.h: $argsJoined" }
                if ($ArgumentList -ccontains '-ffreestanding') { throw 'MSVC must not receive -ffreestanding' }
            } else {
                $includes = [Collections.Generic.List[string]]::new()
                for ($i = 0; $i -lt ($ArgumentList.Count - 1); $i++) {
                    if ($ArgumentList[$i] -ceq '-include') { $includes.Add($ArgumentList[$i + 1]) }
                }
                if ($includes -cnotcontains $declPath) {
                    throw "gcc/clang compile missing -include declarations.h: $argsJoined"
                }
                $c23ProbePath = [IO.Path]::GetFullPath((Join-Path $WorkingDirectory 'tests/e2e/c23_reserved_name_probe.h'))
                if ($ArgumentList -ccontains '-std=c23') {
                    if ($includes -cnotcontains $c23ProbePath) {
                        throw "c23 compile missing -include c23_reserved_name_probe.h: $argsJoined"
                    }
                } elseif ($includes -ccontains $c23ProbePath) {
                    throw "non-c23 compile must not include c23_reserved_name_probe.h: $argsJoined"
                }
                $isFs = $Name -like '*-freestanding'
                if ($isFs -and (($ArgumentList -cnotcontains '-ffreestanding') -or ($ArgumentList -cnotcontains '-fno-builtin'))) {
                    throw "freestanding gcc/clang missing -ffreestanding -fno-builtin: $argsJoined"
                }
                if ((-not $isFs) -and ($ArgumentList -ccontains '-ffreestanding')) {
                    throw "hosted gcc/clang must not pass -ffreestanding: $argsJoined"
                }
            }
            $charSign = if ($ArgumentList -ccontains '-funsigned-char' -or $ArgumentList -ccontains '/J') { 'unsigned' }
                        elseif ($ArgumentList -ccontains '-fsigned-char') { 'signed' }
                        else { 'default' }
            [IO.File]::WriteAllText((Join-Path $LogDirectory 'char-sign.txt'), $charSign)
        }
        'link-*' { }
        'run-case-*' {
            if ($TimeoutMilliseconds -ne 5000) { throw 'case run must have 5000ms timeout' }
            $isFs = $Name -like '*-freestanding'
            $caseName = [IO.Path]::GetFileName([IO.Path]::GetDirectoryName($LogDirectory))
            $charSign = [IO.File]::ReadAllText((Join-Path $LogDirectory 'char-sign.txt')).Trim()
            if ($mode -ceq 'wrong-crash') {
                $exitCode = 139
            } elseif ($caseName -ceq 'long_cast' -and $mode -ceq 'lp64') {
                if ($isFs) { $exitCode = 42; $stdout = "CYTLUS_TRAP_HANDLER`n" } else { $exitCode = $hostedTrapExit }
            } elseif ($caseName -ceq 'char_cast' -and $charSign -ceq 'unsigned') {
                if ($isFs) { $exitCode = 42; $stdout = "CYTLUS_TRAP_HANDLER`n" } else { $exitCode = $hostedTrapExit }
            } else {
                $exitCode = 0
            }
        }
    }
    $stdoutPath = Join-Path $LogDirectory "$Name.stdout.log"
    $stderrPath = Join-Path $LogDirectory "$Name.stderr.log"
    $null = [IO.Directory]::CreateDirectory($LogDirectory)
    [IO.File]::WriteAllText($stdoutPath, $stdout)
    [IO.File]::WriteAllText($stderrPath, $stderr)
    @{ Name = $Name; ExitCode = $exitCode; Started = $true; TimedOut = $false; StartError = $null
        StdoutPath = $stdoutPath; StderrPath = $stderrPath; StdoutText = $stdout; StderrText = $stderr }
}

Export-ModuleMember -Function Invoke-CapturedCommand
'@ | Set-Content -LiteralPath (Join-Path $support 'CapturedCommand.psm1') -Encoding utf8

# Fixture cases: one non-c_char conditional case, one c_char conditional case
[IO.File]::WriteAllLines((Join-Path $casesDir 'long_cast.cyt'), @(
    '// exit: 0',
    '// trap-if: LONG_MAX > INT32_MAX',
    '#[export] fn cst_run() -> i32 { 0 }'
), $Utf8)
[IO.File]::WriteAllLines((Join-Path $casesDir 'char_cast.cyt'), @(
    '// exit: 0',
    '// trap-if: CHAR_SIGNED == 0',
    'extern "C" fn take_c(c: c_char);',
    '#[export] fn cst_run() -> i32 { 0 }'
), $Utf8)

function Assert-Runner([string]$Mode, [string]$MsvcState, [int]$Exit, [int]$Pass, [int]$Fail, [int]$Skip, [string]$Line, [string[]]$Arguments = @()) {
    [IO.File]::WriteAllText((Join-Path $root 'probe-mode.txt'), $Mode, $Utf8)
    [IO.File]::WriteAllText((Join-Path $root 'msvc-state.txt'), $MsvcState, $Utf8)
    $output = & $pwsh -NoProfile -File $runner @Arguments 2>&1
    $summary = "合計: $($Pass + $Fail + $Skip)  PASS: $Pass  FAIL: $Fail  SKIP: $Skip"
    if ($LASTEXITCODE -ne $Exit -or $output -cnotcontains $summary -or ($Line -and -not ($output -clike $Line))) {
        throw "Expected exit $Exit, '$summary' and '$Line' (mode=$Mode msvc=$MsvcState); got exit ${LASTEXITCODE}:`n$($output -join "`n")"
    }
    $output
}

# gcc LLP64: long_cast (default x 2 profiles = 2) + char_cast (default, unsigned-char, signed-char x 2 profiles = 6) = 8 PASS
$null = Assert-Runner 'llp64' 'ready' 0 8 0 0 'PASS gcc-c11-O0/unsigned-char/freestanding char_cast (trap)'
$null = Assert-Runner 'llp64' 'ready' 0 8 0 0 'PASS gcc-c11-O0/signed-char/hosted char_cast (exit=0)'
$null = Assert-Runner 'llp64' 'ready' 0 8 0 0 'PASS gcc-c11-O0/default/hosted long_cast (exit=0)'

# gcc LP64: long_cast now expects trap and passes
$null = Assert-Runner 'lp64' 'ready' 0 8 0 0 'PASS gcc-c11-O0/default/hosted long_cast (trap)'
$null = Assert-Runner 'lp64' 'ready' 0 8 0 0 'PASS gcc-c11-O0/default/freestanding long_cast (trap)'

# MSVC ready: long_cast (default x 2 = 2) + char_cast (default, unsigned-char(/J) x 2 = 4) = 6 PASS
$null = Assert-Runner 'llp64' 'ready' 0 6 0 0 'PASS msvc-c11-O0/unsigned-char/hosted char_cast (trap)' @('-Compiler', 'msvc')

# MSVC missing: reasoned SKIP, exit 0
$null = Assert-Runner 'llp64' 'missing' 0 0 0 1 'SKIP msvc-c11-O0 (*)' @('-Compiler', 'msvc')

# MSVC broken probe: FAIL, exit 1 (not skipped)
$null = Assert-Runner 'llp64' 'broken' 1 0 1 0 'FAIL msvc-c11-O0 preparation The x64 MSVC environment failed the C probe' @('-Compiler', 'msvc')

# MSVC broken probe with another lane: MSVC fails, remaining gcc lane still runs, exit 1
$brokenMixedOut = Assert-Runner 'llp64' 'broken' 1 8 1 0 'FAIL msvc-c11-O0 preparation The x64 MSVC environment failed the C probe' @('-Compiler', 'msvc,gcc')
Assert-True ([bool]($brokenMixedOut -clike 'PASS gcc-c11-O0/default/hosted long_cast (exit=0)')) 'broken MSVC lane must not abort remaining gcc lane'

# C23 lane includes c23_reserved_name_probe.h alongside declarations.h
$null = Assert-Runner 'llp64' 'ready' 0 8 0 0 'PASS gcc-c23-O0/default/hosted long_cast (exit=0)' @('-Compiler', 'gcc', '-Std', 'c23')

# clang multi-opt: 8 PASS x 2 opts = 16 PASS
$null = Assert-Runner 'llp64' 'ready' 0 16 0 0 'PASS clang-c11-O2/unsigned-char/freestanding char_cast (trap)' @('-Compiler', 'clang', '-Opt', 'O0,O2')

# Mixed gcc + missing MSVC: 8 PASS, 1 SKIP, exit 0
$null = Assert-Runner 'llp64' 'missing' 0 8 0 1 'SKIP msvc-c11-O0 (*)' @('-Compiler', 'gcc,msvc')

# Failure (unexpected crash 139): exit 1 and logs retained under target/test-logs/c-scalar-types/
$failOut = Assert-Runner 'wrong-crash' 'ready' 1 0 8 0 'FAIL gcc-c11-O0/default/hosted long_cast *'
$logLine = @($failOut | Where-Object { $_ -like 'logs: *' }) | Select-Object -First 1
Assert-True ([bool]$logLine) 'failure run prints logs path'
$logDir = $logLine.Substring(6).Trim()
Assert-True ($logDir -like '*c-scalar-types*') "log dir under target/test-logs/c-scalar-types: $logDir"
Assert-True (Test-Path -LiteralPath (Join-Path $logDir 'default/long_cast/hosted/verdict.json')) 'failed case verdict.json retained'

# Filter matching nothing -> exit 1
$null = Assert-Runner 'llp64' 'ready' 1 0 0 0 "ERROR: -Filter 'absent'*" @('-Filter', 'absent')

Write-Output "PASS C scalar types runner contracts logs=$root"
