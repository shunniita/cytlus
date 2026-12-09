#!/usr/bin/env pwsh
param([string[]]$Compiler = @('gcc'))

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$Utf8 = [Text.UTF8Encoding]::new($false, $true)
[Console]::OutputEncoding = $Utf8
$ProjectRoot = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$Support = Join-Path $ProjectRoot 'tests/test_support'
foreach ($module in 'CapturedCommand', 'CargoArtifact', 'MsvcEnvironment') {
    Import-Module (Join-Path $Support "$module.psm1") -Force
}
$compilers = @($Compiler | ForEach-Object { $_.Split(',').Trim() })
if ($compilers.Count -eq 0 -or @($compilers | Select-Object -Unique).Count -ne $compilers.Count) {
    throw '-Compiler requires distinct compiler names'
}
foreach ($name in $compilers) {
    if ($name -cnotin 'gcc', 'clang', 'msvc') { throw "unsupported compiler '$name'" }
}
$LogRoot = Join-Path $ProjectRoot ("target/test-logs/export-headers/task-4/runtime-" + (Get-Date -Format 'yyyyMMdd-HHmmss-fff'))
$null = [IO.Directory]::CreateDirectory($LogRoot)
$commands = [Collections.Generic.List[object]]::new()
$results = [Collections.Generic.List[object]]::new()

function Invoke-Step([string]$Directory, [string]$Name, [string]$Executable, [string[]]$Arguments,
    [switch]$ExpectFailure) {
    $result = Invoke-CapturedCommand -Name $Name -FilePath $Executable -ArgumentList $Arguments `
        -WorkingDirectory $ProjectRoot -LogDirectory $Directory -TimeoutMilliseconds 60000
    $commands.Add([ordered]@{
        Name = $Name; Executable = $Executable; Arguments = $Arguments; WorkingDirectory = $ProjectRoot
        ExitCode = $result.ExitCode; Started = $result.Started; TimedOut = $result.TimedOut
        StartError = $result.StartError; StdoutPath = $result.StdoutPath; StderrPath = $result.StderrPath
    })
    if (-not $result.Started -or $result.TimedOut -or $result.StartError) {
        throw "${Name}: command unavailable or timed out: $($result.StartError)"
    }
    if (($ExpectFailure -and $result.ExitCode -eq 0) -or (-not $ExpectFailure -and $result.ExitCode -ne 0)) {
        throw "${Name}: unexpected exit $($result.ExitCode); see $Directory"
    }
    $result
}

$failed = $false
try {
    $build = Invoke-Step $LogRoot 'cargo-build' 'cargo' @('build', '--quiet', '--message-format=json-render-diagnostics')
    $cytlus = Get-CytlusCargoExecutable $build.StdoutText
    $source = Join-Path $PSScriptRoot 'exports.cyt'
    $caller = Join-Path $PSScriptRoot 'caller.c'
    foreach ($name in $compilers) {
        foreach ($profile in 'hosted', 'freestanding') {
            $directory = Join-Path $LogRoot "$name-c11-O0-$profile"
            $null = [IO.Directory]::CreateDirectory($directory)
            $verdict = [ordered]@{ Configuration = "$name-c11-O0-$profile"; Verdict = 'FAIL'; Reason = '' }
            try {
                $msvc = $name -ceq 'msvc'
                $cc = if ($msvc) { Initialize-MsvcEnvironment } else {
                    (Get-Command $name -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
                }
                if (-not $cc) { throw "compiler '$name' unavailable" }
                $probe = Join-Path $Support 'compiler_family.c.in'
                $familyArgs = if ($msvc) { @('/nologo', '/EP', '/Tc', $probe) } else { @('-E', '-P', '-x', 'c', $probe) }
                $family = Invoke-Step $directory 'compiler-family' $cc $familyArgs
                if ($family.StdoutText.Trim() -cne $name) { throw "compiler family mismatch for $cc" }
                $versionArgs = if ($msvc) { @('/nologo', '/Bv', '/Zs', (Join-Path $Support 'msvc_x64_probe.c')) } else { @('--version') }
                $null = Invoke-Step $directory 'compiler-version' $cc $versionArgs

                $header = Join-Path $directory 'cytlus_exports.h'
                $conversionArgs = @($source, '--emit-header', $header)
                if ($profile -ceq 'freestanding') { $conversionArgs = @('--freestanding') + $conversionArgs }
                $conversion = Invoke-Step $directory 'transpile' $cytlus $conversionArgs
                if ($conversion.StderrText.Length -ne 0 -or -not (Test-Path -LiteralPath $header)) {
                    throw 'expected a generated header and empty compiler stderr'
                }
                $public = [IO.File]::ReadAllText($header, $Utf8)
                if ($public -match '\b(?:AbiHidden|eh_private|eh_callback|eh_record)\b') {
                    throw 'header exposes a private type, ordinary function, callback or external function'
                }
                $generated = Join-Path $directory 'exports.c'
                [IO.File]::WriteAllText($generated, $conversion.StdoutText, $Utf8)
                $extension = if ($msvc) { '.obj' } else { '.o' }
                $generatedObject = Join-Path $directory "exports$extension"
                $callerObject = Join-Path $directory "caller$extension"
                $executable = Join-Path $directory $(if ($msvc -or $IsWindows) { 'runtime.exe' } else { 'runtime' })
                if ($msvc) {
                    $options = Get-MsvcC11Arguments -Opt O0 -Source $caller -Executable $executable
                    $flags = @($options | Where-Object { $_ -ne $caller -and $_ -cnotlike '/F[oe]*' })
                    $callerArgs = $flags + @('/c', "/I$directory", "/Fo$callerObject", $caller)
                    $generatedArgs = $flags + @('/c', "/Fo$generatedObject", $generated)
                    $linkArgs = @('/nologo', $generatedObject, $callerObject, "/Fe$executable")
                } else {
                    $flags = @('-std=c11', '-O0', '-pedantic-errors', '-Werror=implicit-function-declaration', '-Werror=incompatible-pointer-types')
                    $callerArgs = $flags + @('-I', $directory, '-c', $caller, '-o', $callerObject)
                    $generatedArgs = $flags + @('-c', $generated, '-o', $generatedObject)
                    if ($profile -ceq 'freestanding') { $generatedArgs = @('-ffreestanding') + $generatedArgs }
                    $linkArgs = @($generatedObject, $callerObject, '-o', $executable)
                }

                $hidden = "$header.hidden"
                [IO.File]::Move($header, $hidden)
                try {
                    $missing = Invoke-Step $directory 'missing-header-control' $cc $callerArgs -ExpectFailure
                    $diagnostic = $missing.StdoutText + "`n" + $missing.StderrText
                    $pattern = "(?:fatal error:\s*['`"]?cytlus_exports\.h['`"]?(?:: No such file or directory| file not found)|" +
                        "Cannot open include file:\s*['`"]cytlus_exports\.h['`"]:)"
                    if ($diagnostic -notmatch $pattern -or (Test-Path -LiteralPath $callerObject)) {
                        throw 'missing-header control did not fail specifically for cytlus_exports.h'
                    }
                } finally { [IO.File]::Move($hidden, $header) }

                $null = Invoke-Step $directory 'compile-generated' $cc $generatedArgs
                $null = Invoke-Step $directory 'compile-caller' $cc $callerArgs
                if (-not (Test-Path -LiteralPath $generatedObject) -or -not (Test-Path -LiteralPath $callerObject)) {
                    throw 'separate compilation did not produce both object files'
                }
                $null = Invoke-Step $directory 'link' $cc $linkArgs
                $run = Invoke-Step $directory 'run' $executable @()
                if ($run.StdoutText.Replace("`r`n", "`n") -cne "export header ABI: PASS`n" -or $run.StderrText -cne '') {
                    throw 'runtime streams differ from the independently specified expected output'
                }
                $verdict.Verdict = 'PASS'
            } catch {
                $failed = $true
                $verdict.Reason = $_.Exception.Message
            }
            $results.Add($verdict)
            [IO.File]::WriteAllText((Join-Path $directory 'verdict.json'), ($verdict | ConvertTo-Json), $Utf8)
            Write-Host "$($verdict.Verdict) $($verdict.Configuration) $($verdict.Reason)"
        }
    }
} catch {
    $failed = $true
    Write-Host "FAIL $($_.Exception.Message)"
} finally {
    $hashes = @(Get-ChildItem -LiteralPath $PSScriptRoot -File | ForEach-Object { Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256 })
    [IO.File]::WriteAllText((Join-Path $LogRoot 'manifest.json'), (@{
        Inputs = $hashes; Commands = $commands; Results = $results
    } | ConvertTo-Json -Depth 8), $Utf8)
    Write-Host "Logs: $LogRoot"
}
if ($failed) { exit 1 }
exit 0
