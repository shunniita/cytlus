param([ValidateSet('All','gcc','clang','msvc')][string]$CompilerFilter='All',[ValidateSet('All','c99','c11','c17','c23')][string]$StandardFilter='All',[ValidateSet('All','O0','O2')][string]$OptFilter='All',[string]$CompilerExecutable="",[string]$RecordDirectory='')
# Task 5: 生成Cの括弧、固定値と到達traceを16構成で検証する。
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$Root = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
Import-Module ([WildcardPattern]::Escape("$Root/tests/test_support/CapturedCommand.psm1")) -Force
Import-Module ([WildcardPattern]::Escape("$Root/tests/float/FloatRecord.psm1")) -Force
$RunId = 'parentheses-' + [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ') + '-' + $PID
$Logs = "$Root/target/test-logs/$RunId"
if ($RecordDirectory) { $Logs=Join-Path $RecordDirectory 'parentheses' }
$null = [IO.Directory]::CreateDirectory($Logs)
function Run($Name, $Exe, $Arguments, $AllowStderr = $false, $Expected=$null) {
    $Result = Invoke-CapturedCommand -Name $Name -FilePath $Exe -ArgumentList $Arguments -WorkingDirectory $Root -LogDirectory $Logs -TimeoutMilliseconds 30000
    if ($RecordDirectory) { $null=Write-FloatMeasurement $Result $Exe $Arguments $Root $Logs 'parentheses' $Expected }
    if (-not $Result.Started -or $Result.StartError -or $Result.ExitCode -ne 0 -or $Result.TimedOut -or (-not $AllowStderr -and $Result.StderrText.Length -ne 0)) {
        throw "$Name failed: exit=$($Result.ExitCode) stderr=$($Result.StderrText) logs=$Logs"
    }
    return $Result.StdoutText
}
$Build = Run 'build' 'cargo' @('build', '--quiet', '--message-format=json-render-diagnostics') $true
$Cytlusc = Get-FloatCytlusExecutable $Build $RecordDirectory
$Source = Get-Content -LiteralPath "$Root/tests/e2e/cases/63_expression_parentheses.cyt" -Raw
$Functions = ''
$Checks = ''
$Index = 0
function IntegerValue($A, $Op, $B) {
    $A = [double]$A
    $B = [double]$B
    switch ($Op) {
        '+' { return $A + $B }
        '-' { return $A - $B }
        '*' { return $A * $B }
        '/' { return [Math]::Truncate($A / $B) }
        '%' { return $A % $B }
    }
}
function BooleanValue($A, $Op, $B) {
    switch ($Op) {
        '&&' { return $A -and $B }
        '||' { return $A -or $B }
        '==' { return $A -eq $B }
        '!=' { return $A -ne $B }
        '<' { return $A -lt $B }
        '<=' { return $A -le $B }
        '>' { return $A -gt $B }
        '>=' { return $A -ge $B }
    }
}
function FloatValue($A, $Op, $B) {
    if ($Op -eq '/') { return [double]$A / [double]$B }
    return IntegerValue $A $Op $B
}
# 型が許す全算術pairと左右。整数の実loweringはCommaになる。
foreach ($Parent in @('+', '-', '*', '/', '%')) {
    foreach ($Child in @('+', '-', '*', '/', '%')) {
        foreach ($Side in @('left', 'right')) {
            $Expr = if ($Side -eq 'left') { "(a $Child b) $Parent c" } else { "a $Parent (b $Child c)" }
            $Expected = if ($Side -eq 'left') { IntegerValue (IntegerValue 25 $Child 7) $Parent 3 } else { IntegerValue 25 $Parent (IntegerValue 7 $Child 3) }
            $Functions += "fn arithmetic$Index(a: i32, b: i32, c: i32) -> i32 { return $Expr; }`n"
            $Checks += "if arithmetic$Index(25, 7, 3) != $Expected { return 20; }`n"
            $Index++
        }
    }
}
# 比較6種の算術子、bool等価比較の比較子、論理2種の比較子を両側で生成する。
foreach ($Width in @('f32', 'f64')) {
    foreach ($Parent in @('+', '-', '*', '/')) {
        foreach ($Child in @('+', '-', '*', '/')) {
            foreach ($Side in @('left', 'right')) {
                $Expr = if ($Side -eq 'left') { "(a $Child b) $Parent c" } else { "a $Parent (b $Child c)" }
                $Value = if ($Side -eq 'left') { FloatValue (FloatValue 16 $Child 4) $Parent 2 } else { FloatValue 16 $Parent (FloatValue 4 $Child 2) }
                $Expected = ([double]$Value).ToString('R', [Globalization.CultureInfo]::InvariantCulture)
                if (-not $Expected.Contains('.')) { $Expected += '.0' }
                $Functions += "fn floating$Index(a: $Width, b: $Width, c: $Width) -> $Width { return $Expr; }`n"
                $Checks += "if floating$Index(16.0$Width, 4.0$Width, 2.0$Width) != $Expected$Width { return 29; }`n"
                $Index++
            }
        }
    }
}
foreach ($Compare in @('<', '<=', '>', '>=', '==', '!=')) {
    foreach ($Arith in @('+', '-', '*', '/', '%')) {
        $Functions += "fn comparison$Index(a: i32, b: i32, c: i32) -> bool { return (a $Arith b) $Compare c; }`n"
        $Expected = (BooleanValue (IntegerValue 25 $Arith 7) $Compare 3).ToString().ToLowerInvariant()
        $Checks += "if comparison$Index(25, 7, 3) != $Expected { return 21; }`n"
        $Index++
        $Functions += "fn comparison$Index(a: i32, b: i32, c: i32) -> bool { return a $Compare (b $Arith c); }`n"
        $Expected = (BooleanValue 25 $Compare (IntegerValue 7 $Arith 3)).ToString().ToLowerInvariant()
        $Checks += "if comparison$Index(25, 7, 3) != $Expected { return 22; }`n"
        $Index++
    }
    foreach ($Equality in @('==', '!=')) {
        $Functions += "fn comparison$Index(a: i32, b: i32, flag: bool) -> bool { return (a $Compare b) $Equality flag; }`n"
        $Expected = (BooleanValue (BooleanValue 25 $Compare 7) $Equality $true).ToString().ToLowerInvariant()
        $Checks += "if comparison$Index(25, 7, true) != $Expected { return 23; }`n"
        $Index++
        $Functions += "fn comparison$Index(a: i32, b: i32, flag: bool) -> bool { return flag $Equality (a $Compare b); }`n"
        $Expected = (BooleanValue $true $Equality (BooleanValue 25 $Compare 7)).ToString().ToLowerInvariant()
        $Checks += "if comparison$Index(25, 7, true) != $Expected { return 24; }`n"
        $Index++
    }
    foreach ($Logic in @('&&', '||')) {
        $Functions += "fn comparison$Index(a: i32, b: i32, flag: bool) -> bool { return (a $Compare b) $Logic flag; }`n"
        $Expected = (BooleanValue (BooleanValue 25 $Compare 7) $Logic $true).ToString().ToLowerInvariant()
        $Checks += "if comparison$Index(25, 7, true) != $Expected { return 25; }`n"
        $Index++
        $Functions += "fn comparison$Index(a: i32, b: i32, flag: bool) -> bool { return flag $Logic (a $Compare b); }`n"
        $Expected = (BooleanValue $true $Logic (BooleanValue 25 $Compare 7)).ToString().ToLowerInvariant()
        $Checks += "if comparison$Index(25, 7, true) != $Expected { return 26; }`n"
        $Index++
    }
}
foreach ($Parent in @('&&', '||', '==', '!=')) {
    foreach ($Child in @('&&', '||', '==', '!=')) {
        $Functions += "fn boolean$Index(a: bool, b: bool, c: bool) -> bool { return (a $Child b) $Parent c; }`n"
        foreach ($A in @($false, $true)) { foreach ($B in @($false, $true)) { foreach ($C in @($false, $true)) {
            $Expected = (BooleanValue (BooleanValue $A $Child $B) $Parent $C).ToString().ToLowerInvariant()
            $Checks += "if boolean$Index($($A.ToString().ToLowerInvariant()), $($B.ToString().ToLowerInvariant()), $($C.ToString().ToLowerInvariant())) != $Expected { return 27; }`n"
        } } }
        $Index++
        $Functions += "fn boolean$Index(a: bool, b: bool, c: bool) -> bool { return a $Parent (b $Child c); }`n"
        foreach ($A in @($false, $true)) { foreach ($B in @($false, $true)) { foreach ($C in @($false, $true)) {
            $Expected = (BooleanValue $A $Parent (BooleanValue $B $Child $C)).ToString().ToLowerInvariant()
            $Checks += "if boolean$Index($($A.ToString().ToLowerInvariant()), $($B.ToString().ToLowerInvariant()), $($C.ToString().ToLowerInvariant())) != $Expected { return 28; }`n"
        } } }
        $Index++
    }
}
foreach ($Op in @('&&', '||', '==', '!=')) {
    foreach ($Expr in @("!a $Op b", "a $Op !b", "!(a $Op b)")) {
        $Functions += "fn prefix$Index(a: bool, b: bool) -> bool { return $Expr; }`n"
        $Expected = switch ($Expr) {
            "!a $Op b" { BooleanValue $false $Op $false }
            "a $Op !b" { BooleanValue $true $Op $true }
            default { -not (BooleanValue $true $Op $false) }
        }
        $Checks += "if prefix$Index(true, false) != $($Expected.ToString().ToLowerInvariant()) { return 30; }`n"
        $Index++
    }
}
foreach ($Op in @('<', '<=', '>', '>=', '==', '!=')) {
    $Functions += "fn prefix$Index(a: i32, b: i32) -> bool { return !(a $Op b); }`n"
    $Expected = (-not (BooleanValue 25 $Op 7)).ToString().ToLowerInvariant()
    $Checks += "if prefix$Index(25, 7) != $Expected { return 31; }`n"
    $Index++
    foreach ($Expr in @("-a $Op b", "a $Op -b")) {
        $Functions += "fn prefix$Index(a: f64, b: f64) -> bool { return $Expr; }`n"
        $Expected = if ($Expr.StartsWith('-')) { BooleanValue -16 $Op 4 } else { BooleanValue 16 $Op -4 }
        $Checks += "if prefix$Index(16.0f64, 4.0f64) != $($Expected.ToString().ToLowerInvariant()) { return 33; }`n"
        $Index++
    }
}
foreach ($Op in @('+', '-', '*', '/')) {
    foreach ($Expr in @("-a $Op b", "a $Op -b", "-(a $Op b)")) {
        $Functions += "fn prefix$Index(a: f64, b: f64) -> f64 { return $Expr; }`n"
        $Expected = switch ($Expr) {
            "-a $Op b" { FloatValue -16 $Op 4 }
            "a $Op -b" { FloatValue 16 $Op -4 }
            default { -(FloatValue 16 $Op 4) }
        }
        $Expected = ([double]$Expected).ToString('R', [Globalization.CultureInfo]::InvariantCulture)
        $Checks += "if prefix$Index(16.0, 4.0) != $Expected.0f64 { return 32; }`n"
        $Index++
    }
}
foreach ($Op in @('+', '-', '*', '/', '%')) {
    foreach ($Expr in @("-a $Op b", "a $Op -b", "-(a $Op b)")) {
        $Functions += "fn prefix$Index(a: i32, b: i32) -> i32 { return $Expr; }`n"
        $Expected = switch ($Expr) {
            "-a $Op b" { IntegerValue -16 $Op 4 }
            "a $Op -b" { IntegerValue 16 $Op -4 }
            default { -(IntegerValue 16 $Op 4) }
        }
        $Checks += "if prefix$Index(16, 4) != $Expected { return 34; }`n"
        $Index++
    }
}
$Position = $Source.LastIndexOf('    return 0;')
$Source = $Functions + $Source.Insert($Position, $Checks)
$Cytlus = "$Logs/parentheses.cyt"
[IO.File]::WriteAllText($Cytlus, $Source, [Text.UTF8Encoding]::new($false))
$Generated = Run 'transpile' $Cytlusc @($Cytlus)
# 到達したoperandのみを観測する。生成した呼出し側とhelperは変更しない。
foreach ($Probe in @(@('left', '16', 'L'), @('right', '8', 'R'))) {
    $Original = "i32 $($Probe[0])(void) {`n    return $($Probe[1]);`n}"
    if (-not $Generated.Contains($Original)) { throw 'trace injection target missing' }
    $Generated = $Generated.Replace($Original, "i32 $($Probe[0])(void) { putchar('$($Probe[2])'); return $($Probe[1]); }")
}
$C = "$Logs/parentheses.c"
[IO.File]::WriteAllText($C, $Generated, [Text.UTF8Encoding]::new($false))
$Count = 0
if ($CompilerFilter -eq 'msvc') {
    if ($StandardFilter -eq 'All') { $StandardFilter = 'c11' }
    if ($StandardFilter -ne 'c11') { throw 'MSVC requires C11.' }
    Import-Module ([WildcardPattern]::Escape("$PSScriptRoot/../test_support/MsvcEnvironment.psm1")) -Force
    $CompilerExecutable = Initialize-MsvcEnvironment -ExpectedExecutable $CompilerExecutable
    if (-not $CompilerExecutable) { throw 'MSVC x64 build tools were not found.' }
}
$Compilers=if($CompilerFilter -eq 'All'){@('gcc','clang')}else{@($CompilerFilter)}
$Standards=if($StandardFilter -eq 'All'){@('c99','c11','c17','c23')}else{@($StandardFilter)}
$Optimizations=if($OptFilter -eq 'All'){@('O0','O2')}else{@($OptFilter)}
foreach ($Compiler in $Compilers) {
    $CompilerCommand=if($CompilerExecutable){$CompilerExecutable}else{$Compiler}
    foreach ($Std in $Standards) {
        foreach ($Opt in $Optimizations) {
            $Name = "$Compiler-$Std-$Opt"
            $Exe = "$Logs/$Name.exe"
            $Arguments = @("-std=$Std", "-$Opt", '-Wall', '-Wextra', '-Wparentheses', '-Werror')
            if ($Compiler -eq 'clang') { $Arguments += '-Wparentheses-equality' }
            $BuildArguments = if ($Compiler -eq 'msvc') {
                Get-MsvcC11Arguments $Opt $C $Exe
            } else {
                $Arguments + @($C, '-o', $Exe)
            }
            $null = Run "$Name-compile" $CompilerCommand $BuildArguments
            $Trace = Run "$Name-run" $Exe @() $false @{exit='zero';stdout='LRLR';stderr='';textMode='raw';failureClass='nonconforming';typedCaseCount=$Index;assertion='all embedded value checks and reachable operand trace'}
            if ($Trace -cne 'LRLR') { throw "$Name trace expected LRLR, got '$Trace' logs=$Logs" }
            $Count++
        }
    }
}
if ($Index -ne 311) { throw "typed operator case count changed: $Index" }
if ($Count -ne ($Compilers.Count * $Standards.Count * $Optimizations.Count)) { throw "incomplete matrix: $Count" }
Write-Host "PASS: $Count configurations, $Index typed operator/side cases, values and LRLR trace; logs=$Logs"
