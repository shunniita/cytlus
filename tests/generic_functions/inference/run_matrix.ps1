#!/usr/bin/env pwsh
#requires -Version 7.0
param(
    [ValidateSet('All', 'gcc', 'clang')][string]$Compiler = 'All',
    [ValidateSet('All', 'c99', 'c11', 'c17', 'c23')][string]$Standard = 'All',
    [ValidateSet('All', 'O0', 'O2')][string]$Optimization = 'All',
    [ValidateSet('All', 'hosted', 'freestanding')][string]$Profile = 'All',
    [switch]$Probe,
    [switch]$LibraryOnly,
    [string]$RecordDirectory = ''
)
$inputs = @('../inference_rejected*.cyt', '../matrix_support.cyt', 'rejections.json') | ForEach-Object {
    Get-Item -Path (Join-Path $PSScriptRoot $_) | ForEach-Object {
        [IO.Path]::GetRelativePath("$PSScriptRoot/../../..", $_.FullName).Replace('\', '/')
    }
}
$options = @{
    Compiler = $Compiler; Standard = $Standard; Optimization = $Optimization; Profile = $Profile
    Probe = $Probe; LibraryOnly = $LibraryOnly; RecordDirectory = $RecordDirectory
    SuiteDirectory = $PSScriptRoot; SuiteName = 'generic-function-inference'
    SourceName = '../inference_accepted.cyt'; ModuleInputs = @('../matrix_support.cyt'); CaseCount = 15
    RejectionScript = 'tests/generic_functions/inference/check_rejections.py'
    RejectionInputs = @('tests/generic_types/docs.py') + @($inputs)
}
if ($LibraryOnly) { . "$PSScriptRoot/../../tagged_unions/run_matrix.ps1" @options; return }
& "$PSScriptRoot/../../tagged_unions/run_matrix.ps1" @options
exit $LASTEXITCODE
