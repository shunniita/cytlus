#!/usr/bin/env pwsh
param(
    [string[]]$Compiler = @('gcc'),
    [string[]]$Std = @('c11'),
    [string[]]$Opt = @('O0'),
    [string]$Filter = '*'
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$Utf8 = [Text.UTF8Encoding]::new($false, $true)
[Console]::OutputEncoding = $Utf8
$ProjectRoot = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$Support = Join-Path $ProjectRoot 'tests/test_support'
$TrapMarker = 'CYTLUS_TRAP_HANDLER'

$RequiredProbeKeys = @(
    'CHAR_MIN', 'CHAR_MAX', 'CHAR_SIGNED',
    'SCHAR_MIN', 'SCHAR_MAX', 'UCHAR_MAX',
    'SHRT_MIN', 'SHRT_MAX', 'USHRT_MAX',
    'INT_MIN', 'INT_MAX', 'UINT_MAX',
    'LONG_MIN', 'LONG_MAX', 'ULONG_MAX',
    'LLONG_MIN', 'LLONG_MAX', 'ULLONG_MAX',
    'SIZE_MAX'
)

$FixedWidthConstants = [ordered]@{
    INT8_MIN   = '-128'
    INT8_MAX   = '127'
    UINT8_MAX  = '255'
    INT16_MIN  = '-32768'
    INT16_MAX  = '32767'
    UINT16_MAX = '65535'
    INT32_MIN  = '-2147483648'
    INT32_MAX  = '2147483647'
    UINT32_MAX = '4294967295'
    INT64_MIN  = '-9223372036854775808'
    INT64_MAX  = '9223372036854775807'
    UINT64_MAX = '18446744073709551615'
}

class BoundaryCaseFailure : System.Exception {
    BoundaryCaseFailure([string]$message) : base($message) {}
}

function Get-ConfigurationValues($Values, [string]$Name, [string[]]$Allowed) {
    $selected = @($Values | ForEach-Object { $_.Split(',').Trim() })
    if ($selected.Count -eq 0) { throw "-$Name requires a value" }
    $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($value in $selected) {
        if ($value -cnotin $Allowed -or -not $seen.Add($value)) {
            throw "invalid or duplicate -${Name} value '$value' (allowed: $($Allowed -join ', '))"
        }
    }
    $selected
}

function Read-BoundaryCase($File) {
    $fields = @{}
    $lines = [IO.File]::ReadAllLines($File.FullName, $Utf8)
    $bodyStart = 0
    for ($i = 0; $i -lt $lines.Length; $i++) {
        $line = $lines[$i]
        if ($line -cmatch '^\s*//\s*([\w-]+):\s*(.*?)\s*$') {
            $key = $Matches[1]
            if ($key -cnotin 'exit', 'trap-if', 'c-char' -or $fields.ContainsKey($key)) {
                throw "unknown or duplicate case field '$key'"
            }
            $fields[$key] = $Matches[2]
            $bodyStart = $i + 1
        } else {
            if ($line -cmatch '^\s*//\s*(exit|trap-if|c-char)\b') {
                throw "malformed case field '$line'"
            }
            $bodyStart = $i
            break
        }
    }

    if (-not $fields.ContainsKey('exit')) {
        throw "case '$($File.BaseName)' requires an exit field"
    }
    $alwaysTrap = $false
    $expectedExit = $null
    if ($fields['exit'] -ceq 'trap') {
        $alwaysTrap = $true
        if ($fields.ContainsKey('trap-if')) {
            throw "case '$($File.BaseName)' cannot combine 'exit: trap' with 'trap-if'"
        }
    } else {
        [int]$parsedExit = 0
        if ($fields['exit'] -cnotmatch '^[0-9]+$' -or -not [int]::TryParse($fields['exit'], [ref]$parsedExit) -or $parsedExit -gt 255) {
            throw "case '$($File.BaseName)' exit must be 'trap' or an integer in 0..255"
        }
        $expectedExit = $parsedExit
    }

    $trapIf = $null
    if ($fields.ContainsKey('trap-if')) {
        if ([string]::IsNullOrWhiteSpace($fields['trap-if'])) {
            throw "case '$($File.BaseName)' trap-if must not be empty"
        }
        $trapIf = $fields['trap-if']
    }

    $usesCChar = $false
    if ($fields.ContainsKey('c-char')) {
        if ($fields['c-char'] -ceq 'true') {
            $usesCChar = $true
        } elseif ($fields['c-char'] -ceq 'false') {
            $usesCChar = $false
        } else {
            throw "case '$($File.BaseName)' c-char must be 'true' or 'false'"
        }
    } else {
        for ($i = $bodyStart; $i -lt $lines.Length; $i++) {
            $code = $lines[$i] -replace '//.*$', ''
            if ($code -cmatch '\bc_char\b') {
                $usesCChar = $true
                break
            }
        }
    }

    [pscustomobject]@{
        Name       = $File.BaseName
        Source     = $File.FullName
        Exit       = $expectedExit
        TrapIf     = $trapIf
        AlwaysTrap = $alwaysTrap
        UsesCChar  = $usesCChar
        Error      = $null
    }
}

function Read-ProbeOutput([string]$Output) {
    $table = [Collections.Generic.Dictionary[string, Numerics.BigInteger]]::new([StringComparer]::Ordinal)
    foreach ($entry in $FixedWidthConstants.GetEnumerator()) {
        $table[$entry.Key] = [Numerics.BigInteger]::Parse($entry.Value, [Globalization.CultureInfo]::InvariantCulture)
    }

    $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($rawLine in ($Output -split '\r?\n')) {
        $line = $rawLine.Trim()
        if (-not $line) { continue }
        if ($line -cnotmatch '^([A-Z][A-Z0-9_]*)\s*=\s*(-?[0-9]+)$') {
            throw "malformed probe output line '$line'"
        }
        $key = $Matches[1]
        if (-not $seen.Add($key)) {
            throw "duplicate probe key '$key'"
        }
        $table[$key] = [Numerics.BigInteger]::Parse($Matches[2], [Globalization.CultureInfo]::InvariantCulture)
    }

    foreach ($required in $RequiredProbeKeys) {
        if (-not $seen.Contains($required)) {
            throw "missing required probe key '$required'"
        }
    }
    $charSigned = $table['CHAR_SIGNED']
    if ($charSigned -ne [Numerics.BigInteger]::Zero -and $charSigned -ne [Numerics.BigInteger]::One) {
        throw "CHAR_SIGNED must be 0 or 1 (got $charSigned)"
    }
    $expectedSigned = if ($table['CHAR_MIN'] -lt [Numerics.BigInteger]::Zero) { [Numerics.BigInteger]::One } else { [Numerics.BigInteger]::Zero }
    if ($charSigned -ne $expectedSigned) {
        throw "CHAR_SIGNED=$charSigned is inconsistent with CHAR_MIN=$($table['CHAR_MIN'])"
    }
    $table
}

function ConvertTo-ConditionTokens([string]$Expression) {
    $tokens = [Collections.Generic.List[object]]::new()
    $i = 0
    while ($i -lt $Expression.Length) {
        $ch = $Expression[$i]
        if ([char]::IsWhiteSpace($ch)) { $i++; continue }
        if ($i + 1 -lt $Expression.Length) {
            $two = $Expression.Substring($i, 2)
            if ($two -cin '&&', '||', '==', '!=', '<=', '>=') {
                $tokens.Add(@{ Kind = 'op'; Value = $two })
                $i += 2
                continue
            }
        }
        if ($ch -cin '!', '<', '>', '(', ')') {
            $tokens.Add(@{ Kind = 'op'; Value = [string]$ch })
            $i++
            continue
        }
        $rest = $Expression.Substring($i)
        if ($rest -cmatch '^(-?[0-9]+)') {
            $tokens.Add(@{ Kind = 'int'; Value = $Matches[1] })
            $i += $Matches[1].Length
            continue
        }
        if ($rest -cmatch '^([A-Za-z_][A-Za-z0-9_]*)') {
            $tokens.Add(@{ Kind = 'ident'; Value = $Matches[1] })
            $i += $Matches[1].Length
            continue
        }
        throw "unexpected character '$ch' in condition '$Expression'"
    }
    $tokens
}

function Read-ConditionAtom($State) {
    if ($State.Pos -ge $State.Tokens.Count) { throw 'unexpected end of condition' }
    $tok = $State.Tokens[$State.Pos]
    $State.Pos++
    if ($tok.Kind -ceq 'int') {
        return [Numerics.BigInteger]::Parse($tok.Value, [Globalization.CultureInfo]::InvariantCulture)
    }
    if ($tok.Kind -ceq 'ident') {
        $val = [Numerics.BigInteger]::Zero
        if (-not $State.Probe.TryGetValue($tok.Value, [ref]$val)) {
            throw "unknown probe symbol '$($tok.Value)'"
        }
        return $val
    }
    throw "expected integer or symbol, got '$($tok.Value)'"
}

function Read-ConditionUnary($State) {
    if ($State.Pos -ge $State.Tokens.Count) { throw 'unexpected end of condition' }
    $tok = $State.Tokens[$State.Pos]
    if ($tok.Kind -ceq 'op' -and $tok.Value -ceq '!') {
        $State.Pos++
        return -not (Read-ConditionUnary $State)
    }
    if ($tok.Kind -ceq 'op' -and $tok.Value -ceq '(') {
        $State.Pos++
        $val = Read-ConditionOr $State
        if ($State.Pos -ge $State.Tokens.Count -or $State.Tokens[$State.Pos].Value -cne ')') {
            throw "missing closing ')' in condition"
        }
        $State.Pos++
        return $val
    }
    if ($tok.Kind -ceq 'ident' -and $tok.Value -cin 'always', 'true', 'never', 'false') {
        $State.Pos++
        return ($tok.Value -cin 'always', 'true')
    }

    $lhs = Read-ConditionAtom $State
    if ($State.Pos -ge $State.Tokens.Count) { throw 'expected comparison operator' }
    $opTok = $State.Tokens[$State.Pos]
    if ($opTok.Kind -cne 'op' -or $opTok.Value -cnotin '==', '!=', '<', '<=', '>', '>=') {
        throw "expected comparison operator, got '$($opTok.Value)'"
    }
    $State.Pos++
    $rhs = Read-ConditionAtom $State
    switch ($opTok.Value) {
        '==' { return $lhs -eq $rhs }
        '!=' { return $lhs -ne $rhs }
        '<'  { return $lhs -lt $rhs }
        '<=' { return $lhs -le $rhs }
        '>'  { return $lhs -gt $rhs }
        '>=' { return $lhs -ge $rhs }
    }
}

function Read-ConditionAnd($State) {
    $val = Read-ConditionUnary $State
    while ($State.Pos -lt $State.Tokens.Count -and $State.Tokens[$State.Pos].Value -ceq '&&') {
        $State.Pos++
        $rhs = Read-ConditionUnary $State
        $val = $val -and $rhs
    }
    $val
}

function Read-ConditionOr($State) {
    $val = Read-ConditionAnd $State
    while ($State.Pos -lt $State.Tokens.Count -and $State.Tokens[$State.Pos].Value -ceq '||') {
        $State.Pos++
        $rhs = Read-ConditionAnd $State
        $val = $val -or $rhs
    }
    $val
}

function Test-ProbeCondition([string]$Expression, $Probe) {
    $tokens = @(ConvertTo-ConditionTokens $Expression)
    if ($tokens.Count -eq 0) { throw 'empty condition' }
    $state = @{ Tokens = $tokens; Pos = 0; Probe = $Probe }
    $result = Read-ConditionOr $state
    if ($state.Pos -ne $tokens.Count) {
        throw "unexpected trailing token '$($tokens[$state.Pos].Value)' in condition '$Expression'"
    }
    [bool]$result
}

function Resolve-BoundaryExpectation($Case, $Probe) {
    if ($Case.AlwaysTrap) {
        return [pscustomobject]@{ ExpectTrap = $true; ExpectedExit = $null; Label = 'trap' }
    }
    if ($Case.TrapIf -and (Test-ProbeCondition $Case.TrapIf $Probe)) {
        return [pscustomobject]@{ ExpectTrap = $true; ExpectedExit = $null; Label = 'trap' }
    }
    [pscustomobject]@{ ExpectTrap = $false; ExpectedExit = $Case.Exit; Label = "exit=$($Case.Exit)" }
}

function Test-BoundaryOutcome {
    param(
        [ValidateSet('hosted', 'freestanding')][string]$Profile,
        $Expectation,
        [int]$ExitCode,
        [AllowEmptyString()][string]$StdoutText,
        [bool]$TimedOut,
        [bool]$IsWindowsPlatform = ($env:OS -eq 'Windows_NT')
    )

    if ($TimedOut) {
        return [pscustomobject]@{ Passed = $false; Reason = 'timed out' }
    }
    $normalizedStdout = $StdoutText -creplace '\r\n?', "`n"
    if ($Expectation.ExpectTrap) {
        if ($Profile -ceq 'hosted') {
            # Windows UCRT abort() exits with 3; POSIX SIGABRT (signal 6) reports 128 + 6 = 134.
            $expectedSignalExit = if ($IsWindowsPlatform) { 3 } else { 134 }
            if ($ExitCode -eq $expectedSignalExit) {
                return [pscustomobject]@{ Passed = $true; Reason = '' }
            }
            return [pscustomobject]@{ Passed = $false; Reason = "expected hosted SIGABRT (exit $expectedSignalExit), actual exit $ExitCode" }
        }
        $hasMarker = ($normalizedStdout -ceq "$TrapMarker`n")
        if ($ExitCode -eq 42 -and $hasMarker) {
            return [pscustomobject]@{ Passed = $true; Reason = '' }
        }
        return [pscustomobject]@{ Passed = $false; Reason = "expected freestanding trap ($TrapMarker + exit 42), actual exit $ExitCode marker=$hasMarker" }
    }

    if ($Profile -ceq 'freestanding' -and $normalizedStdout.Contains($TrapMarker)) {
        return [pscustomobject]@{ Passed = $false; Reason = "unexpected freestanding trap marker when expecting exit $($Expectation.ExpectedExit)" }
    }
    if ($ExitCode -eq $Expectation.ExpectedExit) {
        return [pscustomobject]@{ Passed = $true; Reason = '' }
    }
    [pscustomobject]@{ Passed = $false; Reason = "expected exit $($Expectation.ExpectedExit), actual $ExitCode" }
}

if ($MyInvocation.InvocationName -eq '.') { return }

function New-Verdict([string]$Configuration, [string]$CaseName) {
    [ordered]@{
        Configuration = $Configuration; Case = $CaseName; Verdict = ''; Reason = ''
        Commands = [Collections.Generic.List[object]]::new()
    }
}

function Save-Verdict($Verdict, [string]$Directory) {
    $null = [IO.Directory]::CreateDirectory($Directory)
    [IO.File]::WriteAllText((Join-Path $Directory 'verdict.json'), ($Verdict | ConvertTo-Json -Depth 8), $Utf8)
}

function Invoke-Stage($Verdict, [string]$Directory, [string]$Name, [string]$Executable, [string[]]$Arguments,
    [int]$TimeoutMilliseconds = 0) {
    $entry = [ordered]@{
        Stage = $Name; Executable = $Executable; Arguments = $Arguments; WorkingDirectory = $ProjectRoot
        ExitCode = $null; Started = $false; TimedOut = $false; StartError = $null
        StdoutPath = $null; StderrPath = $null
    }
    $Verdict.Commands.Add($entry)
    $result = Invoke-CapturedCommand -Name $Name -FilePath $Executable -ArgumentList $Arguments `
        -WorkingDirectory $ProjectRoot -LogDirectory $Directory -TimeoutMilliseconds $TimeoutMilliseconds
    foreach ($field in 'ExitCode', 'Started', 'TimedOut', 'StartError', 'StdoutPath', 'StderrPath') {
        $entry[$field] = $result.$field
    }
    if (-not $result.Started -or $result.StartError -or $null -eq $result.ExitCode) {
        throw "${Name}: command could not be evaluated: $($result.StartError)"
    }
    $result
}

function Assert-StageSuccess($Result, [switch]$Msvc, [switch]$Quiet) {
    if ($Result.TimedOut) { throw [BoundaryCaseFailure]::new("$($Result.Name): timed out") }
    if ($Result.ExitCode -ne 0) { throw [BoundaryCaseFailure]::new("$($Result.Name): exit $($Result.ExitCode)") }
    if (($Msvc -and ($Result.StdoutText + $Result.StderrText) -match '\bwarning C[0-9]+\b') -or
        ($Quiet -and $Result.StderrText.Length -gt 0)) {
        throw [BoundaryCaseFailure]::new("$($Result.Name): compiler diagnostics")
    }
}

function Build-CytlusExecutable([string]$Directory) {
    $verdict = New-Verdict 'build' 'cytlusc'
    $build = Invoke-Stage $verdict $Directory 'cargo-build' 'cargo' @('build', '--quiet', '--message-format=json-render-diagnostics')
    Assert-StageSuccess $build
    Get-CytlusCargoExecutable $build.StdoutText
}

function Initialize-Lane($Lane, $Verdict, [string]$Directory) {
    $probe = Join-Path $Support 'compiler_family.c.in'
    $arguments = @('-E', '-P', '-x', 'c', $probe)
    if ($Lane.Msvc) {
        $arguments = @('/nologo', '/EP', '/Tc', $probe)
        $options = Get-MsvcC11Arguments -Opt $Lane.Opt -Source $probe -Executable (Join-Path $Directory 'probe.exe')
        $Lane.CompileFlags = @($options | Where-Object { $_ -ne $probe -and $_ -cnotlike '/F[oe]*' })
    } else {
        $Lane.CompileFlags = @("-std=$($Lane.Std)", "-$($Lane.Opt)", '-pedantic-errors',
            '-Werror=implicit-function-declaration', '-Werror=unused-function', '-Werror=parentheses', '-Werror=unused-label')
        if ($Lane.Std -ceq 'c23') {
            $Lane.CompileFlags += @('-include', (Join-Path $ProjectRoot 'tests/e2e/c23_reserved_name_probe.h'))
        }
    }
    $family = Invoke-Stage $Verdict $Directory 'compiler-family' $Lane.Executable $arguments
    Assert-StageSuccess $family
    if ($family.StdoutText.Trim() -cne $Lane.Compiler) {
        throw "compiler family mismatch: expected $($Lane.Compiler), observed $($family.StdoutText.Trim())"
    }
}

function Initialize-Variant($Lane, $Variant, $Verdict, [string]$Directory) {
    $probeSrc = Join-Path $PSScriptRoot 'probe.c'
    $vendorSrc = Join-Path $PSScriptRoot 'vendor.c'
    $probeExe = Join-Path $Directory 'probe.exe'
    $probeArgs = @($Lane.CompileFlags) + @($Variant.CharSignFlags)
    if ($Lane.Msvc) {
        $probeObj = Join-Path $Directory 'probe.obj'
        $probeArgs += @("/Fo$probeObj", "/Fe$probeExe", $probeSrc)
    } else {
        $probeArgs += @($probeSrc, '-o', $probeExe)
    }
    $compileProbe = Invoke-Stage $Verdict $Directory "compile-probe-$($Variant.Name)" $Lane.Executable $probeArgs
    Assert-StageSuccess $compileProbe -Msvc:$Lane.Msvc

    $runProbe = Invoke-Stage $Verdict $Directory "run-probe-$($Variant.Name)" $probeExe @() 5000
    Assert-StageSuccess $runProbe
    $probe = Read-ProbeOutput $runProbe.StdoutText
    if ($Variant.Name -ceq 'unsigned-char' -and $probe['CHAR_SIGNED'] -ne [Numerics.BigInteger]::Zero) {
        throw "unsigned-char variant produced CHAR_SIGNED=$($probe['CHAR_SIGNED'])"
    }
    if ($Variant.Name -ceq 'signed-char' -and $probe['CHAR_SIGNED'] -ne [Numerics.BigInteger]::One) {
        throw "signed-char variant produced CHAR_SIGNED=$($probe['CHAR_SIGNED'])"
    }

    $vendorObj = Join-Path $Directory $(if ($Lane.Msvc) { 'vendor.obj' } else { 'vendor.o' })
    $vendorArgs = @($Lane.CompileFlags) + @($Variant.CharSignFlags) + @('-I', $PSScriptRoot)
    if ($Lane.Msvc) {
        $vendorArgs += @('/c', "/Fo$vendorObj", $vendorSrc)
    } else {
        $vendorArgs += @('-c', $vendorSrc, '-o', $vendorObj)
    }
    $compileVendor = Invoke-Stage $Verdict $Directory "compile-vendor-$($Variant.Name)" $Lane.Executable $vendorArgs
    Assert-StageSuccess $compileVendor -Msvc:$Lane.Msvc

    [pscustomobject]@{ Probe = $probe; VendorObject = $vendorObj }
}

function Invoke-CaseProfile($Lane, $Variant, $VariantState, $Case, [string]$Profile, $Verdict, [string]$Directory) {
    $transpileArgs = if ($Profile -ceq 'freestanding') { @('--freestanding', $Case.Source) } else { @($Case.Source) }
    $transpile = Invoke-Stage $Verdict $Directory "transpile-$Profile" $Lane.Cytlus $transpileArgs
    Assert-StageSuccess $transpile -Quiet

    $caseSrc = Join-Path $Directory 'case.c'
    [IO.File]::WriteAllText($caseSrc, $transpile.StdoutText, $Utf8)

    $declarations = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot 'declarations.h'))
    $caseObj = Join-Path $Directory $(if ($Lane.Msvc) { 'case.obj' } else { 'case.o' })
    $compileArgs = @($Lane.CompileFlags) + @($Variant.CharSignFlags) + @('-I', $PSScriptRoot)
    if ($Lane.Msvc) {
        $compileArgs += @('/FI', $declarations, '/c', "/Fo$caseObj", $caseSrc)
    } else {
        if ($Profile -ceq 'freestanding') {
            $compileArgs += @('-ffreestanding', '-fno-builtin')
        }
        $compileArgs += @('-include', $declarations, '-c', $caseSrc, '-o', $caseObj)
    }
    $compile = Invoke-Stage $Verdict $Directory "compile-case-$Profile" $Lane.Executable $compileArgs
    Assert-StageSuccess $compile -Msvc:$Lane.Msvc

    $caseExe = Join-Path $Directory 'case.exe'
    $linkArgs = if ($Lane.Msvc) {
        @('/nologo', "/Fe$caseExe", $VariantState.VendorObject, $caseObj, '/link', '/WX')
    } else {
        @($VariantState.VendorObject, $caseObj, '-o', $caseExe, "-$($Lane.Opt)")
    }
    $link = Invoke-Stage $Verdict $Directory "link-$Profile" $Lane.Executable $linkArgs
    Assert-StageSuccess $link -Msvc:$Lane.Msvc

    $run = Invoke-Stage $Verdict $Directory "run-case-$Profile" $caseExe @() 5000
    $expectation = Resolve-BoundaryExpectation $Case $VariantState.Probe
    $outcome = Test-BoundaryOutcome -Profile $Profile -Expectation $expectation `
        -ExitCode $run.ExitCode -StdoutText $run.StdoutText -TimedOut $run.TimedOut
    if (-not $outcome.Passed) {
        throw [BoundaryCaseFailure]::new("run-case-${Profile}: $($outcome.Reason)")
    }
    $expectation
}

$counts = @{ passed = 0; failed = 0; skipped = 0 }
try {
    foreach ($module in 'CapturedCommand', 'CargoArtifact', 'MsvcEnvironment') {
        Import-Module ([WildcardPattern]::Escape((Join-Path $Support "$module.psm1"))) -Force
    }
    $compilers = @(Get-ConfigurationValues $Compiler 'Compiler' @('gcc', 'clang', 'msvc'))
    $standards = @(Get-ConfigurationValues $Std 'Std' @('c99', 'c11', 'c17', 'c23'))
    $optimizations = @(Get-ConfigurationValues $Opt 'Opt' @('O0', 'O2'))
    if ('msvc' -cin $compilers -and ($standards.Count -ne 1 -or $standards[0] -cne 'c11' -or
        $optimizations.Count -ne 1 -or $optimizations[0] -cne 'O0')) {
        throw 'msvc only supports -Std c11 -Opt O0'
    }

    $casesRoot = Join-Path $PSScriptRoot 'cases'
    $cases = @(if (Test-Path -LiteralPath $casesRoot) {
        foreach ($file in Get-ChildItem -LiteralPath $casesRoot -File -Filter '*.cyt' | Sort-Object Name) {
            try { Read-BoundaryCase $file } catch { [pscustomobject]@{ Name = $file.BaseName; Source = $file.FullName; UsesCChar = $false; Error = $_.Exception.Message } }
        }
    })
    $selected = @($cases | Where-Object { $_.Error -or $_.Name -like $Filter })
    if ($selected.Count -eq 0) {
        Write-Host "ERROR: -Filter '$Filter' で実行するケースがありません"
        Write-Output '合計: 0  PASS: 0  FAIL: 0  SKIP: 0'
        exit 1
    }

    $cytlusExe = $null
    $hasCharCases = [bool]($selected | Where-Object { -not $_.Error -and $_.UsesCChar })

    foreach ($cc in $compilers) {
        foreach ($standard in $standards) {
            foreach ($optimization in $optimizations) {
                $laneName = "$cc-$standard-$optimization"
                $isMsvc = ($cc -ceq 'msvc')
                $runId = "$laneName-$([DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ'))-$PID"
                $laneLogDir = Join-Path $ProjectRoot "target/test-logs/c-scalar-types/$runId"
                $laneHasFailure = $false
                $lane = @{
                    Name = $laneName; Compiler = $cc; Std = $standard; Opt = $optimization
                    Msvc = $isMsvc; Executable = $cc; CompileFlags = @(); Cytlus = $null
                }

                $prepDir = Join-Path $laneLogDir 'preparation'
                $prepVerdict = New-Verdict $laneName '*'
                $prepReady = $false
                $laneSkipped = $false
                try {
                    if ($isMsvc) {
                        $executable = Initialize-MsvcEnvironment
                        if (-not $executable) {
                            $reason = if ($env:OS -eq 'Windows_NT') { 'MSVC が見つからない' } else { 'Windows 以外の環境' }
                            Write-Host "SKIP $laneName ($reason)"
                            $counts.skipped++
                            $laneSkipped = $true
                        } else {
                            $lane.Executable = $executable
                        }
                    }
                    if (-not $laneSkipped) {
                        if (-not $cytlusExe) {
                            $cytlusExe = Build-CytlusExecutable $prepDir
                        }
                        $lane.Cytlus = $cytlusExe
                        Initialize-Lane $lane $prepVerdict $prepDir
                        $prepVerdict.Verdict = 'ready'
                        $prepReady = $true
                    }
                } catch {
                    $prepVerdict.Verdict = 'failed'
                    $prepVerdict.Reason = $_.Exception.Message
                    Save-Verdict $prepVerdict $prepDir
                    $laneHasFailure = $true
                    Write-Host "FAIL $laneName preparation $($_.Exception.Message)"
                    $counts.failed++
                }

                if ($prepReady) {
                    $variants = @([pscustomobject]@{ Name = 'default'; CharSignFlags = @(); CharOnly = $false })
                    if ($hasCharCases) {
                        if ($isMsvc) {
                            $variants += [pscustomobject]@{ Name = 'unsigned-char'; CharSignFlags = @('/J'); CharOnly = $true }
                        } else {
                            $variants += [pscustomobject]@{ Name = 'unsigned-char'; CharSignFlags = @('-funsigned-char'); CharOnly = $true }
                            $variants += [pscustomobject]@{ Name = 'signed-char'; CharSignFlags = @('-fsigned-char'); CharOnly = $true }
                        }
                    }

                    foreach ($variant in $variants) {
                        $variantCases = @($selected | Where-Object { (-not $variant.CharOnly) -or $_.UsesCChar })
                        if ($variantCases.Count -eq 0) { continue }

                        $variantPrepDir = Join-Path $laneLogDir "$($variant.Name)/preparation"
                        $variantVerdict = New-Verdict "$laneName/$($variant.Name)" '*'
                        $variantState = $null
                        try {
                            $variantState = Initialize-Variant $lane $variant $variantVerdict $variantPrepDir
                        } catch {
                            $variantVerdict.Verdict = 'failed'
                            $variantVerdict.Reason = $_.Exception.Message
                            Save-Verdict $variantVerdict $variantPrepDir
                            $laneHasFailure = $true
                            Write-Host "FAIL $laneName/$($variant.Name) preparation $($_.Exception.Message)"
                            $counts.failed++
                            continue
                        }

                        foreach ($case in $variantCases) {
                            if ($case.Error) {
                                $errDir = Join-Path $laneLogDir "$($variant.Name)/$($case.Name)"
                                $v = New-Verdict "$laneName/$($variant.Name)" $case.Name
                                $v.Verdict = 'failed'
                                $v.Reason = $case.Error
                                Save-Verdict $v $errDir
                                $laneHasFailure = $true
                                Write-Host "FAIL $laneName/$($variant.Name) $($case.Name) $($case.Error)"
                                $counts.failed++
                                continue
                            }

                            foreach ($profile in 'hosted', 'freestanding') {
                                $configKey = "$laneName/$($variant.Name)/$profile"
                                $caseDir = Join-Path $laneLogDir "$($variant.Name)/$($case.Name)/$profile"
                                $verdict = New-Verdict $configKey $case.Name
                                try {
                                    $null = [IO.Directory]::CreateDirectory($caseDir)
                                    $exp = Invoke-CaseProfile $lane $variant $variantState $case $profile $verdict $caseDir
                                    $verdict.Verdict = 'passed'
                                    Write-Host "PASS $configKey $($case.Name) ($($exp.Label))"
                                    $counts.passed++
                                    Remove-Item -LiteralPath $caseDir -Recurse -Force -ErrorAction SilentlyContinue
                                } catch {
                                    $verdict.Verdict = 'failed'
                                    $verdict.Reason = $_.Exception.Message
                                    Save-Verdict $verdict $caseDir
                                    $laneHasFailure = $true
                                    Write-Host "FAIL $configKey $($case.Name) $($_.Exception.Message)"
                                    $counts.failed++
                                }
                            }
                        }
                    }
                }

                if ($laneHasFailure) {
                    Write-Host "logs: $laneLogDir"
                } elseif (Test-Path -LiteralPath $laneLogDir) {
                    Remove-Item -LiteralPath $laneLogDir -Recurse -Force -ErrorAction SilentlyContinue
                }
            }
        }
    }
} catch {
    Write-Host "FAIL $($_.Exception.Message)"
    $counts.failed++
}

$total = $counts.passed + $counts.failed + $counts.skipped
Write-Output "合計: $total  PASS: $($counts.passed)  FAIL: $($counts.failed)  SKIP: $($counts.skipped)"
if ($counts.failed -gt 0 -or ($counts.passed + $counts.skipped) -eq 0) { exit 1 }
exit 0
