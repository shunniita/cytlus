param(
    [switch]$Compact,
    [string]$Python = 'python',
    [string]$Cargo = 'cargo',
    [string]$Cytlusc,
    [string]$Gcc = 'gcc',
    [string]$Clang = 'clang',
    [string[]]$Suite,
    [string[]]$Case,
    [string[]]$Compiler,
    [string[]]$Standard,
    [string[]]$Optimization,
    [double]$NonreturnTimeout = 0.5,
    [string]$Output,
    [switch]$NegativeControl
)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$OutputEncoding = [Console]::OutputEncoding
$arguments = @("$PSScriptRoot/run.py", '--cargo', $Cargo, '--gcc', $Gcc, '--clang', $Clang,
    '--nonreturn-timeout', $NonreturnTimeout.ToString([Globalization.CultureInfo]::InvariantCulture))
if ($Compact) { $arguments += '--compact' }
if ($Cytlusc) { $arguments += @('--cytlusc', $Cytlusc) }
if ($Output) { $arguments += @('--output', $Output) }
if ($NegativeControl) { $arguments += '--negative-control' }
foreach ($pair in @(@('suite', $Suite), @('case', $Case), @('compiler', $Compiler),
        @('standard', $Standard), @('optimization', $Optimization))) {
    foreach ($value in $pair[1]) { $arguments += @("--$($pair[0])", $value) }
}
& $Python @arguments
exit $LASTEXITCODE
