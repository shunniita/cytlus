[CmdletBinding(DefaultParameterSetName = 'Directory')]
param(
 [Parameter(Position = 0, ParameterSetName = 'Directory')][string]$CandidateDirectory = '',
 [Parameter(Mandatory, ParameterSetName = 'Compact')][string]$CandidateLog
)
$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
if (-not (Test-Path -LiteralPath "$PSScriptRoot/FloatRelease.psm1")) { throw 'Task10 release record reader missing' }
$Root=[IO.Path]::GetFullPath("$PSScriptRoot/../..")
Import-Module ([WildcardPattern]::Escape("$PSScriptRoot/FloatRelease.psm1")) -Force
Import-Module ([WildcardPattern]::Escape("$PSScriptRoot/FloatRecord.psm1")) -Force
Import-Module ([WildcardPattern]::Escape("$Root/tests/test_support/CapturedCommand.psm1")) -Force
$Logs=Join-Path $Root "target/test-logs/float/release-tests-$([DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ'))-$PID"
$null=[IO.Directory]::CreateDirectory($Logs);$Total=0
function Check($Condition,[string]$Message){if(-not $Condition){throw $Message};$script:Total++;Write-Host "PASS $Message"}
function Owned([string]$Path){
 $Path=[IO.Path]::GetFullPath($Path)
 if(-not $Path.StartsWith([IO.Path]::GetFullPath($Logs)+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase)){throw 'mutation outside owned target directory'}
 $Path
}
if ($PSCmdlet.ParameterSetName -eq 'Compact') {
 $Pattern = '^(qualified|unverified|nonconforming) float candidate cells=[0-9]+ calibrations=[0-9]+ logs=(.+)$'
 $Summary = @(Select-String -LiteralPath $CandidateLog -Pattern $Pattern -CaseSensitive -Encoding utf8)
 if ($Summary.Count -ne 1 -or $Summary[0].Matches[0].Groups[1].Value -cne 'qualified') {
  throw "No unique qualified float candidate in $CandidateLog"
 }
 $CandidateDirectory = $Summary[0].Matches[0].Groups[2].Value
} elseif (-not $CandidateDirectory) {foreach($D in @(Get-ChildItem -LiteralPath "$Root/target/test-logs/float" -Directory -Filter 'candidate-*'|Sort-Object Name -Descending)){
 if(Test-Path -LiteralPath "$($D.FullName)/run.json"){$Run=Get-Content -LiteralPath "$($D.FullName)/run.json" -Raw|ConvertFrom-Json -AsHashtable
 if($Run.cells.Count -eq 16 -and $Run.calibrations.Count -eq 2 -and $Run.result.status -ceq 'qualified'){$CandidateDirectory=$D.FullName;break}}
}}
Check ([bool]$CandidateDirectory) 'complete candidate available'
$Run=Get-Content -LiteralPath (Join-Path $CandidateDirectory 'run.json') -Raw|ConvertFrom-Json -AsHashtable
Check ($Run.cells.Count -eq 16 -and $Run.calibrations.Count -eq 2 -and $Run.result.status -ceq 'qualified') "full qualified candidate inventory in $CandidateDirectory"
$Qualification=Owned (Join-Path $Logs 'qualification');$null=[IO.Directory]::CreateDirectory($Qualification)
foreach($Entry in $Run.cells){Copy-Item -LiteralPath (Join-Path $CandidateDirectory (Split-Path $Entry.record)) -Destination (Owned (Join-Path $Qualification $Entry.name)) -Recurse}
$Child=Invoke-CapturedCommand -Name 'release-complete' -FilePath 'pwsh' -ArgumentList @('-NoProfile','-File',"$PSScriptRoot/run_float.ps1",'-Release','-QualificationRoot',$Qualification) -WorkingDirectory $Root -LogDirectory $Logs -TimeoutMilliseconds 180000
Check ($Child.Started -and -not $Child.TimedOut -and -not $Child.StartError -and $Child.ExitCode -eq 0 -and $Child.StdoutText -match '合計: 16 PASS: 16 FAIL: 0 SKIP: 0') 'actual isolated release positive (stdout/stderr preserved in logs)'
$Cell=Join-Path $Qualification $Run.cells[0].name;$RecordPath=Owned (Join-Path $Cell 'record.json')
[byte[]]$Original=[IO.File]::ReadAllBytes($RecordPath)
$Platform=Get-FloatRecordPlatform ([Text.Encoding]::UTF8.GetString($Original)|ConvertFrom-Json -AsHashtable -DateKind String)
$Suffix=$FloatPlatforms[$Platform].Suffix
function Mutant([string]$Name,[scriptblock]$Change,[string]$Reason=''){try{
 $R=[Text.Encoding]::UTF8.GetString($Original)|ConvertFrom-Json -AsHashtable -DateKind String
 & $Change $R;Write-FloatJson $RecordPath $R
 $Result=Test-FloatRecord $Cell $Root;Check (-not $Result.ready -and (-not $Reason -or $Result.reason -ceq $Reason)) "$Name rejected: $($Result.reason)"
}finally{[IO.File]::WriteAllBytes($RecordPath,$Original)}}
foreach($Kind in @('observation','build')){try{
 $R=[Text.Encoding]::UTF8.GetString($Original)|ConvertFrom-Json -AsHashtable -DateKind String
 if($Kind -ceq 'observation'){
  $M=$R.evidence.measurements|Where-Object id -ceq 'runner.compiler-version'
 }else{
  $B=$R.build.commands[0]
  $M=$R.evidence.measurements|Where-Object id -ceq $B.measurementId
 }
 $M.reproduction.executable=$M.reproduction.executable.Replace('\','/')
 if($Kind -ceq 'build'){$B.executable=$M.reproduction.executable}
 Write-FloatJson $RecordPath $R
 $Result=Test-FloatRecord $Cell $Root
 Check ($Result.ready) "compiler path separators accepted ($Kind): $($Result.reason)"
}finally{[IO.File]::WriteAllBytes($RecordPath,$Original)}}
Mutant 'different compiler executable' {param($R)$R.compiler.executable+='.different'} 'compiler identity observation mismatch'
foreach($Id in @('numeric.cytlus-numeric','literals.cytlus-literals','parentheses.transpile',
 'runner.T10-unit-generate','stop.cytlus-stop','stop.cytlus-peer')){
 Mutant "wrong generator profile $Id with consistent raw/portable paths" {param($R)
  $M=$R.evidence.measurements|Where-Object id -ceq $Id
  $Profile=if($Id -ceq 'stop.cytlus-peer'){'debug'}else{'release'}
  $Tool=$R.identity.cytlusExecutables|Where-Object profile -ceq $Profile
  $OriginalCell=[IO.Path]::GetDirectoryName([IO.Path]::GetDirectoryName(($R.evidence.measurements|Where-Object id -ceq 'numeric.format').reproduction.executable))
  $M.reproduction.executable=Join-Path $OriginalCell $Tool.path
  $M.reproduction.portable.executable=@{kind='record-artifact';path="{record}/$($Tool.path)"}
 } "Cytlus generator profile mismatch $Id"
}
Mutant 'duplicate compiler profile' {param($R)
 $R.identity.cytlusExecutables[1].profile=$R.identity.cytlusExecutables[0].profile
 $R.identity.configurationHash=Get-FloatConfigurationHash (Get-FloatRecordConfiguration $R)
} 'Cytlus executable profile/path mismatch'
Mutant 'relative compiler executable for the same file' {param($R)
 $Absolute=[IO.Path]::GetFullPath($R.compiler.executable)
 $R.compiler.executable=[IO.Path]::GetRelativePath([Environment]::CurrentDirectory,$Absolute)
 if([IO.Path]::IsPathFullyQualified($R.compiler.executable) -or [IO.Path]::GetFullPath($R.compiler.executable) -cne $Absolute){throw 'invalid relative compiler control'}
} 'compiler identity observation mismatch'
Mutant 'field missing' {param($R)$null=$R.compiler.Remove('version')}
Mutant 'reason missing' {param($R)$null=$R.result.Remove('reason')}
Mutant 'boolean schema' {param($R)$R.identity.schema=$true}
Mutant 'failed measurement' {param($R)$R.evidence.measurements[0].observed.exitCode=7}
Mutant 'support failure disguised as expected nonzero/qualified' {param($R)
 $M=$R.evidence.measurements|Where-Object id -eq 'numeric.c-build'
 $M.expected.exit='nonzero';$M.observed.exitCode=7;$M.result.status='qualified';$R.result.status='qualified'
}
Mutant 'timeout' {param($R)$R.evidence.measurements[0].observed.timedOut=$true}
Mutant 'empty evidence' {param($R)$R.evidence.measurements=@()}
Mutant 'old source' {param($R)$R.identity.source.hash='0'*64}
Mutant 'swapped compiler family' {param($R)
 $R.compiler.family=if($R.compiler.family -eq 'gcc'){'clang'}else{'gcc'}
 $R.identity.configurationHash=Get-FloatConfigurationHash (Get-FloatRecordConfiguration $R)
} 'compiler family mismatch'
Mutant 'weakened numeric oracle' {param($R)($R.evidence.measurements|Where-Object id -eq 'numeric.T5-contract-32').expected.stdout=$null}
Mutant 'weakened stop exit' {param($R)($R.evidence.measurements|Where-Object id -eq 'stop.production-left-nested-32').expected.exit='zero'}
Mutant 'calibration identity' {param($R)$R.runtime.calibration.associationHash='0'*64} 'calibration identity mismatch'
# Linux host evidence is checked before the artifact inventory, so mutating it would mask the path check.
Mutant 'external artifact path' {param($R)@($R.evidence.artifacts|Where-Object {-not $_.path.StartsWith('host/')})[0].path='../outside'}
Mutant 'observed stream differs from log' {param($R)$R.evidence.measurements[0].observed.stdout+='tampered'}
$CalPath=Owned (Join-Path $Cell 'calibration/record.json');[byte[]]$CalOriginal=[IO.File]::ReadAllBytes($CalPath)
try{Mutant 'raw constant supplementary observation absent' {param($R)
 $Cal=[Text.Encoding]::UTF8.GetString($CalOriginal)|ConvertFrom-Json -AsHashtable -DateKind String
 ($Cal.evidence.measurements|Where-Object id -eq 'numeric.calibration-T5-constant-32').id='numeric.calibration-other-32'
 Write-FloatJson $CalPath $Cal
 $Hash=Get-FloatHash $CalPath;$R.runtime.calibration.recordSha256=$Hash
 $Entry=$R.evidence.artifacts|Where-Object path -eq 'calibration/record.json'
 $Entry.sha256=$Hash;$Entry.bytes=([IO.FileInfo]::new($CalPath)).Length
}}finally{[IO.File]::WriteAllBytes($CalPath,$CalOriginal)}
try{[IO.File]::WriteAllText($RecordPath,'{"identity":');Check (-not (Test-FloatRecord $Cell $Root).ready) 'partial JSON rejected'}finally{[IO.File]::WriteAllBytes($RecordPath,$Original)}
foreach($Relative in @('numeric/numeric.c','numeric/format.stdout.log')){
 $Path=Owned (Join-Path $Cell $Relative);[byte[]]$Bytes=[IO.File]::ReadAllBytes($Path)
 try{[IO.File]::AppendAllText($Path,'tamper');Check (-not (Test-FloatRecord $Cell $Root).ready) "actual artifact/log tamper $Relative rejected"}finally{[IO.File]::WriteAllBytes($Path,$Bytes)}
}
foreach($Relative in @('literals/literals.c','numeric/numeric.c','parentheses/parentheses.c',
 'stop/stop-hosted.c','stop/stop-original.c','stop/stop-production.c','stop/stop-test.c','unit.c',
 'inputs/repo/tests/float/stop_harness.c','inputs/repo/tests/float/stop_oracles.csv',
 'qualification.c',"stop/stop-production$Suffix")){
 $Path=Owned (Join-Path $Cell $Relative);[byte[]]$Bytes=[IO.File]::ReadAllBytes($Path)
 try{
  Remove-Item -LiteralPath $Path
  Mutant "file and inventory missing $Relative" {param($R)
   $R.evidence.artifacts=@($R.evidence.artifacts|Where-Object path -CNE $Relative)
   foreach($Field in @('generatedC','harnesses','oracles')){
    $R.identity[$Field]=@($R.identity[$Field]|Where-Object path -CNE $Relative)
   }
  }
 }finally{[IO.File]::WriteAllBytes($Path,$Bytes)}
}
Mutant 'existing executable omitted from inventory' {param($R)
 $R.evidence.artifacts=@($R.evidence.artifacts|Where-Object path -CNE "stop/stop-production$Suffix")
} 'portable executable not inventoried'
foreach($Joined in @($false,$true)){
Mutant "compile header input absent (joined=$Joined) with consistent arguments and configuration hash" {param($R)
 $B=$R.build.commands|Where-Object measurementId -CEQ 'numeric.c-build'
 $M=$R.evidence.measurements|Where-Object id -CEQ $B.measurementId
 $OriginalCell=[IO.Path]::GetDirectoryName([IO.Path]::GetDirectoryName(($R.evidence.measurements|Where-Object id -CEQ 'numeric.format').reproduction.executable))
 $M.reproduction.argumentList+=$(if($Joined){@("-include$OriginalCell/missing.h")}else{@('-include',"$OriginalCell/missing.h")})
 $M.reproduction.portable.argumentList+=$(if($Joined){@('-include{record}/missing.h')}else{@('-include','{record}/missing.h')})
 $B.argumentList=@($M.reproduction.argumentList);$B.portable=$M.reproduction.portable
 $R.identity.configurationHash=Get-FloatConfigurationHash (Get-FloatRecordConfiguration $R)
}
}
foreach($Relative in @('numeric/numeric.c','numeric/numeric-without-result-volatile.c')){
 $Path=Owned (Join-Path $Cell "calibration/$Relative");[byte[]]$Bytes=[IO.File]::ReadAllBytes($Path)
 try{
  Remove-Item -LiteralPath $Path
  Mutant "calibration file and inventories missing $Relative" {param($R)
   $Cal=[Text.Encoding]::UTF8.GetString($CalOriginal)|ConvertFrom-Json -AsHashtable -DateKind String
   $Cal.evidence.artifacts=@($Cal.evidence.artifacts|Where-Object path -CNE $Relative)
   $Cal.identity.generatedC=@($Cal.identity.generatedC|Where-Object path -CNE $Relative)
   Write-FloatJson $CalPath $Cal
   $R.evidence.artifacts=@($R.evidence.artifacts|Where-Object path -CNE "calibration/$Relative")
   $Hash=Get-FloatHash $CalPath;$R.runtime.calibration.recordSha256=$Hash
   $Entry=$R.evidence.artifacts|Where-Object path -CEQ 'calibration/record.json'
   $Entry.sha256=$Hash;$Entry.bytes=([IO.FileInfo]::new($CalPath)).Length
  }
 }finally{
  [IO.File]::WriteAllBytes($Path,$Bytes)
  [IO.File]::WriteAllBytes($CalPath,$CalOriginal)
 }
}
$Removed=Owned (Join-Path $Logs 'removed')
try{
 Move-Item -LiteralPath $Cell -Destination $Removed
 $Result=Test-FloatRelease $Qualification $Root
 Check (-not $Result.ready -and $Result.reasons -ccontains 'required 16 canonical slots cannot be covered by 15 records') '15 configurations rejected'
}finally{Move-Item -LiteralPath $Removed -Destination $Cell}
$Duplicate=Owned (Join-Path $Qualification 'duplicate')
try{
 Copy-Item -LiteralPath $Cell -Destination $Duplicate -Recurse
 $Result=Test-FloatRelease $Qualification $Root
 Check (-not $Result.ready -and $Result.reasons -ccontains 'duplicate configuration hash') 'same configuration duplicate rejected'
}finally{Remove-Item -LiteralPath $Duplicate -Recurse -Force}
if($Platform -ceq 'linux-x86_64-glibc'){
 Mutant 'glibc version changed' {param($R)$R.runtime.cRuntime.glibcVersion+='.different'} 'glibc observation mismatch: glibcVersion'
 Mutant 'loaded libc path changed' {param($R)$R.runtime.cRuntime.loadedLibcPath+='.different'} 'glibc observation mismatch: loadedLibcPath'
 Mutant 'glibc dependency removed' {param($R)
  $R.runtime.cRuntime.neededLibraries=@($R.runtime.cRuntime.neededLibraries | Where-Object {$_ -cne 'libc.so.6'})
 } 'glibc observation mismatch: neededLibraries'
 Mutant 'loader observation removed' {param($R)
  $R.evidence.measurements=@($R.evidence.measurements | Where-Object id -CNE 'runner.numeric-libc-loader')
 } 'Linux runtime observation missing: runner.numeric-libc-loader'
 Mutant 'objdump target changed' {param($R)
  ($R.evidence.measurements | Where-Object id -CEQ 'runner.numeric-elf-needed').reproduction.argumentList[1]+='.different'
 } 'glibc observation mismatch: runner.numeric-elf-needed'
 Mutant 'distribution changed' {param($R)$R.runtime.host.distribution.id+='.different'} 'Linux host observation mismatch: distribution.id'
 Mutant 'kernel changed' {param($R)$R.runtime.host.kernel+='.different'} 'Linux host observation mismatch: kernel'
 Mutant 'LP64 long size changed' {param($R)$R.runtime.abi.observations.long_bytes=4} 'ABI missing or inconsistent'
 Mutant 'unknown platform' {param($R)$R.runtime.host.platform='unknown'} 'unsupported runtime platform'
 foreach($Mixed in @(@{path=$RecordPath;original=$Original;kind='matrix'},@{path=$CalPath;original=$CalOriginal;kind='calibration'})){
  try{
   $R=[Text.Encoding]::UTF8.GetString($Mixed.original)|ConvertFrom-Json -AsHashtable -DateKind String
   $null=$R.runtime.host.Remove('platform')
   Write-FloatJson $Mixed.path $R
   $Result=Test-FloatRelease $Qualification $Root
   Check (-not $Result.ready -and $Result.passed -eq 0 -and $Result.reasons -ccontains 'mixed runtime platforms: linux-x86_64-glibc, windows-x64') "mixed platform from $($Mixed.kind) rejected"
  }finally{[IO.File]::WriteAllBytes($Mixed.path,$Mixed.original)}
 }
 foreach($Field in @('glibcVersion','neededLibraries')){
  $R=[Text.Encoding]::UTF8.GetString($Original)|ConvertFrom-Json -AsHashtable -DateKind String
  $Hash=Get-FloatConfigurationHash (Get-FloatRecordConfiguration $R)
  if($Field -ceq 'glibcVersion'){$R.runtime.cRuntime.glibcVersion+='.different'}
  else{$R.runtime.cRuntime.neededLibraries[0]+='.different'}
  Check ($Hash -ceq $R.identity.configurationHash -and (Get-FloatConfigurationHash (Get-FloatRecordConfiguration $R)) -cne $Hash) "$Field changes configuration identity"
 }
}
$Empty=Owned (Join-Path $Logs 'empty');$null=[IO.Directory]::CreateDirectory($Empty)
$Child=Invoke-CapturedCommand -Name 'release-empty' -FilePath 'pwsh' -ArgumentList @('-NoProfile','-File',"$PSScriptRoot/run_float.ps1",'-Release','-QualificationRoot',$Empty) -WorkingDirectory $Root -LogDirectory $Logs -TimeoutMilliseconds 30000
Check ($Child.Started -and -not $Child.TimedOut -and -not $Child.StartError -and $Child.ExitCode -eq 1) 'actual empty release NOT_READY'
$Smoke=Join-Path $Logs 'smoke';$null=[IO.Directory]::CreateDirectory($Smoke)
$Fixture="$Root/tests/e2e/cases/64_unit_prelude.cyt";Copy-Item -LiteralPath $Fixture -Destination (Join-Path $Smoke 'input.cyt')
$G=Invoke-CapturedCommand -Name 'cytlusc' -FilePath (Join-Path $Cell "inputs/tools/cytlusc-debug$Suffix") -ArgumentList @($Fixture) -WorkingDirectory $Root -LogDirectory $Smoke
Check ($G.Started -and -not $G.TimedOut -and -not $G.StartError -and $G.ExitCode -eq 0) 'actual current Cytlus CLI source-to-C'
$C=Join-Path $Smoke 'generated.c';[IO.File]::WriteAllText($C,$G.StdoutText)
foreach($CC in @('gcc','clang')){
 $Exe=Join-Path $Smoke "$CC$Suffix"
 $B=Invoke-CapturedCommand -Name "$CC-build" -FilePath $CC -ArgumentList @('-std=c11','-O2',$C,'-o',$Exe) -WorkingDirectory $Root -LogDirectory $Smoke
 $E=Invoke-CapturedCommand -Name "$CC-run" -FilePath $Exe -ArgumentList @() -WorkingDirectory $Root -LogDirectory $Smoke
 Check ($B.Started -and -not $B.TimedOut -and -not $B.StartError -and $B.ExitCode -eq 0 -and $E.Started -and -not $E.TimedOut -and -not $E.StartError -and $E.ExitCode -eq 0 -and $E.StdoutText -ceq '' -and $E.StderrText -ceq '') "actual CLI->$CC executable normal"
 Write-FloatJson (Join-Path $Smoke "$CC.evidence.json") @{sourceHash=Get-FloatHash $Fixture;cHash=Get-FloatHash $C;executableHash=Get-FloatHash $Exe;generation=$G;build=$B;execution=$E}
}
Write-Host "release boundary candidate=$CandidateDirectory logs=$Logs"
Write-Host "合計: $Total PASS: $Total FAIL: 0 SKIP: 0"
