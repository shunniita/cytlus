#!/usr/bin/env pwsh
#requires -Version 7.0
& "$PSScriptRoot/../tagged_unions/run_matrix.ps1" -SuiteDirectory $PSScriptRoot `
    -SuiteName 'checked-addition' -SourceName 'matrix.cyt' -ModuleInputs @() -CaseCount 15
exit $LASTEXITCODE
