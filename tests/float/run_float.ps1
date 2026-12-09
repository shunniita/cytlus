param(
    [ValidateSet('All','gcc','clang','msvc')][string]$Compiler = 'All',
    [ValidateSet('All','c99','c11','c17','c23')][string]$Standard = 'All',
    [ValidateSet('All','O0','O2')][string]$Opt = 'All',
    [string]$CompilerExecutable = '',
    [string]$NumericOraclePath = "$PSScriptRoot/numeric_oracles.csv",
    [int]$CommandTimeoutMilliseconds = 180000,
    [switch]$NoCalibration,
    [switch]$Release,
    [string]$QualificationRoot = "$PSScriptRoot/qualification"
)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$Root = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
Import-Module ([WildcardPattern]::Escape("$Root/tests/test_support/CapturedCommand.psm1")) -Force
Import-Module ([WildcardPattern]::Escape("$PSScriptRoot/FloatRecord.psm1")) -Force
if ($Release -and $Compiler -eq 'msvc') { throw 'MSVC verification does not produce a release candidate.' }
if ($Release) {
    Import-Module ([WildcardPattern]::Escape("$PSScriptRoot/FloatRelease.psm1")) -Force
    $Check = Test-FloatRelease $QualificationRoot $Root
    $Check.reasons | ForEach-Object { Write-Host "NOT_READY $_" }
    Write-Host "合計: 16 PASS: $($Check.passed) FAIL: $(16-$Check.passed) SKIP: 0"
    if ($Check.ready) { exit 0 }; exit 1
}
$Suffix = if ($IsWindows) { '.exe' } else { '' }
$RunId = "candidate-$([DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ'))-$PID"
$RunDirectory = Join-Path $Root "target/test-logs/float/$RunId"
$null = [IO.Directory]::CreateDirectory($RunDirectory)
$SourceIdentity = Get-FloatSourceIdentity $Root
$Environment = Get-FloatEnvironment
$Assets = @('tests/float/run_float.ps1','tests/float/FloatRecord.psm1',
    'tests/test_support/CapturedCommand.psm1','tests/test_support/CargoArtifact.psm1','tests/float/run_numeric.ps1','tests/float/numeric.cyt',
    'tests/float/numeric_harness.c','tests/float/numeric_oracles.csv','tests/float/format.oracle',
    'tests/float/run_stop.ps1','tests/float/stop.cyt','tests/float/stop_harness.c','tests/float/stop_oracles.csv',
    'tests/float/run_literals.ps1','tests/float/literals.cyt','tests/float/literals_harness.c',
    'tests/float/qualification_harness.c','tests/parentheses/run_parentheses.ps1',
    'tests/e2e/cases/63_expression_parentheses.cyt','tests/e2e/cases/64_unit_prelude.cyt',
    'tests/snapshot/expected/64_unit_prelude.c')
$InputHashes = @($Assets | Sort-Object -CaseSensitive | ForEach-Object {
    [ordered]@{ path = $_; sha256 = Get-FloatHash (Join-Path $Root $_) -CanonicalText }
})
$HostObservation = [ordered]@{
    os = [Runtime.InteropServices.RuntimeInformation]::OSDescription
    processArchitecture = [Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture.ToString()
    osArchitecture = [Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()
    cpu = @{ value = $null; source = 'unknown' }
}
if ($IsWindows) {
    try {
        $HostObservation.cpu = @{ value = (Get-ItemProperty -LiteralPath 'HKLM:\HARDWARE\DESCRIPTION\System\CentralProcessor\0').ProcessorNameString.Trim();
            source = 'registry HKLM HARDWARE DESCRIPTION System CentralProcessor 0 ProcessorNameString' }
    } catch {
        $HostObservation.cpu = @{ value = [Environment]::GetEnvironmentVariable('PROCESSOR_IDENTIFIER'); source = 'PROCESSOR_IDENTIFIER environment fallback; registry unavailable' }
    }
}

function CaptureCell($Name, $File, $Arguments, $Expected=$null) {
    $Logs = Join-Path $Cell 'runner'
    $r = Invoke-CapturedCommand -Name $Name -FilePath $File -ArgumentList $Arguments -WorkingDirectory $Root -LogDirectory $Logs -TimeoutMilliseconds $CommandTimeoutMilliseconds
    $m = Write-FloatMeasurement $r $File $Arguments $Root $Logs 'runner' $Expected
    if ($m.result.status -ne 'qualified') {
        throw "$Name $($m.result.status): $($m.result.reason -join ', ') logs=$Logs`n$($r.StdoutText)`n$($r.StderrText)"
    }
    $r
}

function Save-LinuxHostObservation($Record, $Reasons) {
    $Directory = Join-Path $Cell 'host'
    $Files = @{ 'os-release'='/etc/os-release'; osrelease='/proc/sys/kernel/osrelease'; cpuinfo='/proc/cpuinfo' }
    $Raw = @{}
    foreach ($Name in $Files.Keys) {
        $Path = Join-Path $Directory $Name
        # procfs reports a zero size for files that still have readable content.
        try {
            $null = [IO.Directory]::CreateDirectory($Directory)
            [IO.File]::WriteAllText($Path, [IO.File]::ReadAllText($Files[$Name]))
            $Raw[$Name] = [IO.File]::ReadAllText($Path)
        } catch { $Raw[$Name] = '' }
    }
    $Observed = Convert-FloatLinuxHost $Raw
    $Record.runtime.host = [ordered]@{
        os=$HostObservation.os; processArchitecture=$HostObservation.processArchitecture; osArchitecture=$HostObservation.osArchitecture
        cpu=$Observed.cpu; platform='linux-x86_64-glibc'; kernel=$Observed.kernel; distribution=$Observed.distribution
    }
    foreach ($Field in @('id','versionId','prettyName')) {
        if ([string]::IsNullOrWhiteSpace($Observed.distribution[$Field])) { $Reasons.Add("Linux host observation missing: distribution.$Field") }
    }
    if (-not $Observed.kernel) { $Reasons.Add('Linux host observation missing: kernel') }
    if (-not $Observed.cpu.value) { $Reasons.Add('Linux host observation missing: cpu') }
}

function Get-LinuxCRuntime([string]$Numeric) {
    $Expected = @{exit='zero';failureClass='unverified'}
    try { $Needed = CaptureCell 'numeric-elf-needed' 'objdump' @('-p',$Numeric) $Expected }
    catch { throw 'glibc dependency not observed' }
    $Libraries = @(Get-FloatElfNeeded $Needed.StdoutText)
    if ($Libraries -cnotcontains 'libc.so.6') { throw 'numeric executable does not dynamically link glibc' }
    try { $Loader = CaptureCell 'numeric-libc-loader' 'env' @('LD_DEBUG=libs',$Numeric,'format') $Expected }
    catch { throw 'loaded libc not observed' }
    $Libc = Get-FloatLoadedLibcPath $Loader.StderrText
    if (-not [IO.Path]::IsPathFullyQualified($Libc)) { throw 'loaded libc not observed' }
    try { $Version = CaptureCell 'libc-version' $Libc @() $Expected }
    catch { throw 'glibc version not observed' }
    $Banner = Get-FloatGlibcBanner $Version.StdoutText
    if (-not $Banner.version) { throw 'glibc version not observed' }
    @{
        kind='linux-elf-glibc'; method='actual numeric ELF NEEDED (objdump -p), loader trace (LD_DEBUG=libs), loaded libc banner'
        neededLibraries=$Libraries; loadedLibcPath=$Libc; glibcVersion=$Banner.version; glibcBanner=$Banner.banner
        measurementIds=@{needed='runner.numeric-elf-needed';loader='runner.numeric-libc-loader';version='runner.libc-version'}
    }
}

function Read-FloatCellMeasurements([string]$Directory) {
    Get-ChildItem -LiteralPath $Directory -Recurse -File -Filter '*.measurement.json' |
        Sort-Object FullName | ForEach-Object {
            Get-Content -LiteralPath $_.FullName -Raw | ConvertFrom-Json -AsHashtable
        }
}

function Assert-FloatNumericOracle {
    $Cases = @(Import-Csv -LiteralPath $NumericOraclePath)
    if ($Cases.Count -ne 345 -or (Get-FloatHash $NumericOraclePath -CanonicalText) -cne 'f5f201ed847627767fa34e5b8bdc526930fef0e2eab9207aa1f561aca4d5dff0') {
        throw 'numeric oracle malformed, incomplete, or not the canonical fixed 345 cases'
    }
}

function InvokeFloatCases($CCompiler, $CStandard, $Optimization, $Calibration, $ActualCompiler, $CytlusExecutable) {
    $Arguments = @('-NoProfile','-File',"$PSScriptRoot/run_numeric.ps1",'-Compiler',$CCompiler,
        '-CompilerExecutable',$ActualCompiler,'-Standard',$CStandard,'-Opt',$Optimization,
        '-RecordDirectory',$Cell,'-OraclePath',$NumericOraclePath)
    if ($Calibration) { $Arguments += '-Calibration' }
    $null = CaptureCell 'numeric-suite' 'pwsh' $Arguments @{exit='zero';failureClass=$(if($Calibration){'unverified'}else{'nonconforming'})}
    if (-not $Calibration) {
        $null = CaptureCell 'stop-suite' 'pwsh' @('-NoProfile','-File',"$PSScriptRoot/run_stop.ps1",'-Compiler',$CCompiler,
            '-CompilerExecutable',$ActualCompiler,'-Standard',$CStandard,'-Opt',$Optimization,'-Profile','debug','-RecordDirectory',$Cell)
        $null = CaptureCell 'literals-suite' 'pwsh' @('-NoProfile','-File',"$PSScriptRoot/run_literals.ps1",'-Compiler',$CCompiler,
            '-CompilerExecutable',$ActualCompiler,'-Standard',$CStandard,'-Opt',$Optimization,'-RecordDirectory',$Cell)
        $null = CaptureCell 'parentheses-suite' 'pwsh' @('-NoProfile','-File',"$Root/tests/parentheses/run_parentheses.ps1",
            '-CompilerFilter',$CCompiler,'-CompilerExecutable',$ActualCompiler,'-StandardFilter',$CStandard,'-OptFilter',$Optimization,'-RecordDirectory',$Cell)
        $UnitExpected = ([IO.File]::ReadAllText("$Root/tests/snapshot/expected/64_unit_prelude.c") -replace '\r', '').Trim()
        $Unit = CaptureCell 'T10-unit-generate'  $CytlusExecutable @("$Root/tests/e2e/cases/64_unit_prelude.cyt") @{
            exit='zero';stdout=$UnitExpected;stderr='';failureClass='nonconforming';assertion='exact existing Unit prelude, void return and field Unit snapshot' }
        $UnitC = Join-Path $Cell 'unit.c'; [IO.File]::WriteAllText($UnitC, $Unit.StdoutText)
        $UnitExe = Join-Path $Cell "unit$Suffix"
        $UnitBuildArguments = if ($CCompiler -eq 'msvc') {
            Get-MsvcC11Arguments $Optimization $UnitC $UnitExe
        } else {
            @("-std=$CStandard","-$Optimization",$UnitC,'-o',$UnitExe)
        }
        $null = CaptureCell 'T10-unit-compile' $ActualCompiler $UnitBuildArguments
        $null = CaptureCell 'T10-unit-run' $UnitExe @() @{exit='zero';stdout='';stderr='';failureClass='nonconforming'}
    }
}

if ($Compiler -eq 'msvc') {
    if ($Standard -notin @('All','c11')) { throw 'MSVC verification requires C11.' }
    Import-Module ([WildcardPattern]::Escape("$Root/tests/test_support/MsvcEnvironment.psm1")) -Force
    Import-Module ([WildcardPattern]::Escape("$Root/tests/test_support/CargoArtifact.psm1")) -Force
    $Msvc = Initialize-MsvcEnvironment -ExpectedExecutable $CompilerExecutable
    if (-not $Msvc) { throw 'MSVC x64 build tools were not found.' }
    $Optimizations = if ($Opt -eq 'All') { @('O0','O2') } else { @($Opt) }
    $Passed = 0
    foreach ($Optimization in $Optimizations) {
        $Cell = Join-Path $RunDirectory "matrix-msvc-c11-$Optimization"
        $null = [IO.Directory]::CreateDirectory($Cell)
        try {
            Assert-FloatNumericOracle
            $Build = CaptureCell 'cargo-build' 'cargo' @('build','--quiet','--message-format=json-render-diagnostics')
            $CytlusExecutable = Get-CytlusCargoExecutable $Build.StdoutText
            InvokeFloatCases 'msvc' 'c11' $Optimization $false $Msvc $CytlusExecutable
            foreach ($Suite in @('numeric','stop','literals','parentheses')) {
                $Measurements = @(Read-FloatCellMeasurements (Join-Path $Cell $Suite))
                if (-not $Measurements.Count) { throw "$Suite did not record measurements." }
                $Bad = @($Measurements | Where-Object { $_.result.status -ne 'qualified' })
                if ($Bad.Count) {
                    $Details = $Bad | ForEach-Object { "$($_.id): $($_.result.reason -join ', ')" }
                    throw "$Suite failed: $($Details -join '; ') logs=$Cell"
                }
            }
            $Passed++
            Write-Host "PASS MSVC c11 $Optimization"
        } catch {
            Write-Host "FAIL MSVC c11 ${Optimization}: $_"
        }
    }
    $Failed = $Optimizations.Count - $Passed
    Write-Host "合計: $($Optimizations.Count) PASS: $Passed FAIL: $Failed SKIP: 0"
    if ($Failed) { exit 1 }
    exit 0
}

function CopyInput([string]$RelativePath) {
    $Target = Join-Path $Cell "inputs/repo/$RelativePath"
    $null = [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($Target))
    Copy-Item -LiteralPath (Join-Path $Root $RelativePath) -Destination $Target
}

function PortablePath([string]$Value, [string]$CompilerPath) {
    Convert-FloatArtifactPath $Value $Root $Cell $Suffix $CompilerPath
}

function ParseObservations([string]$Text) {
    $Values = [ordered]@{}
    foreach ($Line in ($Text -split '\r?\n')) {
        if ($Line -match '^([A-Za-z_][A-Za-z_0-9]*)=(-?[0-9]+)$') { $Values[$Matches[1]] = [long]$Matches[2] }
    }
    $Values
}

function InvokeCell([string]$CCompiler, [string]$CStandard, [string]$Optimization, [bool]$Calibration) {
    $Kind = if ($Calibration) { 'calibration' } else { 'matrix' }
    $Name = "$Kind-$CCompiler-$CStandard-$Optimization"
    $script:Cell = Join-Path $RunDirectory $Name
    $null = [IO.Directory]::CreateDirectory($Cell)
    $RecordPath = Join-Path $Cell 'record.json'
    $Reasons = [Collections.Generic.List[string]]::new()
    $Record = [ordered]@{
        identity = [ordered]@{ schema = 1; targetId = $Name; configurationHash = $null; cytlusCommit = $null;
            source = $SourceIdentity; inputHashes = $InputHashes; generatedC = @(); harnesses = @(); oracles = @(); cytlusExecutables = @() }
        compiler = [ordered]@{ family = $CCompiler; executable = $null; binarySha256 = $null; version = $null; targetTriple = $null; standard = $CStandard }
        build = [ordered]@{ kind = $Kind; optimization = $Optimization; commands = @(); additionalInputs = @(); libraries = @(); effectEnvironment = $Environment }
        runtime = [ordered]@{ host = $HostObservation; abi = $null; cRuntime = $null; floatingFormat = $null; runtimeInputResults = @(); profiles = $null }
        evidence = [ordered]@{ measurements = @(); artifacts = @() }
        result = [ordered]@{ status = 'unverified'; reason = @('candidate not completed'); timestampUtc = [DateTime]::UtcNow.ToString('o') }
    }
    Write-FloatJson $RecordPath $Record
    try {
        if ($IsLinux -and $HostObservation.processArchitecture -ceq 'X64') { Save-LinuxHostObservation $Record $Reasons }
        $Platform = Get-FloatRecordPlatform $Record
        $Record.identity.cytlusCommit = (CaptureCell 'cytlus-commit' 'git' @('rev-parse','HEAD')).StdoutText.Trim()
        $Selected = if ($CompilerExecutable) { $CompilerExecutable } else { $CCompiler }
        $ActualCompiler = Resolve-FloatExecutable $Selected $PWD.ProviderPath
        $Record.compiler.executable = $ActualCompiler
        $Record.compiler.version = (CaptureCell 'compiler-version' $ActualCompiler @('--version')).StdoutText
        $Record.compiler.targetTriple = (CaptureCell 'compiler-target' $ActualCompiler @('-dumpmachine')).StdoutText.Trim()
        $Record.compiler.binarySha256 = Get-FloatHash $ActualCompiler
        if (-not $Record.compiler.version -or -not $Record.compiler.targetTriple) { throw 'compiler identity observation missing' }
        Assert-FloatNumericOracle
        foreach ($InputPath in @($SourceIdentity.files.path) + $Assets) { CopyInput $InputPath }
        $ProbeC = Join-Path $Cell 'qualification.c'; Copy-Item -LiteralPath "$PSScriptRoot/qualification_harness.c" -Destination $ProbeC
        $ProbeExe = Join-Path $Cell "qualification$Suffix"
        $null = CaptureCell 'abi-compile' $ActualCompiler @("-std=$CStandard","-$Optimization",$ProbeC,'-o',$ProbeExe,'-lm')
        $Abi = CaptureCell 'abi-observe' $ProbeExe @()
        $ObservedAbi = ParseObservations $Abi.StdoutText
        $AbiName = if ($ObservedAbi.pointer_bytes -eq 8 -and $ObservedAbi.long_bytes -eq 4 -and $ObservedAbi.int_bytes -eq 4 -and $ObservedAbi.CHAR_BIT -eq 8) { 'LLP64' }
            elseif ($ObservedAbi.pointer_bytes -eq 8 -and $ObservedAbi.long_bytes -eq 8 -and $ObservedAbi.int_bytes -eq 4 -and $ObservedAbi.CHAR_BIT -eq 8) { 'LP64' } else { 'unknown' }
        $Record.runtime.abi = @{ observations = $ObservedAbi; dataModel = $AbiName; measurementId = 'runner.abi-observe' }
        if ($Platform -ceq 'linux-x86_64-glibc' -and $AbiName -cne $FloatPlatforms[$Platform].DataModel) {
            throw "data model $AbiName does not match $Platform"
        }
        if ($AbiName -eq 'unknown') { throw 'C ABI observations not recognized; no ABI assumed' }
        $ObservedFamily = Get-FloatCompilerFamily $ObservedAbi
        if ($ObservedFamily -ne $CCompiler) { throw "compiler family mismatch: expected $CCompiler, observed $ObservedFamily" }
        InvokeFloatCases $CCompiler $CStandard $Optimization $Calibration $ActualCompiler (Join-Path $Cell "inputs/tools/cytlusc-debug$Suffix")
        if ($IsWindows) {
            $Imports = CaptureCell 'numeric-pe-imports' 'objdump' @('-p',(Join-Path $Cell "numeric/numeric$Suffix"))
            $Dlls = @([regex]::Matches($Imports.StdoutText, 'DLL Name:\s*([^\r\n]+)') | ForEach-Object { $_.Groups[1].Value.Trim() })
            if (-not @($Dlls | Where-Object { $_ -match '(?i)ucrt|msvcrt|api-ms-win-crt-' }).Count) { throw 'actual numeric executable C runtime imports not identified' }
            $UcrtCandidate = Join-Path $env:SystemRoot 'System32/ucrtbase.dll'
            $Record.runtime.cRuntime = @{ method='actual numeric PE import table, objdump -p'; importedDLLs=$Dlls; measurementId='runner.numeric-pe-imports';
                systemUcrtbaseCandidate=@{path=$UcrtCandidate;version=(Get-Item -LiteralPath $UcrtCandidate).VersionInfo.FileVersion;loadedPathVerified=$false} }
            if (-not $HostObservation.cpu.value) { throw 'CPU observation unavailable' }
        } elseif ($Platform -ceq 'linux-x86_64-glibc' -and $HostObservation.osArchitecture -ceq 'X64') {
            $Record.runtime.cRuntime = Get-LinuxCRuntime (Join-Path $Cell "numeric/numeric$Suffix")
        } else { throw 'C runtime identification unsupported on this host' }
        foreach ($Profile in $(if ($Calibration) { @('debug') } else { @('debug','release') })) {
            $Target = Join-Path $Cell "inputs/tools/cytlusc-$Profile$Suffix"
            $Record.identity.cytlusExecutables += @{profile=$Profile;path=[IO.Path]::GetRelativePath($Cell,$Target).Replace('\','/');sha256=Get-FloatHash $Target}
        }
    } catch { $Reasons.Add($_.Exception.Message) }
    finally {
        $Measurements = @(Read-FloatCellMeasurements $Cell)
        foreach ($Measurement in $Measurements) {
            $Command = $Measurement.reproduction
            $ExecutablePath = PortablePath $Command.executable $Record.compiler.executable
            $Measurement.reproduction.portable = [ordered]@{
                executable = @{ kind = $(if ($ExecutablePath.StartsWith('{record}/')) { 'record-artifact' } else { 'host-tool' }); path = $ExecutablePath }
                argumentList = @($Command.argumentList | ForEach-Object { PortablePath $_ $Record.compiler.executable })
                workingDirectory = PortablePath $Command.workingDirectory $Record.compiler.executable
                recordToken = '{record} denotes the copied record directory; arguments are data, never shell source'
            }
            foreach ($Stream in @('stdout','stderr')) {
                if ($Measurement.logs[$Stream]) { $Measurement.logs[$Stream] = [IO.Path]::GetRelativePath($Cell,$Measurement.logs[$Stream]).Replace('\','/') }
            }
        }
        $Record.evidence.measurements = $Measurements
        $Record.build.commands = @($Measurements | Where-Object { $_.reproduction.argumentList -contains '-o' } |
            ForEach-Object { @{measurementId=$_.id;executable=$_.reproduction.executable;argumentList=@($_.reproduction.argumentList);portable=$_.reproduction.portable} })
        $Record.build.libraries = @($Record.build.commands.argumentList | Where-Object { $_ -match '^-l' } | Sort-Object -Unique)
        $Record.build.additionalInputs = @($Assets | ForEach-Object { "inputs/repo/$_" })
        $Format = @($Measurements | Where-Object id -eq 'numeric.format')
        if ($Format.Count -eq 1) { $Record.runtime.floatingFormat = @{observations=ParseObservations $Format[0].observed.stdout;measurementId='numeric.format'} }
        $Record.runtime.runtimeInputResults = @($Measurements | Where-Object { $_.id -match '^numeric\.T[567]-' } |
            ForEach-Object { @{id=$_.id;input=$_.expected.runtimeInput;observed=$_.observed;result=$_.result} })
        $GeneratedDebug = @($Measurements | Where-Object { $_.id -eq 'numeric.cytlus-numeric' -and $_.observed.started -and -not $_.observed.timedOut -and $_.observed.exitCode -eq 0 })
        $Peer = @($Measurements | Where-Object { $_.id -eq 'stop.cytlus-peer' -and $_.result.status -eq 'qualified' })
        $Record.runtime.profiles = @{executed=$(if($GeneratedDebug.Count){@('debug')}else{@()});
            generatedEquivalent=$(if($Peer.Count -eq 1){@('release')}else{@()});
            measurementId=$(if($Peer.Count -eq 1){'stop.cytlus-peer'}else{$null});
            note='profiles describe actual generator execution and measured release C equivalence; release-generated artifact not separately executed in this cell'}
        $Artifacts = @(Get-ChildItem -LiteralPath $Cell -Recurse -File | Where-Object { $_.FullName -ne $RecordPath } | Sort-Object FullName | ForEach-Object {
            $Relative = [IO.Path]::GetRelativePath($Cell,$_.FullName).Replace('\','/')
            $Role = if ($Relative -eq 'qualification.c') {'observation-source'}
                elseif ($Relative -match '^inputs/repo/src/|^inputs/repo/Cargo\.') {'cytlus-source'}
                elseif ($Relative -match 'harness\.c$') {'harness'} elseif ($Relative -match '^inputs/repo/tests/snapshot/expected/|oracle.*\.(csv|oracle)$|\.oracle$') {'oracle'}
                elseif ($Relative -match '\.c$' -and $Relative -notmatch '^inputs/') {'generated-c'}
                elseif ($Relative -match '\.(stdout|stderr)\.log$') {'process-log'} else {'supporting-artifact'}
            $Hash = $null
            try { $Hash = Get-FloatHash $_.FullName } catch { $Reasons.Add("artifact hash unavailable: $Relative") }
            @{path=$Relative;role=$Role;sha256=$Hash;bytes=$_.Length}
        })
        $Record.evidence.artifacts = $Artifacts
        $Record.identity.generatedC = @($Artifacts | Where-Object role -eq 'generated-c')
        $Record.identity.harnesses = @($Artifacts | Where-Object role -eq 'harness')
        $Record.identity.oracles = @($Artifacts | Where-Object role -eq 'oracle')
        $Bad = @($Measurements | Where-Object { $_.result.status -ne 'qualified' })
        try {
            if ((Get-FloatSourceIdentity $Root).hash -cne $SourceIdentity.hash) { $Reasons.Add('Cytlus source changed during qualification') }
            foreach ($InputHash in $InputHashes) {
                if ((Get-FloatHash (Join-Path $Root $InputHash.path) -CanonicalText) -cne $InputHash.sha256) { $Reasons.Add("qualification input changed: $($InputHash.path)") }
            }
        } catch { $Reasons.Add("source/input stability observation failed: $($_.Exception.Message)") }
        $State = if (@($Bad | Where-Object { $_.result.status -eq 'nonconforming' }).Count) { 'nonconforming' }
            elseif ($Bad.Count -or $Reasons.Count) { 'unverified' } else { 'qualified' }
        if (-not $Measurements.Count -or -not $Record.runtime.floatingFormat -or -not $Record.runtime.abi -or -not $Record.runtime.cRuntime -or -not $Record.identity.cytlusExecutables.Count) {
            if ($State -eq 'qualified') { $State='unverified' }; $Reasons.Add('required observations or artifacts missing')
        }
        foreach ($BadMeasurement in $Bad) { $Reasons.Add("$($BadMeasurement.id): $($BadMeasurement.result.status) $($BadMeasurement.result.reason -join ', ')") }
        $Record.identity.configurationHash = Get-FloatConfigurationHash (Get-FloatRecordConfiguration $Record)
        $Record.identity.calibrationAssociationHash = Get-FloatCalibrationAssociationHash $Record
        $Record.identity.targetId = "$Name-$($Record.identity.configurationHash.Substring(0,12))"
        if (-not $Calibration -and $State -eq 'qualified') {
            $State = 'unverified'; $Reasons.Add('separate FMA calibration association pending')
        }
        $Record.result = [ordered]@{status=$State;reason=@($Reasons);timestampUtc=[DateTime]::UtcNow.ToString('o')}
        Write-FloatJson $RecordPath $Record
    }
    Write-Host "$($Record.result.status) $Name measurements=$($Measurements.Count) record=$RecordPath"
    @{name=$Name;kind=$Kind;compiler=$CCompiler;standard=$CStandard;optimization=$Optimization;status=$Record.result.status;configurationHash=$Record.identity.configurationHash;record="$Name/record.json"}
}

$Compilers = if ($Compiler -eq 'All') { @('gcc','clang') } else { @($Compiler) }
$Standards = if ($Standard -eq 'All') { @('c99','c11','c17','c23') } else { @($Standard) }
$Optimizations = if ($Opt -eq 'All') { @('O0','O2') } else { @($Opt) }
if ($CompilerExecutable -and $Compiler -eq 'All') { throw 'CompilerExecutable requires a selected compiler family' }
$Summary = [ordered]@{schema=1;runId=$RunId;cells=@();calibrations=@();result=@{status='unverified';reason='run pending'}}
Write-FloatJson (Join-Path $RunDirectory 'run.json') $Summary
foreach ($Family in $Compilers) { foreach ($Std in $Standards) { foreach ($Optimization in $Optimizations) {
    $Summary.cells += InvokeCell $Family $Std $Optimization $false
    Write-FloatJson (Join-Path $RunDirectory 'run.json') $Summary
} } }
if (-not $NoCalibration) { foreach ($Family in $Compilers) { $Summary.calibrations += InvokeCell $Family 'c11' 'O2' $true } }
$Stable = $true
try {
    $Stable = (Get-FloatSourceIdentity $Root).hash -ceq $SourceIdentity.hash
    foreach ($InputHash in $InputHashes) { if ((Get-FloatHash (Join-Path $Root $InputHash.path) -CanonicalText) -cne $InputHash.sha256) { $Stable=$false } }
} catch { $Stable=$false }
if (-not $Stable) {
    foreach ($Entry in @($Summary.cells)+@($Summary.calibrations)) {
        $Path=Join-Path $RunDirectory $Entry.record
        $Changed=Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json -AsHashtable
        if ($Changed.result.status -ne 'nonconforming') { $Changed.result.status='unverified' }
        $Changed.result.reason += 'Cytlus source or qualification inputs changed or became unavailable during run'
        $Entry.status=$Changed.result.status;Write-FloatJson $Path $Changed
    }
}
foreach ($Entry in $Summary.cells) {
    $Path = Join-Path $RunDirectory $Entry.record
    $TargetRecord = Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json -AsHashtable
    $Matching = @($Summary.calibrations | Where-Object compiler -eq $Entry.compiler)
    $Association = @{status='unverified';reason='matching separate FMA calibration missing';recordPath=$null;
        associationHash=$TargetRecord.identity.calibrationAssociationHash;rawConstantRole='supplementary observed result, not a qualification gate'}
    if ($Matching.Count -eq 1) {
        $CalibrationPath = Join-Path $RunDirectory $Matching[0].record
        $CalibrationRecord = Get-Content -LiteralPath $CalibrationPath -Raw | ConvertFrom-Json -AsHashtable
        $Association.status = if ($CalibrationRecord.identity.calibrationAssociationHash -ceq $TargetRecord.identity.calibrationAssociationHash -and $CalibrationRecord.result.status -eq 'qualified') {'qualified'} else {'unverified'}
        $Association.reason = if ($Association.status -eq 'qualified') {'matching compiler binary/version/triple, host, source and fixed fixture/oracle hashes'} else {'separate calibration incomplete, ineffective, failed or identity mismatch'}
        $Destination = Join-Path (Split-Path $Path) 'calibration'
        Copy-Item -LiteralPath (Split-Path $CalibrationPath) -Destination $Destination -Recurse
        $Association.recordPath = 'calibration/record.json'
        $Association.recordSha256 = Get-FloatHash (Join-Path $Destination 'record.json')
        $Association.configurationHash = $CalibrationRecord.identity.configurationHash
        $TargetRecord.evidence.artifacts += @(Get-ChildItem -LiteralPath $Destination -Recurse -File | Sort-Object FullName | ForEach-Object {
            @{path=[IO.Path]::GetRelativePath((Split-Path $Path),$_.FullName).Replace('\','/');role='separate-calibration-artifact';sha256=Get-FloatHash $_.FullName;bytes=$_.Length}
        })
    }
    $TargetRecord.runtime.calibration = $Association
    $PendingOnly = $TargetRecord.result.status -eq 'unverified' -and @($TargetRecord.result.reason).Count -eq 1 -and $TargetRecord.result.reason[0] -eq 'separate FMA calibration association pending'
    if ($PendingOnly -and $Association.status -eq 'qualified') {
        $TargetRecord.result.status='qualified';$TargetRecord.result.reason=@()
    } else {
        $TargetRecord.result.reason = @($TargetRecord.result.reason | Where-Object { $_ -ne 'separate FMA calibration association pending' })
        if ($Association.status -ne 'qualified') { $TargetRecord.result.reason += $Association.reason }
    }
    $Entry.status = $TargetRecord.result.status
    $TargetRecord.result.timestampUtc = [DateTime]::UtcNow.ToString('o')
    Write-FloatJson $Path $TargetRecord
}
$AllResults = @($Summary.cells) + @($Summary.calibrations)
$Complete = $Summary.cells.Count -eq 16 -and $Summary.calibrations.Count -eq 2 -and @($AllResults | Where-Object status -ne 'qualified').Count -eq 0
$State = if ($Complete) {'qualified'} elseif (@($AllResults | Where-Object status -eq 'nonconforming').Count) {'nonconforming'} else {'unverified'}
$Summary.result = @{status=$State;reason=$(if($Complete){'complete 16 matrix configurations and both separate FMA calibrations'}else{'missing, failed, or selected subset of required configurations/calibrations'});timestampUtc=[DateTime]::UtcNow.ToString('o')}
Write-FloatJson (Join-Path $RunDirectory 'run.json') $Summary
Write-Host "$State float candidate cells=$($Summary.cells.Count) calibrations=$($Summary.calibrations.Count) logs=$RunDirectory"
Write-Host "合計: 18 PASS: $(@($AllResults | Where-Object status -eq 'qualified').Count) FAIL: $(18-@($AllResults | Where-Object status -eq 'qualified').Count) SKIP: 0"
if (-not $Complete) { exit 1 }
