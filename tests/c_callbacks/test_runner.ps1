$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
Import-Module "$PSScriptRoot/RuntimeSupport.psm1" -Force

function New-Result {
    @{ Started = $true; TimedOut = $false; StartError = $null; ExitCode = 0; StdoutText = ''; StderrText = '' }
}

Assert-CallbackOutcome (New-Result)
$banner = New-Result
$banner.StdoutText = "scenario.c`n"
Assert-CallbackCompileOutcome $banner $true
$banner.StdoutText += "warning C4101: unreferenced local variable`n"
$rejected = $false
try { Assert-CallbackCompileOutcome $banner $true } catch { $rejected = $true }
if (-not $rejected) { throw 'accepted MSVC warning' }
$checks = @(
    @{ Field = 'ExitCode'; Value = 1 },
    @{ Field = 'StdoutText'; Value = "CYTLUS_TRAP_HANDLER`n" },
    @{ Field = 'StderrText'; Value = "unexpected`n" },
    @{ Field = 'Started'; Value = $false },
    @{ Field = 'TimedOut'; Value = $true },
    @{ Field = 'StartError'; Value = 'cannot start process' }
)
foreach ($check in $checks) {
    $result = New-Result
    $result[$check.Field] = $check.Value
    $rejected = $false
    try { Assert-CallbackOutcome $result } catch { $rejected = $true }
    if (-not $rejected) { throw "accepted broken runtime boundary: $($check.Field)" }
}
foreach ($selection in @(@('gcc', 'gcc'), @('unknown'), @(''))) {
    $rejected = $false
    try { $null = Get-CallbackSelection $selection @('gcc', 'clang', 'msvc') } catch { $rejected = $true }
    if (-not $rejected) { throw "accepted invalid configuration: $selection" }
}
$selected = @(Get-CallbackSelection @('gcc,clang') @('gcc', 'clang', 'msvc'))
if (($selected -join ',') -cne 'gcc,clang') { throw 'lost matrix compiler selection' }
Write-Output 'PASS callback runner boundaries (6 outcomes, 4 selections, MSVC banner/warning)'

$trap = [pscustomobject]@{ Exit = 0; Stdout = "mark 1`n"; Stderr = ''; Trap = $true }
foreach ($profile in @('hosted', 'freestanding')) {
    $result = [pscustomobject](New-Result)
    $result.ExitCode = if ($profile -ceq 'hosted') { 3 } else { 42 }
    $result.StdoutText = if ($profile -ceq 'hosted') { "mark 1`r`n" } else { "mark 1`r`nCYTLUS_TRAP_HANDLER`r`n" }
    Assert-CallbackCase $result $trap $profile $true
    $result.StdoutText = "mark 1`nFORBIDDEN C call`n"
    $rejected = $false
    try { Assert-CallbackCase $result $trap $profile $true } catch { $rejected = $true }
    if (-not $rejected) { throw 'accepted C invocation after trap' }
}
$linux = [pscustomobject](New-Result)
$linux.ExitCode = 134
$linux.StdoutText = "mark 1`n"
Assert-CallbackCase $linux $trap 'hosted' $false
Assert-CallbackEntries "static void cytlus_callback_0(void);`nstatic void cytlus_callback_0(void) {`n}" 1
$rejected = $false
try { Assert-CallbackEntries 'static void cytlus_callback_0(void);' 1 } catch { $rejected = $true }
if (-not $rejected) { throw 'accepted eliminated callback entry' }
Write-Output 'PASS profile trap outcomes, forbidden call trace, callback entry elimination'
