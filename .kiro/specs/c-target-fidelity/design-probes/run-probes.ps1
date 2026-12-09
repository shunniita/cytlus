$ErrorActionPreference = 'Stop'
$probeSource = $PSScriptRoot
$projectRoot = (Resolve-Path (Join-Path $probeSource '../../../..')).Path
$probeRoot = Join-Path $projectRoot ('target/c-target-fidelity-design/probes-' + $PID)
New-Item -ItemType Directory -Force $probeRoot | Out-Null
$rows = @()
$runtimeArgs = @(
    '0x1.000002p0', '0x1.fffffcp-1',
    '0x1.0000000000001p0', '0x1.ffffffffffffep-1',
    '0x1p-126', '0x1p-149', '-0x1p-149', '-0x0p+0', '0x1.fffffep127', 'nan',
    '0x1p-1022', '0x1p-1074', '-0x1p-1074', '-0x0p+0', '0x1.fffffffffffffp1023', 'nan'
)

foreach ($compiler in @('gcc', 'clang')) {
    foreach ($std in @('c99', 'c11', 'c17', 'c23')) {
        foreach ($opt in @('O0', 'O2')) {
            $exe = Join-Path $probeRoot "$compiler-$std-$opt.exe"
            $cArgs = @("-std=$std", "-$opt", '-Wall', '-Wextra', '-Werror', '-Wparentheses')
            if ($compiler -eq 'clang') { $cArgs += '-Wparentheses-equality' }
            & $compiler @cArgs (Join-Path $probeSource 'rounding-probe.c') '-o' $exe
            if ($LASTEXITCODE -ne 0) { throw "Compile failed: $compiler $std $opt" }
            $constant = & $exe
            if ($LASTEXITCODE -ne 0) { throw "Constant probe failed: $compiler $std $opt exit $LASTEXITCODE" }
            $runtime = & $exe @runtimeArgs
            if ($LASTEXITCODE -ne 0) { throw "Runtime probe failed: $compiler $std $opt exit $LASTEXITCODE" }
            $rows += "$compiler $std $opt PASS $constant $runtime"
        }
    }
}

foreach ($compiler in @('gcc', 'clang')) {
    $warningArgs = @('-Wall', '-Wextra', '-Werror', '-Wparentheses')
    if ($compiler -eq 'clang') { $warningArgs += '-Wparentheses-equality' }
    $sensitivityArgs = @('-std=c11', '-O2', '-mfma', '-ffp-contract=fast') + $warningArgs
    $roundedExe = Join-Path $probeRoot "$compiler-contraction-rounded.exe"
    $rawExe = Join-Path $probeRoot "$compiler-contraction-raw.exe"
    & $compiler @sensitivityArgs (Join-Path $probeSource 'rounding-probe.c') '-o' $roundedExe
    if ($LASTEXITCODE -ne 0) { throw "Rounded contraction calibration compile failed: $compiler" }
    & $roundedExe @runtimeArgs | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Rounded contraction calibration failed expected rounded success: $compiler exit $LASTEXITCODE" }
    & $compiler @sensitivityArgs '-DPROBE_RAW_RESULT' (Join-Path $probeSource 'rounding-probe.c') '-o' $rawExe
    if ($LASTEXITCODE -ne 0) { throw "Raw contraction calibration compile failed: $compiler" }
    & $rawExe @runtimeArgs | Out-Null
    if ($LASTEXITCODE -ne 11) { throw "Raw contraction negative control did not distinguish rounding: $compiler exit $LASTEXITCODE" }
    $rows += "$compiler contraction-calibration PASS rounded=0 raw=11"
}

if ([System.Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture -eq [System.Runtime.InteropServices.Architecture]::X64) {
    foreach ($compiler in @('gcc', 'clang')) {
        foreach ($opt in @('O0', 'O2')) {
            $exe = Join-Path $probeRoot "$compiler-ftz-$opt.exe"
            $cArgs = @('-std=c11', "-$opt", '-Wall', '-Wextra', '-Werror', '-Wparentheses')
            if ($compiler -eq 'clang') { $cArgs += '-Wparentheses-equality' }
            & $compiler @cArgs (Join-Path $probeSource 'rounding-probe.c') (Join-Path $probeSource 'ftz-probe.c') '-o' $exe
            if ($LASTEXITCODE -ne 0) { throw "FTZ negative-control compile failed: $compiler $opt" }
            & $exe @runtimeArgs | Out-Null
            $ftzExit = $LASTEXITCODE
            if ($ftzExit -ne 12) { throw "FTZ negative control did not fail at the f32 subnormal-result oracle: $compiler $opt exit $ftzExit" }
            $rows += "$compiler ftz-$opt PASS rejected=$ftzExit"
        }
    }
} else {
    $rows += 'ftz-negative-control SKIP non-x64 design host'
}

$literalExe = Join-Path $probeRoot 'literal-probe.exe'
& rustc (Join-Path $probeSource 'literal-probe.rs') '-o' $literalExe
if ($LASTEXITCODE -ne 0) { throw 'Rust probe compile failed' }
$literal = & $literalExe
if ($LASTEXITCODE -ne 0) { throw 'Rust literal probe failed' }
$rows += $literal
$rows | Set-Content -Encoding utf8 (Join-Path $probeRoot 'probe-results.txt')
$rows
Write-Output "logs=$probeRoot"
