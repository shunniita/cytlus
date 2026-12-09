#!/usr/bin/env pwsh
#requires -Version 7.0
param(
    [ValidateSet('All', 'gcc', 'clang')][string]$Compiler = 'All',
    [ValidateSet('All', 'c99', 'c11', 'c17', 'c23')][string]$Standard = 'All',
    [ValidateSet('All', 'O0', 'O2')][string]$Optimization = 'All',
    [ValidateSet('All', 'hosted', 'freestanding')][string]$Profile = 'All',
    [switch]$Probe
)

& "$PSScriptRoot/../tagged_unions/run_matrix.ps1" @PSBoundParameters `
    -SuiteDirectory $PSScriptRoot -SuiteName 'match-patterns' -SourceName 'matrix.cyt' `
    -ModuleInputs @('support.cyt') -CaseCount 24
exit $LASTEXITCODE
