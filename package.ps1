<#
.SYNOPSIS
  Builds the mods and assembles dist\<id>\ (mod.toml, the DLL, README.md) for each.
.PARAMETER Zip
  Also makes dist\<id>-<version>.zip of each (what a release carries).
.PARAMETER Install
  A mods folder to copy each dist\<id> into, replacing the old one.
#>
param([string]$Install, [switch]$Zip)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
Push-Location $root
try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

    $dist = Join-Path $root 'dist'
    if (Test-Path $dist) { Remove-Item $dist -Recurse -Force }
    New-Item -ItemType Directory -Path $dist | Out-Null

    $manifests = Get-ChildItem -Path $root -Filter mod.toml -Recurse -File |
        Where-Object { $_.FullName -notmatch '\\(target|dist|template)\\' }
    foreach ($manifest in $manifests) {
        $dir = $manifest.Directory.FullName
        $text = Get-Content $manifest.FullName -Raw
        $id  = [regex]::Match($text, '(?m)^\s*id\s*=\s*"([^"]+)"').Groups[1].Value
        $dll = [regex]::Match($text, '(?m)^\s*dll\s*=\s*"([^"]+)"').Groups[1].Value
        $version = [regex]::Match($text, '(?m)^\s*version\s*=\s*"([^"]+)"').Groups[1].Value
        if (-not $id -or -not $dll) { throw "$($manifest.FullName) has no id or dll" }
        $built = Join-Path $root "target\release\$dll"
        if (-not (Test-Path $built)) { throw "${id}: $built was not built" }
        $out = Join-Path $dist $id
        New-Item -ItemType Directory -Path $out | Out-Null
        Copy-Item $manifest.FullName $out
        Copy-Item $built $out
        $readme = Join-Path $dir 'README.md'
        if (Test-Path $readme) { Copy-Item $readme $out }
        Write-Host "packaged $id -> $out"
        if ($Zip) {
            $zipPath = Join-Path $dist "$id-$version.zip"
            Compress-Archive -Path $out -DestinationPath $zipPath
            Write-Host "zipped $id -> $zipPath"
        }
    }

    if ($Install) {
        New-Item -ItemType Directory -Force -Path $Install | Out-Null
        foreach ($mod in Get-ChildItem $dist -Directory) {
            $target = Join-Path $Install $mod.Name
            if (Test-Path $target) { Remove-Item $target -Recurse -Force }
            Copy-Item $mod.FullName $target -Recurse
            Write-Host "installed $($mod.Name) -> $target"
        }
    }
} finally {
    Pop-Location
}

