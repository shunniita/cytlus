#requires -Version 7.0
param()
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$env:PYTHONIOENCODING = 'utf-8'
$root = [System.IO.Path]::GetFullPath("$PSScriptRoot/../..")
Push-Location $root
try {
    Import-Module ([WildcardPattern]::Escape("$root/tests/test_support/CargoArtifact.psm1")) -Force
    $build = cargo build --bin cytlusc --message-format=json-render-diagnostics
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    $compiler = Get-CytlusCargoExecutable ($build -join "`n")
    python "$PSScriptRoot/run_guide.py" $compiler
    exit $LASTEXITCODE
} finally {
    Pop-Location
}
