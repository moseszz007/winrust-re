# Downloads PecoFence (portable ZIP, Apache-2.0, https://github.com/DayuanJiang/PecoFence) and puts the files the WinRust
# "pecofence" plugin embeds into payload\. Run once before scripts\build-plugins.ps1 / scripts\build-all.ps1 (build-plugins.ps1
# calls this script itself).
#   powershell -ExecutionPolicy Bypass -File scripts\fetch-pecofence.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$ver = '0.5.6'
$url = "https://github.com/DayuanJiang/PecoFence/releases/download/v$ver/pecofence-v$ver-x64-portable.zip"
$payload = Join-Path $root 'payload'
New-Item -ItemType Directory -Force $payload | Out-Null
$tmp = Join-Path $env:TEMP "pecofence-v$ver-portable.zip"
$shaFile = Join-Path $env:TEMP "pecofence-v$ver-portable.zip.sha256"
$curl = Join-Path $env:SystemRoot 'System32\curl.exe'
if (-not (Test-Path $tmp) -or (Get-Item $tmp).Length -eq 0) {
    & $curl -fsSL --retry 3 --retry-delay 2 --retry-all-errors --connect-timeout 20 --max-time 300 -o $tmp $url
    if ($LASTEXITCODE) { throw "PecoFence ZIP download failed: $url" }
}
if (-not (Test-Path $shaFile) -or (Get-Item $shaFile).Length -eq 0) {
    & $curl -fsSL --retry 3 --retry-delay 2 --retry-all-errors --connect-timeout 20 --max-time 60 -o $shaFile "$url.sha256"
    if ($LASTEXITCODE) { throw "PecoFence SHA-256 download failed: $url.sha256" }
}
$want = ((Get-Content $shaFile -Raw).Trim() -split '\s+')[0].ToLower()
$got = (Get-FileHash $tmp -Algorithm SHA256).Hash.ToLower()
if ($want.Length -ne 64 -or $want -ne $got) { throw "PecoFence ZIP sha256 mismatch: want $want, got $got" }
Add-Type -AssemblyName System.IO.Compression.FileSystem
$z = [System.IO.Compression.ZipFile]::OpenRead($tmp)
try {
    $map = [ordered]@{
        'pecofence.exe'            = 'pecofence.exe'
        'pecofence-shell.exe'      = 'pecofence-shell.exe'
        'pecofence-watchdog.exe'   = 'pecofence-watchdog.exe'
        'pecofence-cli.exe'        = 'pecofence-cli.exe'
        'WebView2Loader.dll'       = 'WebView2Loader.dll'
        'LICENSE'                  = 'PecoFence-LICENSE.txt'
        'THIRD-PARTY-LICENSES.txt' = 'PecoFence-THIRD-PARTY-LICENSES.txt'
    }
    foreach ($k in $map.Keys) {
        $entry = $z.Entries | Where-Object { $_.FullName -eq $k -or $_.FullName.EndsWith("/$k") } | Select-Object -First 1
        if (-not $entry) { throw "PecoFence ZIP has no $k" }
        $dst = Join-Path $payload $map[$k]
        [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $dst, $true)
        "{0} -> payload\{1} ({2} bytes)" -f $k, $map[$k], (Get-Item $dst).Length
    }
} finally { $z.Dispose() }
Write-Host "payload\pecofence* ready (PecoFence v$ver)"
