param([ValidateSet('gcc','clang')][string]$Compiler='gcc')
$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$Root=[IO.Path]::GetFullPath("$PSScriptRoot/../..")
Import-Module ([WildcardPattern]::Escape("$PSScriptRoot/../test_support/CapturedCommand.psm1")) -Force
$Logs=Join-Path $Root "target/test-logs/float/stop-negative-$([DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ'))-$PID"
foreach($Mutation in @('Guard','Order','Termination','Fixture','Oracle')){
 $Arguments=@('-NoProfile','-File',"$PSScriptRoot/run_stop.ps1",'-Compiler',$Compiler)
 $Expected=switch($Mutation){Guard{'test-left-nested-32 failed started=True timeout=True'}Order{'trace expected='}Termination{'hosted-left-nested-32 failed started=True timeout=True'}Fixture{'stop fixture absent'}Oracle{'stop oracle weakened or incomplete'}}
 if($Mutation -eq 'Fixture'){$Arguments+=@('-FixturePath',"$Logs/absent.cyt")}
 elseif($Mutation -eq 'Oracle'){
  New-Item -ItemType Directory -Force $Logs | Out-Null
  $Weak=Join-Path $Logs 'weakened[1].csv';$Rows=@(Import-Csv -LiteralPath "$PSScriptRoot/stop_oracles.csv");$Rows[0].trace='RLGQPC';$Rows|Export-Csv -LiteralPath $Weak;$Arguments+=@('-OraclePath',$Weak)
 }else{$Arguments+=@('-Mutation',$Mutation)}
 $r=Invoke-CapturedCommand -Name $Mutation -FilePath pwsh -ArgumentList $Arguments -WorkingDirectory $Root -LogDirectory $Logs -TimeoutMilliseconds 180000
 if(-not $r.Started -or $r.TimedOut -or $r.StartError -or $r.ExitCode -eq 0 -or $r.StderrText -notlike "*$Expected*"){throw "negative $Mutation did not reject intended boundary started=$($r.Started) timeout=$($r.TimedOut) exit=$($r.ExitCode) error=$($r.StartError) stderr=$($r.StderrText)"}
}
Write-Host "PASS stop negative checks=5 logs=$Logs"
