#!/usr/bin/env pwsh
#requires -Version 7.0
& "$PSScriptRoot/../tagged_unions/run_matrix.ps1" -SuiteDirectory $PSScriptRoot `
    -SuiteName 'checked-subtraction-negation' -SourceName 'matrix.cyt' -ModuleInputs @() -CaseCount 24
exit $LASTEXITCODE
