param([ValidateSet('gcc','clang','msvc')][string]$Compiler='gcc',[ValidateSet('c99','c11','c17','c23')][string]$Standard='c11',[ValidateSet('O0','O2')][string]$Opt='O2',[ValidateSet('debug','release')][string]$Profile='debug',[ValidateSet('None','Guard','Order','Termination')][string]$Mutation='None',[string]$CompilerExecutable="",[string]$RecordDirectory="",[string]$FixturePath="$PSScriptRoot/stop.cyt",[string]$OraclePath="$PSScriptRoot/stop_oracles.csv")
$ErrorActionPreference='Stop'
if ($Compiler -eq 'msvc') {
    if ($Standard -ne 'c11') { throw 'MSVC requires C11.' }
    Import-Module ([WildcardPattern]::Escape("$PSScriptRoot/../test_support/MsvcEnvironment.psm1")) -Force
    $CompilerExecutable = Initialize-MsvcEnvironment -ExpectedExecutable $CompilerExecutable
    if (-not $CompilerExecutable) { throw 'MSVC x64 build tools were not found.' }
}
$CompilerCommand=if($CompilerExecutable){$CompilerExecutable}else{$Compiler}
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
if(-not (Test-Path -LiteralPath $FixturePath)){throw 'stop fixture absent'}
$Root=[IO.Path]::GetFullPath("$PSScriptRoot/../..")
$Suffix=if($IsWindows){'.exe'}else{''}
Import-Module ([WildcardPattern]::Escape("$PSScriptRoot/../test_support/CapturedCommand.psm1")) -Force
Import-Module ([WildcardPattern]::Escape("$PSScriptRoot/FloatRecord.psm1")) -Force
$Logs=Join-Path $Root "target/test-logs/float/stop-$Compiler-$Standard-$Opt-$Profile-$([DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ'))-$PID"
if($RecordDirectory){$Logs=Join-Path $RecordDirectory 'stop'}
function Capture($Name,$File,$Arguments,$Trap=$false,$Expected=$null,[int]$TimeoutMilliseconds=10000){
 $r=Invoke-CapturedCommand -Name $Name -FilePath $File -ArgumentList $Arguments -WorkingDirectory $Root -LogDirectory $Logs -TimeoutMilliseconds $TimeoutMilliseconds
 if($RecordDirectory){$null=Write-FloatMeasurement $r $File $Arguments $Root $Logs 'stop' $Expected}
 if(-not $r.Started -or $r.TimedOut -or $r.StartError -or ($Trap -and $r.ExitCode -eq 0) -or (-not $Trap -and $r.ExitCode -ne 0)){throw "$Name failed started=$($r.Started) timeout=$($r.TimedOut) exit=$($r.ExitCode) error=$($r.StartError) stderr=$($r.StderrText) logs=$Logs"};$r
}
$Cases=@(Import-Csv -LiteralPath $OraclePath)
$Canonical=@(Import-Csv -LiteralPath "$PSScriptRoot/stop_oracles.csv")
# Pin normalized fixed expectations independently of the selectable input path.
$OracleText=([IO.File]::ReadAllText("$PSScriptRoot/stop_oracles.csv") -replace '\r','').TrimEnd()+"`n"
$OracleHash=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($OracleText)))
if($OracleHash -cne '9A7F5B79B77B009207DC9591A62B7FAC7F528AD906D6C84AE8432A3C69055703'){throw 'stop oracle weakened or incomplete'}
if($Cases.Count -ne 38 -or @($Cases | Group-Object id | Where-Object Count -ne 1).Count){throw 'stop oracle weakened or incomplete'}
if(($Cases|ConvertTo-Csv)-join "`n" -cne (($Canonical|ConvertTo-Csv)-join "`n")){throw 'stop oracle weakened or incomplete'}
$BuildArgs=@('build','--quiet','--message-format=json-render-diagnostics');if($Profile -eq 'release'){$BuildArgs+='--release'}
$BuildTimeoutMilliseconds=120000
$Build=Capture 'cargo-build' cargo $BuildArgs -TimeoutMilliseconds $BuildTimeoutMilliseconds
$Cytlusc=Get-FloatCytlusExecutable $Build.StdoutText $RecordDirectory $Profile
$Peer=if($Profile -eq 'debug'){'release'}else{'debug'}
$PeerBuild=@('build','--quiet','--message-format=json-render-diagnostics');if($Peer -eq 'release'){$PeerBuild+='--release'}
$OtherBuild=Capture 'cargo-peer-build' cargo $PeerBuild -TimeoutMilliseconds $BuildTimeoutMilliseconds
$PeerCytlusc=Get-FloatCytlusExecutable $OtherBuild.StdoutText $RecordDirectory $Peer
$Generated=(Capture 'cytlus-stop' $Cytlusc @($FixturePath)).StdoutText
# Profiles cannot select float behavior: debug/release must generate identical fixture C.
$Other=(Capture 'cytlus-peer' $PeerCytlusc @($FixturePath) $false @{exit='zero';stdout=$Generated;textMode='raw';assertion='debug/release generated C equality';failureClass='nonconforming'}).StdoutText
if($Other -cne $Generated){throw 'profile changes generated float contract'}
function ReplaceExact($Text,$Pattern,$Replacement,$Count){$n=[regex]::Matches($Text,$Pattern).Count;if($n -ne $Count){throw "instrument match count expected=$Count actual=$n pattern=$Pattern"};[regex]::Replace($Text,$Pattern,$Replacement)}
$Instrumented=$Generated
foreach($w in @(32,64)){
 foreach($entry in @(@('left','L'),@('right','R'),@('boom','B'),@('spin','S'))){$Instrumented=ReplaceExact $Instrumented "(f$w stop_$($entry[0])$w\([^;{}\r\n]+\) \{)" ('$1'+"`n    stop_trace('$($entry[1])');") 1}
 foreach($op in @('ok','lefttrap','righttrap')){$Instrumented=ReplaceExact $Instrumented "(f$w stop_$op$w\([^;{}\r\n]+\) \{[\s\S]*?)(    return r;)" ('$1'+"    stop_trace('P');`n"+'$2') 1}
}
$Instrumented=ReplaceExact $Instrumented '(    if \(rhs == 0\.0f?\) \{ cytlus_trap\(\); \})' ("    stop_trace('G');`n"+'$1') 2
$Instrumented=ReplaceExact $Instrumented '(    volatile (?:float|double) result = lhs / rhs;)' ('$1'+"`n    stop_trace('Q');") 2
$Sections=[IO.File]::ReadAllText("$PSScriptRoot/stop_harness.c").Split('/* CYTLUS_STOP_MAIN */')
if($Sections.Count -ne 2){throw 'stop harness split invalid'}
$Prelude=$Sections[0]
$Main=$Sections[1]
# Declarations precede generated entry bodies; production keeps its original abort definition.
$Prefix="#include <stdio.h>`n#include <stdlib.h>`n"+$Prelude
$Original=Join-Path $Logs 'stop-original.c';[IO.File]::WriteAllText($Original,$Generated)
# Hosted trace records effects before abort durably; unmodified production checks abnormal status and caller sentinel.
# Empty production stdout alone is never treated as evidence that operand effects did not occur.
foreach($Mode in @('test','hosted','production')){
  $Source=if($Mode -eq 'production'){$Generated}else{$Instrumented}
 # Deliberate mutants prove fixed reachability/termination oracles reject regressions.
 if($Mutation -eq 'Guard' -and $Mode -ne 'production'){$Source=ReplaceExact $Source '    if \(rhs == 0\.0f?\) \{ cytlus_trap\(\); \}' '' 2}
 if($Mutation -eq 'Order'){$Source=$Source.Replace("stop_trace('L');","stop_trace('R');")}
 if($Mutation -eq 'Termination' -and $Mode -eq 'hosted'){$Source=ReplaceExact $Source 'static void cytlus_trap\(void\) \{ abort\(\); \}' 'static void cytlus_trap(void) { }' 1}
 if($Mode -eq 'test'){$Source=ReplaceExact $Source 'static void cytlus_trap\(void\) \{ abort\(\); \}' 'static void cytlus_trap(void) { stop_test_trap(); }' 1}
 $Path=Join-Path $Logs "stop-$Mode.c";[IO.File]::WriteAllText($Path,$Prefix+$Source+$Main)
 $Exe=Join-Path $Logs "stop-$Mode$Suffix"
 $BuildArguments = if ($Compiler -eq 'msvc') {
     $MsvcArguments = (Get-MsvcC11Arguments $Opt $Path $Exe) + @("/I$PSScriptRoot", '/fp:strict')
     if ($Mode -eq 'production' -and $Opt -eq 'O2') {
         # Runtime oracles verify that deliberate zero inputs stop before division.
         $MsvcArguments += '/wd4723'
     }
     $MsvcArguments
 } else {
     @("-std=$Standard","-$Opt",'-I',$PSScriptRoot,$Path,'-o',$Exe,'-lm')
 }
 $null=Capture "build-$Mode" $CompilerCommand $BuildArguments
 foreach($c in $Cases){
  $Trap=$Mode -ne 'test' -and $c.status -eq 'trap'

  $ExpectedTrace=if($Mode -eq 'production'){if($c.status -eq 'trap'){''}else{'C'}}else{$c.trace};if($Mode -ne 'test' -and $c.status -eq 'trap'){$ExpectedTrace=$ExpectedTrace.TrimEnd('T')}
  $Expected=if($Trap){''}elseif($c.status -eq 'trap'){'trap'}else{$c.expected}
  $Predicate=if($Trap){'nonzero'}else{'zero'}
  $r=Capture "$Mode-$($c.id)" $Exe @($c.width,$c.op,$c.lhs,$c.rhs,'runtime') $Trap @{exit=$Predicate;stdout=$Expected;stderr=$ExpectedTrace;failureClass='nonconforming';runtimeInput=$c;mode=$Mode}
  if($r.StderrText.Trim() -cne $ExpectedTrace){throw "$Mode $($c.id) trace expected=$ExpectedTrace actual=$($r.StderrText) logs=$Logs"}
  if($r.StdoutText.Trim() -cne $Expected){throw "$Mode $($c.id) result expected=$Expected actual=$($r.StdoutText) logs=$Logs"}
 }
}
Write-Host "PASS stop $Compiler $Standard $Opt $Profile cases=$($Cases.Count) processes=$($Cases.Count*3) logs=$Logs"
