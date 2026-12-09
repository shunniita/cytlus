#!/usr/bin/env pwsh
#requires -Version 7.0
& "$PSScriptRoot/../tagged_unions/run_matrix.ps1" -SuiteDirectory $PSScriptRoot `
    -SuiteName 'checked-multiplication' -SourceName 'matrix.cyt' -ModuleInputs @() -CaseCount 16
exit $LASTEXITCODE
