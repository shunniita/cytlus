#!/usr/bin/env pwsh
param(
    [Parameter(Mandatory)][string]$SourceRoot,
    [Parameter(Mandatory)][string]$TargetDir
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

Import-Module "$PSScriptRoot/../test_support/CargoArtifact.psm1" -Force
Import-Module "$PSScriptRoot/../test_support/CapturedCommand.psm1" -Force

$source = (Resolve-Path -LiteralPath $SourceRoot).ProviderPath
$target = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($TargetDir)
$manifest = Join-Path $target 'artifacts.json'
$logs = Join-Path $target 'artifact-logs'
$null = [IO.Directory]::CreateDirectory($logs)
if (Test-Path -LiteralPath $manifest -PathType Leaf) { Remove-Item -LiteralPath $manifest }

function Get-ApplicationPath([string]$Name) {
    (Get-Command $Name -CommandType Application | Select-Object -First 1).Source
}

function Invoke-ArtifactCommand([string]$Name, [string]$FilePath, [string[]]$Arguments) {
    $result = Invoke-CapturedCommand -Name $Name -FilePath $FilePath -ArgumentList $Arguments `
        -WorkingDirectory $source -LogDirectory $logs -TimeoutMilliseconds 600000
    [ordered]@{
        step = $Name
        argv = @($FilePath) + $Arguments
        cwd = $source
        exit_code = $result.ExitCode
        stdout = $result.StdoutPath
        stderr = $result.StderrPath
    } | ConvertTo-Json -Compress | Add-Content -LiteralPath "$logs/commands.jsonl"
    if ($result.ExitCode -ne 0 -or $result.StartError -or $result.TimedOut) {
        throw "$Name failed (exit $($result.ExitCode)); stderr=$($result.StderrPath)"
    }
    $result
}

function Get-ArtifactIdentity([string]$Path) {
    $resolved = (Resolve-Path -LiteralPath $Path).ProviderPath
    @{
        path = $resolved
        sha256 = (Get-FileHash -LiteralPath $resolved -Algorithm SHA256).Hash.ToLowerInvariant()
    }
}

[IO.File]::WriteAllText("$logs/commands.jsonl", '')
$git = Get-ApplicationPath git
$commit = (Invoke-ArtifactCommand 'git-head' $git @('rev-parse', 'HEAD')).StdoutText.Trim()
$diff = Invoke-ArtifactCommand 'git-diff' $git @('diff', '--no-ext-diff', '--binary', 'HEAD', '--')
$untracked = Invoke-ArtifactCommand 'git-untracked' $git @('ls-files', '--others', '--exclude-standard', '-z')
$untrackedFiles = @(foreach ($file in $untracked.StdoutText.Split("`0", [StringSplitOptions]::RemoveEmptyEntries)) {
    Get-ArtifactIdentity (Join-Path $source $file)
})

$rustup = Get-ApplicationPath rustup
$cargo = (Invoke-ArtifactCommand 'cargo-path' $rustup @('which', 'cargo')).StdoutText.Trim()
$rustc = (Invoke-ArtifactCommand 'rustc-path' $rustup @('which', 'rustc')).StdoutText.Trim()
$python = Get-ApplicationPath python3
$tools = [ordered]@{
    powershell = @{ path = (Get-Process -Id $PID).Path; version = $PSVersionTable.PSVersion.ToString() }
    cargo = @{ path = $cargo; version = (Invoke-ArtifactCommand 'cargo-version' $cargo @('--version')).StdoutText.Trim() }
    rustc = @{ path = $rustc; version = (Invoke-ArtifactCommand 'rustc-version' $rustc @('-vV')).StdoutText.Trim() }
    python = @{ path = $python; version = (Invoke-ArtifactCommand 'python-version' $python @('--version')).StdoutText.Trim() }
}
$standards = @('c99', 'c11', 'c17', 'c23')
$probe = Join-Path $logs 'c-standard-probe.c'
[IO.File]::WriteAllText($probe, "int main(void) { return 0; }`n")
foreach ($name in @('gcc', 'clang')) {
    $compiler = Get-ApplicationPath $name
    $version = (Invoke-ArtifactCommand "$name-version" $compiler @('--version')).StdoutText.Trim()
    foreach ($standard in $standards) {
        $null = Invoke-ArtifactCommand "$name-$standard" $compiler @("-std=$standard", '-pedantic-errors', '-Werror', '-fsyntax-only', $probe)
    }
    $tools[$name] = @{ path = $compiler; version = $version; standards = $standards }
}

$buildArgs = @('build', '--locked', '--lib', '--bin', 'cytlusc', '--message-format=json-render-diagnostics',
    '--manifest-path', (Join-Path $source 'Cargo.toml'), '--target-dir', $target)
# Cargo と観測器で同じ rustc を使うため、呼び出し元の RUSTC 指定をビルド中だけ上書きする。
$previousRustc = $env:RUSTC
try {
    $env:RUSTC = $rustc
    $build = Invoke-ArtifactCommand 'cargo-build' $cargo $buildArgs
}
finally {
    $env:RUSTC = $previousRustc
}
$cli = Get-CytlusCargoExecutable $build.StdoutText
$cliIdentity = Get-ArtifactIdentity $cli
$records = @($build.StdoutText -split '\r?\n' | Where-Object { $_ } | ConvertFrom-Json |
    Where-Object { $_.reason -ceq 'compiler-artifact' })
$package = ($records | Where-Object {
    $_.target.name -ceq 'cytlusc' -and $_.target.kind -ccontains 'bin' -and $_.executable -ceq $cli
}).package_id
$libraries = @($records | Where-Object {
    $_.package_id -ceq $package -and $_.target.name -ceq 'cytlus' -and $_.target.kind -ccontains 'lib'
} | ForEach-Object { $_.filenames } | Where-Object { $_.EndsWith('.rlib', [StringComparison]::Ordinal) })
if ($libraries.Count -ne 1) { throw "expected one cytlus rlib from Cargo, found $($libraries.Count)" }
$library = Get-ArtifactIdentity $libraries[0]
$observerSource = Join-Path $PSScriptRoot 'compat/diagnostics.rs'
$observerName = if ($IsWindows) { 'std_core_diagnostics.exe' } else { 'std_core_diagnostics' }
$observer = Join-Path $target $observerName
$dependencies = Join-Path (Split-Path -Parent $cli) 'deps'
$linkArgs = @('--edition=2024', '--crate-name', 'std_core_diagnostics', '-D', 'warnings',
    '--extern', "cytlus=$($library.path)", '-L', "dependency=$dependencies", '-o', $observer, $observerSource)
$null = Invoke-ArtifactCommand 'rustc-link' $rustc $linkArgs

[ordered]@{
    format = 1
    source = @{
        root = $source
        commit = $commit
        tracked_diff = Get-ArtifactIdentity $diff.StdoutPath
        untracked_files = $untrackedFiles
    }
    artifacts = @{
        cli = $cliIdentity
        rlib = $library
        observer = Get-ArtifactIdentity $observer
    }
    observer_source = Get-ArtifactIdentity $observerSource
    tools = $tools
    build = @{ argv = @($cargo) + $buildArgs; rustc = $rustc; exit_code = $build.ExitCode }
    link = @{ argv = @($rustc) + $linkArgs; exit_code = 0 }
    commands = "$logs/commands.jsonl"
} | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $manifest -Encoding utf8
Write-Output $manifest
