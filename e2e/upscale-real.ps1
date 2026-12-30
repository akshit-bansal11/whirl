# The real engine and models, fetched by Whirl's own downloader and run by whirl-convert.exe: every
# amount, transparency, and a PC without Vulkan. For GitHub Actions only: it downloads and runs
# outside programs, copies a Vulkan loader into System32 and registers a driver.
param([Parameter(Mandatory)][string]$Exe, [string]$Out = 'e2e/out')
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if (-not $env:GITHUB_ACTIONS) { throw 'for GitHub Actions only' }
Add-Type -AssemblyName System.Drawing

$Exe = (Resolve-Path $Exe).Path
$Out = (New-Item -ItemType Directory -Force $Out).FullName
$work = (New-Item -ItemType Directory -Force "$env:RUNNER_TEMP/upscale").FullName
$env:LOCALAPPDATA = "$work/local"
$addons = "$env:LOCALAPPDATA\Whirl\addons"

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class Job {
    [StructLayout(LayoutKind.Sequential)] struct Basic { public long a, b; public uint Flags; public UIntPtr c, d; public uint e; public UIntPtr f; public uint g, h; }
    [StructLayout(LayoutKind.Sequential)] struct Io { public ulong a, b, c, d, e, f; }
    [StructLayout(LayoutKind.Sequential)] struct Extended { public Basic Basic; public Io Io; public UIntPtr ProcessMemory, JobMemory, PeakProcess, PeakJob; }
    [DllImport("kernel32.dll")] static extern IntPtr CreateJobObjectW(IntPtr a, IntPtr b);
    [DllImport("kernel32.dll")] static extern bool SetInformationJobObject(IntPtr j, int c, ref Extended i, int n);
    [DllImport("kernel32.dll")] static extern bool QueryInformationJobObject(IntPtr j, int c, ref Extended i, int n, IntPtr r);
    [DllImport("kernel32.dll")] public static extern bool AssignProcessToJobObject(IntPtr j, IntPtr p);
    public static IntPtr Create(ulong limit) {
        var job = CreateJobObjectW(IntPtr.Zero, IntPtr.Zero);
        var info = new Extended();
        info.Basic.Flags = 0x2200u; // kill on close, job memory
        info.JobMemory = (UIntPtr)limit;
        if (!SetInformationJobObject(job, 9, ref info, Marshal.SizeOf(info))) throw new Exception("job limits");
        return job;
    }
    public static ulong Peak(IntPtr job) {
        var info = new Extended();
        QueryInformationJobObject(job, 9, ref info, Marshal.SizeOf(info), IntPtr.Zero);
        return info.PeakJob.ToUInt64();
    }
}
'@

# Arguments go as a list. The line on stdin is what whirl.exe sends once its job holds the program.
function Convert-Run([string[]]$Arguments) {
    $info = [Diagnostics.ProcessStartInfo]::new($Exe)
    foreach ($a in $Arguments) { $info.ArgumentList.Add($a) }
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $info.UseShellExecute = $false
    $job = [Job]::Create(4GB)
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $p = [Diagnostics.Process]::Start($info)
    [void][Job]::AssignProcessToJobObject($job, $p.Handle)
    $stdout = $p.StandardOutput.ReadToEndAsync()
    $stderr = $p.StandardError.ReadToEndAsync()
    $p.StandardInput.Write("{}`n")
    $p.StandardInput.Close()
    if (-not $p.WaitForExit(300000)) { $p.Kill($true); throw "timed out: $Arguments" }
    [pscustomobject]@{
        Code = $p.ExitCode; Seconds = [math]::Round($clock.Elapsed.TotalSeconds, 1)
        PeakMB = [math]::Round([Job]::Peak($job) / 1MB); Out = $stdout.Result; Err = $stderr.Result
    }
}

function Assert($Condition, $What) { if (-not $Condition) { throw "failed: $What" } }

# Half a red square on nothing, so that transparency can be seen.
function New-Picture($Path, [int]$Size) {
    $b = [Drawing.Bitmap]::new($Size, $Size, [Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [Drawing.Graphics]::FromImage($b)
    $g.Clear([Drawing.Color]::Transparent)
    $g.FillEllipse([Drawing.Brushes]::SteelBlue, $Size / 8, $Size / 8, $Size * 3 / 4, $Size * 3 / 4)
    $g.FillRectangle([Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(128, 255, 0, 0)), 0, 0, $Size / 4, $Size / 4)
    $g.Dispose(); $b.Save($Path, [Drawing.Imaging.ImageFormat]::Png); $b.Dispose()
}

function Read-Picture($Path) {
    $b = [Drawing.Bitmap]::new($Path)
    $w = $b.Width
    $seen = [pscustomobject]@{
        Width = $w; Height = $b.Height
        Empty = $b.GetPixel($w - 1, 0).A; Half = $b.GetPixel([int]($w / 16), [int]($w / 16)).A
        Solid = $b.GetPixel([int]($w / 2), [int]($w / 2)).A
    }
    $b.Dispose(); $seen
}

function Get-Error($Run) {
    ($Run.Err -split "`r?`n" | Where-Object { $_ -match '"state":"failed"' } | Select-Object -First 1 | ConvertFrom-Json).error
}

# Every add-on, so every address, size and checksum of the list is checked again.
foreach ($id in 'upscale-fast', 'upscale-photo', 'upscale-hifi') {
    $r = Convert-Run @('addon-get', '--id', $id, '--dir', $addons)
    Assert ($r.Code -eq 0) "download $id`: $($r.Err)"
    Write-Host "DOWNLOAD|$id|s=$($r.Seconds)"
}
Get-ChildItem $addons -File | ForEach-Object { Write-Host "FILE|$($_.Name)|$($_.Length)" }

New-Picture "$work/small.png" 64
$menu = { (Convert-Run @('menu', '--count', '1', '--ext', 'png', '--', "$work/small.png")).Out | ConvertFrom-Json }
function Get-Entry($Menu) { $Menu.pages.items | Where-Object id -eq 'upscale' }

Write-Host '=== without Vulkan'
$loaderThere = Test-Path "$env:SystemRoot\System32\vulkan-1.dll"
Write-Host "vulkan-1.dll in System32: $loaderThere"
if (-not $loaderThere) {
    $entry = Get-Entry (& $menu)
    Assert (@($entry.options | Where-Object off).Count -eq 4) 'every amount is grey without a loader'
}
$r = Convert-Run @('run', '--to', 'upscale', '--option', '4x:fast', '--out', (New-Item -ItemType Directory "$work/none").FullName, '--', "$work/small.png")
Assert ($r.Code -ne 0) 'a run without Vulkan fails'
Assert ((Get-Error $r) -eq 'Needs a graphics card with Vulkan.') "without Vulkan: $(Get-Error $r)"
Assert (@(Get-ChildItem "$work/none" -Force).Count -eq 0) 'nothing stays'

Write-Host '=== TEST ONLY: a Vulkan loader and a software driver, never shipped'
function Fetch($Url, $Name, $Sha) {
    $path = "$work/$Name"
    curl.exe -sSfL --retry 5 --retry-all-errors -o $path $Url
    if ($LASTEXITCODE) { throw "download failed: $Url" }
    $hash = (Get-FileHash $path -Algorithm SHA256).Hash.ToLower()
    if ($hash -ne $Sha) { throw "hash of $Name is $hash" }
    $path
}
$loader = Fetch 'https://sdk.lunarg.com/sdk/download/1.4.370.0/windows/vulkan-runtime-components.zip' vulkan.zip 'c6da9e9a9cd77302e93fa4d1c5e1bbe7587abad80108d5dbebebe0d9ee9dd82f'
$mesa = Fetch 'https://github.com/pal1000/mesa-dist-win/releases/download/26.3.3/mesa3d-26.3.3-release-msvc.7z' mesa.7z '13e1eac06eae95235d9fc539479e76249aae620073db2a9f3724c25a4d92f48c'
7z x -y "-o$work/vk" $loader | Out-Null
7z x -y "-o$work/mesa" $mesa 'x64/vulkan_lvp.dll' 'x64/lvp_icd.x86_64.json' | Out-Null
if (-not $loaderThere) {
    $dll = @(Get-ChildItem "$work/vk" -Recurse -Filter vulkan-1.dll | Where-Object FullName -Match 'x64')[0]
    Copy-Item $dll.FullName "$env:SystemRoot\System32\"
}
# The loader ignores its environment variables in an elevated process, as here.
New-Item -Path 'HKLM:\SOFTWARE\Khronos\Vulkan\Drivers' -Force | Out-Null
New-ItemProperty -Path 'HKLM:\SOFTWARE\Khronos\Vulkan\Drivers' -Name "$work\mesa\x64\lvp_icd.x86_64.json" -Value 0 -PropertyType DWord -Force | Out-Null

$entry = Get-Entry (& $menu)
Assert (@($entry.options | Where-Object off).Count -eq 0) 'no amount is grey'
Assert ($entry.options[3].note -eq '1024 x 1024 px') "the note: $($entry.options[3].note)"
Assert (@($entry.options[0].options).Count -eq 4) 'a ring of four models'

Write-Host '=== every amount, the Fast model'
foreach ($n in 2, 4, 8, 16) {
    $to = (New-Item -ItemType Directory "$work/x$n").FullName
    $r = Convert-Run @('run', '--to', 'upscale', '--option', "${n}x:fast", '--out', $to, '--', "$work/small.png")
    Assert ($r.Code -eq 0) "${n}x: $(Get-Error $r)"
    $made = "$to/small (${n}x).png"
    Assert (@(Get-ChildItem $to -Force).Count -eq 1) "${n}x leaves only the result"
    $seen = Read-Picture $made
    $steps = @($r.Err -split "`r?`n" | Where-Object { $_ -match '"progress"' }).Count
    Write-Host "RUN|${n}x|64->$($seen.Width)|s=$($r.Seconds)|peakMB=$($r.PeakMB)|empty=$($seen.Empty)|half=$($seen.Half)|solid=$($seen.Solid)|progressLines=$steps"
    Assert ($seen.Width -eq 64 * $n -and $seen.Height -eq 64 * $n) "${n}x size"
    Assert ($seen.Empty -lt 16 -and $seen.Solid -gt 240 -and $seen.Half -gt 64 -and $seen.Half -lt 192) "${n}x transparency"
    Copy-Item $made "$Out/real-${n}x.png"
}

Write-Host '=== the other models, and a before and after'
$b = [Drawing.Bitmap]::new(160, 100)
$g = [Drawing.Graphics]::FromImage($b)
$g.Clear([Drawing.Color]::WhiteSmoke)
$g.FillEllipse([Drawing.Brushes]::DarkOrange, 90, 30, 56, 56)
$g.DrawString('Whirl 4x', [Drawing.Font]::new('Segoe UI', 14), [Drawing.Brushes]::Black, 8, 8)
foreach ($i in 0..8) { $g.DrawLine([Drawing.Pens]::Navy, 8 + 6 * $i, 45, 40 + 6 * $i, 92) }
$g.Dispose(); $b.Save("$work/sample.png", [Drawing.Imaging.ImageFormat]::Png)
# Enlarged the plain way, to lie beside the result.
$big = [Drawing.Bitmap]::new(640, 400)
$g = [Drawing.Graphics]::FromImage($big)
$g.InterpolationMode = [Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
$g.DrawImage($b, 0, 0, 640, 400)
$g.Dispose(); $big.Save("$Out/before.png", [Drawing.Imaging.ImageFormat]::Png); $big.Dispose(); $b.Dispose()
foreach ($m in 'fast', 'photo', 'drawings', 'fidelity') {
    $to = (New-Item -ItemType Directory "$work/$m").FullName
    $r = Convert-Run @('run', '--to', 'upscale', '--option', "4x:$m", '--out', $to, '--', "$work/sample.png")
    Assert ($r.Code -eq 0) "$m`: $(Get-Error $r)"
    Write-Host "RUN|$m|160x100 4x|s=$($r.Seconds)|peakMB=$($r.PeakMB)"
    Copy-Item "$to/sample (4x).png" "$Out/after-$m.png"
}
