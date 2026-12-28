# Downloads the pinned NSIS into a folder, checks its hash and prints the path of makensis.exe.
param([Parameter(Mandatory)][string]$To)
$ErrorActionPreference = 'Stop'
$version = '3.11'
$hash = 'c7d27f780ddb6cffb4730138cd1591e841f4b7edb155856901cdf5f214394fa1'
New-Item -ItemType Directory -Force $To | Out-Null
$zip = Join-Path $To "nsis-$version.zip"
curl.exe -sSfL --retry 3 -o $zip "https://downloads.sourceforge.net/project/nsis/NSIS%203/$version/nsis-$version.zip"
if ($LASTEXITCODE -ne 0) { throw 'NSIS download failed' }
$found = (Get-FileHash $zip -Algorithm SHA256).Hash
if ($found -ne $hash) { throw "NSIS hash is $found, not $hash" }
Expand-Archive $zip $To -Force
(Resolve-Path (Join-Path $To "nsis-$version\makensis.exe")).Path
