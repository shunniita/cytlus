$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function New-CapturedBoundaryError {
    param(
        [Parameter(Mandatory)]
        [string]$Stage,

        [Parameter(Mandatory)]
        [AllowEmptyString()]
        [string]$Target,

        [Parameter(Mandatory)]
        [System.Exception]$Exception
    )

    "Captured command boundary failure during $Stage for '$Target': $($Exception.Message)"
}

function Join-CapturedStderrWithBoundaryErrors {
    param(
        [Parameter(Mandatory)]
        [AllowEmptyString()]
        [string]$CapturedText,

        [Parameter(Mandatory)]
        [AllowEmptyCollection()]
        [System.Collections.Generic.List[string]]$BoundaryErrors
    )

    if ($BoundaryErrors.Count -eq 0) {
        return $CapturedText
    }

    $result = $CapturedText
    if ($result.Length -gt 0 -and -not ($result.EndsWith("`r") -or $result.EndsWith("`n"))) {
        $result += [Environment]::NewLine
    }

    $result += ($BoundaryErrors -join [Environment]::NewLine)
    $result + [Environment]::NewLine
}

function Invoke-CapturedCommand {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [ValidateNotNullOrEmpty()]
        [string]$Name,

        [Parameter(Mandatory)]
        [ValidateNotNullOrEmpty()]
        [string]$FilePath,

        [Parameter(Mandatory)]
        [AllowEmptyCollection()]
        [string[]]$ArgumentList,

        [Parameter(Mandatory)]
        [ValidateNotNullOrEmpty()]
        [string]$WorkingDirectory,

        [Parameter(Mandatory)]
        [ValidateNotNullOrEmpty()]
        [string]$LogDirectory,

        [ValidateRange(0, [int]::MaxValue)]
        [int]$TimeoutMilliseconds = 0
    )

    $stopwatch = [System.Diagnostics.Stopwatch]::StartNew()
    $boundaryErrors = [System.Collections.Generic.List[string]]::new()
    $utf8WithoutBom = [System.Text.UTF8Encoding]::new($false, $true)
    $stdoutPath = $null
    $stderrPath = $null
    $stdoutText = ''
    $capturedStderrText = ''
    $started = $false
    $timedOut = $false
    $childExitCode = -1
    $process = $null
    $canStart = $true
    $stage = 'constructing log paths'

    try {
        try {
            $safeName = [System.Text.RegularExpressions.Regex]::Replace($Name, '[^A-Za-z0-9._-]', '_')
            $stdoutPath = [System.IO.Path]::Combine($LogDirectory, "$safeName.stdout.log")
            $stderrPath = [System.IO.Path]::Combine($LogDirectory, "$safeName.stderr.log")
        }
        catch {
            $null = $boundaryErrors.Add((New-CapturedBoundaryError -Stage $stage -Target $LogDirectory -Exception $_.Exception))
            $canStart = $false
        }

        if ($canStart) {
            $stage = 'creating log directory'
            try {
                if (-not [System.IO.Directory]::Exists($LogDirectory)) {
                    $null = [System.IO.Directory]::CreateDirectory($LogDirectory)
                }
            }
            catch {
                $null = $boundaryErrors.Add((New-CapturedBoundaryError -Stage $stage -Target $LogDirectory -Exception $_.Exception))
                $canStart = $false
            }
        }

        if ($canStart) {
            $stdoutReady = $true
            $stderrReady = $true

            $stage = 'preparing stdout log'
            try {
                [System.IO.File]::WriteAllText($stdoutPath, '', $utf8WithoutBom)
            }
            catch {
                $null = $boundaryErrors.Add((New-CapturedBoundaryError -Stage $stage -Target $stdoutPath -Exception $_.Exception))
                $stdoutReady = $false
            }

            $stage = 'preparing stderr log'
            try {
                [System.IO.File]::WriteAllText($stderrPath, '', $utf8WithoutBom)
            }
            catch {
                $null = $boundaryErrors.Add((New-CapturedBoundaryError -Stage $stage -Target $stderrPath -Exception $_.Exception))
                $stderrReady = $false
            }

            $canStart = $stdoutReady -and $stderrReady
        }

        if ($canStart) {
            $stage = 'configuring process start'
            try {
                $startInfo = [System.Diagnostics.ProcessStartInfo]::new()
                $startInfo.FileName = $FilePath
                $startInfo.WorkingDirectory = $WorkingDirectory
                $startInfo.UseShellExecute = $false
                $startInfo.CreateNoWindow = $true
                $startInfo.RedirectStandardOutput = $true
                $startInfo.RedirectStandardError = $true
                $startInfo.StandardOutputEncoding = $utf8WithoutBom
                $startInfo.StandardErrorEncoding = $utf8WithoutBom

                foreach ($argument in $ArgumentList) {
                    $startInfo.ArgumentList.Add($argument)
                }

                $process = [System.Diagnostics.Process]::new()
                $process.StartInfo = $startInfo
            }
            catch {
                $null = $boundaryErrors.Add((New-CapturedBoundaryError -Stage $stage -Target $FilePath -Exception $_.Exception))
            }

            if ($null -ne $process) {
                $stage = 'starting process'
                try {
                    $started = $process.Start()
                    if (-not $started) {
                        throw [System.InvalidOperationException]::new('Process.Start returned false.')
                    }
                }
                catch {
                    $null = $boundaryErrors.Add((New-CapturedBoundaryError -Stage $stage -Target $FilePath -Exception $_.Exception))
                }
            }
        }

        if ($started) {
            $stdoutRead = $null
            $stderrRead = $null

            $stage = 'starting stdout read'
            try {
                $stdoutRead = $process.StandardOutput.ReadToEndAsync()
            }
            catch {
                $null = $boundaryErrors.Add((New-CapturedBoundaryError -Stage $stage -Target $FilePath -Exception $_.Exception))
            }

            $stage = 'starting stderr read'
            try {
                $stderrRead = $process.StandardError.ReadToEndAsync()
            }
            catch {
                $null = $boundaryErrors.Add((New-CapturedBoundaryError -Stage $stage -Target $FilePath -Exception $_.Exception))
            }

            $stage = 'waiting for process exit'
            try {
                if ($TimeoutMilliseconds -gt 0 -and -not $process.WaitForExit($TimeoutMilliseconds)) {
                    $timedOut = $true
                    $process.Kill($true)
                    $process.WaitForExit()
                }
                elseif ($TimeoutMilliseconds -eq 0) {
                    $process.WaitForExit()
                }

                if (-not $timedOut) {
                    $childExitCode = $process.ExitCode
                }
            }
            catch {
                $null = $boundaryErrors.Add((New-CapturedBoundaryError -Stage $stage -Target $FilePath -Exception $_.Exception))
            }

            if ($null -ne $stdoutRead) {
                $stage = 'decoding stdout'
                try {
                    $stdoutText = $stdoutRead.GetAwaiter().GetResult()
                }
                catch {
                    $null = $boundaryErrors.Add((New-CapturedBoundaryError -Stage $stage -Target $FilePath -Exception $_.Exception))
                }
            }

            if ($null -ne $stderrRead) {
                $stage = 'decoding stderr'
                try {
                    $capturedStderrText = $stderrRead.GetAwaiter().GetResult()
                }
                catch {
                    $null = $boundaryErrors.Add((New-CapturedBoundaryError -Stage $stage -Target $FilePath -Exception $_.Exception))
                }
            }
        }
    }
    catch {
        $null = $boundaryErrors.Add((New-CapturedBoundaryError -Stage $stage -Target $FilePath -Exception $_.Exception))
    }
    finally {
        if ($null -ne $process) {
            if ($started) {
                try {
                    if (-not $process.HasExited) {
                        $process.Kill($true)
                        $process.WaitForExit()
                    }

                    if ($childExitCode -eq -1 -and $process.HasExited) {
                        $childExitCode = $process.ExitCode
                    }
                }
                catch {
                    $null = $boundaryErrors.Add((New-CapturedBoundaryError -Stage 'cleaning up started process' -Target $FilePath -Exception $_.Exception))
                }
            }

            try {
                $process.Dispose()
            }
            catch {
                $null = $boundaryErrors.Add((New-CapturedBoundaryError -Stage 'disposing process' -Target $FilePath -Exception $_.Exception))
            }
        }
    }

    if ($null -ne $stdoutPath) {
        try {
            [System.IO.File]::WriteAllText($stdoutPath, $stdoutText, $utf8WithoutBom)
        }
        catch {
            $null = $boundaryErrors.Add((New-CapturedBoundaryError -Stage 'persisting stdout log' -Target $stdoutPath -Exception $_.Exception))
        }
    }

    $stderrText = Join-CapturedStderrWithBoundaryErrors -CapturedText $capturedStderrText -BoundaryErrors $boundaryErrors
    if ($null -ne $stderrPath) {
        try {
            [System.IO.File]::WriteAllText($stderrPath, $stderrText, $utf8WithoutBom)
        }
        catch {
            $null = $boundaryErrors.Add((New-CapturedBoundaryError -Stage 'persisting stderr log' -Target $stderrPath -Exception $_.Exception))
            $stderrText = Join-CapturedStderrWithBoundaryErrors -CapturedText $capturedStderrText -BoundaryErrors $boundaryErrors
        }
    }

    $stopwatch.Stop()
    $startError = if ($boundaryErrors.Count -eq 0) {
        $null
    }
    else {
        $boundaryErrors -join [Environment]::NewLine
    }
    $exitCode = if ($timedOut) {
        -1
    }
    elseif ($boundaryErrors.Count -eq 0) {
        $childExitCode
    }
    elseif ($childExitCode -ne 0 -and $childExitCode -ne -1) {
        $childExitCode
    }
    else {
        -1
    }

    [pscustomobject][ordered]@{
        Name       = $Name
        Started    = $started
        TimedOut   = $timedOut
        ExitCode   = $exitCode
        DurationMs = [long]$stopwatch.ElapsedMilliseconds
        StdoutPath = $stdoutPath
        StderrPath = $stderrPath
        StdoutText = $stdoutText
        StderrText = $stderrText
        StartError = $startError
    }
}

Export-ModuleMember -Function Invoke-CapturedCommand
