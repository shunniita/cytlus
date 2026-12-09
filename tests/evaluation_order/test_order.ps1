param(
    [ValidateSet('gcc', 'clang')][string]$Compiler = 'gcc',
    [ValidateSet('c99', 'c11', 'c17', 'c23')][string]$Standard = 'c11',
    [ValidateSet('O0', 'O2')][string]$Opt = 'O2',
    [switch]$UnitOnly,
    [string]$RecordDirectory = ''
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$TestDirectory = $PSScriptRoot
$Root = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$SelectedCompiler = $Compiler
$SelectedStandard = $Standard
$SelectedOpt = $Opt
$SelectedRecordDirectory = $RecordDirectory
. "$PSScriptRoot/run_order.ps1"
$Compiler = $SelectedCompiler
$Standard = $SelectedStandard
$Opt = $SelectedOpt
$Logs = if ($SelectedRecordDirectory) { [IO.Path]::GetFullPath($SelectedRecordDirectory) } else {
    Join-Path $Root "target/test-logs/evaluation-order/contracts-$([DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ'))-$PID"
}
$null = New-Item -ItemType Directory -Force $Logs
$script:Checks = 0
function Assert-Rejected([string]$Name, [scriptblock]$Action, [string]$Message) {
    $Rejected = $false
    try { & $Action } catch {
        if ($_.Exception.Message -notlike "*$Message*") { throw "$Name failed for an unintended reason: $_" }
        $Rejected = $true
    }
    if (-not $Rejected) { throw "$Name was accepted" }
    $script:Checks++
    Write-Output "PASS $Name"
}
function New-Observation([string]$Trace = '@S', [bool]$TimedOut = $true, [int]$ExitCode = -1, [string]$Stdout = '') {
    [pscustomobject]@{ Started = $true; StartError = $null; TimedOut = $TimedOut; ExitCode = $ExitCode; StdoutText = $Stdout; StderrText = $Trace }
}
$TimeoutOracle = [pscustomobject]@{ id = 'spin-first'; status = 'timeout'; expected = ''; trace = '@S'; entry = 'S' }
foreach ($Budgets in @(@{ spin = 500; process = 10000 }, @{ spin = 300; process = 2000 })) {
    foreach ($Status in @('ok', 'trap', 'timeout')) {
        $Expected = if ($Status -ceq 'timeout') { $Budgets.spin } else { $Budgets.process }
        $Actual = Get-OrderCaseTimeoutMilliseconds $Status $Budgets.spin $Budgets.process
        if ($Actual -ne $Expected) { throw "wrong $Status deadline: expected=$Expected actual=$Actual" }
        $script:Checks++
        Write-Output "PASS $Status deadline spin=$($Budgets.spin) process=$($Budgets.process)"
    }
}
Assert-OrderObservation (New-Observation) $TimeoutOracle
Assert-Rejected 'bare timeout' { Assert-OrderObservation (New-Observation '') $TimeoutOracle } 'trace mismatch'
Assert-Rejected 'driver-only timeout' { Assert-OrderObservation (New-Observation '@') $TimeoutOracle } 'trace mismatch'
Assert-Rejected 'success instead of timeout' { Assert-OrderObservation (New-Observation '@S' $false 0) $TimeoutOracle } 'status mismatch'
Assert-Rejected 'timeout with unexpected stdout' { Assert-OrderObservation (New-Observation '@S' $true -1 'unexpected') $TimeoutOracle } 'stdout mismatch'
$OkOracle = [pscustomobject]@{ id = 'success'; status = 'ok'; expected = '42'; trace = '@LRFC'; entry = '' }
Assert-OrderObservation (New-Observation '@LRFC' $false 0 "42`n") $OkOracle
Assert-OrderObservation (New-Observation '@LRFC' $false 0 "42`r`n") $OkOracle
foreach ($Invalid in @("42`r", " 42`n", "42 `r`n", "42`r`nextra`r`n", "43`r`n")) {
    Assert-Rejected 'invalid success stdout' { Assert-OrderObservation (New-Observation '@LRFC' $false 0 $Invalid) $OkOracle } 'stdout mismatch'
}
Assert-Rejected 'wrong value' { Assert-OrderObservation (New-Observation '@LRFC' $false 0 "43`n") $OkOracle } 'stdout mismatch'
Assert-Rejected 'duplicate entry' { Assert-OrderObservation (New-Observation '@LLRFC' $false 0 "42`n") $OkOracle } 'trace mismatch'
Assert-Rejected 'reverse entries' { Assert-OrderObservation (New-Observation '@RLFC' $false 0 "42`n") $OkOracle } 'trace mismatch'
Assert-Rejected 'extra whitespace' { Assert-OrderObservation (New-Observation '@LRFC ' $false 0 "42`n") $OkOracle } 'trace mismatch'
$TrapOracle = [pscustomobject]@{ id = 'trap-first'; status = 'trap'; expected = ''; trace = '@B'; entry = '' }
Assert-OrderObservation (New-Observation '@B' $false 134) $TrapOracle
Assert-Rejected 'timeout instead of trap' { Assert-OrderObservation (New-Observation '@B') $TrapOracle } 'status mismatch'
foreach ($Mode in @('trace', 'original')) {
    $Trace = if ($Mode -ceq 'trace') { '@B' } else { '@' }
    foreach ($Exit in @(-1, 134)) {
        Assert-Rejected "$Mode trap timeout exit=$Exit" {
            Assert-OrderObservation (New-Observation $Trace $true $Exit) $TrapOracle $Mode
        } 'expected=trap actual=timeout'
    }
}
Assert-Rejected 'success trace does not excuse timeout' {
    Assert-OrderObservation (New-Observation '@LRFC' $true 0 "42`n") $OkOracle
} 'expected=ok actual=timeout'
Assert-Rejected 'trap continued' { Assert-OrderObservation (New-Observation '@BC' $false 134) $TrapOracle } 'trace mismatch'
Assert-Rejected 'start failed' { $r = New-Observation; $r.Started = $false; Assert-OrderObservation $r $TimeoutOracle } 'boundary failure'
Assert-Rejected 'capture failed' { $r = New-Observation; $r.StartError = 'log write failed'; Assert-OrderObservation $r $TimeoutOracle } 'boundary failure'
Assert-Rejected 'sentinel exit is not a trap' { Assert-OrderObservation (New-Observation '@B' $false -1) $TrapOracle } 'boundary failure'
Assert-Rejected 'unpaired original timeout' { Assert-OrderObservation (New-Observation '@') $TimeoutOracle 'original' } 'paired trace'
Assert-OrderObservation (New-Observation '@') $TimeoutOracle 'original' (New-Observation)
Assert-Rejected 'original paired with bare timeout' { Assert-OrderObservation (New-Observation '@') $TimeoutOracle 'original' (New-Observation '') } 'trace mismatch'
Assert-Rejected 'timeout oracle has no entry' {
    $Bad = [pscustomobject]@{ id = 'spin-first'; status = 'timeout'; expected = ''; trace = '@S'; entry = '' }
    Assert-OrderObservation (New-Observation) $Bad
} 'requires a generated-function entry'
$Signatures = "i32 order_left(void);`r`n" + (((Get-OrderEntries).Keys | ForEach-Object { "i32 $_(void) {`r`n}`r`n" }) -join '')
$Plan = @(Get-OrderInsertionPlan $Signatures)
$Traced = Add-OrderEntryTrace $Signatures $Plan
$Restored = [regex]::Replace($Traced, "\n    order_trace\('[A-Z]'\);", '')
if ($Plan.Count -ne (Get-OrderEntries).Count -or @($Plan | Where-Object actual -ne 1).Count -or $Restored -cne $Signatures) { throw 'entry-only insertion changed original text' }
Assert-Rejected 'missing insertion' {
    $Missing = $Signatures.Replace('order_left', 'renamed_left')
    Add-OrderEntryTrace $Missing @(Get-OrderInsertionPlan $Missing)
} 'insertion count mismatch'
Assert-Rejected 'duplicate insertion' {
    $Duplicate = $Signatures + "i32 order_left(void) {`n}`n"
    Add-OrderEntryTrace $Duplicate @(Get-OrderInsertionPlan $Duplicate)
} 'insertion count mismatch'
Assert-Rejected 'stale insertion plan' { Add-OrderEntryTrace ($Signatures.Replace('order_left', 'renamed_left')) $Plan } 'insertion count mismatch'
Assert-Rejected 'empty insertion plan' { Add-OrderEntryTrace $Signatures @() } 'insertion plan empty'
$Canonical = @(Read-OrderOracles "$TestDirectory/order_oracles.csv")
$InvalidOracle = Join-Path $Logs 'invalid-oracle.csv'
$BadRows = @(Import-Csv -LiteralPath "$TestDirectory/order_oracles.csv")
$BadRows[0].trace = '@RLFC'
$BadRows | Export-Csv -LiteralPath $InvalidOracle
Assert-Rejected 'weakened fixed oracle' { Read-OrderOracles $InvalidOracle } 'differs from fixed expectations'
$DuplicateOracle = Join-Path $Logs 'duplicate-oracle.csv'
@($Canonical + $Canonical[0]) | Export-Csv -LiteralPath $DuplicateOracle
Assert-Rejected 'duplicate oracle id' { Read-OrderOracles $DuplicateOracle } 'id invalid or duplicate'
$EmptyOracle = Join-Path $Logs 'empty-oracle.csv'
[IO.File]::WriteAllText($EmptyOracle, '"id","status","expected","trace","entry"' + "`n")
Assert-Rejected 'empty oracle' { Read-OrderOracles $EmptyOracle } 'oracle is empty'
$UnknownOracle = Join-Path $Logs 'unknown-status.csv'
$BadRows = @(Import-Csv -LiteralPath "$TestDirectory/order_oracles.csv")
$BadRows[0].status = 'anything'
$BadRows | Export-Csv -LiteralPath $UnknownOracle
Assert-Rejected 'unknown oracle status' { Read-OrderOracles $UnknownOracle } 'status or trace invalid'
$EntryOracle = Join-Path $Logs 'empty-entry.csv'
$BadRows = @(Import-Csv -LiteralPath "$TestDirectory/order_oracles.csv")
$BadRows[2].entry = ''
$BadRows | Export-Csv -LiteralPath $EntryOracle
Assert-Rejected 'empty timeout oracle entry' { Read-OrderOracles $EntryOracle } 'timeout entry invalid'

$UnitStdout = Join-Path $Logs 'captured.stdout.log'
$UnitStderr = Join-Path $Logs 'captured.stderr.log'
[IO.File]::WriteAllText($UnitStdout, '')
[IO.File]::WriteAllText($UnitStderr, '@S')
$Captured = [pscustomobject]@{ Name = 'unit'; Started = $true; StartError = $null;
    StdoutPath = $UnitStdout; StderrPath = $UnitStderr; StdoutText = ''; StderrText = '@S' }
Assert-OrderCapturedResult $Captured
Assert-Rejected 'missing captured log' {
    $Missing = $Captured.PSObject.Copy(); $Missing.StderrPath = Join-Path $Logs 'absent.log'
    Assert-OrderCapturedResult $Missing
} 'boundary failure'
Assert-Rejected 'incomplete captured log' {
    $Incomplete = $Captured.PSObject.Copy(); $Incomplete.StderrText = '@ST'
    Assert-OrderCapturedResult $Incomplete
} 'log content mismatch'

if (-not $UnitOnly) {
    Import-Module ([WildcardPattern]::Escape("$TestDirectory/../test_support/CapturedCommand.psm1")) -Force
    Import-Module ([WildcardPattern]::Escape("$TestDirectory/../test_support/CargoArtifact.psm1")) -Force
    function Invoke-RunnerCheck([string]$Name, [string[]]$Extra, [string]$ExpectedFailure = '', [string]$DeclaredCompiler = $Compiler) {
        $Directory = Join-Path $Logs $Name
        $Arguments = @('-NoProfile', '-File', "$TestDirectory/run_order.ps1", '-Compiler', $DeclaredCompiler,
            '-Standard', $Standard, '-Opt', $Opt, '-NonterminationTimeoutMilliseconds', '500', '-RecordDirectory', $Directory) + $Extra
        $Result = Invoke-CapturedCommand -Name $Name -FilePath 'pwsh' -ArgumentList $Arguments -WorkingDirectory $Root -LogDirectory $Logs -TimeoutMilliseconds 240000
        [IO.File]::WriteAllText((Join-Path $Logs "$Name.command.json"), (@{
            executable = 'pwsh'; arguments = $Arguments; workingDirectory = $Root; result = $Result
        } | ConvertTo-Json -Depth 20))
        if (-not $Result.Started -or $Result.StartError -or $Result.TimedOut) { throw "runner $Name boundary failure: $($Result.StartError)" }
        $Record = Get-Content -LiteralPath (Join-Path $Directory 'record.json') -Raw | ConvertFrom-Json
        if ($ExpectedFailure) {
            if ($Result.ExitCode -eq 0 -or $Record.outcome -cne 'failed' -or $Record.failure -notlike "*$ExpectedFailure*") {
                throw "runner $Name did not reject intended boundary: exit=$($Result.ExitCode) failure=$($Record.failure) stderr=$($Result.StderrText)"
            }
        } elseif ($Result.ExitCode -ne 0 -or $Record.outcome -cne 'passed') { throw "runner $Name failed: $($Result.StderrText)" }
        $script:Checks++
        Write-Host "PASS runner $Name exit=$($Result.ExitCode) logs=$Directory"
        $Record
    }
    $Positive = Invoke-RunnerCheck 'positive' @()
    $BuildCommand = $Positive.commands | Where-Object name -CEQ 'cargo-build'
    $GenerationCommand = $Positive.commands | Where-Object name -CEQ 'generate'
    $BuiltCompiler = Get-CytlusCargoExecutable $BuildCommand.result.StdoutText
    if ($Positive.cytlusc.path -cne $BuiltCompiler -or $GenerationCommand.executable -cne $BuiltCompiler) { throw 'generated C must come from the recorded Cargo executable' }
    if ($Positive.cases.Count -ne (2 * $Canonical.Count) -or @($Positive.cases | Where-Object passed -ne $true).Count -or
        $Positive.insertions.Count -ne (Get-OrderEntries).Count -or @($Positive.insertions | Where-Object actual -ne 1).Count) { throw 'positive evidence incomplete' }
    if ($Positive.timeoutMilliseconds -ne 500 -or $Positive.processTimeoutMilliseconds -ne 10000) { throw 'runner deadline settings mismatch' }
    foreach ($Case in $Positive.cases) {
        $Command = @($Positive.commands | Where-Object name -CEQ "$($Case.mode)-$($Case.id)")
        $Expected = if ($Case.expected.status -ceq 'timeout') { 500 } else { 10000 }
        if ($Command.Count -ne 1 -or $Command[0].timeoutMilliseconds -ne $Expected) { throw 'runner case deadline mismatch' }
    }
    foreach ($InputFile in $Positive.inputs) {
        if ((Get-FileHash -LiteralPath $InputFile.artifact.path).Hash -cne $InputFile.artifact.sha256) { throw 'input evidence hash mismatch' }
    }
    if ($Positive.binaries.Count -ne 2 -or $Positive.sources.Count -ne 2 -or
        (($Positive.binaries.mode | Sort-Object) -join ',') -cne 'original,trace') { throw 'binary/source evidence incomplete' }
    foreach ($Artifact in @($Positive.generated, $Positive.instrumented, $Positive.cytlusc) + @($Positive.binaries.artifact) + @($Positive.sources.artifact)) {
        if ((Get-FileHash -LiteralPath $Artifact.path).Hash -cne $Artifact.sha256) { throw 'generated evidence hash mismatch' }
    }
    $GeneratedText = [IO.File]::ReadAllText($Positive.generated.path)
    $TraceText = [IO.File]::ReadAllText($Positive.instrumented.path)
    if ([regex]::Replace($TraceText, "\n    order_trace\('[A-Z]'\);", '') -cne $GeneratedText) { throw 'generated expressions changed by instrumentation' }
    foreach ($Command in $Positive.commands) {
        if (-not (Test-Path -LiteralPath $Command.result.StdoutPath) -or -not (Test-Path -LiteralPath $Command.result.StderrPath)) { throw 'captured logs absent' }
        if ([IO.File]::ReadAllText($Command.result.StdoutPath) -cne $Command.result.StdoutText -or
            [IO.File]::ReadAllText($Command.result.StderrPath) -cne $Command.result.StderrText) { throw 'captured logs incomplete' }
    }
    Assert-OrderStructure $GeneratedText
    . "$TestDirectory/order_mutations.ps1"
    Test-OrderMutations $Positive $Canonical $Compiler $Standard $Opt $Logs
    # Replay real generated-C mutation artifacts through the actual helper. Only
    # stdout is synthesized: these are host-newline contracts, not Windows runs.
    function Test-MutationOutputContract {
        $SavedDirectory = Join-Path $Logs 'mutations'
        $ReplayDirectory = Join-Path $Logs 'mutation-output-contracts'
        $null = New-Item -ItemType Directory -Force $ReplayDirectory
        $SavedCommands = @{}
        foreach ($Path in Get-ChildItem -LiteralPath $SavedDirectory -Filter '*.command.json') {
            $SavedCommands[$Path.BaseName.Replace('.command', '')] = Get-Content -LiteralPath $Path.FullName -Raw | ConvertFrom-Json
        }
        function Invoke-CapturedCommand {
            param($Name, $FilePath, $ArgumentList, $WorkingDirectory, $LogDirectory, $TimeoutMilliseconds)
            $Saved = $SavedCommands[$Name]
            $Result = $Saved.result.PSObject.Copy()
            if ($Name.EndsWith('-build')) {
                # Hash the original real binary; never compile or run a fake one.
                [IO.File]::Copy($Saved.arguments[-1], $ArgumentList[-1])
            }
            if ($Outputs.ContainsKey($Name)) { $Result.StdoutText = $Outputs[$Name] }
            $Result.StdoutPath = Join-Path $LogDirectory "$Name.stdout.log"
            $Result.StderrPath = Join-Path $LogDirectory "$Name.stderr.log"
            [IO.File]::WriteAllText($Result.StdoutPath, $Result.StdoutText)
            [IO.File]::WriteAllText($Result.StderrPath, $Result.StderrText)
            $Result
        }
        $Scenarios = @(
            @{ name = 'lf-21'; slot = "13`n"; recursive = "21`n"; checks = 7 },
            @{ name = 'lf-31'; slot = "13`n"; recursive = "31`n"; checks = 6 },
            @{ name = 'slot-crlf'; slot = "13`r`n"; recursive = "21`n"; checks = 7 },
            @{ name = 'recursive-21-crlf'; slot = "13`n"; recursive = "21`r`n"; checks = 7 },
            @{ name = 'recursive-31-crlf'; slot = "13`n"; recursive = "31`r`n"; checks = 6 }
        )
        foreach ($Target in @('slot', 'recursive-21', 'recursive-31')) {
            $Value = if ($Target -ceq 'slot') { '13' } elseif ($Target -ceq 'recursive-21') { '21' } else { '31' }
            foreach ($Invalid in @(
                @{ name = 'bare-cr'; text = "$Value`r" },
                @{ name = 'leading-space'; text = " $Value`n" },
                @{ name = 'trailing-space'; text = "$Value `r`n" },
                @{ name = 'extra-line'; text = "$Value`r`nextra`r`n" },
                @{ name = 'wrong-value'; text = "99`r`n" }
            )) {
                $Scenario = @{ name = "$Target-$($Invalid.name)"; slot = "13`n"; recursive = "21`n" }
                if ($Target -ceq 'slot') {
                    $Scenario.slot = $Invalid.text
                    $Scenario.failure = 'slot collision must retain the trace and corrupt only the completed value: 12 -> 13'
                } else {
                    $Scenario.recursive = $Invalid.text
                    $Scenario.failure = 'unexpected shared-recursion mutation result'
                }
                $Scenarios += $Scenario
            }
        }
        $Records = [Collections.Generic.List[object]]::new()
        foreach ($Scenario in $Scenarios) {
            $Folder = Join-Path $ReplayDirectory $Scenario.name
            $null = New-Item -ItemType Directory -Force $Folder
            $Outputs = @{ 'slot-collision-run' = $Scenario.slot; 'shared-recursion-run' = $Scenario.recursive }
            $Before = $script:Checks
            $Failure = ''
            try { Test-OrderMutations $Positive $Canonical $Compiler $Standard $Opt $Folder } catch { $Failure = $_.Exception.Message }
            $ActualChecks = $script:Checks - $Before
            $ExpectedFailure = if ($Scenario.ContainsKey('failure')) { $Scenario.failure } else { '' }
            $Passed = $Failure -ceq $ExpectedFailure
            if (-not $ExpectedFailure -and $ActualChecks -ne $Scenario.checks) { $Passed = $false }
            # The helper's JSON and captured logs must retain the raw synthesized
            # bytes, even when its comparison accepts a CRLF representation.
            foreach ($Name in $Outputs.Keys) {
                $CommandPath = Join-Path $Folder "mutations/$Name.command.json"
                if (Test-Path -LiteralPath $CommandPath) {
                    $Recorded = Get-Content -LiteralPath $CommandPath -Raw | ConvertFrom-Json
                    Assert-OrderCapturedResult $Recorded.result
                    if ($Recorded.result.StdoutText -cne $Outputs[$Name]) { throw 'mutation replay changed raw command stdout' }
                } elseif (-not $Failure) { throw 'mutation replay command missing' }
            }
            if (-not $Failure) {
                $Mutations = @(Get-Content -LiteralPath (Join-Path $Folder 'mutations/mutations.json') -Raw | ConvertFrom-Json)
                if ($Mutations.Count -ne 6) { throw 'mutation replay evidence incomplete' }
                foreach ($Mutation in $Mutations | Where-Object name -CIn @('slot-collision', 'shared-recursion')) {
                    if ($Mutation.result.StdoutText -cne $Outputs["$($Mutation.name)-run"]) { throw 'mutation replay changed raw result stdout' }
                    if ($Mutation.name -ceq 'shared-recursion' -and $Scenario.checks -eq 6) {
                        Assert-OrderObservation $Mutation.result (@($Canonical | Where-Object id -CEQ 'recursive')[0])
                    }
                }
            }
            $Records.Add([ordered]@{ name = $Scenario.name; passed = $Passed; expectedFailure = $ExpectedFailure;
                actualFailure = $Failure; mutationChecks = $ActualChecks; stdout = $Outputs; logs = $Folder })
            [IO.File]::WriteAllText((Join-Path $ReplayDirectory 'results.json'), (@{
                scope = 'Synthetic stdout replay of real generated-C mutation artifacts; not Windows execution'
                cases = @($Records.ToArray())
            } | ConvertTo-Json -Depth 20) + "`n")
            if ($Passed) { $script:Checks++; Write-Output "PASS mutation output $($Scenario.name)" }
        }
        $Failed = @($Records | Where-Object passed -ne $true)
        if ($Failed.Count) { throw "mutation output contracts failed: $($Failed.name -join ', ')" }
    }
    Test-MutationOutputContract
    $OriginalFixture = [IO.File]::ReadAllText("$TestDirectory/order.cyt")
    $HangingFixture = Join-Path $Logs 'hanging-trap.cyt'
    [IO.File]::WriteAllText($HangingFixture, $OriginalFixture.Replace('fn order_boom() -> i32 {', 'fn order_boom() -> i32 { while true {}'))
    $Hanging = Invoke-RunnerCheck 'hanging-trap' @('-FixturePath', $HangingFixture) 'expected=trap actual=timeout'
    $Trap = @($Hanging.cases | Where-Object id -CEQ 'trap-first')
    if ($Trap.Count -ne 1 -or $Trap[0].passed -or -not $Trap[0].result.TimedOut -or
        $Trap[0].result.StderrText -cne '@B' -or $Trap[0].result.StdoutText -cne '') { throw 'hanging trap evidence incomplete' }
    $MismatchFixture = Join-Path $Logs 'wrong-value.cyt'
    [IO.File]::WriteAllText($MismatchFixture, $OriginalFixture.Replace('return 20;', 'return 21;'))
    $null = Invoke-RunnerCheck 'mismatch' @('-FixturePath', $MismatchFixture) 'stdout mismatch'
    $MissingFixture = Join-Path $Logs 'missing-entry.cyt'
    [IO.File]::WriteAllText($MissingFixture, $OriginalFixture.Replace('order_left', 'renamed_left'))
    $Missing = Invoke-RunnerCheck 'missing-insertion' @('-FixturePath', $MissingFixture) 'insertion count mismatch'
    if (@($Missing.insertions | Where-Object actual -eq 0).Count -ne 1) { throw 'missing insertion count was not retained' }
    $null = Invoke-RunnerCheck 'invalid-oracle' @('-OraclePath', $InvalidOracle) 'differs from fixed expectations'
    $null = Invoke-RunnerCheck 'missing-compiler' @('-CompilerExecutable', (Join-Path $Logs 'absent-compiler')) 'command boundary failure'
    $OtherFamily = if ($Compiler -eq 'gcc') { 'clang' } else { 'gcc' }
    $null = Invoke-RunnerCheck 'wrong-compiler-family' @('-CompilerExecutable', $Compiler) "expected $OtherFamily, observed $($Compiler.ToLowerInvariant())" $OtherFamily
}
[IO.File]::WriteAllText((Join-Path $Logs 'contracts.json'), (@{ outcome = 'passed'; compiler = $Compiler; standard = $Standard; optimization = $Opt; checks = $script:Checks; unitOnly = [bool]$UnitOnly } | ConvertTo-Json))
Write-Output "PASS order harness contracts $Compiler $Standard $Opt checks=$script:Checks logs=$Logs"
