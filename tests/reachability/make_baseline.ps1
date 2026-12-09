#!/usr/bin/env pwsh
# Supply the full-emission baseline compiler. The historical baseline is 9077957.
# Usage: pwsh -NoProfile -File tests/reachability/make_baseline.ps1 -BaselineCompiler <path>
# Each main.cyt is compiled from its own directory in both profiles.
param(
    [Parameter(Mandatory)]
    [string]$BaselineCompiler,
    [string]$LogDirectory,
    [ValidateNotNullOrEmpty()]
    [string]$BaselineRevision = '9077957'
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$ProjectRoot = [System.IO.Path]::GetFullPath("$PSScriptRoot/../..")
$Compiler = (Resolve-Path -LiteralPath $BaselineCompiler).Path
$OutputDirectory = Join-Path $PSScriptRoot 'baseline'
$Utf8 = [System.Text.UTF8Encoding]::new($false, $true)
if (-not $LogDirectory) {
    $runId = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ') + "-$PID"
    $LogDirectory = Join-Path $ProjectRoot "target/reach-task21/generate/$runId"
}
$LogDirectory = [System.IO.Path]::GetFullPath($LogDirectory, $PWD.ProviderPath)
$null = [System.IO.Directory]::CreateDirectory($LogDirectory)
Import-Module ([WildcardPattern]::Escape("$ProjectRoot/tests/test_support/CapturedCommand.psm1")) -Force

function Get-RelativePath([string]$Path) {
    [System.IO.Path]::GetRelativePath($ProjectRoot, $Path).Replace('\', '/')
}

function Write-Json([string]$Path, $Value) {
    $json = ConvertTo-Json -InputObject $Value -Depth 12
    [System.IO.File]::WriteAllText($Path, $json.Replace("`r`n", "`n") + "`n", $Utf8)
}

# Keep machine-dependent provenance in the logs, not in the reproducible manifest.
Write-Json "$LogDirectory/compiler.json" ([ordered]@{
    baseline_revision = $BaselineRevision
    executable = $Compiler
    sha256 = (Get-FileHash -LiteralPath $Compiler -Algorithm SHA256).Hash.ToLowerInvariant()
    powershell_version = $PSVersionTable.PSVersion.ToString()
})

$entries = [System.Collections.Generic.List[object]]::new()
$outputs = [System.Collections.Generic.List[object]]::new()
$caseNames = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::OrdinalIgnoreCase)
foreach ($suite in @('tests/modules/cases', 'tests/reachability/inputs')) {
    $roots = @(Get-ChildItem -LiteralPath "$ProjectRoot/$suite" -Directory | Sort-Object Name |
        Where-Object { Test-Path -LiteralPath "$($_.FullName)/main.cyt" -PathType Leaf })
    if ($roots.Count -eq 0) { throw "No main.cyt inputs found in $suite" }
    foreach ($case in $roots) {
        if (-not $caseNames.Add($case.Name)) { throw "Duplicate baseline case name: $($case.Name)" }
        # CapturedCommand maps characters such as spaces to underscores in log filenames.
        $caseLogs = Join-Path $LogDirectory "cases/$($case.Name)"
        # flat.cyt is the separate matrix oracle, not an input to main.cyt.
        $inputs = @(Get-ChildItem -LiteralPath $case.FullName -Filter '*.cyt' -File -Recurse |
            Where-Object { $_.Name -ne 'flat.cyt' } | Sort-Object FullName | ForEach-Object {
                [ordered]@{
                    path = Get-RelativePath $_.FullName
                    sha256 = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
                }
            })
        foreach ($profile in @('hosted', 'freestanding')) {
            $arguments = @('main.cyt')
            if ($profile -eq 'freestanding') { $arguments = @('--freestanding', 'main.cyt') }
            $name = "$($case.Name).$profile"
            $result = Invoke-CapturedCommand -Name $name -FilePath $Compiler -ArgumentList $arguments `
                -WorkingDirectory $case.FullName -LogDirectory $caseLogs -TimeoutMilliseconds 30000
            Write-Json "$LogDirectory/$name.command.json" ([ordered]@{
                executable = $Compiler; arguments = $arguments; working_directory = $case.FullName; result = $result
            })
            if (-not $result.Started -or $result.StartError -or $result.TimedOut) {
                throw "Baseline invocation failed for $name; see $LogDirectory"
            }
            if ($result.ExitCode -notin @(0, 1)) { throw "Unexpected compiler exit code for ${name}: $($result.ExitCode)" }
            if ($result.ExitCode -ne 0 -and $result.StdoutText.Length -ne 0) {
                throw "Rejected input emitted C: $name"
            }
            if ($result.ExitCode -eq 0 -and $result.StdoutText.Length -eq 0) {
                throw "Accepted input emitted no C: $name"
            }
            if ($result.StdoutText.Contains("`r")) { throw "Baseline output is not LF: $name" }
            $output = Join-Path $OutputDirectory "$name.c"
            $outputs.Add(@{ Source = $result.StdoutPath; Destination = $output })
            $entries.Add([ordered]@{
                case = $case.Name
                root = "$suite/$($case.Name)/main.cyt"
                working_directory = "$suite/$($case.Name)"
                arguments = $arguments
                inputs = $inputs
                profile = $profile
                baseline_revision = $BaselineRevision
                accepted = ($result.ExitCode -eq 0)
                exit_code = $result.ExitCode
                stdout_path = Get-RelativePath $output
                stdout_sha256 = (Get-FileHash -LiteralPath $result.StdoutPath -Algorithm SHA256).Hash.ToLowerInvariant()
                stderr = $result.StderrText
            })
            Write-Host "$name : exit=$($result.ExitCode)"
        }
    }
}
# Keep the previous baseline intact if a later compiler invocation fails.
$null = [System.IO.Directory]::CreateDirectory($OutputDirectory)
foreach ($file in $outputs) {
    [System.IO.File]::Copy($file.Source, $file.Destination, $true)
}
Write-Json "$OutputDirectory/manifest.json" ([ordered]@{ schema_version = 1; entries = $entries.ToArray() })
Write-Host "Recorded $($entries.Count) entries in $OutputDirectory"
Write-Host "Logs: $LogDirectory"
