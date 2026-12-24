$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    $target = 'x86_64-pc-windows-msvc'
    $start = [System.Diagnostics.ProcessStartInfo]::new(
        'cargo', "metadata --locked --offline --format-version 1 --filter-platform $target"
    )
    $start.UseShellExecute = $false
    $start.WorkingDirectory = $PSScriptRoot
    $start.RedirectStandardOutput = $true
    $start.StandardOutputEncoding = [System.Text.Encoding]::UTF8
    $cargo = [System.Diagnostics.Process]::Start($start)
    try {
        $metadata = $cargo.StandardOutput.ReadToEnd()
        $cargo.WaitForExit()
        if ($cargo.ExitCode -ne 0) { throw 'Could not resolve the locked packages for attribution.' }
        $metadata = $metadata | ConvertFrom-Json
    } finally {
        $cargo.Dispose()
    }
    $packages = $metadata.packages
    $stage = 'target/windows-x64'
    $licenses = Join-Path $stage 'licenses'
    $fontLicenses = Join-Path $licenses 'egui-fonts'
    $dependencyLicenses = Join-Path $licenses 'dependencies'
    New-Item -ItemType Directory -Path $fontLicenses, $dependencyLicenses -Force | Out-Null

    Copy-Item "target/$target/release/LoLAutoQueue.exe", 'LICENSE', 'NOTICE.md', 'Cargo.lock' $stage

    function Get-PackageDirectory([string] $Name) {
        $package = @($packages | Where-Object name -eq $Name)
        if ($package.Count -ne 1) { throw "Expected one locked package named $Name." }
        Split-Path -Parent $package[0].manifest_path
    }

    $ui = Get-PackageDirectory 'fastframe-ui'
    $fonts = Get-PackageDirectory 'fastframe-fonts'
    $egui = Get-PackageDirectory 'epaint_default_fonts'
    $wgpu = Get-PackageDirectory 'wgpu'
    $boost = Get-PackageDirectory 'error-code'
    Copy-Item (Join-Path $ui '../../LICENSE') (Join-Path $licenses 'FastFrame-LICENSE.txt')
    Copy-Item (Join-Path $ui 'NOTICE') (Join-Path $licenses 'FastFrame-NOTICE.txt')
    Copy-Item (Join-Path $ui 'src/icon/lucide/LICENSE.txt') (Join-Path $licenses 'Lucide-LICENSE.txt')
    Copy-Item (Join-Path $fonts 'fonts/Inter-LICENSE.txt') $licenses
    Copy-Item 'assets/fonts/SpaceGrotesk-OFL.txt' $licenses
    Copy-Item (Join-Path $egui 'fonts/*.txt') $fontLicenses
    Copy-Item (Join-Path $wgpu 'LICENSE.APACHE') (Join-Path $licenses 'Apache-2.0.txt')
    Copy-Item (Join-Path $boost 'LICENSE') (Join-Path $licenses 'BSL-1.0.txt')

    $nodes = @{}
    foreach ($node in $metadata.resolve.nodes) { $nodes[$node.id] = $node }
    $seen = [System.Collections.Generic.HashSet[string]]::new()
    $queue = [System.Collections.Generic.Queue[string]]::new()
    $queue.Enqueue($metadata.resolve.root)
    while ($queue.Count -gt 0) {
        $id = $queue.Dequeue()
        if (-not $seen.Add($id)) { continue }
        foreach ($dependency in $nodes[$id].deps) {
            if ($dependency.dep_kinds | Where-Object { $null -eq $_.kind }) {
                $queue.Enqueue($dependency.pkg)
            }
        }
    }

    $inventory = foreach ($package in $packages | Where-Object {
        $_.id -ne $metadata.resolve.root -and $seen.Contains($_.id)
    }) {
        $root = Split-Path -Parent $package.manifest_path
        $notices = @(Get-ChildItem -LiteralPath $root -File | Where-Object {
            $_.Name -match '^(LICEN[CS]E|COPYING|COPYRIGHT|NOTICE)([._-]|$)'
        })
        if ($package.license_file) {
            $notices += Get-Item -LiteralPath (Join-Path $root $package.license_file)
        }
        if ($notices.Count) {
            $reference = "dependencies/$($package.name)-$($package.version)"
            $destination = Join-Path $licenses $reference
            New-Item -ItemType Directory -Path $destination -Force | Out-Null
            Copy-Item -LiteralPath $notices.FullName -Destination $destination
        } elseif ($package.name -like 'fastframe-*' -and $package.source -like 'git+https://github.com/crmne/fastframe?*') {
            $reference = 'FastFrame-LICENSE.txt'
        } elseif ($package.license -match '(^| OR )Apache-2\.0($| OR )' -or $package.name -eq 'epaint_default_fonts') {
            # For a dual license, use the Apache grant. Asset exceptions are listed in NOTICE.md.
            $reference = 'Apache-2.0.txt'
        } elseif ($package.license -eq 'BSL-1.0') {
            $reference = 'BSL-1.0.txt'
        } else {
            throw "No attribution rule for $($package.name) $($package.version)."
        }
        [pscustomobject]@{
            Package = $package.name
            Version = $package.version
            License = $package.license
            Authors = $package.authors -join ', '
            Repository = $package.repository
            Notice = $reference
        }
    }
    $inventory | Export-Csv -LiteralPath (Join-Path $licenses 'dependencies.tsv') -Delimiter "`t" -Encoding UTF8 -NoTypeInformation
} finally {
    Pop-Location
}
