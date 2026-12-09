function Get-CytlusCargoExecutable([string]$BuildOutput) {
    $artifacts = @($BuildOutput -split '\r?\n' | Where-Object { $_ } | ConvertFrom-Json -ErrorAction Stop | Where-Object {
        $_.reason -ceq 'compiler-artifact' -and $_.target.name -ceq 'cytlusc' -and
            $_.target.kind -ccontains 'bin' -and $_.executable
    })
    if ($artifacts.Count -ne 1) { throw "expected one cytlusc executable from Cargo, found $($artifacts.Count)" }
    return $artifacts[0].executable
}

Export-ModuleMember -Function Get-CytlusCargoExecutable
