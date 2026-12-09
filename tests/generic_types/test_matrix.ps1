param([string]$RecordDirectory = '')
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$Root = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$Logs = if ($RecordDirectory) { [IO.Path]::GetFullPath($RecordDirectory, $PWD.ProviderPath) } else {
    Join-Path $Root "target/test-logs/generic-types/contracts-$([guid]::NewGuid().ToString('N'))"
}
$null = [IO.Directory]::CreateDirectory($Logs)
$Checks = [Collections.Generic.List[object]]::new()
function Check([bool]$Condition, [string]$Name) {
    $Checks.Add(@{ name = $Name; passed = $Condition })
    if (-not $Condition) { throw $Name }
}
function Reject([scriptblock]$Action, [string]$Name, [string]$Reason) {
    $message = ''
    try { $null = & $Action } catch { $message = $_.Exception.Message }
    $Checks.Add(@{ name = $Name; passed = ($message -like $Reason); rejection = $message })
    if ($message -notlike $Reason) { throw "$Name expected '$Reason', got '$message'" }
}
try {
    . "$PSScriptRoot/run_matrix.ps1" -LibraryOnly
    Import-Module ([WildcardPattern]::Escape("$Root/tests/test_support/CapturedCommand.psm1")) -Force
    $TuRoot = $Root
    $shell = (Get-Process -Id $PID).Path
    $lanes = @(Get-TaggedLanes)
    Check ($lanes.Count -eq 32 -and @($lanes.Name | Select-Object -Unique).Count -eq 32) '32 distinct lane definitions'
    $probeArea = Join-Path $Logs ([guid]::NewGuid().ToString('N'))
    $probePath = Join-Path $probeArea 'probe[1]'
    $neighbor = Join-Path $probeArea 'probe1'
    $null = [IO.Directory]::CreateDirectory($probePath)
    $null = [IO.Directory]::CreateDirectory($neighbor)
    $neighborRecord = Join-Path $neighbor 'summary.json'
    [IO.File]::WriteAllText($neighborRecord, 'previous independent result')
    $probeTarget = [IO.Path]::Combine($Root, 'target', 'generic types [contract] build')
    $previousTarget = $env:CARGO_TARGET_DIR
    try {
        $env:CARGO_TARGET_DIR = $probeTarget
        $probe = Invoke-TaggedCommand 'probe' $shell @('-NoProfile', '-File', "$PSScriptRoot/run_matrix.ps1",
            '-Compiler', 'GcC', '-Standard', 'C11', '-Optimization', 'o0', '-Profile', 'Hosted', '-Probe', '-RecordDirectory', $probePath) $Logs
    } finally { $env:CARGO_TARGET_DIR = $previousTarget }
    Assert-TaggedCompleted $probe
    $gcc = Get-Content -LiteralPath "$probePath/gcc-family.command.json" -Raw | ConvertFrom-Json
    $gccPath = (Get-Command gcc -CommandType Application | Select-Object -First 1).Source
    Check ($gcc.executable -ceq $gccPath -and $gcc.result.StdoutText.Trim() -ceq 'gcc') 'real probe identified the GCC executable'
    $clangPath = (Get-Command clang -CommandType Application | Select-Object -First 1).Source
    Reject { Assert-TaggedCompilerFamily 'gcc' $clangPath $probeArea } 'Clang cannot qualify a GCC lane' '*expected gcc, observed clang'
    Check ([IO.File]::ReadAllText($neighborRecord) -ceq 'previous independent result') 'neighboring probe record preserved'
    $transpile = Get-Content -LiteralPath "$probePath/generated/transpile-hosted.command.json" -Raw | ConvertFrom-Json
    $relativeCompiler = [IO.Path]::GetRelativePath($probeTarget, $transpile.executable)
    Check (-not [IO.Path]::IsPathRooted($relativeCompiler) -and $relativeCompiler.Split([IO.Path]::DirectorySeparatorChar)[0] -ne '..') 'probe runs the compiler in the configured Cargo target directory'
    $summary = Get-Content -LiteralPath "$probePath/summary.json" -Raw | ConvertFrom-Json
    $cases = @(Read-TaggedOracle "$PSScriptRoot/cases.csv" $GenericCaseCount)
    $lane = @(Get-TaggedLanes 'gcc' 'c11' 'O0' 'hosted')
    Check ($summary.failed -eq 0 -and -not $summary.complete -and $summary.probe -and @($summary.records).Count -eq 1) 'real probe is successful but incomplete'
    Assert-TaggedCoverage $summary.records $lane $cases -RequireLogs
    Check $true 'all real observations and logs accepted'
    $subsetPath = Join-Path $Logs 'unqualified-subset'
    $subset = Invoke-TaggedCommand 'unqualified-subset' $shell @('-NoProfile', '-File', "$PSScriptRoot/run_matrix.ps1",
        '-Compiler', 'gcc', '-Standard', 'c11', '-Optimization', 'O0', '-Profile', 'hosted', '-RecordDirectory', $subsetPath) $Logs
    $subsetSummary = Get-Content -LiteralPath "$subsetPath/summary.json" -Raw | ConvertFrom-Json
    Check ($subset.ExitCode -eq 1 -and $subsetSummary.failed -eq 1 -and -not $subsetSummary.complete -and
        $subsetSummary.error -like '*subset requires -Probe*') 'subset cannot claim matrix success and propagates exit 1'
    function CopyRecords { @($summary.records | ConvertTo-Json -Depth 15 | ConvertFrom-Json) }
    Reject { Assert-TaggedCoverage @() $lane $cases } 'missing lane rejected' '*missing matrix lane*'
    Reject { Assert-TaggedCoverage @($summary.records[0], $summary.records[0]) $lane $cases } 'duplicate lane rejected' '*duplicate lane*'
    $records = CopyRecords; $records[0].cases = @($records[0].cases | Select-Object -Skip 1)
    Reject { Assert-TaggedCoverage $records $lane $cases } 'missing case rejected' '*missing cases*'
    $records = CopyRecords; $records[0].cases[-1] = $records[0].cases[0]
    Reject { Assert-TaggedCoverage $records $lane $cases } 'duplicate case rejected' '*missing or duplicate case*'
    $oracle = Join-Path $Logs 'bad-oracle.csv'
    $oracleText = [IO.File]::ReadAllText("$PSScriptRoot/cases.csv")
    [IO.File]::WriteAllText($oracle, $oracleText.Replace('pair_order,gt_run,0,2407,', 'pair_order,gt_run,0,2408,'))
    $wrongCases = @(Read-TaggedOracle $oracle $GenericCaseCount)
    Reject { Assert-TaggedCoverage $summary.records $lane $wrongCases } 'wrong fixed oracle rejected against real execution' '*failed observation*pair_order*'
    [IO.File]::WriteAllText($oracle, $oracleText + ($oracleText.Split([char]10)[1]) + [char]10)
    Reject { Read-TaggedOracle $oracle $GenericCaseCount } 'duplicate oracle case rejected' '*duplicate case id*'
    [IO.File]::WriteAllText($oracle, ($oracleText -split '\r?\n' | Select-Object -SkipLast 2) -join [char]10)
    Reject { Read-TaggedOracle $oracle $GenericCaseCount } 'missing oracle case rejected' '*oracle rows*'
    $case = [pscustomobject]@{ id = 'boundary'; function = 'unused'; value = '0'; expect = '7'; trace = '' }
    $programs = [ordered]@{
        stdout = '[Console]::Out.WriteLine(8)'
        stderr = '[Console]::Out.WriteLine(7); [Console]::Error.WriteLine("unexpected")'
        exit = '[Console]::Out.WriteLine(7); exit 9'
        timeout = 'Start-Sleep -Seconds 10'
    }
    foreach ($scenario in $programs.Keys) {
        $timeout = if ($scenario -eq 'timeout') { 250 } else { 120000 }
        $result = Invoke-TaggedCommand "actual-$scenario" $shell @('-NoProfile', '-Command', $programs[$scenario]) $Logs $timeout
        $reason = Get-TaggedResultFailure $result $case 'hosted'
        Check ($reason -eq $scenario) "actual $scenario fails for its own reason"
        $Checks.Add(@{ name = "actual-$scenario evidence"; passed = $true; rejection = $reason; result = $result })
    }
    $result = Invoke-TaggedCommand 'actual-start' "$Logs/absent-executable" @() $Logs
    Check ((Get-TaggedResultFailure $result $case 'hosted') -eq 'start') 'actual start failure rejected'
    $Checks.Add(@{ name = 'actual-start evidence'; passed = $true; rejection = 'start'; result = $result })
    $mutableInput = Join-Path $Logs 'mutable-input.txt'
    [IO.File]::WriteAllText($mutableInput, 'original')
    $hashes = @{ $mutableInput = (Get-FileHash -LiteralPath $mutableInput -Algorithm SHA256).Hash }
    Assert-TaggedInputs $hashes
    [IO.File]::WriteAllText($mutableInput, 'changed')
    Reject { Assert-TaggedInputs $hashes } 'changed input rejected' '*input changed during execution*'
    $mutableSuite = Join-Path $Logs 'mutable-suite'
    $mutableLog = Join-Path $Logs 'changed-input'
    $null = [IO.Directory]::CreateDirectory($mutableSuite)
    foreach ($name in @('matrix.cyt', 'matrix_support.cyt', 'cases.csv', 'run_matrix.ps1')) {
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot $name) -Destination $mutableSuite
    }
    $driver = [IO.File]::ReadAllText("$PSScriptRoot/driver.c").Replace('../tagged_unions/driver.c', "$Root/tests/tagged_unions/driver.c".Replace('\', '/'))
    [IO.File]::WriteAllText("$mutableSuite/driver.c", $driver)
    $ready = Join-Path $Logs 'mutator.ready'
    $job = Start-Job -ScriptBlock {
        param($Ready, $Generated, $Oracle)
        [IO.File]::WriteAllText($Ready, 'ready')
        $deadline = [DateTime]::UtcNow.AddSeconds(30)
        while (-not [IO.File]::Exists($Generated)) {
            if ([DateTime]::UtcNow -gt $deadline) { throw 'mutation never reached generated C boundary' }
            Start-Sleep -Milliseconds 10
        }
        [IO.File]::AppendAllText($Oracle, [string][char]10)
        'oracle changed after it was read'
    } -ArgumentList $ready, "$mutableLog/generated/hosted.c", "$mutableSuite/cases.csv"
    try {
        $deadline = [DateTime]::UtcNow.AddSeconds(30)
        while (-not [IO.File]::Exists($ready)) {
            if ([DateTime]::UtcNow -gt $deadline) { throw 'mutator did not start' }
            Start-Sleep -Milliseconds 10
        }
        $changed = Invoke-TaggedCommand 'changed-input' $shell @('-NoProfile', '-File', "$Root/tests/tagged_unions/run_matrix.ps1",
            '-Compiler', 'gcc', '-Standard', 'c11', '-Optimization', 'O0', '-Profile', 'hosted', '-Probe',
            '-SuiteDirectory', $mutableSuite, '-SuiteName', 'generic-types', '-SourceName', 'matrix.cyt',
            '-ModuleInputs', 'matrix_support.cyt', '-CaseCount', "$GenericCaseCount", '-RecordDirectory', $mutableLog) $Logs
        $null = Wait-Job $job -Timeout 30
        Receive-Job $job -ErrorAction Stop | Set-Content -LiteralPath "$Logs/mutation.log" -Encoding utf8
        Check ($job.State -eq 'Completed') 'mutator completed'
        $changedSummary = Get-Content -LiteralPath "$mutableLog/summary.json" -Raw | ConvertFrom-Json
        Check ($changed.ExitCode -eq 1 -and $changedSummary.failed -eq 1 -and -not $changedSummary.complete -and
            $changedSummary.error -like '*input changed during execution*cases.csv') 'real runner rejects changed oracle with exit 1'
        $Checks.Add(@{ name = 'changed input evidence'; passed = $true; rejection = $changedSummary.error; result = $changed })
    } finally { Stop-Job $job; Remove-Job $job }
    @{ failed = 0; checks = $Checks; probe = "$probePath/summary.json" } | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath "$Logs/contracts.json" -Encoding utf8
    Write-Host "PASS generic-types runner contracts checks=$($Checks.Count) logs=$Logs"
} catch {
    @{ failed = 1; error = $_.Exception.Message; checks = $Checks } | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath "$Logs/contracts.json" -Encoding utf8
    Write-Error $_
    exit 1
}
