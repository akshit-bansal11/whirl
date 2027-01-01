# Writes THIRD-PARTY-NOTICES.txt from the cargo-about output and the texts in scripts/licences,
# then fails if a crate in the program is not listed. Run in CI, from the repo root:
#   pwsh scripts/notices.ps1 <cargo-about output> [-Mac | -Linux]
param([Parameter(Mandatory)][string]$Rust, [switch]$Mac, [switch]$Linux)
$ErrorActionPreference = 'Stop'
$targets = @(if ($Mac) { 'aarch64-apple-darwin', 'x86_64-apple-darwin' } elseif ($Linux) { 'x86_64-unknown-linux-gnu', 'aarch64-unknown-linux-gnu' } else { 'x86_64-pc-windows-msvc' })
$programs = @(if ($Mac -or $Linux) { '-p', 'whirl-desktop', '-p', 'whirl-convert', '--features', 'whirl-desktop/app' } else { '-p', 'whirl', '-p', 'whirl-convert' })
$cratesIo = 'registry+https://github.com/rust-lang/crates.io-index'
$rule = '=' * 80

function Read-Text($path) { ([System.IO.File]::ReadAllText((Resolve-Path -LiteralPath $path)) -replace "`r`n", "`n").Trim() }
function Get-Vendored($name) { Read-Text "scripts/licences/$name" }
function New-Section($title, $body) { "$rule`n$title`n$rule`n`n$body" }
function Get-LicenceFiles($dir) {
  @(Get-ChildItem -LiteralPath $dir -File | Where-Object Name -match '^(licen[sc]e|copying|notice)' | Sort-Object Name)
}

# Crates that publish no licence file have their repository's text in scripts/licences.
$unpackaged = @{ 'webview2-com' = 'webview2-rs.txt'; 'webview2-com-macros' = 'webview2-rs.txt'; 'webview2-com-sys' = 'webview2-rs.txt'; 'wuff' = 'wuff.txt'; 'alloc-stdlib' = 'alloc-stdlib.txt' }
# The objc2 repository's MIT licence, one of those each of these may be used under.
foreach ($name in 'block2', 'dispatch2', 'objc2', 'objc2-core-foundation', 'objc2-encode', 'objc2-foundation') { $unpackaged[$name] = 'objc2.txt' }

$json = cargo metadata --format-version 1 --locked --filter-platform $targets[0]
if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed' }
$metadata = $json | ConvertFrom-Json
$packages = $metadata.packages
# The workspace's own crates are not third parties.
$own = @($packages | Where-Object id -in $metadata.workspace_members | ForEach-Object name)

# The crate's own files, or for a git crate those at its repository root.
function Get-Texts($name, $version) {
  $found = @($packages | Where-Object { $_.name -eq $name -and $_.version -eq $version })[0]
  if (-not $found) { throw "$name@$version is not in cargo metadata" }
  $dir = Split-Path $found.manifest_path
  $files = Get-LicenceFiles $dir
  if (-not $files.Count -and $found.source -like 'git+*') { $files = Get-LicenceFiles (Join-Path $dir '../..') }
  if ($files.Count) { return @($files | ForEach-Object { Read-Text $_.FullName }) }
  if ($unpackaged.ContainsKey($name)) { return @(Get-Vendored $unpackaged[$name]) }
  throw "$name@$version has no licence text"
}

# cargo-about leaves a marker where it found no file and would have to use a generic text.
$lines = (Read-Text $Rust) -split "`n" | ForEach-Object {
  if ($_ -notmatch '^@@NO-LICENCE-FILE@@ (.+)$') { return $_ }
  # Crates that share a text are listed together above it.
  $owners = [ordered]@{}
  foreach ($id in $Matches[1] -split ' ') {
    $name, $version = $id -split '@'
    foreach ($text in Get-Texts $name $version) { $owners[$text] = @($owners[$text]) + $id | Where-Object { $_ } }
  }
  ($owners.Keys | ForEach-Object { "From $($owners[$_] -join ', '):`n`n$_" }) -join "`n`n"
}
$rustText = $lines -join "`n"

# The crates really built for the target, as cargo itself sees them.
$tree = foreach ($target in $targets) {
  cargo tree @programs --locked --target $target -e normal --prefix none
  if ($LASTEXITCODE -ne 0) { throw 'cargo tree failed' }
}
$crates = @($tree | ForEach-Object { if ($_ -match '^(\S+) v(\S+)' -and $Matches[1] -notin $own) { "$($Matches[1]) $($Matches[2])" } } | Sort-Object -Unique)
if (-not $crates.Count) { throw 'no crates found' }

# cargo's own tree can hold a crate that cargo-about pruned. List it here from its own files.
$listed = @($rustText -split "`n" | ForEach-Object { if ($_ -match '^ {2}(\S+ \S+)') { $Matches[1] } })
$extra = @($crates | Where-Object { $_ -notin $listed } | ForEach-Object {
    $name, $version = $_ -split ' '
    New-Section $_ ((Get-Texts $name $version) -join "`n`n")
  })

# MPL-2.0 section 3.2: say where the source is.
$mpl = @($packages | Where-Object { $_.license -match 'MPL-2\.0' -and "$($_.name) $($_.version)" -in $crates } | ForEach-Object {
    # A patched or vendored crate has another source, and then "unmodified" would be untrue.
    if ($_.source -ne $cratesIo) { throw "$($_.name) $($_.version) is MPL-2.0 and not from crates.io" }
    "  $($_.name) $($_.version): https://crates.io/crates/$($_.name)/$($_.version)"
  } | Sort-Object)

$out = @("Third-party notices for Whirl`n`nWhirl includes the software listed below, each under its own licence.")
if ($mpl.Count) {
  $out += New-Section 'Source code of the MPL-2.0 crates' "These are used unmodified, as published on crates.io. Their source is available at:`n`n$($mpl -join "`n")"
}
$out += $rustText
$out += $extra
$out += New-Section 'Lucide icons, also in library icons' "The built-in icons are from Lucide. Some of the library icons (stored as lib:name) are derived from Lucide drawings; the others are by the owner of Whirl, under its MIT licence.`n`n$(Get-Vendored 'lucide.txt')`n`n$(Get-Vendored 'feather.txt')"

# Flick: the themes compiled into launcher-core are ports, listed in the same checkout.
$launcher = @($packages | Where-Object name -eq 'launcher-core')[0]
if ($launcher -and ($crates -match '^launcher-core ')) {
  $themes = Read-Text (Join-Path (Split-Path $launcher.manifest_path) '../../THIRD-PARTY-THEMES.md')
  $out += New-Section "Colour themes in Flick's launcher-core" "$themes`n`n$(Get-Vendored 'vscode.txt')"
}
# whirl-media.exe is FFmpeg with the libraries below, built by media-build/build.sh.
$sources = (Get-Content media-build/urls.txt | ForEach-Object { '  ' + ($_ -split ' ')[1] }) -join "`n"
$configure = (Get-Content media-build/configure.txt) -join ' '
if ($Mac -or $Linux) {
  $system, $short, $h264 = if ($Mac) { 'macOS', 'macos', 'H.264 and HEVC are encoded by macOS.' } else { 'Linux', 'linux', 'H.264 is encoded only by an OpenH264 library of Cisco, which is not part of Whirl.' }
  $zlib = if ($Mac) { 'the system zlib' } else { 'zlib' }
  $configure += ' ' + ((Get-Content media-build/configure-$short.txt) -join ' ')
  $out += New-Section 'FFmpeg and its libraries (whirl-media)' @"
whirl-media is a separate program: FFmpeg, unmodified, under the GNU Lesser General Public License
version 2.1 or later, built without GPL or nonfree parts. It links LAME (LGPL), libopus, libvorbis, libogg,
libvpx, libwebp
and dav1d (BSD), and $zlib. $h264

Each Whirl release carries these sources as Whirl-<version>-media-sources-$short.zip. They come from:
$sources

The build scripts, which let you rebuild and replace the program, are in the media-build folder of
Whirl's source: https://github.com/akshit-bansal11/whirl

FFmpeg was configured with the following; the lines starting with @ are what $system changes:
  $configure
"@
} else {
$out += New-Section 'FFmpeg and its libraries (whirl-media.exe)' @"
whirl-media.exe is a separate program: FFmpeg, unmodified, under the GNU Lesser General Public License
version 2.1 or later, built without GPL or nonfree parts. It links LAME (LGPL), libopus, libvorbis, libogg,
libvpx, libwebp
and dav1d (BSD), zlib, and the mingw-w64 runtime. H.264, HEVC and AV1 are encoded by Windows.

Each Whirl release carries these sources as Whirl-<version>-media-sources.zip. They come from:
$sources

The build scripts, which let you rebuild and replace the program, are in the media-build folder of
Whirl's source: https://github.com/akshit-bansal11/whirl

FFmpeg was configured with:
  $configure
"@
}
foreach ($text in Get-ChildItem scripts/licences/media/*.txt | Where-Object { -not ($Mac -and $_.BaseName -in 'mingw-w64-runtime', 'zlib') -and -not ($Linux -and $_.BaseName -eq 'mingw-w64-runtime') } | Sort-Object Name) {
  $out += New-Section "Licence: $($text.BaseName)" (Read-Text $text.FullName)
}
if ($Linux) { $out += New-Section 'noopenh264 (libopenh264.so.8)' (Get-Vendored 'noopenh264.txt') }
# Cisco's licence asks for its whole text where licences are shown.
if ($Linux) { $out += New-Section 'OpenH264 Video Codec provided by Cisco Systems, Inc. (optional download)' (Read-Text 'media-build/openh264-licence.txt') }
# Not in the installer: what the person can download on the Add-ons page, which only Windows has.
if (-not ($Mac -or $Linux)) { $out += New-Section 'Optional downloads: upscaling' @'
These are not part of Whirl. Whirl downloads them only when asked, from their own projects.

- Real-ESRGAN-ncnn-vulkan (upscaling engine): MIT licence, Copyright (c) 2021 Xintao Wang, Copyright (c) 2019 nihui.
  https://github.com/xinntao/Real-ESRGAN-ncnn-vulkan. It comes with vcomp140.dll, Microsoft's OpenMP runtime.
- Real-ESRGAN models (Photo, Drawings, Fast): BSD 3-Clause licence, Copyright (c) 2021 Xintao Wang.
  https://github.com/xinntao/Real-ESRGAN
- 4xHFA2k (High Fidelity) by Philip Hofmann (Phhofm), Creative Commons Attribution 4.0
  (https://creativecommons.org/licenses/by/4.0/), converted to ncnn.
  https://github.com/upscayl/custom-models
'@
}
$out += New-Section 'Rust standard library' (Get-Vendored 'rust-std.txt')

[System.IO.File]::WriteAllText((Join-Path $PWD 'THIRD-PARTY-NOTICES.txt'), ($out -join "`n`n") + "`n")
Write-Host "notices: $($crates.Count) crates, $($mpl.Count) MPL-2.0"
