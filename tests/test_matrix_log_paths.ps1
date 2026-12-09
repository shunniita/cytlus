# Unix runner log-path contracts. Run with pwsh -NoProfile -File tests/test_matrix_log_paths.ps1.
param([string]$RecordDirectory = '')
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$RepositoryRoot = Split-Path -Parent $PSScriptRoot
if ($IsWindows) { throw 'This contract verifies Unix executable/file collisions; Windows is not covered.' }
if (-not $RecordDirectory) {
    $RunId = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ') + '-' + [guid]::NewGuid().ToString('N')
    $RecordDirectory = Join-Path $RepositoryRoot "target/test-logs/matrix-log-paths/$RunId"
}
$RecordDirectory = [IO.Path]::GetFullPath($RecordDirectory)
if ([IO.Directory]::Exists($RecordDirectory) -or [IO.File]::Exists($RecordDirectory)) { throw 'Refusing to overwrite probe evidence' }
$null = [IO.Directory]::CreateDirectory($RecordDirectory)
$Utf8 = [Text.UTF8Encoding]::new($false)
$Pwsh = (Get-Command pwsh -CommandType Application | Select-Object -First 1).Source
Import-Module "$RepositoryRoot/tests/test_support/CapturedCommand.psm1" -Force
$Checks = [Collections.Generic.List[object]]::new()
$Inputs = [ordered]@{}
$HelperPath = "$RepositoryRoot/tests/test_support/CapturedCommand.psm1"
$Inputs[$HelperPath] = (Get-FileHash $HelperPath -Algorithm SHA256).Hash

function Require([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw $Message }
}

function Add-Check([string]$Name, [bool]$Passed, $Detail) {
    $Checks.Add([ordered]@{ name = $Name; passed = $Passed; detail = $Detail })
    [ordered]@{ checks = $Checks } | ConvertTo-Json -Depth 12 | Set-Content "$RecordDirectory/checks.json" -Encoding utf8
    Require $Passed $Name
}

function Read-RunnerFunctions([string]$Root, [string]$Group) {
    $Path = "$Root/tests/$Group/run_matrix.ps1"
    $Inputs[$Path] = (Get-FileHash $Path -Algorithm SHA256).Hash
    $Tokens = $null; $Errors = $null
    $Ast = [Management.Automation.Language.Parser]::ParseFile($Path, [ref]$Tokens, [ref]$Errors)
    Require ($Errors.Count -eq 0) "parse errors in $Path"
    $Names = @('Invoke-Logged', 'Test-Started', 'Add-Observation', 'Run-Case')
    $Definitions = @($Ast.FindAll({ param($Node) $Node -is [Management.Automation.Language.FunctionDefinitionAst] }, $true) | Where-Object Name -in $Names)
    Require ($Definitions.Count -eq 4) "missing or duplicate function in $Path"
    return [scriptblock]::Create(($Definitions | ForEach-Object { $_.Extent.Text }) -join "`n")
}

function Test-KnownCollision($ErrorRecord, [string]$Ancestor, [string]$Target, [string]$OriginalHash) {
    if (-not [IO.File]::Exists($Ancestor) -or [IO.Directory]::Exists($Ancestor)) { return $false }
    if ((Get-FileHash $Ancestor -Algorithm SHA256).Hash -cne $OriginalHash) { return $false }
    $Exception = $ErrorRecord.Exception
    $IoError = $false
    while ($null -ne $Exception) {
        if ($Exception -is [IO.IOException]) { $IoError = $true }
        $Exception = $Exception.InnerException
    }
    return $IoError -and $ErrorRecord.Exception.ToString().Contains($Target, [StringComparison]::Ordinal)
}

function Invoke-Probe([string]$Group, [string]$Profile, [string]$Kind, [bool]$CollisionControl) {
    $Version = if ($CollisionControl) { 'collision-control' } else { 'current' }
    $Label = "$Group-$Profile-$Kind-$Version"
    $LogDirectory = Join-Path $RecordDirectory $Label
    $null = [IO.Directory]::CreateDirectory($LogDirectory)
    $ProjectRoot = $RepositoryRoot
    $Marker = 'CYTLUS_TRAP_HANDLER'
    $Summary = [Collections.Generic.List[object]]::new()
    $Failures = [Collections.Generic.List[string]]::new()
    $Config = 'gcc-c11-O0'
    $Ancestor = "$LogDirectory/$Config/$Profile"
    $Target = "$Ancestor/probe"
    $null = [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($Ancestor))
    [IO.File]::WriteAllText($Ancestor, 'unchanged executable-path file sentinel', $Utf8)
    $OriginalHash = (Get-FileHash $Ancestor -Algorithm SHA256).Hash
    $Probe = "$LogDirectory/child.ps1"
    $Script = switch ($Kind) {
        'good' { "[Console]::Out.WriteLine('11'); [Console]::Out.WriteLine('7'); exit 0" }
        'wrong-value' { "[Console]::Out.WriteLine('11'); [Console]::Out.WriteLine('8'); exit 0" }
        'stderr' { "[Console]::Out.WriteLine('11'); [Console]::Out.WriteLine('7'); [Console]::Error.WriteLine('unexpected'); exit 0" }
        'exit-seven' { "[Console]::Out.WriteLine('11'); [Console]::Out.WriteLine('7'); exit 7" }
        'missing-executable' { 'exit 0' }
        'timeout' { "[Console]::Out.WriteLine('11'); [Console]::Out.WriteLine('7'); Start-Sleep -Seconds 10" }
        'returning-timeout' { "[Console]::Out.WriteLine('CYTLUS_TRAP_HANDLER'); Start-Sleep -Seconds 10" }
        'returning-early-exit' { "[Console]::Out.WriteLine('CYTLUS_TRAP_HANDLER'); exit 42" }
        default { throw "unknown probe kind $Kind" }
    }
    [IO.File]::WriteAllText($Probe, $Script, $Utf8)
    $Case = [pscustomobject]@{ id = 'probe'; function = '-NoProfile'; value = $Probe; trace = "11`n"; expect = '7' }
    if ($Profile -eq 'returning') { $Case.trace = ''; $Case.expect = 'trap' }
    $Executable = if ($Kind -eq 'missing-executable') { "$LogDirectory/absent-command" } else { $Pwsh }
    $Functions = Read-RunnerFunctions $RepositoryRoot $Group
    . $Functions
    $Caught = $null
    try {
        # Reproduce the former file/directory collision without requiring a historical checkout.
        if ($CollisionControl) { $null = [IO.Directory]::CreateDirectory($Target) }
        else { Run-Case $Config $Profile $Case $Executable }
    } catch { $Caught = $_ }
    Require ((Get-FileHash $Ancestor -Algorithm SHA256).Hash -ceq $OriginalHash) "$Label executable-path file changed"
    if ($CollisionControl) {
        Require ($null -ne $Caught) "$Label did not reproduce original collision"
        $Known = Test-KnownCollision $Caught $Ancestor $Target $OriginalHash
        Add-Check "$Label exact collision" $Known ([ordered]@{ type = $Caught.Exception.GetType().FullName; message = $Caught.Exception.Message; target = $Target; ancestor = $Ancestor; ancestor_sha256 = $OriginalHash })
        Require ($Summary.Count -eq 0 -and -not [IO.File]::Exists("$Target/run.command.json")) "$Label unexpectedly ran a case"
        return [pscustomobject]@{ error = $Caught; ancestor = $Ancestor; target = $Target; hash = $OriginalHash }
    }
    if ($null -ne $Caught) { throw $Caught }
    Require ($Summary.Count -eq 1) "$Label missing observation"
    $CommandPath = "$LogDirectory/observations/$Config/$Profile/probe/run.command.json"
    Require ([IO.File]::Exists($CommandPath)) "$Label wrong or absent observation path"
    $Command = Get-Content $CommandPath -Raw | ConvertFrom-Json
    $Result = $Command.result
    $ShouldPass = $Kind -in @('good', 'returning-timeout')
    Require ($Summary[0].passed -eq $ShouldPass -and ($Failures.Count -eq 0) -eq $ShouldPass) "$Label wrong pass/fail predicate"
    foreach ($Stream in @('Stdout', 'Stderr')) {
        Require ([IO.File]::ReadAllText($Result."${Stream}Path") -ceq $Result."${Stream}Text") "$Label incomplete $Stream log"
    }
    if ($Kind -eq 'missing-executable') { Require (-not $Result.Started -and [bool]$Result.StartError) "$Label start failure not observed" }
    else { Require ($Result.Started -and -not $Result.StartError) "$Label did not start" }
    Require ($Result.TimedOut -eq ($Kind -in @('timeout', 'returning-timeout'))) "$Label wrong timeout observation"
    if ($Kind -eq 'exit-seven') { Require ($Result.ExitCode -eq 7) "$Label wrong child exit" }
    Add-Check "$Label expected decision" $true ([ordered]@{ expected_pass = $ShouldPass; actual_pass = $Summary[0].passed; command = $CommandPath; result = $Result })
}

try {
    foreach ($Group in @('moves', 'defer', 'array_bounds')) {
        foreach ($Profile in @('hosted', 'freestanding')) {
            $Collision = Invoke-Probe $Group $Profile 'good' $true
            # A different exception must never count as proof of the original path collision.
            $Unrelated = $null
            try { throw [InvalidOperationException]::new("unrelated: $($Collision.target)") } catch { $Unrelated = $_ }
            Add-Check "$Group-$Profile reject unrelated type" (-not (Test-KnownCollision $Unrelated $Collision.ancestor $Collision.target $Collision.hash)) 'wrong exception type, same target text'
            $WrongTarget = $null
            $Other = "$RecordDirectory/$Group-$Profile-other-file"
            [IO.File]::WriteAllText($Other, 'other ancestor', $Utf8)
            try { $null = [IO.Directory]::CreateDirectory("$Other/child") } catch { $WrongTarget = $_ }
            Require ($null -ne $WrongTarget) 'different-path control failed to produce an exception'
            Add-Check "$Group-$Profile reject unrelated path" (-not (Test-KnownCollision $WrongTarget $Collision.ancestor $Collision.target $Collision.hash)) 'real IOException, different target path'
            Add-Check "$Group-$Profile reject absent ancestor" (-not (Test-KnownCollision $Collision.error "$RecordDirectory/absent-file" $Collision.target $Collision.hash)) 'original exception but no collision file'
            $null = Invoke-Probe $Group $Profile 'good' $false
        }
        foreach ($Kind in @('wrong-value', 'stderr', 'exit-seven', 'missing-executable', 'timeout')) {
            $null = Invoke-Probe $Group 'hosted' $Kind $false
        }
    }
    $null = Invoke-Probe 'array_bounds' 'returning' 'returning-timeout' $false
    $null = Invoke-Probe 'array_bounds' 'returning' 'returning-early-exit' $false
    Require ($Checks.Count -eq 47) 'missing regression checks'
    foreach ($Entry in $Inputs.GetEnumerator()) { Require ((Get-FileHash $Entry.Key -Algorithm SHA256).Hash -ceq $Entry.Value) "input changed: $($Entry.Key)" }
    $Inputs | ConvertTo-Json | Set-Content "$RecordDirectory/input-hashes.json" -Encoding utf8
    [ordered]@{ passed = $Checks.Count; failed = 0; scope = 'actual extracted runner functions and capture helper with synthetic child processes; not generated C matrix'; inputs = $Inputs } | ConvertTo-Json -Depth 8 | Set-Content "$RecordDirectory/result.json" -Encoding utf8
    Write-Host "PASS runner path contracts checks=$($Checks.Count) logs=$RecordDirectory"
} catch {
    [ordered]@{ error = $_.ToString(); stack = $_.ScriptStackTrace; completed_checks = $Checks.Count } | ConvertTo-Json -Depth 6 | Set-Content "$RecordDirectory/failure.json" -Encoding utf8
    Write-Error $_ -ErrorAction Continue
    exit 1
}
