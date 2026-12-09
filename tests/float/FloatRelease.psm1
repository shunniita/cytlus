$ErrorActionPreference='Stop'
Import-Module ([WildcardPattern]::Escape("$PSScriptRoot/FloatRecord.psm1")) -Force

function Require($Condition,[string]$Message) { if (-not $Condition) { throw $Message } }
function Same($Left,$Right) { (Get-FloatConfigurationHash $Left) -ceq (Get-FloatConfigurationHash $Right) }
function SameCompilerPath([string]$Left,[string]$Right) {
    [IO.Path]::IsPathFullyQualified($Left) -and [IO.Path]::IsPathFullyQualified($Right) -and
        [IO.Path]::GetFullPath($Left) -ceq [IO.Path]::GetFullPath($Right)
}
function RecordPath([string]$Directory,[string]$Relative) {
    Require (-not [string]::IsNullOrWhiteSpace($Relative) -and -not [IO.Path]::IsPathRooted($Relative) -and
        $Relative -notmatch '(^|[/\\])\.\.([/\\]|$)') 'external or empty artifact path'
    $Base=[IO.Path]::GetFullPath($Directory).TrimEnd('/','\')+[IO.Path]::DirectorySeparatorChar
    $Path=[IO.Path]::GetFullPath((Join-Path $Directory $Relative))
    Require ($Path.StartsWith($Base,[StringComparison]::OrdinalIgnoreCase)) 'artifact outside record'
    Require ([IO.File]::Exists($Path)) "artifact absent $Relative"
    # Links cannot turn an apparently internal path into an external reference.
    $Part=$Path
    while ($Part.Length -ge $Base.Length) {
        Require (-not ([IO.File]::GetAttributes($Part) -band [IO.FileAttributes]::ReparsePoint)) 'linked artifact path'
        $Part=[IO.Path]::GetDirectoryName($Part)
    }
    $Path
}
function Fields($Map,[string[]]$Names,[string]$Context) {
    Require ($Map -is [Collections.IDictionary]) "$Context must be an object"
    foreach ($Name in $Names) { Require ($Map.Contains($Name) -and $null -ne $Map[$Name]) "$Context missing $Name" }
}
function Strings($Map,[string[]]$Names,[string]$Context) {
    Fields $Map $Names $Context
    foreach ($Name in $Names) { Require ($Map[$Name] -is [string] -and -not [string]::IsNullOrWhiteSpace($Map[$Name])) "$Context empty/nonstring $Name" }
}
function Measurement($Items,[string]$Id) {
    Require ($Items.ContainsKey($Id)) "missing measurement $Id"
    return $Items[$Id]
}
function FixedRows([string]$Path) {
    foreach ($Row in @(Import-Csv -LiteralPath $Path)) { $Map=[ordered]@{}; foreach($P in $Row.PSObject.Properties){$Map[$P.Name]=$P.Value};$Map }
}
function Oracle($Measurement,[string]$Exit,$Out,$Err,[string[]]$Arguments) {
    Require ($Measurement.expected.exit -ceq $Exit) "weakened exit oracle $($Measurement.id)"
    Require ($Measurement.expected.Contains('stdout') -and $Measurement.expected.stdout -ceq $Out -and
        $Measurement.expected.Contains('stderr') -and $Measurement.expected.stderr -ceq $Err) "changed fixed oracle $($Measurement.id)"
    if ($null -ne $Arguments) { Require (Same @($Measurement.reproduction.argumentList) @($Arguments)) "runtime arguments changed $($Measurement.id)" }
}

function RequireLinuxHost($R,[string]$Directory) {
    $Raw=@{}
    foreach($Name in @('os-release','osrelease','cpuinfo')){
        $Relative="host/$Name"
        $Entries=@($R.evidence.artifacts | Where-Object path -CEQ $Relative)
        try {
            $Path=RecordPath $Directory $Relative
            Require ($Entries.Count -eq 1 -and (Get-FloatHash $Path) -ceq $Entries[0].sha256) $Relative
            $Raw[$Name]=[IO.File]::ReadAllText($Path)
        } catch { throw "Linux host observation mismatch: $Relative" }
    }
    $Observed=Convert-FloatLinuxHost $Raw
    $H=$R.runtime.host
    foreach($Field in @('id','versionId','prettyName')){
        Require ($H.distribution.$Field -is [string] -and -not [string]::IsNullOrWhiteSpace($Observed.distribution[$Field]) -and
            $Observed.distribution[$Field] -ceq $H.distribution.$Field) "Linux host observation mismatch: distribution.$Field"
    }
    Require ($H.kernel -is [string] -and $Observed.kernel -and $Observed.kernel -ceq $H.kernel) 'Linux host observation mismatch: kernel'
    Require ($H.cpu.value -is [string] -and $H.cpu.source -is [string] -and $Observed.cpu.value -and
        $Observed.cpu.value -ceq $H.cpu.value -and $Observed.cpu.source -ceq $H.cpu.source) 'Linux host observation mismatch: cpu'
    Require ($H.os -is [string] -and -not [string]::IsNullOrWhiteSpace($H.os) -and
        $H.processArchitecture -is [string] -and $H.osArchitecture -is [string] -and
        $H.processArchitecture -ceq 'X64' -and $H.osArchitecture -ceq 'X64') 'Linux host observation mismatch: architecture'
}

function LinuxRuntimeLog($M,[string]$Stream,[string]$Directory) {
    try {
        $Value=[IO.File]::ReadAllText((RecordPath $Directory $M.logs[$Stream]))
        Require ($Value -ceq $M.observed[$Stream]) $Stream
        $Value
    } catch { throw "glibc observation mismatch: $($M.id).$Stream" }
}

function RequireLinuxRuntime($R,[string]$Directory,$Platform) {
    $Ms=@{}
    foreach($Id in $Platform.RuntimeMeasurements){
        $MatchesForId=@($R.evidence.measurements | Where-Object id -CEQ $Id)
        Require ($MatchesForId.Count -gt 0) "Linux runtime observation missing: $Id"
        $Ms[$Id]=$MatchesForId[0]
    }
    $Needed=$Ms['runner.numeric-elf-needed'];$Loader=$Ms['runner.numeric-libc-loader'];$Version=$Ms['runner.libc-version']
    $Numeric=($R.evidence.measurements | Where-Object id -CEQ 'numeric.format').reproduction.executable
    $C=$R.runtime.cRuntime
    Require ([IO.Path]::IsPathFullyQualified([string]$Numeric) -and [IO.Path]::GetFileName($Needed.reproduction.executable) -ceq 'objdump' -and
        (Same $Needed.reproduction.argumentList @('-p',$Numeric))) 'glibc observation mismatch: runner.numeric-elf-needed'
    Require ([IO.Path]::GetFileName($Loader.reproduction.executable) -ceq 'env' -and
        (Same $Loader.reproduction.argumentList @('LD_DEBUG=libs',$Numeric,'format'))) 'glibc observation mismatch: runner.numeric-libc-loader'
    Require ($C.loadedLibcPath -is [string] -and [IO.Path]::IsPathFullyQualified($C.loadedLibcPath) -and $Version.reproduction.executable -ceq $C.loadedLibcPath -and
        (Same $Version.reproduction.argumentList @())) 'glibc observation mismatch: loadedLibcPath'
    $Libraries=@(Get-FloatElfNeeded (LinuxRuntimeLog $Needed 'stdout' $Directory))
    Require ($Libraries -ccontains 'libc.so.6' -and (Same $Libraries $C.neededLibraries)) 'glibc observation mismatch: neededLibraries'
    Require ((Get-FloatLoadedLibcPath (LinuxRuntimeLog $Loader 'stderr' $Directory)) -ceq $C.loadedLibcPath) 'glibc observation mismatch: loadedLibcPath'
    $Banner=Get-FloatGlibcBanner (LinuxRuntimeLog $Version 'stdout' $Directory)
    Require ($C.glibcBanner -is [string] -and $Banner.banner -ceq $C.glibcBanner) 'glibc observation mismatch: glibcBanner'
    Require ($C.glibcVersion -is [string] -and $Banner.version -and $Banner.version -ceq $C.glibcVersion) 'glibc observation mismatch: glibcVersion'
    Require ($C.kind -ceq 'linux-elf-glibc' -and
        $C.method -ceq 'actual numeric ELF NEEDED (objdump -p), loader trace (LD_DEBUG=libs), loaded libc banner' -and
        (Same $C.measurementIds @{needed=$Needed.id;loader=$Loader.id;version=$Version.id})) 'glibc observation mismatch: runtime metadata'
}

function ReadRecord([string]$Directory,[string]$Root,[string]$Kind) {
    $R=Get-Content -LiteralPath (RecordPath $Directory 'record.json') -Raw | ConvertFrom-Json -AsHashtable -DateKind String
    $Platform=Get-FloatRecordPlatform $R
    Require ($null -ne $Platform) 'unsupported runtime platform'
    $PlatformInfo=$FloatPlatforms[$Platform]
    $Linux=$Platform -ceq 'linux-x86_64-glibc'
    Fields $R @('identity','compiler','build','runtime','evidence','result') 'record'
    Fields $R.identity @('schema','source','inputHashes','generatedC','harnesses','oracles','cytlusExecutables') 'identity'
    Strings $R.identity @('targetId','configurationHash','cytlusCommit','calibrationAssociationHash') 'identity'
    Require (($R.identity.schema -is [long] -or $R.identity.schema -is [int]) -and $R.identity.schema -eq 1) 'unknown schema'
    $Current=Get-FloatSourceIdentity $Root
    Require (Same $Current $R.identity.source) 'old or changed Cytlus source identity'
    foreach ($File in $Current.files) {
        Require ((Get-FloatHash (RecordPath $Directory "inputs/repo/$($File.path)") -CanonicalText) -ceq $File.sha256) 'copied Cytlus source mismatch'
    }
    Require ($R.identity.inputHashes.Count -eq 21) 'qualification inputs missing'
    $InputPaths=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($InputHash in $R.identity.inputHashes) {
        Strings $InputHash @('path','sha256') 'input'
        Require ($InputPaths.Add($InputHash.path)) 'duplicate input'
        $Live=RecordPath $Root $InputHash.path
        Require ((Get-FloatHash $Live -CanonicalText) -ceq $InputHash.sha256 -and
            (Get-FloatHash (RecordPath $Directory "inputs/repo/$($InputHash.path)") -CanonicalText) -ceq $InputHash.sha256) "old qualification input $($InputHash.path)"
    }
    # Expected input inventory is explicit; an attacker cannot exchange the same number of files.
    $ExpectedInputs=@('tests/float/run_float.ps1','tests/float/FloatRecord.psm1','tests/test_support/CapturedCommand.psm1','tests/test_support/CargoArtifact.psm1',
        'tests/float/run_numeric.ps1','tests/float/numeric.cyt','tests/float/numeric_harness.c','tests/float/numeric_oracles.csv',
        'tests/float/format.oracle','tests/float/run_stop.ps1','tests/float/stop.cyt','tests/float/stop_harness.c','tests/float/stop_oracles.csv',
        'tests/float/run_literals.ps1','tests/float/literals.cyt','tests/float/literals_harness.c','tests/float/qualification_harness.c',
        'tests/parentheses/run_parentheses.ps1','tests/e2e/cases/63_expression_parentheses.cyt','tests/e2e/cases/64_unit_prelude.cyt',
        'tests/snapshot/expected/64_unit_prelude.c')
    foreach($Path in $ExpectedInputs){Require ($InputPaths.Contains($Path)) "required input absent $Path"}
    Strings $R.compiler @('family','executable','binarySha256','version','targetTriple','standard') 'compiler'
    $Family=$R.compiler.family.ToLowerInvariant();$Std=$R.compiler.standard.ToLowerInvariant();$Opt=$R.build.optimization.ToUpperInvariant()
    Require ($Family -cin @('gcc','clang') -and $Std -cin @('c99','c11','c17','c23') -and $Opt -cin @('O0','O2')) 'unknown matrix slot'
    Strings $R.build @('kind','optimization') 'build'
    Require ($R.build.kind -ceq $Kind) 'wrong record kind'
    Fields $R.build @('commands','additionalInputs','libraries','effectEnvironment') 'build'
    Require ($R.build.commands.Count -gt 0 -and $R.build.effectEnvironment -is [Collections.IDictionary]) 'build metadata absent'
    Require (Same @($R.build.effectEnvironment.Keys | Sort-Object) @((Get-FloatEnvironment).Keys | Sort-Object)) 'effect environment fields absent'
    if($Linux){
        RequireLinuxHost $R $Directory
    }else{
        Fields $R.runtime @('host','abi','cRuntime','floatingFormat','profiles','runtimeInputResults') 'runtime'
        Strings $R.runtime.host @('os','osArchitecture','processArchitecture') 'host'
        Strings $R.runtime.host.cpu @('value','source') 'CPU'
        Require ($R.runtime.host.os -match 'Windows' -and $R.runtime.host.processArchitecture -ceq 'X64') 'unobserved runtime platform'
    }
    $Abi=$R.runtime.abi.observations
    Require ((Get-FloatCompilerFamily $Abi) -ceq $Family) 'compiler family mismatch'
    $LongBytes=if($Linux){8}else{4}
    Require ($Abi.pointer_bytes -eq 8 -and $Abi.long_bytes -eq $LongBytes -and $Abi.int_bytes -eq 4 -and $Abi.CHAR_BIT -eq 8 -and
        $R.runtime.abi.dataModel -ceq $PlatformInfo.DataModel) 'ABI missing or inconsistent'
    if($Linux){
        RequireLinuxRuntime $R $Directory $PlatformInfo
        Fields $R.runtime @('host','abi','cRuntime','floatingFormat','profiles','runtimeInputResults') 'runtime'
    }else{
        Require ($R.runtime.cRuntime.importedDLLs.Count -gt 0 -and @($R.runtime.cRuntime.importedDLLs | Where-Object {$_ -match '(?i)ucrt|msvcrt|api-ms-win-crt-'}).Count -gt 0) 'CRT observation absent'
        Strings $R.runtime.cRuntime @('method','measurementId') 'CRT'
    }
    Strings $R.result @('status','timestampUtc') 'result'
    $null=[DateTime]::Parse($R.result.timestampUtc)
    Fields $R.result @('reason') 'result'
    Require ($R.result.reason -is [array]) 'result reason must be array'
    Require ($R.result.status -ceq 'qualified' -and $R.result.reason.Count -eq 0) 'record incomplete/failed'
    Require ($R.evidence.artifacts.Count -gt 0 -and $R.evidence.measurements.Count -eq $(if($Kind -ceq 'matrix'){$PlatformInfo.MatrixCount}else{$PlatformInfo.CalibrationCount})) 'empty/incomplete evidence'
    $Inventory=[Collections.Generic.Dictionary[string,object]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach ($A in $R.evidence.artifacts) {
        Strings $A @('path','role','sha256') 'artifact';Fields $A @('bytes') 'artifact'
        Require ($A.sha256 -cmatch '^[a-f0-9]{64}$' -and ($A.bytes -is [long] -or $A.bytes -is [int]) -and $A.bytes -ge 0 -and -not $Inventory.ContainsKey($A.path)) 'bad/duplicate artifact'
        $Inventory.Add($A.path,$A)
    }
    # Required evidence comes from the fixed fixtures, not the record's declared subset.
    $Generated=if($Kind -ceq 'matrix'){
        @('literals/literals.c','numeric/numeric.c','parentheses/parentheses.c','stop/stop-hosted.c',
          'stop/stop-original.c','stop/stop-production.c','stop/stop-test.c','unit.c')
    }else{@('numeric/numeric.c','numeric/numeric-without-result-volatile.c')}
    $RequiredRoles=@{
        generatedC=$Generated
        harnesses=@('literals','numeric','qualification','stop'|ForEach-Object {"inputs/repo/tests/float/$($_)_harness.c"})
        oracles=@('inputs/repo/tests/float/format.oracle','inputs/repo/tests/float/numeric_oracles.csv',
            'inputs/repo/tests/float/stop_oracles.csv','inputs/repo/tests/snapshot/expected/64_unit_prelude.c')
    }
    foreach ($Role in @(@('generatedC','generated-c'),@('harnesses','harness'),@('oracles','oracle'))) {
        Require (Same @($R.identity[$Role[0]].path|Sort-Object) @($RequiredRoles[$Role[0]]|Sort-Object)) "incomplete fixed $($Role[0]) inventory"
        foreach ($A in $R.identity[$Role[0]]) { Require ($Inventory.ContainsKey($A.path) -and (Same $A $Inventory[$A.path]) -and $A.role -ceq $Role[1]) 'identity artifact inventory mismatch' }
    }
    foreach($Path in @('qualification.c')+@($ExpectedInputs|ForEach-Object {"inputs/repo/$_"})+
        @($Current.files|ForEach-Object {"inputs/repo/$($_.path)"})){
        Require ($Inventory.ContainsKey($Path)) "required input not inventoried $Path"
    }
    foreach($A in $Inventory.Values){
        $File=RecordPath $Directory $A.path
        Require (([IO.FileInfo]::new($File)).Length -eq $A.bytes -and (Get-FloatHash $File) -ceq $A.sha256) "artifact hash mismatch $($A.path)"
    }
    Require ($R.identity.cytlusExecutables.Count -eq $(if($Kind -ceq 'matrix'){2}else{1})) 'Cytlus executable inventory incomplete'
    Require (Same @($R.build.additionalInputs) @($ExpectedInputs | ForEach-Object {"inputs/repo/$_"})) 'additional inputs differ from fixed inventory'
    Require (Same @($R.build.libraries) @($R.build.commands.argumentList | Where-Object {$_ -match '^-l'} | Sort-Object -Unique)) 'library inventory differs from argv'
    $Tools=[Collections.Generic.Dictionary[string,object]]::new([StringComparer]::Ordinal)
    foreach($Tool in $R.identity.cytlusExecutables){
        Strings $Tool @('profile','path','sha256') 'Cytlus executable'
        Require ($Tool.profile -cin @('debug','release') -and -not $Tools.ContainsKey($Tool.profile) -and
            $Tool.path -ceq "inputs/tools/cytlusc-$($Tool.profile)$($PlatformInfo.Suffix)") 'Cytlus executable profile/path mismatch'
        Require ($Inventory.ContainsKey($Tool.path) -and $Inventory[$Tool.path].sha256 -ceq $Tool.sha256) 'Cytlus binary absent'
        $Tools.Add($Tool.profile,$Tool)
    }
    $Ids=[Collections.Generic.Dictionary[string,object]]::new([StringComparer]::Ordinal)
    foreach ($M in $R.evidence.measurements) {
        Strings $M @('id') 'measurement';Require (-not $Ids.ContainsKey($M.id)) 'duplicate measurement';$Ids.Add($M.id,$M)
        Fields $M @('expected','observed','logs','reproduction','result') 'measurement'
        Require ($M.expected.exit -is [string] -and $M.expected.exit -cin @('zero','nonzero')) 'missing exit predicate'
        if ($M.id -notmatch '^stop\.(test|hosted|production)-') {
            Require ($M.expected.exit -ceq 'zero') "support measurement must expect normal zero exit $($M.id)"
        }
        $O=$M.observed
        Fields $O @('started','timedOut','exitCode','stdout','stderr','durationMilliseconds') 'observed'
        Require ($O.Contains('startError') -and $O.started -is [bool] -and $O.started -and $O.timedOut -is [bool] -and -not $O.timedOut -and
            [string]::IsNullOrEmpty($O.startError) -and ($O.exitCode -is [long] -or $O.exitCode -is [int])) 'process boundary incomplete'
        Require ($O.stdout -is [string] -and $O.stderr -is [string] -and ($O.durationMilliseconds -is [long] -or $O.durationMilliseconds -is [int]) -and $O.durationMilliseconds -ge 0) 'invalid streams/duration'
        Require ($(if($M.expected.exit -ceq 'zero'){$O.exitCode -eq 0}else{$O.exitCode -ne 0})) "exit mismatch $($M.id)"
        foreach($Stream in @('stdout','stderr')){
            Require ($Inventory.ContainsKey($M.logs[$Stream])) 'stream log not inventoried'
            Require ([IO.File]::ReadAllText((RecordPath $Directory $M.logs[$Stream])) -ceq $O[$Stream]) "stream log mismatch $($M.id)"
            if($M.expected.Contains($Stream) -and $null -ne $M.expected[$Stream]){
                $Value=if($M.expected.textMode -ceq 'raw'){$O[$Stream]}else{$O[$Stream].Trim()}
                Require ($Value -ceq $M.expected[$Stream]) "oracle mismatch $($M.id)"
            }
        }
        Strings $M.reproduction @('executable','workingDirectory') 'reproduction'
        Require ($M.reproduction.argumentList -is [array] -and $M.reproduction.portable.argumentList -is [array]) 'arguments must be arrays'
        foreach($Argument in $M.reproduction.argumentList){Require ($Argument -is [string]) 'nonstring argument'}
        $Portable=$M.reproduction.portable
        Require ($Portable.executable.kind -cin @('record-artifact','host-tool')) 'unknown reproduction path type'
        if($Portable.executable.kind -ceq 'record-artifact'){
            Require ($Portable.executable.path.StartsWith('{record}/')) 'invalid portable executable'
            Require ($Inventory.ContainsKey($Portable.executable.path.Substring(9))) 'portable executable not inventoried'
            $null=RecordPath $Directory $Portable.executable.path.Substring(9)
        }
        foreach($Value in @($Portable.argumentList)+@($Portable.workingDirectory)){
            if($Value.StartsWith('{record}/')){
                $Rel=$Value.Substring(9);Require ($Rel -notmatch '(^|[/\\])\.\.([/\\]|$)' -and -not [IO.Path]::IsPathRooted($Rel)) 'external portable argument'
            }
        }
    }
    $Ms=$Ids
    foreach($Id in @('numeric.c-build','numeric.cargo-build','numeric.compiler-target','numeric.compiler-version',
        'numeric.cytlus-numeric','numeric.format','runner.abi-compile','runner.abi-observe','runner.compiler-target',
        'runner.compiler-version','runner.cytlus-commit')+@($PlatformInfo.RuntimeMeasurements)+@('runner.numeric-suite')) {
        $null=Measurement $Ms $Id
    }
    foreach($Pair in @(@('compiler-version','version'),@('compiler-target','targetTriple'))){
        $M=Measurement $Ms "runner.$($Pair[0])"
        Require ($M.observed.stdout.Trim() -ceq $R.compiler[$Pair[1]].Trim() -and (SameCompilerPath $M.reproduction.executable $R.compiler.executable)) 'compiler identity observation mismatch'
    }
    $Generator=Measurement $Ms 'numeric.cytlus-numeric'
    Require ([IO.File]::ReadAllText((RecordPath $Directory 'numeric/numeric.c')) -ceq
        ($Generator.observed.stdout+[IO.File]::ReadAllText("$PSScriptRoot/numeric_harness.c"))) 'numeric generated translation unit mismatch'
    $OriginalCell=[IO.Path]::GetDirectoryName([IO.Path]::GetDirectoryName((Measurement $Ms 'numeric.format').reproduction.executable))
    $OriginalRoot=$Generator.reproduction.workingDirectory
    foreach($M in $R.evidence.measurements){
        $Portable=$M.reproduction.portable
        $ExpectedPath=Convert-FloatArtifactPath $M.reproduction.executable $OriginalRoot $OriginalCell $PlatformInfo.Suffix $R.compiler.executable
        $ExpectedKind=if ($ExpectedPath.StartsWith('{record}/')) { 'record-artifact' } else { 'host-tool' }
        Require ($Portable.executable.path -ceq $ExpectedPath -and $Portable.executable.kind -ceq $ExpectedKind -and
            $Portable.workingDirectory -ceq (Convert-FloatArtifactPath $M.reproduction.workingDirectory $OriginalRoot $OriginalCell $PlatformInfo.Suffix $R.compiler.executable) -and
            (Same @($Portable.argumentList) @($M.reproduction.argumentList|ForEach-Object {Convert-FloatArtifactPath $_ $OriginalRoot $OriginalCell $PlatformInfo.Suffix $R.compiler.executable}))) 'raw/portable reproduction mismatch'
    }
    $GeneratorProfiles=[ordered]@{'numeric.cytlus-numeric'='debug'}
    if($Kind -ceq 'matrix'){
        $GeneratorProfiles['literals.cytlus-literals']='debug'
        $GeneratorProfiles['parentheses.transpile']='debug'
        $GeneratorProfiles['runner.T10-unit-generate']='debug'
        $GeneratorProfiles['stop.cytlus-stop']='debug'
        $GeneratorProfiles['stop.cytlus-peer']='release'
    }
    foreach($Id in $GeneratorProfiles.Keys){
        $Profile=$GeneratorProfiles[$Id];$M=Measurement $Ms $Id
        Require ($Tools.ContainsKey($Profile) -and $M.reproduction.portable.executable.kind -ceq 'record-artifact' -and
            $M.reproduction.portable.executable.path -ceq "{record}/$($Tools[$Profile].path)") "Cytlus generator profile mismatch $Id"
    }
    $Builds=@($R.evidence.measurements | Where-Object {$_.reproduction.argumentList -contains '-o'})
    Require ($Builds.Count -eq $R.build.commands.Count) 'build inventory count mismatch'
    foreach($B in $R.build.commands){
        $M=Measurement $Ms $B.measurementId
        Require (Same $B @{measurementId=$M.id;executable=$M.reproduction.executable;argumentList=@($M.reproduction.argumentList);portable=$M.reproduction.portable}) 'build arguments inventory mismatch'
        Require ((SameCompilerPath $B.executable $R.compiler.executable) -and $B.argumentList -contains "-std=$Std" -and $B.argumentList -contains "-$Opt") 'compiler or matrix flags mismatch'
        $Previous=''
        foreach($Argument in $B.portable.argumentList){
            Require ($Argument.IndexOf('{record}/',[StringComparison]::Ordinal) -le 0) 'unsupported embedded record path in compile argument'
            if($Argument.StartsWith('{record}/')){
                $Path=$Argument.Substring(9)
                if($Previous -ceq '-I'){
                    $Part=[IO.Path]::GetFullPath((Join-Path $Directory $Path))
                    Require ([IO.Directory]::Exists($Part)) "include directory absent $Path"
                    while($Part.Length -gt [IO.Path]::GetFullPath($Directory).TrimEnd('/','\').Length){
                        Require (-not ([IO.File]::GetAttributes($Part) -band [IO.FileAttributes]::ReparsePoint)) 'linked include directory'
                        $Part=[IO.Path]::GetDirectoryName($Part)
                    }
                }else{
                    Require ($Inventory.ContainsKey($Path)) "compile input/output not inventoried $Path"
                    $null=RecordPath $Directory $Path
                }
            }
            $Previous=$Argument
        }
        Require ($(if($Kind -ceq 'matrix'){-not ($B.argumentList -contains '-mfma' -or $B.argumentList -contains '-ffp-contract=fast')}else{(($B.argumentList -contains '-mfma') -eq ($B.measurementId -match '^numeric\.')) -and (($B.argumentList -contains '-ffp-contract=fast') -eq ($B.measurementId -match '^numeric\.')) })) 'calibration flags misplaced'
    }
    Require ((Get-FloatConfigurationHash (Get-FloatRecordConfiguration $R)) -ceq $R.identity.configurationHash -and
        (Get-FloatCalibrationAssociationHash $R) -ceq $R.identity.calibrationAssociationHash) 'configuration/association hash mismatch'
    $F=Measurement $Ms 'numeric.format';$Invariant=([IO.File]::ReadAllText("$PSScriptRoot/format.oracle").Trim() -replace '\r','')
    $Format=$F.observed.stdout.Trim() -replace '\r',''
    $Round=[regex]::Match($Format,'\nfegetround=(-?[0-9]+)\nFE_TONEAREST=(-?[0-9]+)$')
    Require ($F.expected.assertion -ceq 'format' -and $F.expected.invariant -ceq $Invariant -and $Round.Success -and
        $Round.Groups[1].Value -ceq $Round.Groups[2].Value -and $Format.Substring(0,$Round.Index) -ceq $Invariant) 'floating format/rounding mismatch'
    foreach($Pair in @(@('abi','runner.abi-observe'),@('floatingFormat','numeric.format'))){
        $M=Measurement $Ms $Pair[1];$Observed=@{}
        foreach($Line in ($M.observed.stdout -split '\r?\n')){if($Line -match '^([A-Za-z_][A-Za-z_0-9]*)=(-?[0-9]+)$'){$Observed[$Matches[1]]=[int]$Matches[2]}}
        Require (Same $Observed $R.runtime[$Pair[0]].observations) 'runtime observer metadata mismatch'
    }
    if(-not $Linux){
        $Imports=Measurement $Ms 'runner.numeric-pe-imports'
        $Dlls=@([regex]::Matches($Imports.observed.stdout,'DLL Name:\s*([^\r\n]+)') | ForEach-Object {$_.Groups[1].Value.Trim()})
        Require (Same $Dlls $R.runtime.cRuntime.importedDLLs) 'CRT import metadata mismatch'
    }
    foreach($Row in @(FixedRows "$PSScriptRoot/numeric_oracles.csv")){
        $M=Measurement $Ms "numeric.$($Row.id)"
        Oracle $M 'zero' $Row.expected '' @($Row.width,$Row.op,$Row.lhs,$Row.rhs,$Row.extra)
        Require (Same $M.expected.runtimeInput $Row) 'numeric fixed input changed'
    }
    Require ($R.runtime.runtimeInputResults.Count -eq 345) 'runtime numeric summary missing'
    foreach($Summary in $R.runtime.runtimeInputResults){$M=Measurement $Ms $Summary.id;Require (Same $Summary @{id=$M.id;input=$M.expected.runtimeInput;observed=$M.observed;result=$M.result}) 'runtime input summary mismatch'}
    if($Kind -ceq 'matrix'){
        foreach($Id in @('literals.c-build','literals.cargo-build','literals.cytlus-literals','literals.literal-oracles',
            'parentheses.build','parentheses.transpile','runner.literals-suite','runner.parentheses-suite','runner.stop-suite',
            'runner.T10-unit-compile','runner.T10-unit-generate','runner.T10-unit-run','stop.build-hosted','stop.build-production',
            'stop.build-test','stop.cargo-build','stop.cargo-peer-build','stop.cytlus-peer','stop.cytlus-stop')){$null=Measurement $Ms $Id}
        foreach($Row in @(FixedRows "$PSScriptRoot/stop_oracles.csv")){foreach($Mode in @('test','hosted','production')){
            $M=Measurement $Ms "stop.$Mode-$($Row.id)";$Trap=$Mode -cne 'test' -and $Row.status -ceq 'trap'
            $Trace=if($Mode -ceq 'production'){if($Trap){''}else{'C'}}else{$Row.trace}
            if($Trap){$Trace=$Trace.TrimEnd('T')}
            $Out=if($Trap){''}elseif($Row.status -ceq 'trap'){'trap'}else{$Row.expected}
            Oracle $M $(if($Trap){'nonzero'}else{'zero'}) $Out $Trace @($Row.width,$Row.op,$Row.lhs,$Row.rhs,'runtime')
            Require (Same $M.expected.runtimeInput $Row) 'stop fixed input changed'
        }}
        $Paren=Measurement $Ms "parentheses.$Family-$Std-$Opt-run"
        Oracle $Paren 'zero' 'LRLR' '' @()
        Require ($Paren.expected.typedCaseCount -eq 311 -and $Paren.expected.textMode -ceq 'raw') 'parentheses coverage missing'
        $Warning=Measurement $Ms "parentheses.$Family-$Std-$Opt-compile"
        Require ($Warning.reproduction.argumentList -contains '-Wparentheses' -and
            $(if($Family -ceq 'clang'){$Warning.reproduction.argumentList -contains '-Wparentheses-equality'}else{$true}) -and $Warning.observed.stderr -ceq '') 'warning evidence absent'
        $Unit=Measurement $Ms 'runner.T10-unit-generate'
        Oracle $Unit 'zero' ([IO.File]::ReadAllText("$Root/tests/snapshot/expected/64_unit_prelude.c").Replace("`r",'').Trim()) '' $null
        Oracle (Measurement $Ms 'runner.T10-unit-run') 'zero' '' '' @()
        Oracle (Measurement $Ms 'literals.literal-oracles') 'zero' '' '' @()
        Require (Same (Measurement $Ms 'literals.literal-oracles').expected.checks @('witness=3f800001','negative-zero signs','positive-zero signs','signed-zero equality','subnormal32=00000001','exact64=4004cccccccccccd')) 'literal fixed checks absent'
        $Peer=Measurement $Ms 'stop.cytlus-peer';$Debug=Measurement $Ms 'stop.cytlus-stop'
        Require ($Peer.observed.stdout -ceq $Debug.observed.stdout -and $Peer.expected.textMode -ceq 'raw' -and
            $Peer.expected.stdout -ceq $Debug.observed.stdout -and (Same @($R.runtime.profiles.generatedEquivalent) @('release')) -and
            (Same @($R.runtime.profiles.executed) @('debug'))) 'profile equivalence missing'
        Fields $R.runtime.calibration @('recordPath','recordSha256','configurationHash','associationHash','status','rawConstantRole') 'calibration association'
        $CalPath=RecordPath $Directory $R.runtime.calibration.recordPath
        Require ($R.runtime.calibration.recordPath -ceq 'calibration/record.json' -and (Get-FloatHash $CalPath) -ceq $R.runtime.calibration.recordSha256) 'calibration record hash mismatch'
        $Cal=ReadRecord (Split-Path $CalPath) $Root 'calibration'
        Require ($Cal.identity.calibrationAssociationHash -ceq $R.identity.calibrationAssociationHash -and
            $R.runtime.calibration.associationHash -ceq $Cal.identity.calibrationAssociationHash -and
            $R.runtime.calibration.configurationHash -ceq $Cal.identity.configurationHash -and $R.runtime.calibration.status -ceq 'qualified') 'calibration identity mismatch'
    }else{
        Require ($Std -ceq 'c11' -and $Opt -ceq 'O2') 'wrong calibration configuration'
        foreach($Width in @('32','64')){
            $Constant=Measurement $Ms "numeric.calibration-T5-constant-$Width"
            Require ($Constant.expected.supplementary -eq $true -and $Constant.expected.Contains('stdout') -and
                $null -eq $Constant.expected.stdout -and -not [string]::IsNullOrWhiteSpace($Constant.observed.stdout)) 'raw constant supplementary observation missing'
            $M=Measurement $Ms "numeric.calibration-T5-contract-$Width"
            $Row=@(FixedRows "$PSScriptRoot/numeric_oracles.csv" | Where-Object id -CEQ "T5-contract-$Width")[0]
            Oracle $M 'zero' $(if($Width -ceq '32'){'bits=a8800000;class=normal;sign=1'}else{'bits=b970000000000000;class=normal;sign=1'}) '' @($Row.width,$Row.op,$Row.lhs,$Row.rhs,$Row.extra)
        }
    }
    $R
}

function Test-FloatRelease([string]$QualificationRoot,[string]$RepositoryRoot) {
    $Reasons=[Collections.Generic.List[string]]::new()
    $Slots=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    $Hashes=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    $Platforms=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    $Dirs=@(Get-ChildItem -LiteralPath $QualificationRoot -Directory -ErrorAction SilentlyContinue)
    if($Dirs.Count -lt 16){return @{ready=$false;passed=0;reasons=@("required 16 canonical slots cannot be covered by $($Dirs.Count) records")}}
    # Check duplicate identities before expensive artifact validation; parsing errors still fail closed.
    try { foreach($D in $Dirs){
        $Header=Get-Content -LiteralPath (RecordPath $D.FullName 'record.json') -Raw | ConvertFrom-Json -AsHashtable -DateKind String
        Require ($Hashes.Add([string]$Header.identity.configurationHash)) 'duplicate configuration hash'
        $Platform=Get-FloatRecordPlatform $Header
        Require ($null -ne $Platform) 'unsupported runtime platform'
        $null=$Platforms.Add($Platform)
        $Reference=$Header.runtime.calibration.recordPath
        if($Reference -is [string] -and -not ($D.Attributes -band [IO.FileAttributes]::ReparsePoint)){
            # Missing or unreadable calibration evidence keeps its normal ReadRecord diagnostic.
            try {
                $CalHeader=Get-Content -LiteralPath (RecordPath $D.FullName $Reference) -Raw | ConvertFrom-Json -AsHashtable -DateKind String
            } catch { continue }
            $Platform=Get-FloatRecordPlatform $CalHeader
            Require ($null -ne $Platform) 'unsupported runtime platform'
            $null=$Platforms.Add($Platform)
        }
    }} catch {return @{ready=$false;passed=0;reasons=@($_.Exception.Message)}}
    if($Platforms.Count -gt 1){
        return @{ready=$false;passed=0;reasons=@("mixed runtime platforms: $((@($Platforms) | Sort-Object) -join ', ')")}
    }
    foreach($D in $Dirs){try{
        Require (-not ($D.Attributes -band [IO.FileAttributes]::ReparsePoint)) 'linked record directory'
        $R=ReadRecord $D.FullName $RepositoryRoot 'matrix'
        $null=$Slots.Add("$($R.compiler.family.ToLowerInvariant())-$($R.compiler.standard.ToLowerInvariant())-$($R.build.optimization.ToUpperInvariant())")
    }catch{$Reasons.Add("$($D.Name): $($_.Exception.Message)")}}
    if($Slots.Count -ne 16){$Reasons.Add("required 16 canonical slots missing: observed $($Slots.Count)")}
    @{ready=($Slots.Count -eq 16 -and $Reasons.Count -eq 0);passed=$Slots.Count;reasons=@($Reasons)}
}
function Test-FloatRecord([string]$Directory,[string]$RepositoryRoot) {
    try { $null=ReadRecord $Directory $RepositoryRoot 'matrix'; @{ready=$true;reason=''} }
    catch { @{ready=$false;reason=$_.Exception.Message} }
}
Export-ModuleMember -Function Test-FloatRelease, Test-FloatRecord
