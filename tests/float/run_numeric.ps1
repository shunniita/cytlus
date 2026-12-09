param([ValidateSet('gcc','clang','msvc')][string]$Compiler='gcc',[ValidateSet('c99','c11','c17','c23')][string]$Standard='c11',[ValidateSet('O0','O2')][string]$Opt='O2',[switch]$Calibration,[string]$CompilerExecutable="",[string]$RecordDirectory="",[string]$OraclePath="$PSScriptRoot/numeric_oracles.csv")
$ErrorActionPreference='Stop'
if ($Compiler -eq 'msvc') {
    if ($Calibration -or $Standard -ne 'c11') { throw 'MSVC supports the non-calibration C11 runs.' }
    Import-Module ([WildcardPattern]::Escape("$PSScriptRoot/../test_support/MsvcEnvironment.psm1")) -Force
    $CompilerExecutable = Initialize-MsvcEnvironment -ExpectedExecutable $CompilerExecutable
    if (-not $CompilerExecutable) { throw 'MSVC x64 build tools were not found.' }
}
$CompilerCommand=if($CompilerExecutable){$CompilerExecutable}else{$Compiler}
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
if($Calibration){$Standard='c11';$Opt='O2'}
$Cases=@(Import-Csv -LiteralPath $OraclePath)
if(-not $Cases.Count){throw 'numeric oracle invalid: empty'}
if(@($Cases | Group-Object id | Where-Object Count -ne 1).Count){throw 'numeric oracle invalid: duplicate ID'}
foreach($Required in @('T5-contract-32','T5-contract-64','T5-constant-32','T5-constant-64')){
 if(@($Cases | Where-Object id -eq $Required).Count -ne 1){throw "numeric oracle invalid: missing $Required"}
 $RequiredCase=@($Cases | Where-Object id -eq $Required)[0]
 $Parts=$Required.Split('-')
 if($RequiredCase.op -ne $Parts[1] -or $RequiredCase.width -ne $Parts[2]){throw "numeric oracle invalid: wrong operation/width for $Required"}
}
foreach($c in $Cases){
 if($c.id -notmatch '^[A-Za-z0-9._-]+$' -or -not $c.expected -or $c.width -notin @('32','64') -or $c.op -notin @('add','sub','mul','div','neg','contract','constant','nested','eq','ne','lt','le','gt','ge')){throw 'numeric oracle invalid: malformed row'}
}
$Root=[IO.Path]::GetFullPath("$PSScriptRoot/../..")
$Suffix=if($IsWindows){'.exe'}else{''}
Import-Module ([WildcardPattern]::Escape("$PSScriptRoot/../test_support/CapturedCommand.psm1")) -Force
Import-Module ([WildcardPattern]::Escape("$PSScriptRoot/FloatRecord.psm1")) -Force
$Logs=Join-Path $Root "target/test-logs/float/numeric-$Compiler-$Standard-$Opt-$([DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ'))-$PID"
if($RecordDirectory){$Logs=Join-Path $RecordDirectory 'numeric'}
function Capture($Name,$File,$Arguments,$Expected=$null){
 $r=Invoke-CapturedCommand -Name $Name -FilePath $File -ArgumentList $Arguments -WorkingDirectory $Root -LogDirectory $Logs -TimeoutMilliseconds 60000
 if($RecordDirectory){$null=Write-FloatMeasurement $r $File $Arguments $Root $Logs 'numeric' $Expected}
 if(-not $r.Started -or $r.TimedOut -or $r.StartError -or $r.ExitCode -ne 0){throw "$Name failed started=$($r.Started) timeout=$($r.TimedOut) exit=$($r.ExitCode) error=$($r.StartError) stderr=$($r.StderrText) logs=$Logs"}
 $r
}
$Build=Capture 'cargo-build' 'cargo' @('build','--quiet','--message-format=json-render-diagnostics')
$Cytlusc=Get-FloatCytlusExecutable $Build.StdoutText $RecordDirectory
$Generated=(Capture 'cytlus-numeric' $Cytlusc @("$PSScriptRoot/numeric.cyt")).StdoutText
$Harness=[IO.File]::ReadAllText("$PSScriptRoot/numeric_harness.c")
$Source=Join-Path $Logs 'numeric.c'
[IO.File]::WriteAllText($Source,$Generated+$Harness)
$Exe=Join-Path $Logs "numeric$Suffix"
$Flags=@("-std=$Standard","-$Opt")
if($Calibration){$Flags=@('-std=c11','-O2','-mfma','-ffp-contract=fast')}
if ($Compiler -ne 'msvc') {
    $null=Capture 'compiler-version' $CompilerCommand @('--version')
    $null=Capture 'compiler-target' $CompilerCommand @('-dumpmachine')
}
[IO.File]::WriteAllText((Join-Path $Logs 'host.txt'), "OS=$([Runtime.InteropServices.RuntimeInformation]::OSDescription)`narchitecture=$([Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture)`ncompiler=$(Resolve-FloatExecutable $CompilerCommand)`n")
$BuildArguments = if ($Compiler -eq 'msvc') {
    (Get-MsvcC11Arguments $Opt $Source $Exe) + '/fp:strict'
} else {
    $Flags + @($Source, '-o', $Exe, '-lm')
}
$null=Capture 'c-build' $CompilerCommand $BuildArguments @{exit='zero';failureClass=$(if($Calibration){'unverified'}else{'nonconforming'})}
$FormatExpected=[IO.File]::ReadAllText("$PSScriptRoot/format.oracle").Trim() -replace '\r',''
$Format=Capture 'format' $Exe @('format') @{exit='zero';assertion='format';invariant=$FormatExpected;rounding='fegetround equals FE_TONEAREST';failureClass='nonconforming'}
$FormatExpected=[IO.File]::ReadAllText("$PSScriptRoot/format.oracle").Trim()
$ObservedFormat=$Format.StdoutText.Trim() -replace '\r',''
$Rounding=[regex]::Match($ObservedFormat,'\nfegetround=(-?[0-9]+)\nFE_TONEAREST=(-?[0-9]+)$')
if(-not $Rounding.Success -or $Rounding.Groups[1].Value -cne $Rounding.Groups[2].Value){throw "Q-FORMAT rounding observation mismatch logs=$Logs"}
$InvariantFormat=$ObservedFormat.Substring(0,$Rounding.Index)
if($InvariantFormat -cne ($FormatExpected -replace '\r','')){throw "Q-FORMAT mismatch: $($Format.StdoutText) logs=$Logs"}
foreach($c in $Cases){
 $r=Capture $c.id $Exe @($c.width,$c.op,$c.lhs,$c.rhs,$c.extra) @{exit='zero';stdout=$c.expected;stderr='';failureClass='nonconforming';executionFailureClass=$(if($Calibration){'unverified'}else{$null});runtimeInput=$c}
 if($r.StdoutText.Trim() -cne $c.expected){throw "$($c.id): expected=$($c.expected) actual=$($r.StdoutText.Trim()) logs=$Logs"}
}
if($Calibration){
 $Pattern='volatile (float|double) ([A-Za-z_][A-Za-z_0-9]*) = ([^;]+);'
 $Matches=[regex]::Matches($Generated,$Pattern)
 if($Matches.Count -ne 8){throw "Expected exactly eight typed helper result stores; observed $($Matches.Count)"}
 $Raw=[regex]::Replace($Generated,$Pattern,'$1 $2 = $3;')
 $RawSource=Join-Path $Logs 'numeric-without-result-volatile.c'
 [IO.File]::WriteAllText($RawSource,$Raw+$Harness)
 $RawExe=Join-Path $Logs "numeric-without-result-volatile$Suffix"
 $null=Capture 'calibration-c-build' $CompilerCommand ($Flags+@($RawSource,'-o',$RawExe,'-lm')) @{exit='zero';failureClass='unverified'}
 $CalibrationFailures=@()
 foreach($c in @($Cases | Where-Object {$_.op -in @('contract','constant')})){
  $Fused=if($c.width -eq '32'){'bits=a8800000;class=normal;sign=1'}else{'bits=b970000000000000;class=normal;sign=1'}
  $RawExpected=if($c.op -eq 'contract'){$Fused}else{$null}
  $r=Capture "calibration-$($c.id)" $RawExe @($c.width,$c.op,$c.lhs,$c.rhs,$c.extra) @{exit='zero';stdout=$RawExpected;stderr='';failureClass='unverified';runtimeInput=$c;supplementary=($c.op -eq 'constant')}
  if($c.op -eq 'contract' -and $r.StdoutText.Trim() -cne $Fused){$CalibrationFailures += "unverified FMA calibration $($c.id): expected=$Fused actual=$($r.StdoutText.Trim())"}
  Write-Host "calibration $($c.id): rounded oracle=$($c.expected) raw=$($r.StdoutText.Trim())"
 }
 if($CalibrationFailures.Count){throw (($CalibrationFailures -join "`n")+" logs=$Logs")}
}
Write-Host "PASS numeric $Compiler $Standard $Opt cases=$($Cases.Count) calibration=$Calibration logs=$Logs"
