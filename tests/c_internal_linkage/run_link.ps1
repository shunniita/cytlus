#!/usr/bin/env pwsh
# Links and runs generated C under the internal-linkage rules with gcc and clang, hosted and freestanding:
# same-name coexistence, external entry points, link dependencies, stops, newly accepted input, and
# the frozen behaviour of the pre-change compiler.
param()

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$ProjectRoot = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$RunId = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ') + "-$PID"
$LogDirectory = Join-Path $ProjectRoot "target/test-logs/c-internal-linkage-link/$RunId"
$null = [IO.Directory]::CreateDirectory($LogDirectory)
Import-Module ([WildcardPattern]::Escape("$ProjectRoot/tests/test_support/CapturedCommand.psm1")) -Force
Import-Module ([WildcardPattern]::Escape("$ProjectRoot/tests/test_support/CargoArtifact.psm1")) -Force
$Utf8 = [Text.UTF8Encoding]::new($false)
$suffix = if ($IsWindows) { '.exe' } else { '' }
$LinkDir = "$PSScriptRoot/link"
$Compat = "$PSScriptRoot/compat"
$FamilyProbe = "$ProjectRoot/tests/test_support/compiler_family.c.in"
$Flags = @('-std=c11', '-Wall', '-Wextra', '-Werror', '-Werror=unused-function', '-pedantic-errors')
$Failures = [Collections.Generic.List[string]]::new()
$Count = 0

function Invoke-Logged([string]$Name, [string]$FilePath, [string[]]$Arguments, [string]$Dir, [int]$Timeout = 120000) {
    $null = [IO.Directory]::CreateDirectory($Dir)
    Invoke-CapturedCommand -Name $Name -FilePath $FilePath -ArgumentList $Arguments `
        -WorkingDirectory $ProjectRoot -LogDirectory $Dir -TimeoutMilliseconds $Timeout
}

function Test-Completed($Result) {
    $Result.Started -and -not $Result.StartError -and -not $Result.TimedOut -and $Result.ExitCode -eq 0
}

function Add-Observation([string]$Name, [bool]$Passed, [string]$Detail) {
    $script:Count++
    if ($Passed) { Write-Host "PASS $Name" } else {
        Write-Host "FAIL $Name : $Detail" -ForegroundColor Red
        $Failures.Add($Name)
    }
}

function Stop-Run([string]$Message) {
    Add-Observation 'setup' $false $Message
    exit 1
}

$build = Invoke-Logged 'cargo-build' 'cargo' @('build', '--quiet', '--message-format=json-render-diagnostics') $LogDirectory
if (-not (Test-Completed $build)) { Stop-Run "cargo build failed; see $LogDirectory" }
try { $CytlusExe = Get-CytlusCargoExecutable $build.StdoutText } catch { Stop-Run $_.Exception.Message }

$Compilers = [ordered]@{}
foreach ($compiler in @('gcc', 'clang')) {
    $path = (Get-Command $compiler -CommandType Application | Select-Object -First 1).Source
    $family = Invoke-Logged "$compiler-family" $path @('-E', '-P', '-x', 'c', $FamilyProbe) $LogDirectory
    if (-not (Test-Completed $family)) { Stop-Run "$compiler family probe failed" }
    if ($family.StdoutText.Trim() -cne $compiler) { Stop-Run "compiler family mismatch: expected $compiler" }
    $Compilers[$compiler] = $path
}

# Writes the generated C (and optionally the header); returns the compile result.
function Convert-Cytlus([string]$Source, [string]$Profile, [string]$Dir, [string]$Header = '') {
    $arguments = @($Source)
    if ($Profile -eq 'freestanding') { $arguments = @('--freestanding') + $arguments }
    if ($Header) { $arguments += @('--emit-header', $Header) }
    $t = Invoke-Logged 'transpile' $CytlusExe $arguments $Dir
    if (Test-Completed $t) { [IO.File]::WriteAllText("$Dir/generated.c", $t.StdoutText, $Utf8) }
    return $t
}

# Units are @{ Src; Flags } pairs, each compiled with -c and then linked into one program.
function Build-Exe([string]$Dir, [string]$Compiler, $Units, [string[]]$CommonFlags) {
    $objects = @()
    $index = 0
    foreach ($unit in $Units) {
        $object = "$Dir/unit$index.o"
        $r = Invoke-Logged "compile$index" $Compilers[$Compiler] (@($unit.Src, '-c', '-o', $object) + $CommonFlags + $unit.Flags) $Dir
        if (-not (Test-Completed $r)) { return [pscustomobject]@{ Ok = $false; Stage = 'compile'; Text = $r.StderrText; Exe = $null } }
        $objects += $object
        $index++
    }
    $exe = "$Dir/program$suffix"
    $l = Invoke-Logged 'link' $Compilers[$Compiler] ($objects + @('-o', $exe)) $Dir
    if (-not (Test-Completed $l)) { return [pscustomobject]@{ Ok = $false; Stage = 'link'; Text = $l.StderrText; Exe = $null } }
    return [pscustomobject]@{ Ok = $true; Stage = 'done'; Text = ''; Exe = $exe }
}

function Get-GeneratedUnit([string]$Profile, [string[]]$Extra = @()) {
    $flags = [Collections.Generic.List[string]]::new()
    if ($Profile -eq 'freestanding') { $flags.AddRange([string[]]@('-ffreestanding', '-fno-builtin')) }
    if ($Extra) { $flags.AddRange($Extra) }
    @{ Src = 'generated.c'; Flags = $flags.ToArray() }
}

function Invoke-Program([string]$Exe, [string]$Dir) {
    $r = Invoke-Logged 'run' $Exe @() $Dir 5000
    [pscustomobject]@{ Started = ($r.Started -and -not $r.StartError -and -not $r.TimedOut); Exit = $r.ExitCode
        Out = $r.StdoutText.Replace("`r`n", "`n") }
}

# --- 6.1, 6.2, 6.4, 3.7: link cases -------------------------------------------------------------
$CoexistOut = "c: helper=1001 cb_fn=2001 shared=3001 char=4001`nroot_pub=5002 local_fn=6002`n"
$LinkCases = @(
    @{ Name = 'coexist'; Cyt = 'coexist/main.cyt'
        hosted = @{ C = @('coexist/side.c'); Exit = 191; Out = $CoexistOut }
        freestanding = @{ C = @('coexist/side.c', 'handler.c'); Exit = 191; Out = $CoexistOut } },
    @{ Name = 'export'; Cyt = 'export/main.cyt'
        hosted = @{ C = @('export/side.c'); Exit = 18; Out = '' }
        freestanding = @{ C = @('export/side.c', 'export/entry.c', 'handler.c'); Exit = 0; Out = ''
            Define = '-Dmain=cytlus_main_entry' } },
    @{ Name = 'dep'; Cyt = 'dep/main.cyt'
        hosted = @{ C = @(); Exit = 7; Out = '' }
        freestanding = @{ C = @(); Exit = 7; Out = '' } },
    @{ Name = 'stop'; Cyt = 'stop/main.cyt'
        hosted = @{ C = @('stop/side.c'); Exit = 'trap'; Out = "before`n" }
        freestanding = @{ C = @('stop/side.c', 'handler.c'); Exit = 42; Out = "before`nCYTLUS_TRAP_HANDLER`n" } }
)
foreach ($compiler in $Compilers.Keys) {
    foreach ($profile in @('hosted', 'freestanding')) {
        foreach ($case in $LinkCases) {
            $spec = $case[$profile]
            $label = "$compiler/$profile/$($case.Name)"
            $dir = "$LogDirectory/$label"
            $t = Convert-Cytlus "$LinkDir/$($case.Cyt)" $profile $dir
            if (-not ((Test-Completed $t) -and $t.StderrText.Length -eq 0)) { Add-Observation $label $false "transpile exit=$($t.ExitCode)"; continue }
            $units = @(Get-GeneratedUnit $profile $(if ($spec.ContainsKey('Define')) { @($spec.Define) } else { @() }))
            $units[0].Src = "$dir/generated.c"
            foreach ($c in $spec.C) { $units += @{ Src = "$LinkDir/$c"; Flags = @() } }
            $b = Build-Exe $dir $compiler $units $Flags
            if (-not $b.Ok) { Add-Observation $label $false "$($b.Stage) failed: $($b.Text)"; continue }
            $r = Invoke-Program $b.Exe $dir
            $exitOk = if ($spec.Exit -eq 'trap') { $r.Exit -ne 0 } else { $r.Exit -eq $spec.Exit }
            Add-Observation $label ($r.Started -and $exitOk -and $r.Out -ceq $spec.Out) "exit=$($r.Exit) stdout=[$($r.Out)]"

            if ($case.Name -ne 'coexist') { continue }
            # Negative control: without `static` the colliding functions clash with the C side.
            $text = [IO.File]::ReadAllText("$dir/generated.c")
            $stripped = [regex]::Replace($text, '(?m)^static (i32 (helper|cb_fn|root_pub|local_fn)\()', '$1')
            $removed = [regex]::Matches($text, '(?m)^static i32 (helper|cb_fn|root_pub|local_fn)\(').Count
            $negDir = "$dir/negative"
            $null = [IO.Directory]::CreateDirectory($negDir)
            [IO.File]::WriteAllText("$negDir/generated.c", $stripped, $Utf8)
            $units[0].Src = "$negDir/generated.c"
            $n = Build-Exe $negDir $compiler $units $Flags
            Add-Observation "$label/negative-non-static" (($removed -eq 8) -and $n.Stage -eq 'link' -and $n.Text -match 'multiple definition|duplicate symbol') `
                "stripped=$removed stage=$($n.Stage) $($n.Text)"
        }
    }
}

# --- 3.8: input accepted only after the unreachable function stops colliding -------------------
foreach ($name in @('collision_all', 'collision_partial')) {
    $caller = if ($name -eq 'collision_all') { "$Compat/inputs/$name.c" } else { "$LinkDir/$name.c" }
    foreach ($compiler in $Compilers.Keys) {
        $label = "$compiler/freestanding/$name"
        $dir = "$LogDirectory/$label"
        $header = "$dir/$name.h"
        $null = [IO.Directory]::CreateDirectory($dir)
        $t = Convert-Cytlus "$Compat/inputs/$name.cyt" 'freestanding' $dir $header
        if (-not ((Test-Completed $t) -and $t.StderrText.Length -eq 0)) { Add-Observation $label $false "transpile exit=$($t.ExitCode)"; continue }
        $units = @((Get-GeneratedUnit 'freestanding'), @{ Src = $caller; Flags = @("-I$dir", '-ffreestanding', '-fno-builtin') })
        $units[0].Src = "$dir/generated.c"
        $b = Build-Exe $dir $compiler $units $Flags
        if (-not $b.Ok) { Add-Observation $label $false "$($b.Stage) failed: $($b.Text)"; continue }
        $r = Invoke-Program $b.Exe $dir
        Add-Observation $label ($r.Started -and $r.Exit -eq 0) "exit=$($r.Exit)"
    }
}
$hostedDir = "$LogDirectory/hosted-collision_all"
$h = Convert-Cytlus "$Compat/inputs/collision_all.cyt" 'hosted' $hostedDir
Add-Observation 'hosted/collision_all rejected' ($h.Started -and $h.ExitCode -ne 0) "exit=$($h.ExitCode)"

# --- 6.5: frozen exit code and stdout of the pre-change compiler --------------------------------
function Test-Frozen($Frozen, [string]$Exit, [string]$Out) { ([int]$Frozen.exit_code -eq [int]$Exit) -and $Out -ceq [string]$Frozen.stdout }

foreach ($name in @('callable', 'io_live', 'mixed', 'rename')) {
    $frozen = Get-Content -LiteralPath "$Compat/runtime/$name.json" -Raw | ConvertFrom-Json
    foreach ($compiler in $Compilers.Keys) {
        $label = "frozen/$compiler/$name"
        $dir = "$LogDirectory/$label"
        $null = [IO.Directory]::CreateDirectory($dir)
        $sidecar = "$Compat/inputs/$name.c"
        $hasSidecar = Test-Path -LiteralPath $sidecar -PathType Leaf
        $t = Convert-Cytlus "$ProjectRoot/$($frozen.input)" $frozen.profile $dir $(if ($hasSidecar) { "$dir/$name.h" } else { '' })
        if (-not ((Test-Completed $t) -and $t.StderrText.Length -eq 0)) { Add-Observation $label $false "transpile exit=$($t.ExitCode)"; continue }
        $units = @(@{ Src = "$dir/generated.c"; Flags = @() })
        if ($hasSidecar) { $units += @{ Src = $sidecar; Flags = @("-I$dir") } }
        $b = Build-Exe $dir $compiler $units $Flags
        if (-not $b.Ok) { Add-Observation $label $false "$($b.Stage) failed: $($b.Text)"; continue }
        $r = Invoke-Program $b.Exe $dir
        Add-Observation $label ($r.Started -and (Test-Frozen $frozen $r.Exit $r.Out)) "exit=$($r.Exit) stdout=[$($r.Out)] frozen exit=$($frozen.exit_code) stdout=[$($frozen.stdout)]"
        # One changed character of the frozen stdout (or an added one when it is empty) must be caught.
        $tampered = [pscustomobject]@{ exit_code = $frozen.exit_code
            stdout = if ($frozen.stdout.Length -gt 0) { ([string][char](([int]$frozen.stdout[0]) + 1)) + $frozen.stdout.Substring(1) } else { 'x' } }
        Add-Observation "$label/negative-tampered-stdout" ($r.Started -and -not (Test-Frozen $tampered $r.Exit $r.Out)) 'tampered stdout was accepted'
    }
}

# --- 6.6 / 3.2: inputs whose old whole-file entry kept unused functions build without unused-function --
foreach ($compiler in $Compilers.Keys) {
    foreach ($profile in @('hosted', 'freestanding')) {
        foreach ($name in @('demand', 'legacy')) {
            $label = "$compiler/$profile/$name"
            $dir = "$LogDirectory/$label"
            $t = Convert-Cytlus "$Compat/inputs/$name.cyt" $profile $dir
            if (-not ((Test-Completed $t) -and $t.StderrText.Length -eq 0)) { Add-Observation $label $false "transpile exit=$($t.ExitCode)"; continue }
            $units = @(Get-GeneratedUnit $profile)
            $units[0].Src = "$dir/generated.c"
            $b = Build-Exe $dir $compiler $units $Flags
            if (-not $b.Ok) { Add-Observation $label $false "$($b.Stage) failed: $($b.Text)"; continue }
            $r = Invoke-Program $b.Exe $dir
            Add-Observation $label ($r.Started -and $r.Exit -eq 0) "exit=$($r.Exit)"
        }
    }
}

if ($Count -lt 1 -or $Failures.Count -ne 0) { Write-Host "FAILED: $($Failures.Count) of $Count; logs: $LogDirectory" -ForegroundColor Red; exit 1 }
Write-Host "PASS internal-linkage link and run: $Count observations; logs: $LogDirectory"
