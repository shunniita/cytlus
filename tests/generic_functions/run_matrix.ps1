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
$GenericFunctionCaseCount = 7
$rejectionInputs = @('tests/generic_types/docs.py') + @(
    'diagnostics/arrays.cyt', 'diagnostics/cycle.cyt', 'diagnostics/left.cyt', 'diagnostics/right.cyt',
    'diagnostics/request.cyt', 'diagnostics/reentry.cyt', 'modules/rejected_unreachable.cyt',
    'modules/bad.cyt', 'modules/b.cyt' | ForEach-Object { "tests/generic_functions/$_" }
)
$options = @{
    Compiler = $Compiler; Standard = $Standard; Optimization = $Optimization; Profile = $Profile
    Probe = $Probe; LibraryOnly = $LibraryOnly; RecordDirectory = $RecordDirectory
    SuiteDirectory = $PSScriptRoot; SuiteName = 'generic-functions'
    SourceName = 'matrix.cyt'; ModuleInputs = @('matrix_support.cyt'); CaseCount = $GenericFunctionCaseCount
    RejectionScript = 'tests/generic_functions/check_rejections.py'; RejectionInputs = $rejectionInputs
}
if ($LibraryOnly) { . "$PSScriptRoot/../tagged_unions/run_matrix.ps1" @options; return }
& "$PSScriptRoot/../tagged_unions/run_matrix.ps1" @options
exit $LASTEXITCODE
