# Test-only mutations of the exact generated C saved by the positive runner.
# This file is dot-sourced by test_order.ps1; production generation has no flags.
function Test-OrderMutations($Positive, $Oracles, [string]$Compiler, [string]$Standard, [string]$Opt, [string]$Logs) {
    $Directory = Join-Path $Logs 'mutations'
    $null = New-Item -ItemType Directory -Force $Directory
    $Original = [IO.File]::ReadAllText($Positive.generated.path)
    $Traced = [IO.File]::ReadAllText($Positive.instrumented.path)
    $Harness = [IO.File]::ReadAllText((Join-Path $Positive.logs 'harness.c')).Split('/* CYTLUS_ORDER_MAIN */')
    $Records = [Collections.Generic.List[object]]::new()
    $Utf8 = [Text.UTF8Encoding]::new($false)
    $Suffix = if ($IsWindows) { '.exe' } else { '' }
    [IO.File]::Copy($PSCommandPath, (Join-Path $Directory 'mutation-helper.ps1'))
    function Save-MutationJson([string]$Name, $Value) {
        [IO.File]::WriteAllText((Join-Path $Directory $Name), ($Value | ConvertTo-Json -Depth 20) + "`n", $Utf8)
    }
    function Invoke-MutationCommand([string]$Name, [string]$Executable, [string[]]$Arguments) {
        $Result = Invoke-CapturedCommand -Name $Name -FilePath $Executable -ArgumentList $Arguments -WorkingDirectory $Root -LogDirectory $Directory -TimeoutMilliseconds 60000
        Save-MutationJson "$Name.command.json" ([ordered]@{ executable = $Executable; arguments = $Arguments; workingDirectory = $Root; result = $Result })
        Assert-OrderCapturedResult $Result
        if ($Result.TimedOut) { throw "mutation command timed out: $Name" }
        $Result
    }
    foreach ($Name in @('reverse', 'duplicate', 'short-circuit', 'slot-collision', 'unprotected-while', 'shared-recursion')) {
        $Function = switch ($Name) {
            'short-circuit' { 'cf_short_and' }
            'unprotected-while' { 'cf_dynamic' }
            'shared-recursion' { 'cf_recursive' }
            default { 'order_slots' }
        }
        $Body = Get-OrderFunction $Traced $Function
        $CaseId = switch ($Name) {
            'short-circuit' { 'short-and' }
            'unprotected-while' { 'dynamic-false' }
            'shared-recursion' { 'recursive' }
            default { 'slots' }
        }
        $Pattern = ''; $Replacement = ''; $ExpectedFailure = 'trace mismatch'
        switch ($Name) {
            'reverse' {
                $Pattern = '(cytlus_temp\d+ = eo_right\(\)), (cytlus_temp\d+ = eo_left\(\))'
                $Replacement = '$2, $1'
            }
            'duplicate' {
                # The lookahead identifies only the first call, not every left call.
                $Pattern = 'eo_left\(\)(?=, cytlus_temp\d+ = \()'
                $Replacement = '(eo_left(), eo_left())'
            }
            'short-circuit' {
                $Pattern = 'cf_no\(\) &&'
                $Replacement = 'cf_no() &'
            }
            'slot-collision' {
                $Capture = [regex]::Match($Body, 'return (cytlus_temp\d+) = eo_left\(\), cytlus_temp\d+ = \((cytlus_temp\d+) = eo_right\(\)')
                if (-not $Capture.Success) { throw 'slot mutation capture boundary missing' }
                $Outer = $Capture.Groups[1].Value; $Inner = $Capture.Groups[2].Value
                $Pattern = '(?m)^    return [^\r\n]+;'
                $Replacement = [regex]::Match($Body, $Pattern).Value.Replace($Inner, $Outer)
                $ExpectedFailure = 'stdout mismatch'
            }
            'unprotected-while' {
                $Pattern = 'while \(1\) \{\r?\n        if \(!\(flag\)\) \{\r?\n            break;\r?\n        \}'
                $Replacement = 'while (flag) {'
                $ExpectedFailure = 'protected while mismatch'
            }
            'shared-recursion' {
                $Capture = [regex]::Match($Body, 'return (cytlus_temp\d+) = cf_index\(n\)')
                if (-not $Capture.Success) { throw 'recursive mutation capture boundary missing' }
                $Pattern = '(?m)^    i32 ' + $Capture.Groups[1].Value + ';'
                $Replacement = '    static i32 ' + $Capture.Groups[1].Value + ';'
                $ExpectedFailure = 'recursive capture storage mismatch'
            }
        }
        $Count = [regex]::Matches($Body, $Pattern).Count
        if ($Count -ne 1) { throw "mutation replacement boundary mismatch: $Name count=$Count" }
        $ChangedBody = [regex]::Replace($Body, $Pattern, $Replacement)
        $Mutation = $Traced.Replace($Body, $ChangedBody)
        if ($Mutation -ceq $Traced) { throw "mutation had no effect: $Name" }
        $GeneratedPath = Join-Path $Directory "$Name.generated.c"
        [IO.File]::WriteAllText($GeneratedPath, $Mutation, $Utf8)
        $CPath = Join-Path $Directory "$Name.c"
        [IO.File]::WriteAllText($CPath, $Harness[0] + $Mutation + $Harness[1], $Utf8)
        $Exe = Join-Path $Directory "$Name$Suffix"
        $Build = Invoke-MutationCommand "$Name-build" $Compiler @("-std=$Standard", "-$Opt", '-pedantic-errors', '-Werror=parentheses', $CPath, '-o', $Exe)
        if ($Build.ExitCode -ne 0) { throw "mutation did not compile: $Name stderr=$($Build.StderrText)" }
        $Result = Invoke-MutationCommand "$Name-run" $Exe @($CaseId)
        # Match the central oracle: normalize only the platform newline for
        # comparisons, and preserve the raw result and captured logs as evidence.
        $Stdout = $Result.StdoutText.Replace("`r`n", "`n")
        $Oracle = @($Oracles | Where-Object id -CEQ $CaseId)
        if ($Oracle.Count -ne 1) { throw "mutation oracle boundary missing: $CaseId" }
        if ($Name -ceq 'unprotected-while') {
            # This finite execution intentionally still agrees with its oracle.
            # Only the structural oracle can reliably reject this regression.
            Assert-OrderObservation $Result $Oracle[0]
            Assert-Rejected "mutation $Name" { Assert-OrderStructure $Mutation } $ExpectedFailure
        } elseif ($Name -ceq 'shared-recursion') {
            # C may read the first argument before entering the recursive second
            # argument (Clang: 31), or after it (GCC: 21). Reject shared storage
            # structurally in both cases instead of relying on C argument order.
            if ($Result.ExitCode -ne 0 -or $Result.StderrText -cne $Oracle[0].trace -or
                $Stdout -cnotin @("21`n", "31`n")) { throw 'unexpected shared-recursion mutation result' }
            Assert-Rejected "mutation $Name" { Assert-OrderStructure $Mutation } $ExpectedFailure
            if ($Stdout -ceq "21`n") {
                Assert-Rejected 'shared recursion value corruption' { Assert-OrderObservation $Result $Oracle[0] } 'stdout mismatch'
            }
        } else {
            Assert-OrderStructure $Mutation
            Assert-Rejected "mutation $Name" { Assert-OrderObservation $Result $Oracle[0] } $ExpectedFailure
        }
        if ($Name -ceq 'slot-collision' -and ($Stdout -cne "13`n" -or $Result.StderrText -cne $Oracle[0].trace)) {
            throw 'slot collision must retain the trace and corrupt only the completed value: 12 -> 13'
        }
        $Records.Add([ordered]@{ name = $Name; function = $Function; case = $CaseId; replacements = $Count;
            rejectedBy = $ExpectedFailure; oracle = $Oracle[0]; result = $Result;
            originalHash = (Get-FileHash -LiteralPath $Positive.generated.path).Hash;
            instrumentedHash = (Get-FileHash -LiteralPath $Positive.instrumented.path).Hash;
            generatedHash = (Get-FileHash -LiteralPath $GeneratedPath).Hash;
            sourceHash = (Get-FileHash -LiteralPath $CPath).Hash;
            binaryHash = (Get-FileHash -LiteralPath $Exe).Hash })
        Save-MutationJson 'mutations.json' @($Records.ToArray())
    }
    Save-MutationJson 'helper-hash.json' @{ sha256 = (Get-FileHash -LiteralPath (Join-Path $Directory 'mutation-helper.ps1')).Hash }
}
