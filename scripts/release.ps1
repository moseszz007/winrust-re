# Publishes a GitHub release with a fresh WinRust.exe.
#   release.ps1 v0.2.0 [-Notes "text"]
# Rebuilds everything (build-all.ps1), pushes pending changes, tags, uploads the exe.
# For the auto-updater (src/update) it also uploads manifest.txt and manifest.sig, signed with the
# private key in %USERPROFILE%\.winrust\update-signing.key (tools/winrust-sign). Without that key the release stops.
param([Parameter(Mandatory)][string]$Version, [string]$Notes)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
Set-Location $root
if ($Version -notmatch '^v\d+\.\d+\.\d+$') { throw 'version must look like v0.2.0' }
# the installer shows its own version (CARGO_PKG_VERSION) and compares it with the latest release
$toml = Get-Content "$root\Cargo.toml" -Raw
$toml = [regex]::Replace($toml, '(?m)^version = "[^"]*"', "version = `"$($Version.TrimStart('v'))`"", 1)
[IO.File]::WriteAllText("$root\Cargo.toml", $toml)
& "$PSScriptRoot\build-all.ps1"
cargo build --release -p winrust-sign; if ($LASTEXITCODE) { throw 'winrust-sign build failed' }
# signed before anything is pushed or tagged: a missing key must not leave a half-made release
$dir = Join-Path $env:TEMP "winrust-release-$Version"
if (Test-Path $dir) { Remove-Item $dir -Recurse -Force }
New-Item -ItemType Directory $dir | Out-Null
$exe = Join-Path $dir 'WinRust.exe'
Copy-Item "$root\target\release\plugin-launcher.exe" $exe -Force
$sha = { param($p) (Get-FileHash $p -Algorithm SHA256).Hash.ToLower() }
# manifest names are the payload.txt names; the asset gets dots for spaces (GitHub would rename it that way anyway)
$lines = @('winrust-manifest 1', "version $Version", "$(& $sha $exe) WinRust.exe")
# only WinRust.exe is attached (the plugins ride inside it); the manifest lists it alone, which the auto-updater accepts
$manifest = Join-Path $dir 'manifest.txt'
[IO.File]::WriteAllText($manifest, ($lines -join "`n") + "`n", (New-Object Text.UTF8Encoding $false))
& "$root\target\release\winrust-sign.exe" sign $manifest (Join-Path $dir 'manifest.sig')
if ($LASTEXITCODE) { throw 'signing failed: is the key in %USERPROFILE%\.winrust\update-signing.key?' }
$assets = @(Get-ChildItem $dir | ForEach-Object FullName)
$repo = 'moseszz007/winrust-re'
& "$PSScriptRoot\publish.ps1" -Message "Release $Version"
git tag $Version
$tok = if ($env:GITHUB_TOKEN) { $env:GITHUB_TOKEN } else { $env:GH_TOKEN }
if ($tok) {
    $b64 = [Convert]::ToBase64String([Text.Encoding]::ASCII.GetBytes("x-access-token:$tok"))
    git -c credential.helper= -c "http.https://github.com/.extraheader=AUTHORIZATION: basic $b64" push -q origin $Version
} else {
    git push -q origin $Version
}
if ($LASTEXITCODE) { throw "git push of the tag $Version failed" }
$notesFile = $null
if ($Notes) {
    # through a file: Windows PowerShell mangles double quotes inside a multi-line argument to a native exe
    $notesFile = Join-Path $env:TEMP "winrust-notes-$Version.md"
    [IO.File]::WriteAllText($notesFile, $Notes, (New-Object Text.UTF8Encoding $false))
}
if (Get-Command gh -ErrorAction SilentlyContinue) {
    if ($notesFile) { gh release create $Version @assets --repo $repo --title "WinRust:RE $Version" --notes-file $notesFile }
    else { gh release create $Version @assets --repo $repo --title "WinRust:RE $Version" --generate-notes }
    if ($LASTEXITCODE) { throw "gh release create failed (the tag $Version is already pushed: rerun only this step)" }
} else {
    # no gh CLI: GitHub REST API with a token from GITHUB_TOKEN / GH_TOKEN
    $token = if ($env:GITHUB_TOKEN) { $env:GITHUB_TOKEN } else { $env:GH_TOKEN }
    if (-not $token) { throw 'gh is not installed and GITHUB_TOKEN / GH_TOKEN is not set: the tag is pushed, publish the release by hand or set the token and rerun' }
    $h = @{ Authorization = "Bearer $token"; 'User-Agent' = 'winrust-release'; Accept = 'application/vnd.github+json' }
    $body = if ($notesFile) { [IO.File]::ReadAllText($notesFile) } else { "Release $Version" }
    $payload = @{ tag_name = $Version; name = "WinRust:RE $Version"; body = $body; draft = $false; prerelease = $false } | ConvertTo-Json
    $rel = Invoke-RestMethod -Method Post -Headers $h -Uri "https://api.github.com/repos/$repo/releases" -Body ([Text.Encoding]::UTF8.GetBytes($payload)) -ContentType 'application/json'
    foreach ($file in $assets) {
        $name = [uri]::EscapeDataString((Split-Path $file -Leaf))
        $up = "https://uploads.github.com/repos/$repo/releases/$($rel.id)/assets?name=$name"
        & curl.exe -sS -f -X POST -H "Authorization: Bearer $token" -H "Content-Type: application/octet-stream" --data-binary "@$file" $up | Out-Null
        if ($LASTEXITCODE) { throw "upload failed: $name (the release exists: upload the rest by hand)" }
    }
    Write-Host "release published: $Version"
}
if ($notesFile) { Remove-Item $notesFile }
