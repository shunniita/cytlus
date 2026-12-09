param(
    [Parameter(Mandatory)][string]$Compiler,
    [Parameter(Mandatory)][string]$ApiDriver,
    [Parameter(Mandatory)][string]$LogDirectory,
    [Parameter(Mandatory)][string]$Revision,
    [string]$BaselineManifest,
    [switch]$CheckComparison
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$Root = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$LogDirectory = [IO.Path]::GetFullPath($LogDirectory, $Root)
Import-Module "$Root/tests/test_support/CapturedCommand.psm1" -Force
if ($BaselineManifest) {
    $BaselineManifest = [IO.Path]::GetFullPath($BaselineManifest, $Root)
    $baselineDirectory = Split-Path $BaselineManifest
    if ($baselineDirectory -eq $LogDirectory) { throw 'capture directory overlaps the baseline' }
}

function Get-Digest($Path) {
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash
}

function Assert-SameObservations($Expected, $Actual) {
    if ($Expected.Count -eq 0 -or $Expected.Count -ne $Actual.Count) {
        throw "observation count differs: $($Expected.Count) vs $($Actual.Count)"
    }
    foreach ($i in 0..($Expected.Count - 1)) {
        if (($Expected[$i] | ConvertTo-Json -Compress) -cne ($Actual[$i] | ConvertTo-Json -Compress)) {
            throw "observation differs: $($Expected[$i].input) $($Expected[$i].entry) $($Expected[$i].profile)"
        }
    }
}

function Assert-RejectedComparison($Expected, $Actual) {
    try { Assert-SameObservations $Expected $Actual }
    catch { return }
    throw 'comparison accepted a changed or missing observation'
}

$Compiler = [IO.Path]::GetFullPath($Compiler, $Root)
$ApiDriver = [IO.Path]::GetFullPath($ApiDriver, $Root)
$inputs = @(git -C $Root ls-tree -r --name-only d28c18cdabb6100a41961345f99b7becaddf1eb0 |
    Where-Object { $_ -match '\.cyt$' })
if ($LASTEXITCODE -ne 0 -or $inputs.Count -eq 0) { throw 'could not enumerate baseline inputs' }
$inputs += 'tests/generic_functions/accepted.cyt', 'tests/generic_functions/rejected.cyt'
$rows = [Collections.Generic.List[object]]::new()
$sourceHashes = [ordered]@{}
foreach ($inputPath in $inputs) {
    $path = Join-Path $Root $inputPath
    $sourceHashes[$inputPath] = Get-Digest $path
    foreach ($profile in 'hosted', 'freestanding') {
        foreach ($entry in 'cli', 'single', 'program') {
            if ($entry -eq 'cli') {
                $exe = $Compiler
                $arguments = @($path)
                if ($profile -eq 'freestanding') { $arguments = @('--freestanding', $path) }
            } else {
                $exe = $ApiDriver
                $arguments = @($entry, $profile, $path)
            }
            $result = Invoke-CapturedCommand -Name ("{0:D4}-{1}-{2}" -f $rows.Count, $entry, $profile) `
                -FilePath $exe -ArgumentList $arguments -WorkingDirectory $Root -LogDirectory $LogDirectory
            if (-not $result.Started -or $result.TimedOut -or $result.StartError -or $result.ExitCode -notin 0,1) {
                throw "failed capture for $inputPath ${entry}: $($result.ExitCode)"
            }
            if ($inputPath -like '*/generic_functions/*.cyt') {
                $expectedExit = [int]($inputPath.EndsWith('/rejected.cyt'))
                if ($result.ExitCode -ne $expectedExit) { throw "unexpected result for $inputPath ${entry}: $($result.StderrText)" }
            }
            $rows.Add([ordered]@{
                input = $inputPath; entry = $entry; profile = $profile; exit = $result.ExitCode
                stdout = Get-Digest $result.StdoutPath; stderr = Get-Digest $result.StderrPath
            })
        }
    }
}
$manifest = [ordered]@{
    revision = $Revision; compiler = $Compiler; compiler_sha256 = Get-Digest $Compiler
    api_driver = $ApiDriver; api_driver_sha256 = Get-Digest $ApiDriver
    api_source_sha256 = Get-Digest "$PSScriptRoot/api.rs"
    sources = $sourceHashes; rows = $rows
}
$manifest | ConvertTo-Json -Depth 6 | Set-Content -Encoding utf8 "$LogDirectory/manifest.json"

if ($BaselineManifest) {
    $expected = Get-Content -Raw $BaselineManifest | ConvertFrom-Json -AsHashtable
    if (($expected.sources | ConvertTo-Json -Compress) -cne ($sourceHashes | ConvertTo-Json -Compress) -or
        $expected.api_source_sha256 -cne $manifest.api_source_sha256) { throw 'baseline input hashes differ' }
    Assert-SameObservations $expected.rows $rows
    for ($i = 0; $i -lt $rows.Count; $i++) {
        foreach ($stream in 'stdout', 'stderr') {
            $file = "{0:D4}-{1}-{2}.{3}.log" -f $i, $rows[$i].entry, $rows[$i].profile, $stream
            $before = [IO.File]::ReadAllBytes((Join-Path $baselineDirectory $file))
            $after = [IO.File]::ReadAllBytes((Join-Path $LogDirectory $file))
            if (-not [Linq.Enumerable]::SequenceEqual[byte]($before, $after)) {
                throw "captured bytes differ: $file"
            }
        }
    }
}
if ($CheckComparison) {
    Assert-SameObservations $rows $rows
    $first = [ordered]@{}
    foreach ($key in $rows[0].Keys) { $first[$key] = $rows[0][$key] }
    $original = [IO.File]::ReadAllBytes("$LogDirectory/0000-cli-hosted.stdout.log")
    foreach ($suffix in @(" ", "`r`n")) {
        $changed = "$LogDirectory/whitespace-control.c"
        [IO.File]::WriteAllBytes($changed, $original + [Text.Encoding]::UTF8.GetBytes($suffix))
        $first.stdout = Get-Digest $changed
        Assert-RejectedComparison $rows (@($first) + @($rows.GetRange(1, $rows.Count - 1).ToArray()))
    }
    Assert-RejectedComparison $rows $rows.GetRange(1, $rows.Count - 1)
}
$accepted = @($rows | Where-Object { $_.exit -eq 0 }).Count
Write-Host "inputs=$($inputs.Count) observations=$($rows.Count) accepted=$accepted rejected=$($rows.Count - $accepted)"
