<#
.SYNOPSIS
  Makes a new mod in mods\<Id> from template\.
.EXAMPLE
  .\new-mod.ps1 -Id no-wanted-level -Name "No wanted level" -Author "me"
#>
param(
    [Parameter(Mandatory)][string]$Id,
    [Parameter(Mandatory)][string]$Name,
    [string]$Author = 'CG6mods'
)
$ErrorActionPreference = 'Stop'
if ($Id -notmatch '^[a-z0-9-]+$') { throw "Id: lower-case letters, digits and '-' only" }
$root = $PSScriptRoot
$out = Join-Path $root "mods\$Id"
if (Test-Path $out) { throw "$out already exists" }

$crate = $Id
$dll = ($Id -replace '-', '_') + '.dll'
Copy-Item (Join-Path $root 'template') $out -Recurse
foreach ($file in Get-ChildItem $out -Recurse -File) {
    $text = [IO.File]::ReadAllText($file.FullName)
    $text = $text.Replace('__ID__', $Id).Replace('__CRATE__', $crate).Replace('__DLL__', $dll)
    $text = $text.Replace('__NAME__', $Name).Replace('__AUTHOR__', $Author)
    [IO.File]::WriteAllText($file.FullName, $text, (New-Object Text.UTF8Encoding $false))
}
Write-Host "made $out; add it to the Mods table in README.md"
