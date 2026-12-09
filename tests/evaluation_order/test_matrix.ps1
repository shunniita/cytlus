param([string]$RecordDirectory = '')
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$Root = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$MatrixPath = Join-Path $PSScriptRoot 'run_matrix.ps1'
$Logs = if ($RecordDirectory) { [IO.Path]::GetFullPath($RecordDirectory) } else {
    Join-Path $Root "target/test-logs/evaluation-order/matrix-contracts-$([guid]::NewGuid().ToString('N'))"
}
$null = [IO.Directory]::CreateDirectory($Logs)
. $MatrixPath -LibraryOnly
$script:Checks = 0
function Check([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw $Message }
    $script:Checks++
}
function Reject([scriptblock]$Action, [string]$Message) {
    $Rejected = $false
    try { $null = & $Action } catch { $Rejected = $true }
    Check $Rejected $Message
}
$Four = @(Get-OrderMatrixLanes @('c11'))
$Sixteen = @(Get-OrderMatrixLanes @('c99', 'c11', 'c17', 'c23'))
Check ($Four.Count -eq 4) 'default matrix must have four lanes'
Check ($Sixteen.Count -eq 16) 'full matrix must have sixteen lanes'
Check ((@($Sixteen.Name | Select-Object -Unique)).Count -eq 16) 'all sixteen lanes must be distinct'
Assert-OrderMatrixLanes $Four @('c11')
Reject { Get-OrderMatrixLanes @() } 'empty standards accepted'
Reject { Get-OrderMatrixLanes @('c11', 'c11') } 'duplicate standard accepted'
Reject { Get-OrderMatrixLanes @('c90') } 'unknown standard accepted'
Reject { Assert-OrderMatrixLanes @() @('c11') } 'empty matrix accepted'
Reject { Assert-OrderMatrixLanes $Four[0..2] @('c11') } 'missing lane accepted'
Reject { Assert-OrderMatrixLanes @($Four[0], $Four[0], $Four[2], $Four[3]) @('c11') } 'duplicate lane accepted'
Reject { Assert-OrderMatrixLanes @($Four[1], $Four[0], $Four[2], $Four[3]) @('c11') } 'out-of-order lane accepted'

# Stand-in evidence is confined to this test. Actual execution always uses test_order.ps1.
function New-ProbeResult($Lane, [string]$Directory) {
    $null = [IO.Directory]::CreateDirectory("$Directory/positive")
    $Checks = if ($Lane.Compiler -ceq 'gcc') { 39 } else { 38 }
    $Text = "PASS order harness contracts $($Lane.Compiler) $($Lane.Standard) $($Lane.Opt) checks=$Checks logs=$Directory`n"
    $Result = [pscustomobject]@{ Started = $true; TimedOut = $false; StartError = $null; ExitCode = 0; DurationMs = 1;
        StdoutText = $Text; StderrText = ''; StdoutPath = "$Directory/stdout.log"; StderrPath = "$Directory/stderr.log" }
    [IO.File]::WriteAllText($Result.StdoutPath, $Text)
    [IO.File]::WriteAllText($Result.StderrPath, '')
    @{ outcome = 'passed'; compiler = $Lane.Compiler; standard = $Lane.Standard; optimization = $Lane.Opt; checks = $Checks; unitOnly = $false } |
        ConvertTo-Json | Set-Content -LiteralPath "$Directory/contracts.json"
    $Cases = @(foreach ($Mode in @('trace', 'original')) { foreach ($Row in (Import-Csv -LiteralPath "$PSScriptRoot/order_oracles.csv")) {
        @{ mode = $Mode; id = $Row.id; passed = $true }
    } })
    $CommandNames = @('compiler-version', 'compiler-family', 'cargo-build', 'generate')
    foreach ($Mode in @('trace', 'original')) {
        $CommandNames += @("build-$Mode", "list-$Mode")
        $CommandNames += @((Import-Csv -LiteralPath "$PSScriptRoot/order_oracles.csv").id | ForEach-Object { "$Mode-$_" })
    }
    $Commands = @(foreach ($Name in $CommandNames) {
        $Captured = $Result.PSObject.Copy()
        $Captured | Add-Member -NotePropertyName Name -NotePropertyValue $Name
        if ($Name -ceq 'compiler-family') {
            $Captured.StdoutPath = "$Directory/compiler-family.stdout.log"
            $Captured.StdoutText = "$($Lane.Compiler)`n"
            [IO.File]::WriteAllText($Captured.StdoutPath, $Captured.StdoutText)
        }
        @{ name = $Name; executable = $Lane.Compiler; result = $Captured }
    })
    @{ outcome = 'passed'; compiler = $Lane.Compiler; standard = $Lane.Standard; optimization = $Lane.Opt;
        cases = $Cases; commands = $Commands } | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath "$Directory/positive/record.json"
    $Result
}
$ProbeIndex = 0
foreach ($Scenario in @('valid-gcc', 'valid-clang', 'failure', 'start', 'capture', 'timeout', 'missing-summary', 'invalid-summary',
    'duplicate-summary', 'zero-checks', 'wrong-lane', 'wrong-path', 'missing-log', 'incomplete-log', 'missing-contract', 'unit-only',
    'empty-cases', 'missing-case', 'duplicate-case', 'failed-case', 'empty-commands', 'missing-command', 'duplicate-command', 'missing-nested-log',
    'wrong-family', 'different-build-compiler')) {
    $ProbeIndex++
    $Lane = if ($Scenario -eq 'valid-clang') { $Four[2] } else { $Four[0] }
    $Directory = Join-Path $Logs "$ProbeIndex-$Scenario"
    $Result = New-ProbeResult $Lane $Directory
    $Contracts = Get-Content -LiteralPath "$Directory/contracts.json" -Raw | ConvertFrom-Json
    $Positive = Get-Content -LiteralPath "$Directory/positive/record.json" -Raw | ConvertFrom-Json
    switch ($Scenario) {
        'failure' { $Result.ExitCode = 7 }
        'start' { $Result.Started = $false }
        'capture' { $Result.StartError = 'capture failed' }
        'timeout' { $Result.TimedOut = $true }
        'missing-summary' { $Result.StdoutText = 'partial progress' }
        'invalid-summary' { $Result.StdoutText = $Result.StdoutText.Replace('checks=39', 'checks=39 trailing') }
        'duplicate-summary' { $Result.StdoutText += $Result.StdoutText }
        'zero-checks' { $Result.StdoutText = $Result.StdoutText.Replace('checks=39', 'checks=0') }
        'wrong-lane' { $Result.StdoutText = $Result.StdoutText.Replace('gcc c11 O0', 'clang c11 O0') }
        'wrong-path' { $Result.StdoutText = $Result.StdoutText.Replace("logs=$Directory", 'logs=elsewhere') }
        'unit-only' { $Contracts.unitOnly = $true }
        'empty-cases' { $Positive.cases = @() }
        'missing-case' { $Positive.cases = @($Positive.cases | Select-Object -Skip 1) }
        'duplicate-case' { $Positive.cases[1] = $Positive.cases[0] }
        'failed-case' { $Positive.cases[0].passed = $false }
        'empty-commands' { $Positive.commands = @() }
        'missing-command' { $Positive.commands = @($Positive.commands | Select-Object -Skip 1) }
        'duplicate-command' { $Positive.commands[1] = $Positive.commands[0] }
        'missing-nested-log' { $Positive.commands[0].result.StdoutPath = "$Directory/absent.log" }
        'wrong-family' {
            $Family = ($Positive.commands | Where-Object name -CEQ 'compiler-family').result
            $Family.StdoutText = "clang`n"
            [IO.File]::WriteAllText($Family.StdoutPath, $Family.StdoutText)
        }
        'different-build-compiler' { ($Positive.commands | Where-Object name -CEQ 'build-original').executable = 'other-cc' }
    }
    [IO.File]::WriteAllText($Result.StdoutPath, $Result.StdoutText)
    $Contracts | ConvertTo-Json | Set-Content -LiteralPath "$Directory/contracts.json"
    $Positive | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath "$Directory/positive/record.json"
    if ($Scenario -eq 'missing-log') { Remove-Item -LiteralPath $Result.StderrPath }
    if ($Scenario -eq 'incomplete-log') { [IO.File]::WriteAllText($Result.StdoutPath, 'truncated') }
    if ($Scenario -eq 'missing-contract') { Remove-Item -LiteralPath "$Directory/contracts.json" }
    if ($Scenario -like 'valid-*') {
        Assert-OrderMatrixLaneResult $Result $Lane $Directory
        Check $true "$Scenario rejected"
    } else {
        Reject { Assert-OrderMatrixLaneResult $Result $Lane $Directory } "$Scenario accepted"
    }
}

# Exercise the real serial dispatcher with a local capture double, not a production switch.
& {
    $script:Seen = [Collections.Generic.List[string]]::new()
    function Invoke-CapturedCommand {
        param($Name, $FilePath, $ArgumentList, $WorkingDirectory, $LogDirectory, $TimeoutMilliseconds)
        $script:Seen.Add($Name)
        $Lane = @($Sixteen | Where-Object Name -ceq $Name)[0]
        Check ($FilePath -eq 'pwsh' -and $ArgumentList -contains (Join-Path $PSScriptRoot 'test_order.ps1')) 'dispatcher must use test_order'
        foreach ($Pair in @(@('-Compiler', $Lane.Compiler), @('-Standard', $Lane.Standard), @('-Opt', $Lane.Opt))) {
            $Index = [Array]::IndexOf($ArgumentList, $Pair[0])
            Check ($Index -ge 0 -and $ArgumentList[$Index + 1] -ceq $Pair[1]) "wrong lane argument $($Pair[0])"
        }
        $Directory = $ArgumentList[[Array]::IndexOf($ArgumentList, '-RecordDirectory') + 1]
        $Result = New-ProbeResult $Lane $Directory
        if ($script:FailSecond -and $script:Seen.Count -eq 2) { $Result.ExitCode = 9; $Result.StderrText = 'failure diagnostic'; [IO.File]::WriteAllText($Result.StderrPath, $Result.StderrText) }
        $Result
    }
    foreach ($Full in @($false, $true)) {
        $script:Seen.Clear()
        $script:FailSecond = -not $Full
        $Standards = if ($Full) { @('c99', 'c11', 'c17', 'c23') } else { @('c11') }
        $Lanes = @(Get-OrderMatrixLanes $Standards)
        $Record = Invoke-OrderMatrix $Lanes $Standards $Root (Join-Path $Logs "dispatch-$Full")
        Check (($script:Seen -join ',') -ceq ($Lanes.Name -join ',')) 'dispatcher skipped, repeated or reordered a lane'
        Check ($Record.Succeeded -eq $Full) 'dispatcher did not aggregate failures'
        Check ($Record.Total -eq $Lanes.Count) 'dispatcher total differs from matrix'
    }
}
# A middle-lane real subprocess failure/timeout must propagate while later lanes still run.
Import-Module ([WildcardPattern]::Escape("$PSScriptRoot/../test_support/CapturedCommand.psm1")) -Force
$ProcessProbe = Join-Path $Logs 'process-probe.ps1'
@'
param([string]$Scenario)
if ($Scenario -eq 'timeout') { Start-Sleep -Seconds 2 }
[Console]::Out.WriteLine('PROCESS_STDOUT_SENTINEL')
[Console]::Error.WriteLine('PROCESS_STDERR_SENTINEL')
switch ($Scenario) {
    'failure' { exit 7 }
    'timeout' { Start-Sleep -Seconds 30 }
    'invalid-summary' { Write-Output 'PASS order harness contracts gcc c11 O2 checks=invalid logs=missing' }
}
exit 0
'@ | Set-Content -LiteralPath $ProcessProbe -Encoding utf8NoBOM
& {
    function Invoke-CapturedCommand {
        param($Name, $FilePath, $ArgumentList, $WorkingDirectory, $LogDirectory, $TimeoutMilliseconds)
        $script:Seen.Add($Name)
        $Lane = @($Four | Where-Object Name -ceq $Name)[0]
        $Directory = $ArgumentList[[Array]::IndexOf($ArgumentList, '-RecordDirectory') + 1]
        if ($script:Seen.Count -ne 2) { return (New-ProbeResult $Lane $Directory) }
        $Executable = if ($script:Scenario -eq 'start') { Join-Path $Logs 'missing-executable' } else { 'pwsh' }
        # Give pwsh the same startup budget in every probe before testing its 30-second stall.
        CapturedCommand\Invoke-CapturedCommand -Name $Name -FilePath $Executable -ArgumentList @('-NoProfile', '-File', $ProcessProbe, '-Scenario', $script:Scenario) -WorkingDirectory $Root -LogDirectory $LogDirectory -TimeoutMilliseconds 10000
    }
    foreach ($script:Scenario in @('failure', 'start', 'timeout', 'missing-summary', 'invalid-summary')) {
        $script:Seen.Clear()
        $Directory = Join-Path $Logs "process-$script:Scenario"
        $Record = Invoke-OrderMatrix $Four @('c11') $Root $Directory
        Check (-not $Record.Succeeded -and $Record.Failed -eq 1 -and $Record.Passed -eq 3) "process $script:Scenario falsely succeeded"
        Check (($script:Seen -join ',') -ceq ($Four.Name -join ',')) "process $script:Scenario stopped later lanes"
        $Saved = Get-Content -LiteralPath "$Directory/matrix.json" -Raw | ConvertFrom-Json
        $Failure = $Saved.lanes[1].result
        Check ([bool]$Saved.complete -and $Saved.lanes.Count -eq 4) 'matrix record incomplete'
        Assert-OrderMatrixLogs $Failure
        switch ($script:Scenario) {
            'failure' { Check ($Failure.ExitCode -eq 7) 'native failure code lost' }
            'start' { Check (-not $Failure.Started) 'native start failure lost' }
            'timeout' { Check ($Failure.TimedOut -and $Failure.StdoutText.Contains('PROCESS_STDOUT_SENTINEL') -and $Failure.StderrText.Contains('PROCESS_STDERR_SENTINEL')) 'mid-process timeout or partial output lost' }
            default { Check ($Failure.ExitCode -eq 0) 'summary probes must fail despite zero exit' }
        }
    }
}
Write-Output "PASS order matrix contracts checks=$script:Checks logs=$Logs"
Write-Output "合計: $script:Checks  PASS: $script:Checks  FAIL: 0  SKIP: 0"
