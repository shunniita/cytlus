Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
Import-Module "$PSScriptRoot/../test_support/CapturedCommand.psm1"

function Assert-CallbackOutcome($Result, [int]$Exit = 0, [string]$Stdout = '', [string]$Stderr = '') {
    if (-not $Result.Started -or $Result.TimedOut -or $Result.StartError) {
        throw "command did not finish normally: $($Result.StartError) timeout=$($Result.TimedOut)"
    }
    if ($Result.ExitCode -ne $Exit) { throw "expected exit $Exit, actual $($Result.ExitCode)" }
    if ($Result.StdoutText -cne $Stdout) { throw 'unexpected stdout' }
    if ($Result.StderrText -cne $Stderr) { throw 'unexpected stderr' }
}

function Invoke-CallbackCommand([string]$Name, [string]$Executable, [string[]]$Arguments,
    [string]$Root, [string]$Directory, [int]$TimeoutMilliseconds = 120000) {
    $result = Invoke-CapturedCommand -Name $Name -FilePath $Executable -ArgumentList $Arguments `
        -WorkingDirectory $Root -LogDirectory $Directory -TimeoutMilliseconds $TimeoutMilliseconds
    $record = [ordered]@{
        Executable = $Executable; Arguments = $Arguments; WorkingDirectory = $Root
        Result = $result
        StdoutHash = (Get-FileHash -LiteralPath $result.StdoutPath -Algorithm SHA256).Hash
        StderrHash = (Get-FileHash -LiteralPath $result.StderrPath -Algorithm SHA256).Hash
    }
    $record | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath "$Directory/$Name.json" -Encoding utf8
    return $result
}

function Assert-CallbackCompileOutcome($Result, [bool]$Msvc) {
    if ($Msvc) {
        Assert-CallbackOutcome $Result -Stdout $Result.StdoutText
        if ($Result.StdoutText -match '\bwarning C[0-9]+\b') { throw 'MSVC compiler diagnostics' }
    } else {
        Assert-CallbackOutcome $Result
    }
}

function Get-CallbackSelection([string[]]$Values, [string[]]$Allowed) {
    $selected = @($Values | ForEach-Object { $_.Split(',').Trim() })
    if ($selected.Count -eq 0) { throw 'empty configuration selection' }
    $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($value in $selected) {
        if ($value -cnotin $Allowed -or -not $seen.Add($value)) { throw "invalid or duplicate configuration '$value'" }
    }
    return $selected
}

function Assert-CallbackCase($Result, $Case, [string]$Profile, [bool]$WindowsPlatform = $IsWindows) {
    $expectedExit = $Case.Exit
    $expectedOutput = $Case.Stdout
    if ($Case.PSObject.Properties['Trap'] -and $Case.Trap) {
        if ($Profile -ceq 'freestanding') {
            $expectedExit = 42
            $expectedOutput += "CYTLUS_TRAP_HANDLER`n"
        } else {
            $expectedExit = if ($WindowsPlatform) { 3 } else { 134 }
        }
    }
    $normalized = $Result.PSObject.Copy()
    $normalized.StdoutText = $Result.StdoutText.Replace("`r`n", "`n")
    Assert-CallbackOutcome $normalized -Exit $expectedExit -Stdout $expectedOutput -Stderr $Case.Stderr
}

function Assert-CallbackEntries([string]$Generated, [int]$Expected) {
    $actual = [regex]::Matches($Generated, '(?m)^static [^\r\n]+ cytlus_callback_[0-9]+\([^;\r\n]*\) \{').Count
    if ($actual -ne $Expected) { throw "callback entry count $actual, expected $Expected" }
}

Export-ModuleMember -Function Assert-CallbackOutcome, Assert-CallbackCompileOutcome, Invoke-CallbackCommand, Get-CallbackSelection, Assert-CallbackCase, Assert-CallbackEntries
