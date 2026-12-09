[CmdletBinding()]
param([switch]$NegativeControls)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = (Resolve-Path -LiteralPath "$PSScriptRoot/../..").ProviderPath
$logs = Join-Path $root 'target/test-logs/match-patterns'
$run = Join-Path $logs "compat-$([guid]::NewGuid().ToString('N'))"
$startTree = Join-Path $root 'target/wt-mp-base'
$startCommit = '3b6eab4b0ff9afc204957746146897c06ea08579'

function Invoke-CompatCommand([string]$Name, [string]$Program, [string[]]$Arguments, [string]$Directory) {
    $result = Invoke-CapturedCommand -Name $Name -FilePath $Program -ArgumentList $Arguments -WorkingDirectory $Directory -LogDirectory $run -TimeoutMilliseconds 300000
    if (-not $result.Started -or $result.StartError -or $result.TimedOut -or $result.ExitCode -ne 0) {
        throw "$Name failed (started=$($result.Started) timeout=$($result.TimedOut) exit=$($result.ExitCode)); logs=$run"
    }
    return $result.StdoutText
}

function Build-CompatCompiler([string]$Name, [string]$Directory, [string[]]$TargetArgs = @()) {
    $arguments = @('build', '--locked', '--offline', '--bin', 'cytlusc', '--message-format=json-render-diagnostics') + $TargetArgs
    $output = Invoke-CompatCommand $Name 'cargo' $arguments $Directory
    return Get-CytlusCargoExecutable $output
}

try {
    Import-Module ([WildcardPattern]::Escape("$root/tests/test_support/CapturedCommand.psm1")) -Force
    Import-Module ([WildcardPattern]::Escape("$root/tests/test_support/CargoArtifact.psm1")) -Force
    $inventory = Get-Content -LiteralPath "$PSScriptRoot/compat/inventory.json" -Raw -Encoding utf8 | ConvertFrom-Json
    if ($inventory.start_commit -cne $startCommit) { throw "inventory start commit must be $startCommit" }
    if (-not (Test-Path -LiteralPath "$startTree/.git")) {
        $null = Invoke-CompatCommand 'worktree-add' 'git' @('worktree', 'add', '--detach', 'target/wt-mp-base', $startCommit) $root
    }
    $treeTop = (Invoke-CompatCommand 'start-root' 'git' @('rev-parse', '--show-toplevel') $startTree).Trim()
    $head = (Invoke-CompatCommand 'start-head' 'git' @('rev-parse', 'HEAD') $startTree).Trim()
    if ([IO.Path]::GetFullPath($treeTop) -ne $startTree -or $head -cne $startCommit) {
        throw "expected start worktree $startTree at $startCommit; observed $treeTop at $head"
    }
    $dirty = Invoke-CompatCommand 'start-status' 'git' @('status', '--porcelain', '--untracked-files=all', '--',
        'src', 'Cargo.toml', 'Cargo.lock', 'build.rs', '.cargo', 'rust-toolchain', 'rust-toolchain.toml') $startTree
    if ($dirty.Trim()) { throw "start worktree has compiler source or build configuration changes; logs=$run" }

    $suffix = if ($IsWindows) { '.exe' } else { '' }
    $start = Join-Path $startTree "target/debug/cytlusc$suffix"
    if (-not (Test-Path -LiteralPath $start -PathType Leaf)) {
        $start = Build-CompatCompiler 'start-build' $startTree @('--target-dir', (Join-Path $startTree 'target'))
    } elseif ((Get-FileHash -LiteralPath $start -Algorithm SHA256).Hash -ne $inventory.start_compiler_sha256) {
        # The unrecognized default artifact could have been replaced independently of Cargo.
        $start = Build-CompatCompiler 'start-build' $startTree @('--target-dir', (Join-Path $startTree 'target/compat-start-build'))
    }
    $current = Build-CompatCompiler 'current-build' $root @('--target-dir', (Join-Path $root 'target'))
    if ([IO.Path]::GetFullPath($current) -eq [IO.Path]::GetFullPath($start)) {
        throw "the current Cargo build reported the start compiler path; logs=$run"
    }
    $python = Get-Command python3 -CommandType Application -ErrorAction Stop | Select-Object -First 1
    $arguments = @('-X', 'utf8', '-B', "$PSScriptRoot/compat.py", $root, $start, $current, $logs, $run)
    if ($NegativeControls) { $arguments += '--negative-controls' }
    & $python.Source @arguments
    exit $LASTEXITCODE
} catch {
    Write-Host "FAIL match-patterns compatibility: $($_.Exception.Message)"
    exit 1
}
