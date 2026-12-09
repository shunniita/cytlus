# Compares the Windows float qualification results of two checkouts (requirements 4.3 and 4.4).
# Each checkout builds and reads its own candidate, because the release reader rejects records
# whose source and input hashes differ from the checkout that reads them.
param(
    [Parameter(Mandatory)][string]$BaseRoot,
    [Parameter(Mandatory)][string]$NewRoot,
    [Parameter(Mandatory)][string]$OutDir,
    [Parameter(Mandatory)][string]$BaselineRecord
)
$ErrorActionPreference = 'Stop'
$null = [IO.Directory]::CreateDirectory($OutDir)

function Invoke-Logged([string]$Name, [string]$Root, [string[]]$Arguments) {
    $Out = Join-Path $OutDir "$Name.stdout.log"; $Err = Join-Path $OutDir "$Name.stderr.log"
    $P = Start-Process -FilePath 'pwsh' -ArgumentList $Arguments -WorkingDirectory $Root -NoNewWindow -Wait -PassThru `
        -RedirectStandardOutput $Out -RedirectStandardError $Err
    @{ exit = $P.ExitCode; stdout = [IO.File]::ReadAllText($Out) }
}

# Runs inside the checkout's own modules so that each version judges the same mutations.
$MutationScript = @'
param($Root, $Candidate, $Work)
$ErrorActionPreference = 'Stop'
Import-Module "$Root/tests/float/FloatRelease.psm1" -Force
Import-Module "$Root/tests/float/FloatRecord.psm1" -Force
$Run = Get-Content -LiteralPath "$Candidate/run.json" -Raw | ConvertFrom-Json -AsHashtable
$Q = Join-Path $Work 'qualification'; $null = [IO.Directory]::CreateDirectory($Q)
foreach ($E in $Run.cells) { Copy-Item -LiteralPath (Join-Path $Candidate (Split-Path $E.record)) -Destination (Join-Path $Q $E.name) -Recurse }
$Cell = Join-Path $Q $Run.cells[0].name; $RecordPath = Join-Path $Cell 'record.json'
$Original = [IO.File]::ReadAllBytes($RecordPath)
$Result = [ordered]@{}
$Mutations = [ordered]@{
    'crt-observation-removed' = { param($R) $null = $R.runtime.cRuntime.Remove('importedDLLs') }
    'abi-observation-removed' = { param($R) $null = $R.runtime.Remove('abi') }
    'calibration-mismatch'    = { param($R) $R.runtime.calibration.associationHash = '0' * 64 }
}
foreach ($Name in $Mutations.Keys) {
    try {
        $R = [Text.Encoding]::UTF8.GetString($Original) | ConvertFrom-Json -AsHashtable -DateKind String
        & $Mutations[$Name] $R; Write-FloatJson $RecordPath $R
        $T = Test-FloatRecord $Cell $Root; $Result[$Name] = "ready=$($T.ready) reason=$($T.reason)"
    } finally { [IO.File]::WriteAllBytes($RecordPath, $Original) }
}
$Moved = Join-Path $Work 'held-out'; Move-Item -LiteralPath $Cell -Destination $Moved
$T = Test-FloatRelease $Q $Root; $Result['15-configurations'] = "ready=$($T.ready) reasons=$($T.reasons -join ' | ')"
Move-Item -LiteralPath $Moved -Destination $Cell
Copy-Item -LiteralPath $Cell -Destination (Join-Path $Q 'duplicate') -Recurse
$T = Test-FloatRelease $Q $Root; $Result['duplicate-configuration'] = "ready=$($T.ready) reasons=$($T.reasons -join ' | ')"
$Result | ConvertTo-Json -Compress
'@
$HashScript = @'
param($Root, $Record)
Import-Module "$Root/tests/float/FloatRecord.psm1" -Force
$R = Get-Content -LiteralPath $Record -Raw | ConvertFrom-Json -AsHashtable -DateKind String
[ordered]@{ configuration = Get-FloatConfigurationHash (Get-FloatRecordConfiguration $R); association = Get-FloatCalibrationAssociationHash $R } | ConvertTo-Json -Compress
'@
$MutationFile = Join-Path $OutDir 'mutations.ps1'; [IO.File]::WriteAllText($MutationFile, $MutationScript)
$HashFile = Join-Path $OutDir 'hashes.ps1'; [IO.File]::WriteAllText($HashFile, $HashScript)

$Report = [ordered]@{}
foreach ($Version in @(@('base', $BaseRoot), @('new', $NewRoot))) {
    $Name = $Version[0]; $Root = [IO.Path]::GetFullPath($Version[1])
    $Float = Invoke-Logged "$Name-float" $Root @('-NoProfile', '-File', "$Root/tests/float/run_float.ps1")
    $Line = [regex]::Match($Float.stdout, '(?m)^(qualified|unverified|nonconforming) float candidate cells=\d+ calibrations=\d+ logs=(.+?)\r?$')
    $Candidate = $Line.Groups[2].Value
    $Run = Get-Content -LiteralPath "$Candidate/run.json" -Raw | ConvertFrom-Json -AsHashtable
    $States = [ordered]@{}
    foreach ($E in @($Run.cells) + @($Run.calibrations)) {
        $States[$E.name] = (Get-Content -LiteralPath (Join-Path $Candidate $E.record) -Raw | ConvertFrom-Json -AsHashtable).result.status
    }
    $Release = Invoke-Logged "$Name-release" $Root @('-NoProfile', '-File', "$Root/tests/float/test_release.ps1", '-CandidateLog', (Join-Path $OutDir "$Name-float.stdout.log"))
    # Other PASS lines embed run-specific directories; rejection lines carry only the judged reason.
    $Passes = @([regex]::Matches($Release.stdout, '(?m)^PASS (.+?)\r?$') | ForEach-Object { $_.Groups[1].Value } | Where-Object { $_ -match 'rejected|NOT_READY' })
    $Work = Join-Path $OutDir "$Name-mutations"
    $Mutation = Invoke-Logged "$Name-mutations" $Root @('-NoProfile', '-File', $MutationFile, $Root, $Candidate, $Work)
    $Hash = Invoke-Logged "$Name-hashes" $Root @('-NoProfile', '-File', $HashFile, $Root, $BaselineRecord)
    $Report[$Name] = [ordered]@{
        floatExit = $Float.exit; candidate = $Candidate; runStatus = $Run.result.status; states = $States
        releaseExit = $Release.exit; releasePasses = $Passes
        mutations = ($Mutation.stdout.Trim() | ConvertFrom-Json -AsHashtable); hashes = ($Hash.stdout.Trim() | ConvertFrom-Json -AsHashtable)
    }
}
$B = $Report.base; $N = $Report.new
$Checks = [ordered]@{
    floatExit = $B.floatExit -eq $N.floatExit
    runStatus = $B.runStatus -ceq $N.runStatus
    recordStates = ($B.states | ConvertTo-Json -Compress) -ceq ($N.states | ConvertTo-Json -Compress)
    releaseExit = $B.releaseExit -eq $N.releaseExit
    basePassesKept = @($B.releasePasses | Where-Object { $N.releasePasses -cnotcontains $_ }).Count -eq 0
    mutationReasons = ($B.mutations | ConvertTo-Json -Compress) -ceq ($N.mutations | ConvertTo-Json -Compress)
    baselineHashes = ($B.hashes | ConvertTo-Json -Compress) -ceq ($N.hashes | ConvertTo-Json -Compress)
}
$Report.checks = $Checks
$Report.missingBasePasses = @($B.releasePasses | Where-Object { $N.releasePasses -cnotcontains $_ })
$Report | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $OutDir 'comparison.json') -Encoding utf8
$Checks.GetEnumerator() | ForEach-Object { "{0}: {1}" -f $_.Key, $(if ($_.Value) { 'same' } else { 'DIFFERENT' }) }
if (@($Checks.Values | Where-Object { -not $_ }).Count) { exit 1 }
