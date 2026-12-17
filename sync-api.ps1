<#
.SYNOPSIS
  Copies larp's crates\larp-mod-api\src over api\src (see api\README.md).
.PARAMETER Larp
  The larp (CarGame6) checkout.
.PARAMETER Check
  Only say whether the two differ; exit code 1 if they do.
#>
param(
    [Parameter(Mandatory)][string]$Larp,
    [switch]$Check
)
$ErrorActionPreference = 'Stop'
$from = Join-Path $Larp 'crates\larp-mod-api\src'
$to = Join-Path $PSScriptRoot 'api\src'
if (-not (Test-Path $from)) { throw "$from not found" }
$from = (Resolve-Path $from).Path
$to = (Resolve-Path $to).Path

$differ = @()
$names = @(Get-ChildItem $from -File -Recurse | ForEach-Object { $_.FullName.Substring($from.Length) }) +
         @(Get-ChildItem $to -File -Recurse | ForEach-Object { $_.FullName.Substring($to.Length) }) |
         Sort-Object -Unique
foreach ($n in $names) {
    $a = Join-Path $from $n
    $b = Join-Path $to $n
    if (-not (Test-Path $a) -or -not (Test-Path $b) -or
        (Get-FileHash $a).Hash -ne (Get-FileHash $b).Hash) { $differ += $n }
}
if ($differ.Count -eq 0) { Write-Host 'api\src is the same as larp''s'; exit 0 }
if ($Check) { Write-Host "api\src differs from larp's: $($differ -join ', ')"; exit 1 }
Remove-Item $to -Recurse -Force
Copy-Item $from $to -Recurse
Write-Host "copied larp's larp-mod-api src ($($differ -join ', ') changed); rebuild and test every mod"
