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
$GenericCaseCount = 26
$options = @{ Compiler = $Compiler; Standard = $Standard; Optimization = $Optimization; Profile = $Profile;
    Probe = $Probe; LibraryOnly = $LibraryOnly; SuiteDirectory = $PSScriptRoot; SuiteName = 'generic-types';
    SourceName = 'matrix.cyt'; ModuleInputs = @('matrix_support.cyt'); CaseCount = $GenericCaseCount; RecordDirectory = $RecordDirectory }
if ($LibraryOnly) { . "$PSScriptRoot/../tagged_unions/run_matrix.ps1" @options; return }
& "$PSScriptRoot/../tagged_unions/run_matrix.ps1" @options
exit $LASTEXITCODE
