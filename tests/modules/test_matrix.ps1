#!/usr/bin/env pwsh
# 実runnerを隔離コピーして起動する。外部コマンドの結果だけを模擬し、コンパイルは行わない。
param([string]$RecordDirectory = '')
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$Root = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$Logs = if ($RecordDirectory) { [IO.Path]::GetFullPath($RecordDirectory, $PWD.ProviderPath) } else {
    Join-Path $Root "target/test-logs/modules-contract/$([DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ'))-$PID"
}
$null = [IO.Directory]::CreateDirectory($Logs)
Import-Module ([WildcardPattern]::Escape("$Root/tests/test_support/CapturedCommand.psm1")) -Force
$Pwsh = (Get-Process -Id $PID).Path
$Suffix = if ($IsWindows) { '.exe' } else { '' }
$Results = [Collections.Generic.List[object]]::new()

function Write-Text($Path, $Text) {
    $null = [IO.Directory]::CreateDirectory((Split-Path $Path -Parent))
    [IO.File]::WriteAllText($Path, $Text, [Text.UTF8Encoding]::new($false))
}

# このmoduleはfixture repo内だけで使う。production runnerへテスト専用分岐を加えない。
$FakeCapture = @'
Set-StrictMode -Version Latest
function Invoke-CapturedCommand {
    param($Name, $FilePath, $ArgumentList, $WorkingDirectory, $LogDirectory, $TimeoutMilliseconds)
    $scenario = Get-Content -LiteralPath "$WorkingDirectory/scenario.json" -Raw | ConvertFrom-Json
    $result = [pscustomobject]@{
        Started = $true; StartError = $null; TimedOut = $false; ExitCode = 0
        StdoutText = ''; StderrText = ''
        StdoutPath = "$LogDirectory/$Name.stdout.log"; StderrPath = "$LogDirectory/$Name.stderr.log"
    }
    if ($Name -eq 'revision') { $result.StdoutText = 'contract-fixture' }
    if ($Name -eq 'cargo-build') {
        $result.StdoutText = @{ reason = 'compiler-artifact'; target = @{ name = 'cytlusc'; kind = @('bin') }; executable = $scenario.Compiler } | ConvertTo-Json -Depth 3 -Compress
    }
    if ($Name -eq 'gcc-family') { $result.StdoutText = $scenario.GccFamily }
    if ($Name -eq 'clang-family') { $result.StdoutText = 'clang' }
    if ($Name -like 'transpile-*') {
        if ($Name -notlike '*-baseline' -and $FilePath -cne $scenario.Compiler) { throw 'transpilation must use the Cargo executable' }
        $result.StdoutText = $scenario.Generated + "`n// $Name`n"
        if ($Name -like '*-baseline' -and (Split-Path $ArgumentList[0] -Leaf) -cne 'main.cyt') {
            throw 'BaselineCompiler must transpile main.cyt, not flat.cyt'
        }
    }
    if ($Name -like '*-run') {
        $side = if ($Name -like '*-main-run') { 'Main' } else { 'Reference' }
        $state = $scenario.$side
        $result.ExitCode = $state.Exit
        $result.StdoutText = $state.Stdout
        $result.Started = $state.Started
        $result.StartError = $state.StartError
        $result.TimedOut = $state.TimedOut
    }
    if ($Name -ceq $scenario.TranspileName) {
        switch ($scenario.TranspileFault) {
            'exit' { $result.ExitCode = 17 }
            'timeout' { $result.TimedOut = $true; $result.ExitCode = -1 }
            'start-error' { $result.StartError = 'simulated transpile capture failure' }
            'not-started' { $result.Started = $false; $result.ExitCode = -1 }
            'stderr' { $result.StderrText = 'simulated transpile diagnostic' }
        }
    }
    # 保存失敗はfixture内のfilesystem障害で作る。runnerへテスト用引数は渡さない。
    if (($scenario.StorageFault -eq 'initial' -and $Name -eq 'clang-version') -or
        ($scenario.StorageFault -eq 'update' -and $Name -ceq 'transpile-same_named_decls-main')) {
        $runDirectory = if ($Name -eq 'clang-version') { $LogDirectory } else {
            [IO.Path]::GetFullPath("$LogDirectory/../..")
        }
        $null = [IO.Directory]::CreateDirectory("$runDirectory/input-hashes.json.tmp")
    }
    if ($scenario.StorageFault -eq 'generated-write' -and $Name -ceq 'transpile-same_named_decls-flat') {
        $null = [IO.Directory]::CreateDirectory("$LogDirectory/../../generated/same_named_decls/flat_generated.c")
    }
    [IO.File]::WriteAllText($result.StdoutPath, $result.StdoutText)
    [IO.File]::WriteAllText($result.StderrPath, $result.StderrText)
    $result
}
Export-ModuleMember -Function Invoke-CapturedCommand
'@

function Get-EvidenceErrors($Repo, $RunDirectory, $Mode, $ExpectedGenerated, $ExpectedOnDisk, $Generated, $TranspileName, $TranspileFault) {
    $errors = [Collections.Generic.List[string]]::new()
    try {
        $hashes = Get-Content -LiteralPath "$RunDirectory/input-hashes.json" -Raw | ConvertFrom-Json -AsHashtable
        $expected = [ordered]@{ revision = 'contract-fixture' }
        $expected['cytlusc'] = (Get-FileHash -LiteralPath "$Repo/Cargo [out]/cytlusc$Suffix" -Algorithm SHA256).Hash
        foreach ($path in @('tests/modules/run_matrix.ps1', 'tests/e2e/c23_reserved_name_probe.h', 'tests/test_support/CapturedCommand.psm1', 'tests/test_support/CargoArtifact.psm1', 'tests/test_support/compiler_family.c.in')) {
            $expected[$path] = (Get-FileHash -LiteralPath "$Repo/$path" -Algorithm SHA256).Hash
        }
        if ($Mode -eq 'baseline') {
            $expected['baseline_revision_required'] = '9077957'
            $expected['baseline_compiler_path'] = [IO.Path]::GetFullPath("$Repo/baseline$Suffix")
            $expected['baseline_compiler_sha256'] = (Get-FileHash -LiteralPath "$Repo/baseline$Suffix" -Algorithm SHA256).Hash
        }
        # 全入力を再読込する。main/flatだけでなくmodule/sidecar/stubも含める。
        foreach ($file in Get-ChildItem -LiteralPath "$Repo/tests/modules/cases" -File -Recurse) {
            $path = [IO.Path]::GetRelativePath($Repo, $file.FullName).Replace('\', '/')
            $expected[$path] = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
        }
        foreach ($path in $ExpectedGenerated) {
            $expected["generated:tests/modules/cases/$path"] = (Get-FileHash -LiteralPath "$RunDirectory/generated/$path" -Algorithm SHA256).Hash
        }
        if (@(Compare-Object @($expected.Keys) @($hashes.Keys)).Count -ne 0) { $errors.Add('hash key set differs') }
        foreach ($key in $expected.Keys) {
            if (-not $hashes.ContainsKey($key) -or $hashes[$key] -cne $expected[$key]) { $errors.Add("hash/value mismatch: $key") }
        }
    } catch { $errors.Add("input hashes unreadable: $($_.Exception.Message)") }

    $actualGenerated = @(if (Test-Path -LiteralPath "$RunDirectory/generated") {
        Get-ChildItem -LiteralPath "$RunDirectory/generated" -File -Recurse | ForEach-Object {
            [IO.Path]::GetRelativePath("$RunDirectory/generated", $_.FullName).Replace('\', '/')
        }
    })
    if (@(Compare-Object (@('sentinel') + @($ExpectedOnDisk)) (@('sentinel') + $actualGenerated)).Count -ne 0) {
        $errors.Add('generated file set differs')
    }
    foreach ($path in $actualGenerated) {
        $parts = $path.Split('/')
        $side = $parts[1].Replace('_generated.c', '')
        $content = $Generated + "`n// transpile-$($parts[0])-$side`n"
        if ($Mode -eq 'negative' -and $path -eq 'same_named_decls/flat_generated.c') {
            $content = $content.Replace('make_item_a(5, 7)', 'make_item_a(6, 7)')
        }
        if ([IO.File]::ReadAllText("$RunDirectory/generated/$path") -cne $content) { $errors.Add("generated content mismatch: $path") }
    }

    foreach ($command in Get-ChildItem -LiteralPath $RunDirectory -Filter '*.command.json' -File -Recurse) {
        $record = Get-Content -LiteralPath $command.FullName -Raw | ConvertFrom-Json
        $name = $command.Name.Replace('.command.json', '')
        foreach ($stream in @('stdout', 'stderr')) {
            $path = Join-Path $command.DirectoryName "$name.$stream.log"
            $property = if ($stream -eq 'stdout') { 'StdoutText' } else { 'StderrText' }
            if (-not (Test-Path -LiteralPath $path -PathType Leaf) -or
                [IO.File]::ReadAllText($path) -cne $record.result.$property) { $errors.Add("$stream log mismatch: $name") }
        }
    }
    if ($TranspileName) {
        $commands = @(Get-ChildItem -LiteralPath $RunDirectory -Filter "$TranspileName.command.json" -File -Recurse)
        if ($commands.Count -ne 1) { $errors.Add("missing failed command: $TranspileName") } else {
            $record = Get-Content -LiteralPath $commands[0].FullName -Raw | ConvertFrom-Json
            $faultPresent = switch ($TranspileFault) {
                'exit' { $record.result.ExitCode -eq 17 }
                'timeout' { $record.result.TimedOut }
                'start-error' { [bool]$record.result.StartError }
                'not-started' { -not $record.result.Started }
                'stderr' { $record.result.StderrText -ceq 'simulated transpile diagnostic' }
            }
            if (-not $faultPresent) { $errors.Add("failed command lost fault: $TranspileName") }
        }
    }
    return $errors.ToArray()
}

function Test-Scenario {
    param(
        [string]$Name, [int]$ExpectedExit = 1,
        [string]$MainHeader = '// expect: 41', [string]$FlatHeader = '// expect: 41',
        [int]$MainExit = 41, [int]$ReferenceExit = 41,
        [string]$MainStdout = '', [string]$ReferenceStdout = '',
        [string]$Mode = '', [string]$CaseName = 'same_named_decls',
        [string]$Generated = 'make_item_a(5, 7)',
        [string]$FaultSide = 'Main', [string]$Fault = '',
        [string]$FailureDetail = '', [switch]$NoTranspile,
        [string]$TranspileSide = 'main', [string]$TranspileFault = '',
        [switch]$SecondCase, [string]$StorageFault = '', [string]$GccFamily = 'gcc'
    )
    $dir = Join-Path $Logs $Name
    $repo = "$dir/repo[1]"
    if ($Name -eq 'numeric-correct') {
        Write-Text "$dir/repo1/tests/test_support/CapturedCommand.psm1" "throw 'loaded the neighboring checkout'"
    }
    Write-Text "$repo/tests/test_support/CapturedCommand.psm1" $FakeCapture
    Write-Text "$repo/tests/modules/cases/$CaseName/main.cyt" "$MainHeader`nfn main() -> i32 { return 41; }`n"
    Write-Text "$repo/tests/modules/cases/$CaseName/flat.cyt" "$FlatHeader`nfn main() -> i32 { return 41; }`n"
    foreach ($file in @('helper.cyt', 'sidecar.c', 'baseline_stubs.c')) {
        Write-Text "$repo/tests/modules/cases/$CaseName/$file" "// fixture $file`n"
    }
    if ($SecondCase) {
        Copy-Item -LiteralPath "$repo/tests/modules/cases/$CaseName" -Destination "$repo/tests/modules/cases/zz_later" -Recurse
    }
    Write-Text "$repo/tests/e2e/c23_reserved_name_probe.h" '// fixture probe'
    $compiler = "$repo/Cargo [out]/cytlusc$Suffix"
    Write-Text $compiler 'fixture compiler'
    Write-Text "$repo/target/debug/cytlusc$Suffix" 'previous compiler'
    Write-Text "$repo/baseline$Suffix" 'fixture baseline compiler'
    Copy-Item -LiteralPath "$PSScriptRoot/run_matrix.ps1" -Destination "$repo/tests/modules/run_matrix.ps1"
    Copy-Item -LiteralPath "$Root/tests/test_support/CargoArtifact.psm1" -Destination "$repo/tests/test_support/CargoArtifact.psm1"
    Copy-Item -LiteralPath "$Root/tests/test_support/compiler_family.c.in" -Destination "$repo/tests/test_support/compiler_family.c.in"
    $reference = if ($Mode -eq 'baseline') { 'baseline' } else { 'flat' }
    $faultCase = if ($SecondCase) { 'zz_later' } else { $CaseName }
    $transpileName = if ($TranspileFault) { "transpile-$faultCase-$TranspileSide" } else { '' }
    $scenario = @{
        Compiler = $compiler
        GccFamily = $GccFamily
        TranspileName = $transpileName; TranspileFault = $TranspileFault; StorageFault = $StorageFault
        Generated = $Generated
        Main = @{ Exit = $MainExit; Stdout = $MainStdout; Started = $true; StartError = $null; TimedOut = $false }
        Reference = @{ Exit = $ReferenceExit; Stdout = $ReferenceStdout; Started = $true; StartError = $null; TimedOut = $false }
    }
    switch ($Fault) {
        'timeout' { $scenario[$FaultSide].TimedOut = $true }
        'start-error' { $scenario[$FaultSide].StartError = 'simulated capture failure' }
        'not-started' { $scenario[$FaultSide].Started = $false }
    }
    Write-Text "$repo/scenario.json" ($scenario | ConvertTo-Json -Depth 5)
    $arguments = @('-NoProfile', '-File', "$repo/tests/modules/run_matrix.ps1")
    if ($Mode -eq 'baseline') { $arguments += @('-BaselineCompiler', "$repo/baseline$Suffix") }
    if ($Mode -eq 'negative') { $arguments += '-NegativeControl' }
    $run = Invoke-CapturedCommand -Name 'runner' -FilePath $Pwsh -ArgumentList $arguments `
        -WorkingDirectory $repo -LogDirectory $dir -TimeoutMilliseconds 30000
    $runDirectories = @(Get-ChildItem -LiteralPath "$repo/target/test-logs" -Directory | ForEach-Object {
        Get-ChildItem -LiteralPath $_.FullName -Directory
    })
    $summaries = @(Get-ChildItem -LiteralPath "$repo/target/test-logs" -Filter summary.json -Recurse)
    $passed = $run.Started -and -not $run.StartError -and -not $run.TimedOut -and $run.ExitCode -eq $ExpectedExit
    $detail = "expected_exit=$ExpectedExit actual_exit=$($run.ExitCode)"
    if ($StorageFault -eq 'generated-write') {
        # 想定外のI/O例外ではsummaryを保証しないが、非0と直前の永続化を要求する。
        $passed = $passed -and $summaries.Count -eq 0 -and $run.StderrText.Length -gt 0
    } elseif ($summaries.Count -ne 1) {
        $passed = $false
        $detail += " summary_count=$($summaries.Count)"
    } else {
        $summary = Get-Content -LiteralPath $summaries[0].FullName -Raw | ConvertFrom-Json
        $failures = @($summary.observations | Where-Object { -not $_.passed })
        $lanes = @($summary.observations | Where-Object { $_.name -match '^(gcc|clang)-c(99|11|17|23)-O[02]/' })
        if ($ExpectedExit -eq 0) {
            $passed = $passed -and $summary.failed -eq 0 -and $lanes.Count -eq $(if ($SecondCase) { 32 } else { 16 })
        } else {
            $passed = $passed -and $summary.failed -gt 0 -and $failures.Count -gt 0
            if ($FailureDetail) {
                $passed = $passed -and @($failures | Where-Object { $_.detail -like "*$FailureDetail*" }).Count -gt 0
            } else {
                $passed = $passed -and $lanes.Count -eq 16 -and @($lanes | Where-Object { $_.passed }).Count -eq 0
            }
        }
        if ($NoTranspile -or $TranspileFault -or $StorageFault -or $Name -eq 'negative-replacement-missing') {
            $passed = $passed -and $lanes.Count -eq 0
        }
        if ($TranspileFault) { $passed = $passed -and @($failures | Where-Object name -CEQ $transpileName).Count -eq 1 }
        $detail += " matrix_lanes=$($lanes.Count) runner_failures=$($summary.failed)"
        if ($Mode -eq 'negative' -and $ExpectedExit -eq 0) {
            $negativeOutput = Get-Content -LiteralPath "$($summaries[0].DirectoryName)/generated/$CaseName/flat_generated.c" -Raw
            $passed = $passed -and $negativeOutput.Contains('make_item_a(6, 7)') -and -not $negativeOutput.Contains('make_item_a(5, 7)')
        }
    }
    $evidenceErrors = @()
    if ($runDirectories.Count -ne 1) {
        $evidenceErrors += "run_directory_count=$($runDirectories.Count)"
    } elseif ($StorageFault -eq 'initial') {
        if (Test-Path -LiteralPath "$($runDirectories[0].FullName)/input-hashes.json") { $evidenceErrors += 'unexpected initial hashes after save failure' }
        if (Test-Path -LiteralPath "$($runDirectories[0].FullName)/transpile") { $evidenceErrors += 'transpile started after initial save failure' }
    } else {
        $expectedGenerated = [Collections.Generic.List[string]]::new()
        if (-not $NoTranspile) {
            $fixtureCases = @($CaseName)
            if ($SecondCase) { $fixtureCases += 'zz_later' }
            foreach ($case in $fixtureCases) {
                if ($transpileName -ceq "transpile-$case-main") { break }
                $expectedGenerated.Add("$case/main_generated.c")
                if ($StorageFault -eq 'update' -or $StorageFault -eq 'generated-write' -or
                    $Name -eq 'negative-replacement-missing' -or $transpileName -ceq "transpile-$case-$reference") { break }
                $expectedGenerated.Add("$case/${reference}_generated.c")
            }
        }
        $expectedOnDisk = $expectedGenerated.ToArray()
        if ($StorageFault -eq 'update') { $expectedGenerated.Clear() }
        $evidenceErrors += @(Get-EvidenceErrors $repo $runDirectories[0].FullName $Mode $expectedGenerated.ToArray() `
            $expectedOnDisk $Generated $transpileName $TranspileFault)
    }
    $passed = $passed -and $evidenceErrors.Count -eq 0
    if ($evidenceErrors.Count -gt 0) { $detail += " evidence: $($evidenceErrors -join '; ')" }
    $Results.Add([ordered]@{ name = $Name; passed = [bool]$passed; detail = $detail; result = $run })
    if ($passed) { Write-Host "PASS $Name" } else { Write-Host "FAIL $Name : $detail" }
}

Test-Scenario 'numeric-correct' -ExpectedExit 0
Test-Scenario 'clang-installed-as-gcc' -GccFamily 'clang' -FailureDetail 'expected gcc, observed clang' -NoTranspile
Test-Scenario 'numeric-zero-correct' -ExpectedExit 0 -MainHeader '// expect: 0' -FlatHeader '// expect: 0' -MainExit 0 -ReferenceExit 0
Test-Scenario 'numeric-leading-zero' -ExpectedExit 0 -MainHeader '// expect: 041'
Test-Scenario 'numeric-wrong-zero' -MainExit 0 -ReferenceExit 0
Test-Scenario 'numeric-same-crash' -MainExit 139 -ReferenceExit 139
Test-Scenario 'numeric-main-wrong' -MainExit 0
Test-Scenario 'numeric-reference-wrong' -ReferenceExit 0
Test-Scenario 'trap-correct' -ExpectedExit 0 -MainHeader '// expect: trap' -FlatHeader '// expect: trap' -MainExit 134 -ReferenceExit 134
Test-Scenario 'trap-wrong-zero' -MainHeader '// expect: trap' -FlatHeader '// expect: trap' -MainExit 0 -ReferenceExit 0
Test-Scenario 'trap-different-exits' -MainHeader '// expect: trap' -FlatHeader '// expect: trap' -MainExit 134 -ReferenceExit 139
Test-Scenario 'stdout-mismatch' -MainStdout 'left' -ReferenceStdout 'right'
Test-Scenario 'stdout-case-mismatch' -MainStdout 'value' -ReferenceStdout 'VALUE'
Test-Scenario 'stdout-crlf' -ExpectedExit 0 -MainStdout "value`r`n" -ReferenceStdout "value`n"

foreach ($side in @('Main', 'Flat')) {
    foreach ($metadata in @(
        @{ Name = 'missing'; Header = ''; Detail = 'exactly one // expect:' },
        @{ Name = 'invalid'; Header = '// expect: nope'; Detail = 'invalid // expect:' },
        @{ Name = 'trailing'; Header = '// expect: 41junk'; Detail = 'invalid // expect:' },
        @{ Name = 'overflow'; Header = '// expect: 2147483648'; Detail = 'invalid // expect:' },
        @{ Name = 'duplicate'; Header = "// expect: 41`n// expect: 41"; Detail = 'exactly one // expect:' },
        @{ Name = 'mixed-duplicate'; Header = "// expect: 41`n// expect: nope"; Detail = 'exactly one // expect:' }
    )) {
        $params = @{ Name = "metadata-$($side.ToLower())-$($metadata.Name)"; FailureDetail = $metadata.Detail; NoTranspile = $true }
        $params["${side}Header"] = $metadata.Header
        Test-Scenario @params
    }
}
Test-Scenario 'metadata-mismatch' -FlatHeader '// expect: 42' -FailureDetail 'expect mismatch' -NoTranspile
Test-Scenario 'metadata-trap-mismatch' -FlatHeader '// expect: trap' -FailureDetail 'expect mismatch' -NoTranspile
Test-Scenario 'baseline-correct' -Mode baseline -ExpectedExit 0
Test-Scenario 'baseline-both-wrong' -Mode baseline -MainExit 0 -ReferenceExit 0
Test-Scenario 'baseline-reference-wrong' -Mode baseline -ReferenceExit 0
Test-Scenario 'baseline-metadata-mismatch' -Mode baseline -FlatHeader '// expect: 42' -FailureDetail 'expect mismatch' -NoTranspile
Test-Scenario 'baseline-trap-correct' -Mode baseline -ExpectedExit 0 -MainHeader '// expect: trap' -FlatHeader '// expect: trap' -MainExit 134 -ReferenceExit 134
Test-Scenario 'negative-detected' -Mode negative -ExpectedExit 0 -ReferenceExit 42
Test-Scenario 'negative-stdout-detected' -Mode negative -ExpectedExit 0 -ReferenceStdout 'changed'
Test-Scenario 'negative-not-detected' -Mode negative
Test-Scenario 'negative-main-wrong' -Mode negative -MainExit 0 -ReferenceExit 42
Test-Scenario 'negative-main-crashed' -Mode negative -MainExit 139 -ReferenceExit 42
Test-Scenario 'negative-target-missing' -Mode negative -CaseName 'other' -FailureDetail 'requires same_named_decls' -NoTranspile
Test-Scenario 'negative-replacement-missing' -Mode negative -ReferenceExit 42 -Generated 'unchanged output' -FailureDetail 'replacement did not change'
foreach ($side in @('Main', 'Reference')) {
    foreach ($fault in @('timeout', 'start-error', 'not-started')) {
        Test-Scenario "run-$($side.ToLower())-$fault" -FaultSide $side -Fault $fault
        Test-Scenario "trap-$($side.ToLower())-$fault" -MainHeader '// expect: trap' -FlatHeader '// expect: trap' `
            -MainExit 134 -ReferenceExit 134 -FaultSide $side -Fault $fault
        Test-Scenario "negative-$($side.ToLower())-$fault" -Mode negative -ReferenceExit 42 -FaultSide $side -Fault $fault
    }
}

foreach ($target in @(
    @{ Side = 'main'; Mode = '' }, @{ Side = 'flat'; Mode = '' }, @{ Side = 'baseline'; Mode = 'baseline' }
)) {
    foreach ($fault in @('exit', 'not-started', 'start-error', 'timeout', 'stderr')) {
        Test-Scenario "transpile-$($target.Side)-$fault" -Mode $target.Mode -TranspileSide $target.Side `
            -TranspileFault $fault -FailureDetail 'stderr_len='
    }
    Test-Scenario "transpile-later-$($target.Side)-exit" -Mode $target.Mode -TranspileSide $target.Side `
        -TranspileFault exit -SecondCase -FailureDetail 'exit=17'
}
Test-Scenario 'hash-save-initial-failure' -StorageFault initial -FailureDetail 'cannot persist input hashes'
Test-Scenario 'hash-save-update-failure' -StorageFault update -FailureDetail 'cannot persist input hashes'
Test-Scenario 'generated-write-exception' -StorageFault generated-write

$failed = @($Results | Where-Object { -not $_.passed }).Count
[ordered]@{ checks = $Results.Count; failed = $failed; observations = $Results } |
    ConvertTo-Json -Depth 8 | Set-Content -LiteralPath "$Logs/summary.json" -Encoding utf8
Write-Host "Module matrix contracts: checks=$($Results.Count) failed=$failed logs=$Logs"
if ($failed -gt 0) { exit 1 }
exit 0
