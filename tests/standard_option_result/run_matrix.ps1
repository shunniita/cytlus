#!/usr/bin/env pwsh
#requires -Version 7.0
& "$PSScriptRoot/../tagged_unions/run_matrix.ps1" -SuiteDirectory $PSScriptRoot `
    -SuiteName 'standard-option-result' -SourceName 'matrix.cyt' -ModuleInputs @('support.cyt') -CaseCount 5
exit $LASTEXITCODE
