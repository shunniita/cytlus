param(
    [ValidateSet('gcc', 'clang', 'msvc')][string]$Compiler = 'gcc',
    [ValidateSet('O0', 'O2')][string]$Opt = 'O0',
    [ValidateSet('c99','c11','c17','c23')][string]$Standard = 'c99',
    [string]$CompilerExecutable = '',
    [string]$RecordDirectory = ''
)
$ErrorActionPreference = 'Stop'
if ($Compiler -eq 'msvc') {
    if ($Standard -ne 'c11') { throw 'MSVC requires C11.' }
    Import-Module ([WildcardPattern]::Escape("$PSScriptRoot/../test_support/MsvcEnvironment.psm1")) -Force
    $CompilerExecutable = Initialize-MsvcEnvironment -ExpectedExecutable $CompilerExecutable
    if (-not $CompilerExecutable) { throw 'MSVC x64 build tools were not found.' }
}
$CompilerCommand=if($CompilerExecutable){$CompilerExecutable}else{$Compiler}
$ProjectRoot = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$ExeSuffix = if ($IsWindows) { '.exe' } else { '' }
Import-Module ([WildcardPattern]::Escape("$PSScriptRoot/../test_support/CapturedCommand.psm1")) -Force
Import-Module ([WildcardPattern]::Escape("$PSScriptRoot/FloatRecord.psm1")) -Force
$RunId = "literals-$Compiler-$Opt-$([DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ'))-$PID"
$Logs = Join-Path $ProjectRoot "target/test-logs/float/$RunId"
if ($RecordDirectory) { $Logs=Join-Path $RecordDirectory 'literals' }
function Invoke-Checked($Name, $FilePath, $Arguments, $Expected=$null) {
    $Result = Invoke-CapturedCommand -Name $Name -FilePath $FilePath -ArgumentList $Arguments -WorkingDirectory $ProjectRoot -LogDirectory $Logs
    if ($RecordDirectory) { $null=Write-FloatMeasurement $Result $FilePath $Arguments $ProjectRoot $Logs 'literals' $Expected }
    if (-not $Result.Started -or $Result.TimedOut -or $Result.StartError -or $Result.ExitCode -ne 0) {
        throw "$Name failed: exit=$($Result.ExitCode) stderr=$($Result.StderrText) logs=$Logs"
    }
    return $Result
}
$Build = Invoke-Checked 'cargo-build' 'cargo' @('build', '--quiet', '--message-format=json-render-diagnostics')
$Cytlusc = Get-FloatCytlusExecutable $Build.StdoutText $RecordDirectory
$Generated = Invoke-Checked 'cytlus-literals' $Cytlusc @("$PSScriptRoot/literals.cyt")
$Source = Join-Path $Logs 'literals.c'
[IO.File]::WriteAllText($Source, $Generated.StdoutText + [IO.File]::ReadAllText("$PSScriptRoot/literals_harness.c"))
$Executable = Join-Path $Logs "literals$ExeSuffix"
$BuildArguments = if ($Compiler -eq 'msvc') {
    Get-MsvcC11Arguments $Opt $Source $Executable
} else {
    @("-std=$Standard", "-$Opt", $Source, '-o', $Executable)
}
$null = Invoke-Checked 'c-build' $CompilerCommand $BuildArguments
$null = Invoke-Checked 'literal-oracles' $Executable @() @{exit='zero';stdout='';stderr='';failureClass='nonconforming';assertion='all embedded fixed bits/signbit/zero checks pass';checks=@('witness=3f800001','negative-zero signs','positive-zero signs','signed-zero equality','subnormal32=00000001','exact64=4004cccccccccccd')}
Write-Host "PASS literal bits/signbit $Compiler $Opt; logs=$Logs"
