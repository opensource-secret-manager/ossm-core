# OSSM installer — downloads the latest ossm.exe and adds it to your user PATH.
# Usage:  irm https://github.com/opensource-secret-manager/ossm-core/releases/latest/download/install.ps1 | iex
$ErrorActionPreference = 'Stop'
$repo = if ($env:OSSM_REPO) { $env:OSSM_REPO } else { 'opensource-secret-manager/ossm-core' }
$dir  = Join-Path $env:LOCALAPPDATA 'ossm\bin'
$exe  = Join-Path $dir 'ossm.exe'
$base = "https://github.com/$repo/releases/latest/download"

New-Item -ItemType Directory -Force $dir | Out-Null
Write-Host "Downloading ossm.exe from $repo ..."
Invoke-WebRequest "$base/ossm.exe" -OutFile $exe -UseBasicParsing

$checksumFile = [System.IO.Path]::GetTempFileName()
try {
    Invoke-WebRequest "$base/ossm.exe.sha256" -OutFile $checksumFile -UseBasicParsing
    $expected = ((Get-Content -LiteralPath $checksumFile -Raw).Trim() -split '\s+')[0]
    if ($expected -notmatch '^[0-9a-fA-F]{64}$') {
        throw 'Invalid SHA256 checksum file'
    }
    $actual = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
    if ($expected -ne $actual) { throw 'SHA256 mismatch' }
} catch {
    Remove-Item -LiteralPath $exe -Force -ErrorAction SilentlyContinue
    throw
} finally {
    Remove-Item -LiteralPath $checksumFile -Force -ErrorAction SilentlyContinue
}

$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
if (($userPath -split ';') -notcontains $dir) {
    [Environment]::SetEnvironmentVariable('Path', "$userPath;$dir", 'User')
    Write-Host "Added $dir to your user PATH (open a new terminal to use it everywhere)."
}
if (($env:Path -split ';' ) -notcontains $dir) {
    $env:Path += ";$dir"
}
& $exe --version
Write-Host 'Installed. Try:  ossm init'
