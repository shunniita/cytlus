param(
    [AllowEmptyCollection()][string[]]$Standards = @('c11'),
    [string]$RecordDirectory = '',
    [switch]$LibraryOnly
)

function Get-OrderMatrixLanes([AllowEmptyCollection()][string[]]$Standards) {
    # Comma-separated input also works with pwsh -File, which cannot pass an array on every host.
    $Selected = @($Standards | ForEach-Object { $_.Split(',') })
    if ($Selected.Count -eq 0) { throw 'order matrix standards empty' }
    $Seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($Standard in $Selected) {
        if ($Standard -cnotin @('c99', 'c11', 'c17', 'c23') -or -not $Seen.Add($Standard)) {
            throw "order matrix standard invalid or duplicate: $Standard"
        }
        foreach ($Compiler in @('gcc', 'clang')) {
            foreach ($Opt in @('O0', 'O2')) {
                [pscustomobject]@{ Name = "order-$Compiler-$Standard-$Opt"; Compiler = $Compiler; Standard = $Standard; Opt = $Opt }
            }
        }
    }
}

function Assert-OrderMatrixLanes([AllowEmptyCollection()][object[]]$Lanes, [string[]]$Standards) {
    $Expected = @(Get-OrderMatrixLanes $Standards)
    if ($Lanes.Count -ne $Expected.Count) { throw 'order matrix lane count mismatch or empty' }
    for ($Index = 0; $Index -lt $Expected.Count; $Index++) {
        foreach ($Property in @('Name', 'Compiler', 'Standard', 'Opt')) {
            if ($Lanes[$Index].$Property -cne $Expected[$Index].$Property) {
                throw 'order matrix lane missing, duplicate or out of order'
            }
        }
    }
}

function Assert-OrderMatrixLogs($Result) {
    $Utf8 = [Text.UTF8Encoding]::new($false, $true)
    foreach ($Stream in @('Stdout', 'Stderr')) {
        $Path = $Result."${Stream}Path"
        if (-not $Path -or -not [IO.File]::Exists($Path)) { throw 'order matrix captured log missing' }
        if ([IO.File]::ReadAllText($Path, $Utf8) -cne $Result."${Stream}Text") { throw 'order matrix captured log incomplete' }
    }
}

function Assert-OrderMatrixLaneResult($Result, $Lane, [string]$Directory) {
    if ($Result.Started -isnot [bool] -or -not $Result.Started -or $Result.StartError -or
        $Result.TimedOut -isnot [bool] -or $Result.TimedOut -or $Result.ExitCode -ne 0) {
        throw 'order matrix command failed, did not start, or timed out'
    }
    Assert-OrderMatrixLogs $Result
    $Candidates = @($Result.StdoutText -split '\r?\n' | Where-Object { $_ -match '^\s*PASS order harness contracts' })
    if ($Candidates.Count -ne 1) { throw 'order matrix summary missing or duplicate' }
    $Pattern = '^PASS order harness contracts ' + [regex]::Escape("$($Lane.Compiler) $($Lane.Standard) $($Lane.Opt)") +
        ' checks=(?<checks>[1-9][0-9]*) logs=' + [regex]::Escape($Directory) + '$'
    $Match = [regex]::Match($Candidates[0], $Pattern)
    [int]$Checks = 0
    if (-not $Match.Success -or -not [int]::TryParse($Match.Groups['checks'].Value, [ref]$Checks)) {
        throw 'order matrix summary invalid or wrong lane'
    }
    $Contracts = [IO.File]::ReadAllText((Join-Path $Directory 'contracts.json')) | ConvertFrom-Json
    if ($Contracts.outcome -cne 'passed' -or $Contracts.compiler -cne $Lane.Compiler -or
        $Contracts.standard -cne $Lane.Standard -or $Contracts.optimization -cne $Lane.Opt -or
        $Contracts.checks -ne $Checks -or $Contracts.unitOnly -isnot [bool] -or $Contracts.unitOnly) {
        throw 'order matrix harness evidence incomplete or mismatched'
    }
    # test_order owns oracle/hash/mutation validation. The dispatcher also requires the completed
    # positive record so an empty case suite or a unit-only run cannot count as a matrix lane.
    $Positive = [IO.File]::ReadAllText((Join-Path $Directory 'positive/record.json')) | ConvertFrom-Json
    if ($Positive.outcome -cne 'passed' -or $Positive.compiler -cne $Lane.Compiler -or
        $Positive.standard -cne $Lane.Standard -or $Positive.optimization -cne $Lane.Opt) {
        throw 'order matrix positive evidence failed or mismatched'
    }
    $Ids = @((Import-Csv -LiteralPath (Join-Path $PSScriptRoot 'order_oracles.csv')).id)
    if ($Ids.Count -eq 0 -or $Positive.cases.Count -ne (2 * $Ids.Count)) { throw 'order matrix cases empty or incomplete' }
    $Index = 0
    foreach ($Mode in @('trace', 'original')) {
        foreach ($Id in $Ids) {
            $Case = $Positive.cases[$Index++]
            if ($Case.mode -cne $Mode -or $Case.id -cne $Id -or $Case.passed -isnot [bool] -or -not $Case.passed) {
                throw 'order matrix case missing, duplicate, or failed'
            }
        }
    }
    $ExpectedCommands = @('compiler-version', 'compiler-family', 'cargo-build', 'generate')
    foreach ($Mode in @('trace', 'original')) {
        $ExpectedCommands += @("build-$Mode", "list-$Mode")
        $ExpectedCommands += @($Ids | ForEach-Object { "$Mode-$_" })
    }
    if ($Positive.commands.Count -ne $ExpectedCommands.Count) { throw 'order matrix command evidence empty or incomplete' }
    for ($Index = 0; $Index -lt $ExpectedCommands.Count; $Index++) {
        $Command = $Positive.commands[$Index]
        if ($Command.name -cne $ExpectedCommands[$Index] -or $Command.result.Name -cne $ExpectedCommands[$Index] -or
            $Command.result.Started -isnot [bool] -or -not $Command.result.Started -or $Command.result.StartError) {
            throw 'order matrix command evidence missing, duplicated or failed'
        }
        Assert-OrderMatrixLogs $Command.result
    }
    $Family = $Positive.commands | Where-Object name -CEQ 'compiler-family'
    if ($Family.result.TimedOut -or $Family.result.ExitCode -ne 0 -or $Family.result.StdoutText.Trim() -cne $Lane.Compiler) {
        throw 'order matrix compiler family mismatch'
    }
    foreach ($Build in $Positive.commands | Where-Object name -CIn 'build-trace','build-original') {
        if (-not $Family.executable -or $Build.executable -cne $Family.executable) { throw 'order matrix compiler executable mismatch' }
    }
}

function Invoke-OrderMatrix([AllowEmptyCollection()][object[]]$Lanes, [string[]]$Standards,
    [string]$RepositoryRoot, [string]$LogDirectory) {
    Assert-OrderMatrixLanes $Lanes $Standards
    if ([IO.Directory]::Exists($LogDirectory) -and @(Get-ChildItem -LiteralPath $LogDirectory -Force).Count -gt 0) {
        throw 'order matrix requires an empty record directory'
    }
    $null = [IO.Directory]::CreateDirectory($LogDirectory)
    $Records = [Collections.Generic.List[object]]::new()
    $Inputs = @(foreach ($Path in @($PSCommandPath, (Join-Path $PSScriptRoot 'test_order.ps1'),
        (Join-Path $PSScriptRoot 'order_mutations.ps1'), (Join-Path $PSScriptRoot 'run_order.ps1'),
        (Join-Path $PSScriptRoot '../test_support/CapturedCommand.psm1'), (Join-Path $PSScriptRoot '../test_support/CargoArtifact.psm1'))) {
        $Copy = Join-Path $LogDirectory ([IO.Path]::GetFileName($Path))
        [IO.File]::Copy($Path, $Copy)
        @{ path = $Copy; sha256 = (Get-FileHash -LiteralPath $Copy -Algorithm SHA256).Hash }
    })
    foreach ($Lane in $Lanes) {
        $Directory = Join-Path $LogDirectory $Lane.Name
        $Arguments = @('-NoProfile', '-File', (Join-Path $PSScriptRoot 'test_order.ps1'),
            '-Compiler', $Lane.Compiler, '-Standard', $Lane.Standard, '-Opt', $Lane.Opt, '-RecordDirectory', $Directory)
        $Result = $null
        $Failure = $null
        try {
            $Result = Invoke-CapturedCommand -Name $Lane.Name -FilePath 'pwsh' -ArgumentList $Arguments `
                -WorkingDirectory $RepositoryRoot -LogDirectory $LogDirectory -TimeoutMilliseconds 300000
            Assert-OrderMatrixLaneResult $Result $Lane $Directory
            Write-Host "$($Lane.Name) ok exit=$($Result.ExitCode) duration=$($Result.DurationMs)ms logs=$Directory"
        } catch {
            $Failure = $_.Exception.Message
            Write-Host "FAIL $($Lane.Name): $Failure"
            if ($null -ne $Result) {
                Write-Host "exit code: $($Result.ExitCode)"
                Write-Host "stdout log: $($Result.StdoutPath)"
                Write-Host "stderr log: $($Result.StderrPath)"
                Write-Host '--- stdout ---'
                [Console]::Out.WriteLine($Result.StdoutText)
                Write-Host '--- stderr ---'
                [Console]::Out.WriteLine($Result.StderrText)
            }
        }
        $Records.Add([pscustomobject]@{ lane = $Lane; passed = ($null -eq $Failure); failure = $Failure;
            executable = 'pwsh'; arguments = $Arguments; workingDirectory = $RepositoryRoot; timeoutMilliseconds = 300000; result = $Result })
        # Retain partial progress too if the matrix process itself is later interrupted.
        [IO.File]::WriteAllText((Join-Path $LogDirectory 'matrix.json'), (@{
            inputs = $Inputs; expected = $Lanes; lanes = @($Records.ToArray()); complete = ($Records.Count -eq $Lanes.Count)
        } | ConvertTo-Json -Depth 25))
    }
    $Failed = @($Records | Where-Object passed -eq $false).Count
    [pscustomobject]@{ Succeeded = ($Failed -eq 0); Total = $Lanes.Count; Passed = ($Lanes.Count - $Failed); Failed = $Failed }
}

if ($LibraryOnly) { return }
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$Root = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$Logs = if ($RecordDirectory) { [IO.Path]::GetFullPath($RecordDirectory) } else {
    Join-Path $Root "target/test-logs/evaluation-order/matrix-$([DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ'))-$PID"
}
try {
    Import-Module ([WildcardPattern]::Escape("$PSScriptRoot/../test_support/CapturedCommand.psm1")) -Force
    $Lanes = @(Get-OrderMatrixLanes $Standards)
    $Summary = Invoke-OrderMatrix $Lanes $Standards $Root $Logs
    Write-Output "合計: $($Summary.Total)  PASS: $($Summary.Passed)  FAIL: $($Summary.Failed)  SKIP: 0"
    Write-Output "logs: $Logs"
    if ($Summary.Succeeded) { exit 0 }
} catch {
    [Console]::Error.WriteLine("FAIL order matrix: $($_.Exception.Message) logs=$Logs")
}
exit 1
