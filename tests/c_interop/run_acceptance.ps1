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
$Library = Join-Path $PSScriptRoot 'library'
$Handwritten = Join-Path $PSScriptRoot 'handwritten'
$KnownSpecs = @('c-scalar-types', 'c-float-boundary', 'opaque-handles', 'c-buffers-and-strings', 'c-callbacks', 'export-headers')

class ScenarioFailure : System.Exception {
    ScenarioFailure([string]$message) : base($message) {}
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

function Read-SpecNames([string[]]$Names) {
    $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($name in $Names) {
        if ($name -cnotin $KnownSpecs -or -not $seen.Add($name)) {
            throw "unknown or duplicate specification '$name'"
        }
        $name
    }
}

function Read-Scenario($File, [string[]]$Completed) {
    $fields = @{}
    foreach ($line in [IO.File]::ReadLines($File.FullName, $Utf8)) {
        if ($line -cmatch '^\s*//\s*([\w-]+):\s*(.*?)\s*$') {
            $key = $Matches[1]
            if ($key -cnotin 'requires', 'exit', 'link', 'header', 'retired-by' -or $fields.ContainsKey($key)) {
                throw "unknown or duplicate scenario field '$key'"
            }
            $fields[$key] = $Matches[2]
        } else {
            if ($line -cmatch '^\s*//\s*(requires|exit|link|header|retired-by)\b') {
                throw "malformed scenario field '$line'"
            }
            break
        }
    }
    [int]$expectedExit = 0
    if (-not $fields.ContainsKey('requires') -or $fields['exit'] -cnotmatch '^[0-9]+$' -or
        -not [int]::TryParse($fields['exit'], [ref]$expectedExit) -or $expectedExit -gt 255) {
        throw 'scenario requires a requires field and an exit in 0..255'
    }
    if ($fields.ContainsKey('link')) {
        if ($fields['link'] -cne 'export' -or $fields['header'] -cnotin 'handwritten', 'generated') {
            throw 'link: export requires header: handwritten or header: generated'
        }
    } elseif ($fields.ContainsKey('header')) {
        throw 'header requires link: export'
    }
    $requires = @(Read-SpecNames ($fields['requires'] -split '\s+' | Where-Object { $_ }))
    $retiredBy = @()
    if ($fields.ContainsKey('retired-by')) {
        $retiredBy = @(Read-SpecNames ($fields['retired-by'] -split '\s+'))
    }
    $waiting = @($requires | Where-Object { $_ -cnotin $Completed })
    $status = if ($retiredBy.Count -gt 0 -and -not ($retiredBy | Where-Object { $_ -cnotin $Completed })) {
        '退役'
    } elseif ($waiting.Count -gt 0) {
        '保留'
    } else {
        '必須'
    }
    $stdoutPath = [IO.Path]::ChangeExtension($File.FullName, '.stdout')
    $stdout = if (Test-Path -LiteralPath $stdoutPath) { [IO.File]::ReadAllText($stdoutPath, $Utf8) } else { '' }
    [pscustomobject]@{
        Name = $File.BaseName; Source = $File.FullName; Requires = $requires; Waiting = $waiting; Status = $status
        Header = $fields['header']; Exit = $expectedExit; Stdout = $stdout; Error = $null
    }
}

function Assert-ScenarioDocument($Scenarios) {
    $lines = [IO.File]::ReadAllLines((Join-Path $ProjectRoot 'docs/C_INTEROP_ACCEPTANCE.md'), $Utf8)
    $heading = '## シナリオの状態'
    $start = [Array]::IndexOf($lines, $heading)
    if ($start -lt 0 -or [Array]::LastIndexOf($lines, $heading) -ne $start) { throw "expected one '$heading' section" }
    $table = @(for ($i = $start + 1; $i -lt $lines.Length -and $lines[$i] -notmatch '^#{1,2} '; $i++) {
        if ($lines[$i].Trim()) { $lines[$i].Trim() }
    })
    if ($table.Count -lt 2 -or $table[0] -cne '| シナリオ | 有効化する仕様 | 状態 |' -or
        $table[1] -notmatch '^\|\s*-{3,}\s*\|\s*-{3,}\s*\|\s*-{3,}\s*\|$') {
        throw 'invalid scenario table header'
    }
    $rows = [Collections.Generic.Dictionary[string,object]]::new([StringComparer]::Ordinal)
    foreach ($line in $table | Select-Object -Skip 2) {
        if ($line -cnotmatch '^\|\s*`([^`|]+)`\s*\|\s*(なし|`[a-z-]+`(?:\s+`[a-z-]+`)*)\s*\|\s*(必須|保留|退役)\s*\|$') {
            throw "invalid scenario table row '$line'"
        }
        $name, $dependencies, $status = $Matches[1], $Matches[2], $Matches[3]
        $requires = @()
        if ($dependencies -cne 'なし') { $requires = @(Read-SpecNames ($dependencies.Replace('`', '') -split '\s+')) }
        if (-not $rows.TryAdd($name, @{ Requires = $requires; Status = $status })) {
            throw "duplicate scenario table row '$name'"
        }
    }
    foreach ($scenario in $Scenarios) {
        $row = $null
        if (-not $rows.Remove($scenario.Name, [ref]$row)) { throw "missing scenario table row '$($scenario.Name)'" }
        if ($scenario.Error) { continue }
        if ($row.Status -cne $scenario.Status -or
            (($row.Requires | Sort-Object) -join ' ') -cne (($scenario.Requires | Sort-Object) -join ' ')) {
            throw "scenario table mismatch '$($scenario.Name)'"
        }
    }
    if ($rows.Count -gt 0) { throw "extra scenario table row(s): $($rows.Keys -join ', ')" }
}

function New-Verdict([string]$Configuration, [string]$Scenario) {
    [ordered]@{
        Configuration = $Configuration; Scenario = $Scenario; Verdict = ''; Reason = ''
        Commands = [Collections.Generic.List[object]]::new()
    }
}

function Save-Verdict($Verdict, [string]$Directory) {
    try {
        $null = [IO.Directory]::CreateDirectory($Directory)
        [IO.File]::WriteAllText((Join-Path $Directory 'verdict.json'), ($Verdict | ConvertTo-Json -Depth 8), $Utf8)
    } catch {
        $Verdict.Verdict = 'indeterminate'
        $Verdict.Reason = "$($Verdict.Reason) could not save verdict: $($_.Exception.Message)"
    }
}

function Invoke-Stage($Verdict, [string]$Directory, [string]$Name, [string]$Executable, [string[]]$Arguments,
    [int]$TimeoutMilliseconds = 0) {
    $entry = [ordered]@{
        Stage = $Name; Executable = $Executable; Arguments = $Arguments; WorkingDirectory = $ProjectRoot
        ExitCode = $null; Started = $false; TimedOut = $false; StartError = $null
        StdoutPath = $null; StderrPath = $null
    }
    $Verdict.Commands.Add($entry)
    try {
        $result = Invoke-CapturedCommand -Name $Name -FilePath $Executable -ArgumentList $Arguments `
            -WorkingDirectory $ProjectRoot -LogDirectory $Directory -TimeoutMilliseconds $TimeoutMilliseconds
    } catch {
        $entry.StartError = $_.Exception.Message
        throw
    }
    foreach ($field in 'ExitCode', 'Started', 'TimedOut', 'StartError', 'StdoutPath', 'StderrPath') {
        $entry[$field] = $result.$field
    }
    if (-not $result.Started -or $result.StartError -or $null -eq $result.ExitCode) {
        throw "${Name}: command could not be evaluated: $($result.StartError)"
    }
    if ($result.TimedOut) { throw [ScenarioFailure]::new("${Name}: timeout after ${TimeoutMilliseconds}ms") }
    $result
}

function Assert-StageSuccess($Result, [switch]$Msvc, [switch]$Quiet) {
    if ($Result.ExitCode -ne 0) { throw [ScenarioFailure]::new("$($Result.Name): exit $($Result.ExitCode)") }
    if (($Msvc -and ($Result.StdoutText + $Result.StderrText) -match '\bwarning C[0-9]+\b') -or
        ($Quiet -and $Result.StderrText.Length -gt 0)) {
        throw [ScenarioFailure]::new("$($Result.Name): compiler diagnostics")
    }
}

function Invoke-TranslationUnit($Lane, $Verdict, [string]$Directory, [string]$Stage, [string]$Source,
    [string]$HeaderDirectory, [switch]$MissingHeaderControl, [switch]$LibraryCheck) {
    $object = Join-Path $Directory ([IO.Path]::GetFileNameWithoutExtension($Source) + '.o')
    $arguments = @($Lane.CompileFlags) + @('-I', $Library)
    if ($HeaderDirectory) { $arguments += @('-I', $HeaderDirectory) }
    if ($Lane.Msvc) {
        $object = [IO.Path]::ChangeExtension($object, '.obj')
        $arguments += @('/c', "/Fo$Directory/", $Source)
    } else {
        $arguments += @('-c', $Source, '-o', $object)
    }
    $result = Invoke-Stage $Verdict $Directory $Stage $Lane.Executable $arguments
    if ($MissingHeaderControl) {
        $diagnostics = $result.StdoutText + "`n" + $result.StderrText
        $missingHeader = "(?:fatal error:\s*['`"]?cytlus_exports\.h['`"]?(?:: No such file or directory| file not found)|" +
            "Cannot open include file:\s*['`"]cytlus_exports\.h['`"]:)"
        if ($result.ExitCode -eq 0 -or $diagnostics -notmatch $missingHeader) {
            throw [ScenarioFailure]::new("${Stage}: expected a compile error for missing cytlus_exports.h")
        }
        return
    }
    Assert-StageSuccess $result -Msvc:$Lane.Msvc -Quiet:($LibraryCheck -and -not $Lane.Msvc)
    $object
}

function Initialize-Configuration($Lane, $Verdict, [string]$Directory, [bool]$UseHandwritten) {
    $probe = Join-Path $Support 'compiler_family.c.in'
    $arguments = @('-E', '-P', '-x', 'c', $probe)
    if ($Lane.Msvc) {
        $Lane.Executable = Initialize-MsvcEnvironment
        if (-not $Lane.Executable) { throw 'MSVC x64 build tools were not found' }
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
    $Lane.LibraryObject = Invoke-TranslationUnit $Lane $Verdict $Directory 'compile-library' (Join-Path $Library 'cia.c') -LibraryCheck
    if ($UseHandwritten) {
        $Lane.HandwrittenObject = Invoke-TranslationUnit $Lane $Verdict $Directory 'compile-handwritten' `
            (Join-Path $Library 'cia_export.c') $Handwritten -LibraryCheck
    }
    $build = Invoke-Stage $Verdict $Directory 'cargo-build' 'cargo' @('build', '--quiet', '--message-format=json-render-diagnostics')
    Assert-StageSuccess $build
    $Lane.Cytlus = Get-CytlusCargoExecutable $build.StdoutText
}

function Invoke-Scenario($Lane, $Scenario, $Verdict, [string]$Directory) {
    $conversion = Invoke-Stage $Verdict $Directory 'transpile' $Lane.Cytlus @($Scenario.Source)
    Assert-StageSuccess $conversion -Quiet
    $source = Join-Path $Directory 'scenario.c'
    [IO.File]::WriteAllText($source, $conversion.StdoutText, $Utf8)

    $headerDirectory = ''
    $objects = @($Lane.LibraryObject)
    switch ($Scenario.Header) {
        'handwritten' {
            $headerDirectory = $Handwritten
            $objects += $Lane.HandwrittenObject
        }
        'generated' {
            $headerDirectory = Join-Path $Directory 'generated'
            $null = [IO.Directory]::CreateDirectory($headerDirectory)
            $headerPath = Join-Path $headerDirectory 'cytlus_exports.h'
            $generation = Invoke-Stage $Verdict $Directory 'emit-header' $Lane.Cytlus @($Scenario.Source, '--emit-header', $headerPath)
            Assert-StageSuccess $generation -Quiet
            if (-not [IO.File]::Exists($headerPath)) {
                throw [ScenarioFailure]::new('emit-header: cytlus_exports.h was not generated')
            }
            $objects += Invoke-TranslationUnit $Lane $Verdict $Directory 'compile-export' (Join-Path $Library 'cia_export.c') $headerDirectory
        }
    }
    $objects += Invoke-TranslationUnit $Lane $Verdict $Directory 'compile-scenario' $source $headerDirectory
    $executable = Join-Path $Directory 'scenario.exe'
    $arguments = if ($Lane.Msvc) {
        @('/nologo', "/Fe$executable") + $objects + @('/link', '/WX')
    } else {
        $objects + @('-o', $executable, "-$($Lane.Opt)")
    }
    $link = Invoke-Stage $Verdict $Directory 'link' $Lane.Executable $arguments
    Assert-StageSuccess $link -Msvc:$Lane.Msvc
    $program = Invoke-Stage $Verdict $Directory 'program' $executable @() 5000
    if ($program.ExitCode -ne $Scenario.Exit) {
        throw [ScenarioFailure]::new("program: expected exit $($Scenario.Exit), actual $($program.ExitCode)")
    }
    if (($program.StdoutText -creplace '\r\n?', "`n") -cne ($Scenario.Stdout -creplace '\r\n?', "`n")) {
        throw [ScenarioFailure]::new('program: stdout differs from the expected output')
    }
    if ($Scenario.Header -ceq 'generated' -and $Scenario.Status -ceq '必須') {
        $control = Join-Path $Directory 'without-header'
        $null = [IO.Directory]::CreateDirectory($control)
        Invoke-TranslationUnit $Lane $Verdict $control 'compile-without-header' (Join-Path $Library 'cia_export.c') -MissingHeaderControl
    }
}

function Write-ScenarioVerdict($Verdict) {
    $key = "$($Verdict.Configuration) $($Verdict.Scenario)"
    $reason = ($Verdict.Reason -replace '\s+', ' ').Trim()
    switch ($Verdict.Verdict) {
        'required-passed' { Write-Host "PASS required $key" }
        'required-failed' { Write-Host "FAIL required $key $reason" }
        'pending' { Write-Host "PENDING $key waiting=$($Verdict.Waiting -join ',')" }
        'pending-passed' { Write-Host "FAIL pending-passed $key $reason" }
        'indeterminate' { Write-Host "FAIL indeterminate $key $reason" }
        'retired' { Write-Host "RETIRED $key" }
    }
}

function Invoke-Configuration($Lane, $Scenarios, [bool]$UseHandwritten) {
    $runId = "$($Lane.Name)-$([DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ'))-$PID"
    $directory = Join-Path $ProjectRoot "target/test-logs/c-interop/$runId"
    $preparation = Join-Path $directory 'preparation'
    $prep = New-Verdict $Lane.Name '*'
    if ($Scenarios | Where-Object { -not $_.Error -and $_.Status -cne '退役' }) {
        Write-Host "logs: $directory"
        try {
            Initialize-Configuration $Lane $prep $preparation $UseHandwritten
            $prep.Verdict = 'ready'
        } catch {
            $prep.Verdict = 'indeterminate'
            $prep.Reason = $_.Exception.Message
        }
        Save-Verdict $prep $preparation
    }

    foreach ($scenario in $Scenarios) {
        $verdict = New-Verdict $Lane.Name $scenario.Name
        $caseDirectory = Join-Path $directory "scenarios/$($scenario.Name)"
        if ($scenario.Error) {
            $verdict.Verdict = 'indeterminate'
            $verdict.Reason = $scenario.Error
        } elseif ($scenario.Status -ceq '退役') {
            $verdict.Verdict = 'retired'
            $verdict.Reason = 'retired-by specifications are complete'
        } elseif ($prep.Verdict -ceq 'indeterminate') {
            $verdict.Verdict = 'indeterminate'
            $verdict.Reason = $prep.Reason
            $verdict.Preparation = Join-Path $preparation 'verdict.json'
        } else {
            $verdict.Waiting = $scenario.Waiting
            try {
                $null = [IO.Directory]::CreateDirectory($caseDirectory)
                Invoke-Scenario $Lane $scenario $verdict $caseDirectory
                if ($scenario.Status -ceq '必須') {
                    $verdict.Verdict = 'required-passed'
                } else {
                    $verdict.Verdict = 'pending-passed'
                    $verdict.Reason = "waiting=$($scenario.Waiting -join ','); verify these specifications and mark the scenario required"
                }
            } catch [ScenarioFailure] {
                $verdict.Verdict = if ($scenario.Status -ceq '必須') { 'required-failed' } else { 'pending' }
                $verdict.Reason = $_.Exception.Message
            } catch {
                $verdict.Verdict = 'indeterminate'
                $verdict.Reason = $_.Exception.Message
            }
        }
        Save-Verdict $verdict $caseDirectory
        $verdict
    }
}

$counts = @{'required-passed' = 0; 'required-failed' = 0; pending = 0; 'pending-passed' = 0; indeterminate = 0; retired = 0}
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
    $completed = @(Read-SpecNames ([IO.File]::ReadAllLines((Join-Path $PSScriptRoot 'completed-specs.txt'), $Utf8) | ForEach-Object { $_.Trim() } |
        Where-Object { $_ -and -not $_.StartsWith('#') }))
    $scenarios = @(foreach ($file in Get-ChildItem -LiteralPath "$PSScriptRoot/scenarios" -File -Filter '*.cyt' | Sort-Object Name) {
        try { Read-Scenario $file $completed } catch { [pscustomobject]@{ Name = $file.BaseName; Error = $_.Exception.Message } }
    })
    try {
        Assert-ScenarioDocument $scenarios
    } catch {
        Write-Host "FAIL indeterminate document $($_.Exception.Message)"
        $counts.indeterminate++
    }
    $selected = @($scenarios | Where-Object { $_.Error -or $_.Name -like $Filter })
    foreach ($cc in $compilers) {
        foreach ($standard in $standards) {
            foreach ($optimization in $optimizations) {
                $lane = @{
                    Name = "$cc-$standard-$optimization"; Compiler = $cc; Std = $standard; Opt = $optimization
                    Msvc = ($cc -ceq 'msvc'); Executable = $cc
                }
                Invoke-Configuration $lane $selected ('export-headers' -cnotin $completed) | ForEach-Object {
                    Write-ScenarioVerdict $_
                    $counts[$_.Verdict]++
                }
            }
        }
    }
} catch {
    Write-Host "FAIL indeterminate $($_.Exception.Message)"
    $counts.indeterminate++
}

$passed = $counts['required-passed'] + $counts.pending
$failed = $counts['required-failed'] + $counts['pending-passed'] + $counts.indeterminate
if ($passed + $failed -eq 0) { Write-Host "ERROR: -Filter '$Filter' で判定するシナリオがありません" }
Write-Output "必須: 成功 $($counts['required-passed']) 失敗 $($counts['required-failed'])  保留: $($counts.pending)  判定できない: $($counts.indeterminate)  退役: $($counts.retired)"
Write-Output "合計: $($passed + $failed)  PASS: $passed  FAIL: $failed  SKIP: 0"
if ($failed -gt 0 -or $passed -eq 0) { exit 1 }
exit 0
