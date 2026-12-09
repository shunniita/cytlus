$ErrorActionPreference = 'Stop'
Import-Module ([WildcardPattern]::Escape("$PSScriptRoot/../test_support/CargoArtifact.psm1")) -Force

function Get-FloatCytlusExecutable([string]$BuildOutput, [string]$RecordDirectory,
    [ValidateSet('debug','release')][string]$Profile = 'debug') {
    $Executable = Get-CytlusCargoExecutable $BuildOutput
    if (-not $RecordDirectory) { return $Executable }
    $Suffix = if ($IsWindows) { '.exe' } else { '' }
    $Target = [IO.Path]::GetFullPath((Join-Path $RecordDirectory "inputs/tools/cytlusc-$Profile$Suffix"))
    if ([IO.File]::Exists($Target)) {
        if ((Get-FloatHash $Executable) -cne (Get-FloatHash $Target)) {
            throw "Cargo executable differs from saved $Profile compiler: $Executable"
        }
    } else {
        $null = [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($Target))
        [IO.File]::Copy($Executable, $Target)
    }
    $Target
}

function Get-FloatHash([string]$Path, [switch]$CanonicalText) {
    [byte[]]$Bytes = [IO.File]::ReadAllBytes($Path)
    if ($CanonicalText) { $Bytes = [Text.Encoding]::UTF8.GetBytes(([IO.File]::ReadAllText($Path) -replace '\r\n', "`n")) }
    [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($Bytes)).ToLowerInvariant()
}

function Get-FloatTextHash([string]$Text) {
    [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($Text))).ToLowerInvariant()
}

function Convert-FloatCanonicalValue($Value) {
    if ($Value -is [Collections.IDictionary]) {
        $Sorted = [ordered]@{}
        [string[]]$Keys = @($Value.Keys)
        [Array]::Sort($Keys, [StringComparer]::Ordinal)
        foreach ($Key in $Keys) { $Sorted[$Key] = Convert-FloatCanonicalValue $Value[$Key] }
        return $Sorted
    }
    if ($Value -is [Collections.IEnumerable] -and $Value -isnot [string]) {
        return ,@(foreach ($Item in $Value) { Convert-FloatCanonicalValue $Item })
    }
    $Value
}

function Get-FloatConfigurationHash($Value) {
    Get-FloatTextHash ((Convert-FloatCanonicalValue $Value) | ConvertTo-Json -Depth 40 -Compress)
}

function Convert-FloatArtifactPath([string]$Value, [string]$Root, [string]$RecordDirectory, [string]$Suffix, [string]$CompilerExecutable) {
    if ($null -eq $Value) { return $null }
    $Value = $Value.Replace('\', '/')
    if ($CompilerExecutable -and $Value -ceq $CompilerExecutable.Replace('\', '/')) { return $Value }
    $Repo = $Root.Replace('\', '/')
    $RecordRoot = $RecordDirectory.Replace('\', '/')
    foreach ($Profile in @('debug','release')) {
        $Value = $Value.Replace("$Repo/target/$Profile/cytlusc$Suffix", "{record}/inputs/tools/cytlusc-$Profile$Suffix")
    }
    $Value.Replace($RecordRoot, '{record}').Replace($Repo, '{record}/inputs/repo')
}

function Write-FloatJson([string]$Path, $Value) {
    $null = [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($Path))
    [IO.File]::WriteAllText($Path, ($Value | ConvertTo-Json -Depth 40), [Text.UTF8Encoding]::new($false))
}

function Resolve-FloatExecutable([string]$FilePath, [string]$BaseDirectory = [Environment]::CurrentDirectory) {
    if ([IO.Path]::GetFileName($FilePath) -cne $FilePath) {
        return [IO.Path]::GetFullPath($FilePath, $BaseDirectory)
    }
    $Application = Get-Command $FilePath -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($Application) { return $Application.Source }
    $FilePath
}

function Write-FloatMeasurement($Result, [string]$FilePath, [string[]]$Arguments, [string]$WorkingDirectory,
    [string]$LogDirectory, [string]$Suite, $Expected) {
    if (-not $Expected) { $Expected = @{ exit = 'zero'; failureClass = 'nonconforming' } }
    $Passed = $Result.Started -and -not $Result.TimedOut -and -not $Result.StartError
    $State = if ($Passed) { 'qualified' } else { 'unverified' }
    $Reasons = [Collections.Generic.List[string]]::new()
    if (-not $Passed) { $Reasons.Add('process not started, timed out, or command boundary failed') }
    $ObservedOutput = if ($Expected.textMode -eq 'raw') { $Result.StdoutText } else { $Result.StdoutText.Trim() }
    $ObservedError = if ($Expected.textMode -eq 'raw') { $Result.StderrText } else { $Result.StderrText.Trim() }
    if ($Passed) {
        $ExitMatched = if ($Expected.exit -eq 'nonzero') { $Result.ExitCode -ne 0 } else { $Result.ExitCode -eq 0 }
        if (-not $ExitMatched) { $Reasons.Add("exit predicate $($Expected.exit) failed"); $Passed = $false }
        if ($Expected.Contains('stdout') -and $null -ne $Expected.stdout -and $ObservedOutput -cne $Expected.stdout) {
            $Reasons.Add('stdout oracle mismatch'); $Passed = $false
        }
        if ($Expected.Contains('stderr') -and $null -ne $Expected.stderr -and $ObservedError -cne $Expected.stderr) {
            $Reasons.Add('stderr oracle mismatch'); $Passed = $false
        }
        if ($Expected.assertion -eq 'format') {
            $Output = $ObservedOutput -replace '\r', ''
            $Rounding = [regex]::Match($Output, '\nfegetround=(-?[0-9]+)\nFE_TONEAREST=(-?[0-9]+)$')
            if (-not $Rounding.Success -or $Rounding.Groups[1].Value -cne $Rounding.Groups[2].Value -or
                $Output.Substring(0, $(if ($Rounding.Success) { $Rounding.Index } else { 0 })) -cne $Expected.invariant) {
                $Reasons.Add('floating format or nearest-rounding observation mismatch'); $Passed = $false
            }
        }
        if (-not $Passed) {
            $State = if (-not $ExitMatched -and $Expected.executionFailureClass) { $Expected.executionFailureClass }
                elseif ($Expected.failureClass) { $Expected.failureClass } else { 'nonconforming' }
        }
    }
    $Executable = Resolve-FloatExecutable $FilePath
    $Measurement = [ordered]@{
        id = "$Suite.$($Result.Name)"
        expected = $Expected
        observed = [ordered]@{
            started = [bool]$Result.Started; timedOut = [bool]$Result.TimedOut; startError = $Result.StartError
            exitCode = $Result.ExitCode; stdout = $Result.StdoutText; stderr = $Result.StderrText
            durationMilliseconds = $Result.DurationMs
        }
        logs = @{ stdout = $Result.StdoutPath; stderr = $Result.StderrPath }
        reproduction = [ordered]@{ executable = $Executable; argumentList = @($Arguments); workingDirectory = $WorkingDirectory }
        result = @{ status = $State; reason = @($Reasons) }
    }
    $SafeName = $Result.Name -replace '[^A-Za-z0-9._-]', '_'
    Write-FloatJson (Join-Path $LogDirectory "$SafeName.measurement.json") $Measurement
    $Measurement
}

function Get-FloatSourceIdentity([string]$Root) {
    $Paths = @('Cargo.toml', 'Cargo.lock') + @(Get-ChildItem -LiteralPath "$Root/src" -Recurse -File -Filter '*.rs' |
        ForEach-Object { [IO.Path]::GetRelativePath($Root, $_.FullName).Replace('\', '/') })
    [string[]]$Paths = $Paths
    [Array]::Sort($Paths, [StringComparer]::Ordinal)
    $Files = @($Paths | ForEach-Object {
        [ordered]@{ path = $_; sha256 = Get-FloatHash (Join-Path $Root $_) -CanonicalText }
    })
    [ordered]@{ algorithm = 'SHA256 of ordered relative paths and CRLF-to-LF file SHA256 values';
        hash = Get-FloatTextHash ($Files | ConvertTo-Json -Depth 5 -Compress); files = $Files }
}

function Get-FloatCompilerFamily($Observations) {
    if ($Observations.__GNUC__ -in @(0, 1)) {
        if ($Observations.__clang__ -eq 1) { return 'clang' }
        if ($Observations.__clang__ -eq 0 -and $Observations.__GNUC__ -eq 1) { return 'gcc' }
    }
    'unknown'
}

function Get-FloatEnvironment {
    $Values = [ordered]@{}
    foreach ($Name in @('PATH','CPATH','C_INCLUDE_PATH','CPLUS_INCLUDE_PATH','LIBRARY_PATH','COMPILER_PATH',
        'GCC_EXEC_PREFIX','INCLUDE','LIB','LANG','LC_ALL','MSYSTEM','MINGW_PREFIX','RUSTFLAGS',
        'CARGO_BUILD_TARGET','CARGO_TARGET_DIR','CARGO_ENCODED_RUSTFLAGS','CARGO_INCREMENTAL',
        'RUSTC','RUSTC_WRAPPER','RUSTC_WORKSPACE_WRAPPER','RUSTUP_TOOLCHAIN','SYSTEMROOT','WINDIR',
        'CFLAGS','CPPFLAGS','LDFLAGS','TEMP','TMP')) {
        $Values[$Name] = [Environment]::GetEnvironmentVariable($Name)
    }
    $Values
}

$FloatPlatforms = @{
    'windows-x64' = @{ Suffix='.exe'; DataModel='LLP64'; RuntimeMeasurements=@('runner.numeric-pe-imports'); MatrixCount=493; CalibrationCount=363 }
    'linux-x86_64-glibc' = @{ Suffix=''; DataModel='LP64'; RuntimeMeasurements=@('runner.numeric-elf-needed','runner.numeric-libc-loader','runner.libc-version');
        MatrixCount=495; CalibrationCount=365 }
}

function Get-FloatRecordPlatform($Record) {
    $HostEvidence = $Record.runtime.host
    if ($HostEvidence -isnot [Collections.IDictionary] -or -not $HostEvidence.Contains('platform')) { return 'windows-x64' }
    if ($HostEvidence.platform -is [string] -and $HostEvidence.platform -ceq 'linux-x86_64-glibc') { return 'linux-x86_64-glibc' }
    $null
}

function Convert-FloatLinuxHost($Files) {
    $Distribution = [ordered]@{ id=$null; versionId=$null; prettyName=$null }
    foreach ($Field in @(@('ID','id'),@('VERSION_ID','versionId'),@('PRETTY_NAME','prettyName'))) {
        $Value = [regex]::Match([string]$Files['os-release'], "(?m)^$($Field[0])=([^\r\n]*)").Groups[1].Value.Trim()
        if ($Value -cmatch '^"(.*)"$') { $Value = $Matches[1] -creplace '\\([\\$"`])', '$1' }
        elseif ($Value -cmatch "^'(.*)'$") { $Value = $Matches[1] }
        $Distribution[$Field[1]] = $Value
    }
    @{
        distribution=$Distribution; kernel=([string]$Files.osrelease).Trim()
        cpu=@{ value=[regex]::Match([string]$Files.cpuinfo, '(?m)^model name[ \t]*:[ \t]*([^\r\n]+)').Groups[1].Value.Trim();
            source='host/cpuinfo model name' }
    }
}

function Get-FloatElfNeeded([string]$Text) {
    [regex]::Matches($Text, '(?m)^[ \t]+NEEDED[ \t]+(\S+)[ \t]*\r?$') | ForEach-Object { $_.Groups[1].Value }
}

function Get-FloatLoadedLibcPath([string]$Text) {
    [regex]::Match($Text, '(?m)calling init:[ \t]+(\S+/libc\.so\.6)[ \t]*\r?$').Groups[1].Value
}

function Get-FloatGlibcBanner([string]$Text) {
    $Banner = ($Text -split '\r?\n', 2)[0]
    @{ banner=$Banner; version=[regex]::Match($Banner, 'release version (\d+\.\d+)').Groups[1].Value }
}

function Get-FloatRecordConfiguration($Record) {
    $Configuration = [ordered]@{ sourceHash=$Record.identity.source.hash; inputs=$Record.identity.inputHashes; compiler=$Record.compiler;
        kind=$Record.build.kind; optimization=$Record.build.optimization; compileCommands=@($Record.build.commands.portable);
        environment=$Record.build.effectEnvironment; host=$Record.runtime.host; abi=$Record.runtime.abi;
        importedDlls=$Record.runtime.cRuntime.importedDLLs; format=$Record.runtime.floatingFormat; cytlusExecutables=$Record.identity.cytlusExecutables }
    if ((Get-FloatRecordPlatform $Record) -ceq 'linux-x86_64-glibc') {
        $Runtime = $Record.runtime.cRuntime
        $Configuration.linuxRuntime = @{ neededLibraries=$Runtime.neededLibraries; glibcVersion=$Runtime.glibcVersion; glibcBanner=$Runtime.glibcBanner }
    }
    $Configuration
}

function Get-FloatCalibrationAssociationHash($Record) {
    Get-FloatConfigurationHash ([ordered]@{ compilerExecutable=$Record.compiler.executable;compilerBinary=$Record.compiler.binarySha256;
        compilerVersion=$Record.compiler.version;targetTriple=$Record.compiler.targetTriple;
        sourceHash=$Record.identity.source.hash;inputs=$Record.identity.inputHashes;host=$Record.runtime.host })
}

Export-ModuleMember -Function Get-FloatCytlusExecutable, Get-FloatRecordConfiguration, Get-FloatCalibrationAssociationHash, Get-FloatHash, Get-FloatTextHash, Write-FloatJson, Write-FloatMeasurement,
    Get-FloatSourceIdentity, Get-FloatEnvironment, Get-FloatConfigurationHash, Convert-FloatArtifactPath, Resolve-FloatExecutable, Get-FloatCompilerFamily,
    Get-FloatRecordPlatform, Convert-FloatLinuxHost, Get-FloatElfNeeded, Get-FloatLoadedLibcPath, Get-FloatGlibcBanner -Variable FloatPlatforms
