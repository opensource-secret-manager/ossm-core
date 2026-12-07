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

try {
    $expected = ((Invoke-WebRequest "$base/ossm.exe.sha256" -UseBasicParsing).Content -split '\s+')[0]
    $actual = (Get-FileHash $exe -Algorithm SHA256).Hash.ToLower()
    if ($expected -and $expected -ne $actual) { Remove-Item $exe; throw "SHA256 mismatch" }
} catch [System.Net.WebException] { Write-Warning 'checksum file not found, skipping verification' }

$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
if (($userPath -split ';') -notcontains $dir) {
    [Environment]::SetEnvironmentVariable('Path', "$userPath;$dir", 'User')
    $env:Path += ";$dir"
    Write-Host "Added $dir to your user PATH (open a new terminal to use it everywhere)."
}
& $exe --version
Write-Host 'Installed. Try:  ossm init'
