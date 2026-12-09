param([string]$RecordDirectory = '')
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$Root = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$Logs = if ($RecordDirectory) { [IO.Path]::GetFullPath($RecordDirectory) } else {
    Join-Path $Root "target/test-logs/tagged-unions/contracts-$([guid]::NewGuid().ToString('N'))"
}
$null = [IO.Directory]::CreateDirectory($Logs)
. "$PSScriptRoot/run_matrix.ps1" -LibraryOnly
Import-Module "$Root/tests/test_support/CapturedCommand.psm1" -Force
$Checks = [Collections.Generic.List[object]]::new()
function Check([bool]$Condition, [string]$Name) {
    $Checks.Add(@{ name = $Name; passed = $Condition })
    if (-not $Condition) { throw $Name }
}
function Reject([scriptblock]$Action, [string]$Name) {
    $rejected = $false
    try { $null = & $Action } catch { $rejected = $true }
    Check $rejected $Name
}
try {
    $Lanes = @(Get-TaggedLanes)
    Check ($Lanes.Count -eq 32) 'all 32 lanes exist'
    Check (@($Lanes.Name | Select-Object -Unique).Count -eq 32) 'lane identities are unique'
    Reject { Get-TaggedLanes -Compiler 'unknown' } 'unknown compiler rejected'
    $Case = [pscustomobject]@{ id = 'probe'; function = 'tu_probe'; value = '0'; expect = '7'; trace = '1;2' }
    function GoodResult {
        [pscustomobject]@{ Started = $true; StartError = $null; TimedOut = $false; ExitCode = 0;
            StdoutText = "1$([char]10)2$([char]10)7$([char]10)"; StderrText = '' }
    }
    Check (Test-TaggedResult (GoodResult) $Case 'hosted') 'fixed value and trace accepted'
    foreach ($scenario in @('start', 'capture', 'timeout', 'exit', 'stdout', 'stderr')) {
        $result = GoodResult
        switch ($scenario) {
            'start' { $result.Started = $false }
            'capture' { $result.StartError = 'capture boundary failed' }
            'timeout' { $result.TimedOut = $true }
            'exit' { $result.ExitCode = 7 }
            'stdout' { $result.StdoutText = "2$([char]10)1$([char]10)7$([char]10)" }
            'stderr' { $result.StderrText = 'unexpected diagnostic' }
        }
        Check (-not (Test-TaggedResult $result $Case 'hosted')) "$scenario rejected"
    }
    $trap = $Case.PSObject.Copy(); $trap.expect = 'trap'; $trap.trace = ''
    foreach ($profile in @('hosted', 'freestanding')) {
        $result = GoodResult
        $result.ExitCode = if ($profile -eq 'hosted') { 43 } else { 42 }
        $result.StdoutText = if ($profile -eq 'hosted') { "CYTLUS_ABORT$([char]10)" } else { "CYTLUS_TRAP_HANDLER$([char]10)" }
        Check (Test-TaggedResult $result $trap $profile) "$profile trap marker accepted"
        $result.ExitCode = 1
        Check (-not (Test-TaggedResult $result $trap $profile)) "$profile crash rejected"
    }
    $Records = @(foreach ($lane in $Lanes) {
        [pscustomobject]@{ name = $lane.Name; cases = @([pscustomobject]@{ id = $Case.id; passed = $true; result = (GoodResult) }) }
    })
    Assert-TaggedCoverage $Records $Lanes @($Case)
    Check $true 'complete evidence accepted'
    Reject { Assert-TaggedCoverage @() $Lanes @($Case) } 'empty matrix rejected'
    Reject { Assert-TaggedCoverage $Records[1..31] $Lanes @($Case) } 'missing lane rejected'
    $duplicate = @($Records); $duplicate[31] = $Records[0]
    Reject { Assert-TaggedCoverage $duplicate $Lanes @($Case) } 'duplicate lane rejected'
    $Records[0].cases = @()
    Reject { Assert-TaggedCoverage $Records $Lanes @($Case) } 'missing case rejected'
    $Records[0].cases = @([pscustomobject]@{ id = $Case.id; passed = $true; result = (GoodResult) })
    $Records[0].cases[0].result.TimedOut = $true
    Reject { Assert-TaggedCoverage $Records $Lanes @($Case) } 'lying PASS for timeout rejected'
    $Records[0].cases[0].result = GoodResult
    $Records[0].cases[0].passed = 'true'
    Reject { Assert-TaggedCoverage $Records $Lanes @($Case) } 'nonboolean PASS rejected'

    $oracle = Join-Path $Logs 'oracle.csv'
    $valid = "id,function,value,expect,trace$([char]10)probe,tu_probe,0,7,1;2$([char]10)"
    [IO.File]::WriteAllText($oracle, $valid)
    Check (@(Read-TaggedOracle $oracle 1).Count -eq 1) 'valid oracle accepted'
    foreach ($bad in @('', $valid.Replace('id,function', 'wrong,function'),
            $valid.Replace(',0,7,', ',not_integer,7,'), $valid.Replace(',7,', ',unknown,'),
            $valid.Replace('1;2', '1;;2'), ($valid + "probe,tu_probe,0,7,1;2$([char]10)"),
            $valid.Replace('probe,tu_probe', '../probe,tu_probe'))) {
        [IO.File]::WriteAllText($oracle, $bad)
        Reject { Read-TaggedOracle $oracle 1 } 'broken oracle rejected'
    }
    [IO.File]::WriteAllText($oracle, $valid)
    Reject { Read-TaggedOracle $oracle 2 } 'oracle case omission rejected'
    $absent = Invoke-CapturedCommand -Name 'actual-start-failure' -FilePath "$Logs/no-such-executable" -ArgumentList @() -WorkingDirectory $Root -LogDirectory $Logs
    Check (-not (Test-TaggedResult $absent $Case 'hosted')) 'actual start failure rejected'
    $timeout = Invoke-CapturedCommand -Name 'actual-timeout' -FilePath (Get-Process -Id $PID).Path -ArgumentList @('-NoProfile', '-Command', 'Start-Sleep -Seconds 10') -WorkingDirectory $Root -LogDirectory $Logs -TimeoutMilliseconds 250
    Check ($timeout.TimedOut -and -not (Test-TaggedResult $timeout $Case 'hosted')) 'actual timeout rejected'
    $failed = Invoke-CapturedCommand -Name 'actual-exit' -FilePath (Get-Process -Id $PID).Path -ArgumentList @('-NoProfile', '-Command', 'exit 7') -WorkingDirectory $Root -LogDirectory $Logs
    Check ($failed.ExitCode -eq 7 -and -not (Test-TaggedResult $failed $Case 'hosted')) 'actual failed process rejected'
    @{ failed = 0; checks = $Checks } | ConvertTo-Json -Depth 8 | Set-Content "$Logs/contracts.json" -Encoding utf8
    Write-Host "PASS tagged-unions runner contracts checks=$($Checks.Count) logs=$Logs"
} catch {
    @{ failed = 1; error = $_.Exception.Message; checks = $Checks } | ConvertTo-Json -Depth 8 | Set-Content "$Logs/contracts.json" -Encoding utf8
    Write-Error $_
    exit 1
}
