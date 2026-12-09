param([switch]$InspectComplete, [string]$CandidateDirectory='')
$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
if(-not (Test-Path -LiteralPath "$PSScriptRoot/run_float.ps1")){throw 'Task9 qualification runner missing'}
$Root=[IO.Path]::GetFullPath("$PSScriptRoot/../..")
Import-Module ([WildcardPattern]::Escape("$Root/tests/test_support/CapturedCommand.psm1")) -Force
Import-Module ([WildcardPattern]::Escape("$PSScriptRoot/FloatRecord.psm1")) -Force
$Logs=Join-Path $Root "target/test-logs/float/record-tests-$([DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ'))-$PID"
$null=[IO.Directory]::CreateDirectory($Logs)
function Check($Condition,[string]$Message){if(-not $Condition){throw $Message}}

$Selected = Join-Path $Logs 'work[1]'
$Neighbor = Join-Path $Logs 'work1'
foreach ($Directory in @($Selected, $Neighbor)) {
 $null = [IO.Directory]::CreateDirectory((Join-Path $Directory 'src'))
 [IO.File]::WriteAllText((Join-Path $Directory 'Cargo.toml'), '')
 [IO.File]::WriteAllText((Join-Path $Directory 'Cargo.lock'), '')
}
[IO.File]::WriteAllText((Join-Path $Selected 'src/selected.rs'), '')
[IO.File]::WriteAllText((Join-Path $Neighbor 'src/neighbor.rs'), '')
$SourcePaths = (Get-FloatSourceIdentity $Selected).files.path
Check (($SourcePaths -join ',') -ceq 'Cargo.lock,Cargo.toml,src/selected.rs') 'source inventory must use the selected checkout'

# Serialization order may change between PowerShell processes; argument order may not.
$A=@{compiler=@{version='v1';path='gcc'};args=@('-O2','input.c','-lm');env=@{CPATH='a';LANG='C'}}
$B=@{env=@{LANG='C';CPATH='a'};args=@('-O2','input.c','-lm');compiler=@{path='gcc';version='v1'}}
Check ((Get-FloatConfigurationHash $A) -ceq (Get-FloatConfigurationHash $B)) 'map insertion order changed configuration hash'
$B.args=@('-lm','input.c','-O2')
Check ((Get-FloatConfigurationHash $A) -cne (Get-FloatConfigurationHash $B)) 'argument order lost'
$B.args=$A.args;$B.compiler.version='v2'
Check ((Get-FloatConfigurationHash $A) -cne (Get-FloatConfigurationHash $B)) 'compiler identity lost'
$B.compiler.version='v1';$B.env.CPATH='b'
Check ((Get-FloatConfigurationHash $A) -cne (Get-FloatConfigurationHash $B)) 'effect environment lost'
$PlatformRecord=@{runtime=@{host=@{}}}
Check ((Get-FloatRecordPlatform $PlatformRecord) -ceq 'windows-x64') 'missing platform must select legacy Windows'
$PlatformRecord.runtime.host.platform='linux-x86_64-glibc'
Check ((Get-FloatRecordPlatform $PlatformRecord) -ceq 'linux-x86_64-glibc') 'Linux platform not recognized'
foreach($Unsupported in @($null,'','LINUX-X86_64-GLIBC','unknown')){
 $PlatformRecord.runtime.host.platform=$Unsupported
 Check ($null -eq (Get-FloatRecordPlatform $PlatformRecord)) 'unsupported platform accepted'
}
$Roles=@(foreach($Run in @('uuid-one','uuid-two')){
 Get-FloatConfigurationHash @{args=@((Convert-FloatArtifactPath "C:/repo/target/test-logs/float/$Run/numeric/numeric.c" 'C:/repo' "C:/repo/target/test-logs/float/$Run" '.exe'),'-o',
 (Convert-FloatArtifactPath "C:/repo/target/test-logs/float/$Run/numeric/numeric.exe" 'C:/repo' "C:/repo/target/test-logs/float/$Run" '.exe'))}
})
Check ($Roles[0] -ceq $Roles[1]) 'ephemeral record directory hides duplicate configuration'
$Empty=Join-Path $Logs 'empty';[IO.File]::WriteAllText($Empty,'')
Check ((Get-FloatHash $Empty) -ceq 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855') 'empty artifact hash failed'
$Text=Join-Path $Logs 'line-endings';[IO.File]::WriteAllText($Text,"a`r`nb`r`n");$Windows=Get-FloatHash $Text -CanonicalText
[IO.File]::WriteAllText($Text,"a`nb`n");Check ((Get-FloatHash $Text -CanonicalText) -ceq $Windows) 'CRLF source normalization failed'
[IO.File]::WriteAllText($Text,"a`rb`n");Check ((Get-FloatHash $Text -CanonicalText) -cne $Windows) 'standalone CR was changed'

function Boundary($Name,$File,$Arguments,$Expected,$State,$Timeout=10000){
 $r=Invoke-CapturedCommand -Name $Name -FilePath $File -ArgumentList $Arguments -WorkingDirectory $Root -LogDirectory $Logs -TimeoutMilliseconds $Timeout
 $m=Write-FloatMeasurement $r $File $Arguments $Root $Logs 'test' $Expected
 Check ($m.result.status -eq $State) "$Name incorrect state=$($m.result.status)"
 $m
}
$Failed=Boundary 'exit7' 'pwsh' @('-NoProfile','-Command','exit 7') @{exit='zero'} 'nonconforming'
Check ($Failed.observed.started -and -not $Failed.observed.timedOut -and -not $Failed.observed.startError -and $Failed.observed.exitCode -eq 7) 'actual Exit7 boundary absent'
$null=Boundary 'expected-nonzero' 'pwsh' @('-NoProfile','-Command','exit 7') @{exit='nonzero';stdout='';stderr=''} 'qualified'
$null=Boundary 'wrong-bits' 'pwsh' @('-NoProfile','-Command','[Console]::WriteLine("bits=00000000")') @{exit='zero';stdout='bits=3f800000'} 'nonconforming'
$null=Boundary 'wrong-trace' 'pwsh' @('-NoProfile','-Command','[Console]::Error.Write("RLG")') @{exit='zero';stderr='LRG'} 'nonconforming'
$null=Boundary 'ineffective-fma' 'pwsh' @('-NoProfile','-Command','[Console]::WriteLine("bits=00000000")') @{exit='zero';stdout='bits=a8800000';failureClass='unverified'} 'unverified'
$null=Boundary 'calibration-execution-unavailable' 'pwsh' @('-NoProfile','-Command','exit 7') @{exit='zero';stdout='bits=00000000';failureClass='nonconforming';executionFailureClass='unverified'} 'unverified'
$null=Boundary 'raw-constant-supplement' 'pwsh' @('-NoProfile','-Command','[Console]::WriteLine("supplementary-bits")') @{exit='zero';stdout=$null;supplementary=$true} 'qualified'
$Missing=Boundary 'not-started' (Join-Path $Logs 'absent-compiler.exe') @() @{exit='zero'} 'unverified'
Check (-not $Missing.observed.started -and $Missing.observed.startError) 'missing process boundary absent'
$Timeout=Boundary 'timeout' 'pwsh' @('-NoProfile','-Command','Start-Sleep -Seconds 10') @{exit='zero'} 'unverified' 1000
Check ($Timeout.observed.started -and $Timeout.observed.timedOut) 'actual timeout boundary absent'

# Actual runner preflight failures must persist six sections in fresh directories.
$MissingCompilerName = if ($IsWindows) { 'missing-gcc.exe' } else { 'missing-gcc' }
$MissingCompiler = Join-Path $Selected $MissingCompilerName
Copy-Item -LiteralPath (Get-Command git -CommandType Application | Select-Object -First 1).Source -Destination (Join-Path $Neighbor $MissingCompilerName)
$Previous=$null;$PreviousHash=$null
foreach($Attempt in @(1,2)){
 $r=Invoke-CapturedCommand -Name "missing-compiler-$Attempt" -FilePath 'pwsh' -ArgumentList @('-NoProfile','-File',"$PSScriptRoot/run_float.ps1",'-Compiler','gcc','-Standard','c11','-Opt','O2','-NoCalibration','-CompilerExecutable',$MissingCompiler) -WorkingDirectory $Root -LogDirectory $Logs -TimeoutMilliseconds 30000
 Check ($r.Started -and -not $r.TimedOut -and -not $r.StartError -and $r.ExitCode -ne 0) 'runner failure child did not execute'
 $Match=[regex]::Match($r.StdoutText,'logs=([^\r\n]+)\r?$',[Text.RegularExpressions.RegexOptions]::Multiline)
 Check $Match.Success "missing compiler did not persist run logs: $($r.StdoutText) $($r.StderrText)"
 $Directory=$Match.Groups[1].Value.Trim()
 Check ([IO.Path]::GetDirectoryName($Directory) -ceq [IO.Path]::GetFullPath("$Root/target/test-logs/float")) 'failure candidate written outside the selected checkout'
 $Record=Get-Content -LiteralPath "$Directory/matrix-gcc-c11-O2/record.json" -Raw | ConvertFrom-Json -AsHashtable
 Check ($Record.identity.source.files.path -ccontains 'src/main.rs') 'failure candidate omitted compiler sources'
 $Version = $Record.evidence.measurements | Where-Object id -ceq 'runner.compiler-version'
 Check ($Record.compiler.executable -ceq $MissingCompiler -and $Version.reproduction.executable -ceq $MissingCompiler -and -not $Version.observed.started -and $Version.observed.startError) 'missing compiler must not resolve to a neighboring executable'
 Check ($Version.reproduction.portable.executable.kind -ceq 'host-tool' -and
        $Version.reproduction.portable.executable.path -ceq $MissingCompiler.Replace('\','/')) 'checkout-local C compiler must retain its host path'
 Check ($Record.result.status -eq 'unverified') 'missing compiler was qualified or nonconforming'
 foreach($Section in @('identity','compiler','build','runtime','evidence','result')){Check ($Record.Contains($Section)) "missing section $Section"}
 if($Previous){Check ($Directory -cne $Previous) 'runner reused previous directory';Check ((Get-FloatHash "$Previous/matrix-gcc-c11-O2/record.json") -ceq $PreviousHash) 'old candidate overwritten'}
 $Previous=$Directory;$PreviousHash=Get-FloatHash "$Directory/matrix-gcc-c11-O2/record.json"
}
$Gcc = (Get-Command gcc -CommandType Application | Select-Object -First 1).Source
$r = Invoke-CapturedCommand -Name 'wrong-compiler-family' -FilePath 'pwsh' -ArgumentList @('-NoProfile','-File',"$PSScriptRoot/run_float.ps1",'-Compiler','clang','-CompilerExecutable',$Gcc,'-Standard','c11','-Opt','O0','-NoCalibration') -WorkingDirectory $Root -LogDirectory $Logs -TimeoutMilliseconds 30000
$Match = [regex]::Match($r.StdoutText, '(?m)^unverified float candidate cells=1 calibrations=0 logs=(.+)$')
Check ($r.Started -and -not $r.TimedOut -and $r.ExitCode -eq 1 -and $Match.Success) 'wrong compiler family must leave an unverified candidate'
$Record = Get-Content -LiteralPath (Join-Path $Match.Groups[1].Value.Trim() 'matrix-clang-c11-O0/record.json') -Raw | ConvertFrom-Json -AsHashtable
Check ($Record.result.reason -ccontains 'compiler family mismatch: expected clang, observed gcc') 'wrong frontend was not identified'
$Malformed=Join-Path $Logs 'malformed.csv';[IO.File]::WriteAllText($Malformed,"id,expected`nwrong,empty`n")
$r=Invoke-CapturedCommand -Name 'malformed-oracle' -FilePath 'pwsh' -ArgumentList @('-NoProfile','-File',"$PSScriptRoot/run_float.ps1",'-Compiler','gcc','-Standard','c11','-Opt','O2','-NoCalibration','-NumericOraclePath',$Malformed) -WorkingDirectory $Root -LogDirectory $Logs -TimeoutMilliseconds 30000
Check ($r.Started -and -not $r.TimedOut -and -not $r.StartError -and $r.ExitCode -ne 0) 'malformed oracle not rejected'
$Match=[regex]::Match($r.StdoutText,'logs=([^\r\n]+)\r?$',[Text.RegularExpressions.RegexOptions]::Multiline)
Check $Match.Success 'malformed oracle lost failure candidate'
$Record=Get-Content -LiteralPath "$($Match.Groups[1].Value.Trim())/matrix-gcc-c11-O2/record.json" -Raw | ConvertFrom-Json -AsHashtable
Check ($Record.result.status -eq 'unverified' -and ($Record.result.reason -join ' ') -like '*numeric oracle malformed*') 'malformed oracle state/reason lost'

if($IsLinux -and [Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture -eq 'X64'){
 $Tools=Join-Path $Logs 'runtime-tools';$null=[IO.Directory]::CreateDirectory($Tools)
 $Objdump=Join-Path $Tools 'objdump'
 $OriginalPath=$env:PATH
 try {
  $env:PATH="$Tools$([IO.Path]::PathSeparator)$OriginalPath"
  foreach($Case in @(
   @{name='elf-probe-not-started'; script="#!$Tools/missing-interpreter`n"; started=$false; reason='glibc dependency not observed'},
   @{name='elf-probe-no-glibc'; script="#!/bin/sh`nprintf '  NEEDED               libm.so.6\n'`n"; started=$true; reason='numeric executable does not dynamically link glibc'}
  )){
   [IO.File]::WriteAllText($Objdump,$Case.script)
   [IO.File]::SetUnixFileMode($Objdump,'UserRead, UserWrite, UserExecute')
   $r=Invoke-CapturedCommand -Name $Case.name -FilePath 'pwsh' -ArgumentList @('-NoProfile','-File',"$PSScriptRoot/run_float.ps1",
     '-Compiler','gcc','-Standard','c11','-Opt','O2','-NoCalibration') -WorkingDirectory $Root -LogDirectory $Logs -TimeoutMilliseconds 180000
   $Match=[regex]::Match($r.StdoutText,'(?m)^unverified float candidate cells=1 calibrations=0 logs=([^\r\n]+)')
   Check ($r.Started -and -not $r.TimedOut -and $r.ExitCode -eq 1 -and $Match.Success) "$($Case.name) must leave an unverified candidate"
   $Record=Get-Content -LiteralPath "$($Match.Groups[1].Value)/matrix-gcc-c11-O2/record.json" -Raw | ConvertFrom-Json -AsHashtable
   $M=$Record.evidence.measurements | Where-Object id -CEQ 'runner.numeric-elf-needed'
   Check ($Record.result.status -ceq 'unverified' -and $Record.result.reason -ccontains $Case.reason -and $M.observed.started -eq $Case.started -and
    $(if($Case.started){$M.observed.exitCode -eq 0}else{$M.observed.startError})) "$($Case.name) state/reason lost"
  }
 } finally { $env:PATH=$OriginalPath }
}

if($InspectComplete){
 Check ([bool]$CandidateDirectory) 'InspectComplete needs CandidateDirectory'
 $Run=Get-Content -LiteralPath "$CandidateDirectory/run.json" -Raw | ConvertFrom-Json -AsHashtable
 Check ($Run.cells.Count -eq 16 -and $Run.calibrations.Count -eq 2 -and $Run.result.status -eq 'qualified') 'complete candidate not qualified'
 Check (@($Run.cells | Group-Object configurationHash | Where-Object Count -ne 1).Count -eq 0) 'duplicate matrix configuration'
 foreach($Entry in @($Run.cells)+@($Run.calibrations)){
  $Directory=Join-Path $CandidateDirectory (Split-Path $Entry.record)
  $Record=Get-Content -LiteralPath "$Directory/record.json" -Raw | ConvertFrom-Json -AsHashtable
  Check ($Record.result.status -eq 'qualified') "candidate cell failed $($Entry.name)"
  Check ($Record.compiler.executable -and $Record.compiler.version -and $Record.compiler.targetTriple -and $Record.identity.source.hash -and $Record.identity.generatedC.Count -and $Record.identity.harnesses.Count -and $Record.identity.oracles.Count) "identity missing $($Entry.name)"
  $Platform=Get-FloatRecordPlatform $Record
  Check ($null -ne $Platform) "unsupported runtime platform $($Entry.name)"
  $PlatformInfo=$FloatPlatforms[$Platform]
  Check ($Record.runtime.abi.dataModel -ceq $PlatformInfo.DataModel -and $Record.runtime.floatingFormat.observations.fegetround -eq $Record.runtime.floatingFormat.observations.FE_TONEAREST) "runtime absent $($Entry.name)"
  Check ($Record.evidence.measurements.Count -eq $(if($Entry.kind -ceq 'matrix'){$PlatformInfo.MatrixCount}else{$PlatformInfo.CalibrationCount})) "measurement count changed $($Entry.name)"
  foreach($Id in $PlatformInfo.RuntimeMeasurements){
   Check (@($Record.evidence.measurements | Where-Object id -CEQ $Id).Count -eq 1) "runtime measurement absent $($Entry.name) $Id"
  }
  if($Platform -ceq 'windows-x64'){
   Check ($Record.runtime.cRuntime.importedDLLs.Count) "CRT observation absent $($Entry.name)"
  }else{
   Check ($Record.runtime.cRuntime.neededLibraries -ccontains 'libc.so.6' -and $Record.runtime.cRuntime.loadedLibcPath -and
    $Record.runtime.cRuntime.glibcVersion -and $Record.runtime.cRuntime.glibcBanner) "glibc observation absent $($Entry.name)"
  }
  Check (@($Record.evidence.measurements | Where-Object {$_.result.status -ne 'qualified' -or -not $_.observed.started -or $_.observed.timedOut -or $_.observed.startError}).Count -eq 0) "measurement failure $($Entry.name)"
  Check (@($Record.evidence.measurements | Where-Object {$_.id -match '^numeric\.T[567]-'}).Count -eq 345) "numeric missing $($Entry.name)"
  foreach($Artifact in $Record.evidence.artifacts){Check ((Get-FloatHash (Join-Path $Directory $Artifact.path)) -ceq $Artifact.sha256) "artifact mismatch $($Entry.name) $($Artifact.path)"}
  if($Entry.kind -eq 'matrix'){
   Check ($Record.runtime.calibration.status -eq 'qualified' -and $Record.runtime.calibration.associationHash -ceq $Record.identity.calibrationAssociationHash -and (Get-FloatHash "$Directory/calibration/record.json") -ceq $Record.runtime.calibration.recordSha256) "calibration association missing $($Entry.name)"
   Check (@($Record.evidence.measurements | Where-Object {$_.id -match '^stop\.(test|hosted|production)-'}).Count -eq 114) "stop missing $($Entry.name)"
   Check (@($Record.build.commands | Where-Object {$_.argumentList -contains '-mfma' -or $_.argumentList -contains '-ffp-contract=fast'}).Count -eq 0) "calibration flags leaked $($Entry.name)"
   Check (@($Record.evidence.measurements | Where-Object {$_.id -match '^parentheses\..*-run$' -and $_.expected.typedCaseCount -eq 311 -and $_.observed.stdout -ceq 'LRLR'}).Count -eq 1) "parentheses missing $($Entry.name)"
  }else{
   Check (@($Record.build.commands | Where-Object {$_.argumentList -contains '-mfma' -and $_.argumentList -contains '-ffp-contract=fast'}).Count -eq 2) "calibration flags missing $($Entry.name)"
   foreach($Width in @('32','64')){Check (@($Record.evidence.measurements | Where-Object {$_.id -eq "numeric.calibration-T5-contract-$Width" -and $_.expected.stdout -ceq $_.observed.stdout.Trim()}).Count -eq 1) "raw runtime not fused $($Entry.name) $Width"}
  }
 }
 $r=Invoke-CapturedCommand -Name 'missing-calibration' -FilePath 'pwsh' -ArgumentList @('-NoProfile','-File',"$PSScriptRoot/run_float.ps1",'-Compiler','gcc','-Standard','c11','-Opt','O2','-NoCalibration') -WorkingDirectory $Root -LogDirectory $Logs -TimeoutMilliseconds 180000
 Check ($r.Started -and -not $r.TimedOut -and -not $r.StartError -and $r.ExitCode -ne 0) 'missing calibration runner did not reject'
 $Match=[regex]::Match($r.StdoutText,'logs=([^\r\n]+)\r?$',[Text.RegularExpressions.RegexOptions]::Multiline)
 Check $Match.Success 'missing calibration candidate lost'
 $Record=Get-Content -LiteralPath "$($Match.Groups[1].Value.Trim())/matrix-gcc-c11-O2/record.json" -Raw | ConvertFrom-Json -AsHashtable
 Check ($Record.result.status -eq 'unverified' -and $Record.runtime.calibration.status -eq 'unverified' -and ($Record.result.reason -join ' ') -like '*calibration missing*' -and @($Record.evidence.measurements | Where-Object {$_.result.status -ne 'qualified'}).Count -eq 0) 'successful measurements compensated for missing calibration'
}
Write-Host "PASS record boundary/hash/preservation tests inspectComplete=$InspectComplete logs=$Logs"
