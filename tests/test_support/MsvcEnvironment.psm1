function Initialize-MsvcEnvironment {
    param([string]$ExpectedExecutable)

    $PSNativeCommandUseErrorActionPreference = $false
    if ($env:OS -ne "Windows_NT") { return $null }
    Remove-Item -LiteralPath env:CL, env:_CL_ -ErrorAction SilentlyContinue
    $probe = Join-Path $PSScriptRoot "msvc_x64_probe.c"
    $msvcReady = {
        param([string]$ProbeSource)
        $compiler = Get-Command cl.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
        if (-not $compiler) { return @{ Ready = $false; Output = "cl.exe was not found." } }
        $ErrorActionPreference = "Continue"
        $probeOutput = & $compiler.Source /nologo /Zs "/Tc$ProbeSource" 2>&1
        @{ Ready = ($LASTEXITCODE -eq 0); Output = $probeOutput; Executable = $compiler.Source }
    }
    $result = & $msvcReady $probe
    if (-not $result.Ready) {
        $vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio/Installer/vswhere.exe"
        $vsRoot = if (Test-Path -LiteralPath $vswhere) {
            & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
        }
        $vcvars = if ($vsRoot) { Join-Path $vsRoot "VC/Auxiliary/Build/vcvars64.bat" }
        if (-not $vcvars -or -not (Test-Path -LiteralPath $vcvars)) {
            return $null
        }
        foreach ($line in (cmd /d /c "`"$vcvars`" >nul 2>nul && set")) {
            if ($line -match '^([^=]+)=(.*)$') {
                Set-Item -LiteralPath "env:$($Matches[1])" -Value $Matches[2]
            }
        }
        Remove-Item -LiteralPath env:CL, env:_CL_ -ErrorAction SilentlyContinue
        $result = & $msvcReady $probe
        if (-not $result.Ready) {
            throw "The x64 MSVC environment failed the C probe: $($result.Output)"
        }
    }
    if ($ExpectedExecutable) {
        $expected = Get-Command $ExpectedExecutable -CommandType Application -ErrorAction Stop | Select-Object -First 1
        if ($expected.Source -ine $result.Executable) {
            throw "Requested compiler is not the active MSVC x64 compiler: $ExpectedExecutable"
        }
    }
    $result.Executable
}

function Get-MsvcC11Arguments {
    param(
        [ValidateSet("O0", "O2")][string]$Opt,
        [string]$Source,
        [string]$Executable
    )

    $optimization = if ($Opt -eq "O0") { "/Od" } else { "/O2" }
    $object = [IO.Path]::ChangeExtension($Executable, ".obj")
    @("/nologo", "/utf-8", "/TC", "/std:c11", $optimization, "/W3", "/WX", "/wd4101", "/Fo$object", "/Fe$Executable", $Source)
}

Export-ModuleMember -Function Initialize-MsvcEnvironment, Get-MsvcC11Arguments
