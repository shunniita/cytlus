$ErrorActionPreference='Stop'
$Root=[IO.Path]::GetFullPath("$PSScriptRoot/../..")
Import-Module ([WildcardPattern]::Escape("$PSScriptRoot/../test_support/CapturedCommand.psm1")) -Force
$Logs=Join-Path $Root "target/test-logs/float/oracle-boundary-$([DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ'))-$PID"
$null=[IO.Directory]::CreateDirectory($Logs)
$Rows=@(Import-Csv -LiteralPath "$PSScriptRoot/numeric_oracles.csv")
$Malformed=@($Rows | ForEach-Object {$_ | Select-Object *})
($Malformed | Where-Object id -eq 'T5-contract-32').op='constant'
$Variants=@{
 malformed=$Malformed
 empty=@()
 duplicate=@($Rows)+@($Rows[0])
 missing=@($Rows | Where-Object {$_.id -ne 'T5-contract-32'})
}
foreach($Name in @('empty','duplicate','missing','malformed')){
 $Csv=Join-Path $Logs "oracle[$Name].csv"
 if($Name -eq 'empty'){[IO.File]::WriteAllText($Csv,'id,width,op,lhs,rhs,extra,expected')}else{$Variants[$Name] | Export-Csv -LiteralPath $Csv}
 $r=Invoke-CapturedCommand -Name $Name -FilePath 'pwsh' -ArgumentList @('-NoProfile','-File',"$PSScriptRoot/run_numeric.ps1",'-OraclePath',$Csv,'-Calibration') -WorkingDirectory $Root -LogDirectory $Logs -TimeoutMilliseconds 60000
 if(-not $r.Started -or $r.TimedOut -or $r.StartError -or $r.ExitCode -eq 0 -or $r.StderrText -notmatch 'numeric oracle invalid'){throw "Oracle boundary $Name was not rejected: exit=$($r.ExitCode) stderr=$($r.StderrText) logs=$Logs"}
 Write-Host "PASS reject $Name exit=$($r.ExitCode)"
}
Write-Host "PASS numeric oracle boundary logs=$Logs"
