# OSSM installer (Windows x64). Keep the old binary until verification succeeds.
$ErrorActionPreference = 'Stop'
$repo = if ($env:OSSM_REPO) { $env:OSSM_REPO } else { 'opensource-secret-manager/ossm-core' }
$version = if ($env:OSSM_VERSION) { $env:OSSM_VERSION } else {
    (Invoke-RestMethod "https://api.github.com/repos/$repo/releases/latest").tag_name
}
if ($version -notmatch '^v[0-9]+\.[0-9]+\.[0-9]+$') { throw 'Invalid release version' }
if (-not [Environment]::Is64BitOperatingSystem -or $env:PROCESSOR_ARCHITECTURE -eq 'ARM64' -or $env:PROCESSOR_ARCHITEW6432 -eq 'ARM64') {
    throw 'This installer supports Windows x64 only.'
}
$dir = Join-Path $env:LOCALAPPDATA 'ossm\bin'
$exe = Join-Path $dir 'ossm.exe'
$base = "https://github.com/$repo/releases/download/$version"
New-Item -ItemType Directory -Force $dir | Out-Null
$temporary = Join-Path $dir ([Guid]::NewGuid().ToString() + '.download')
$checksumFile = [IO.Path]::GetTempFileName()
try {
    Write-Host "Downloading OSSM $version from $repo ..."
    Invoke-WebRequest "$base/ossm.exe" -OutFile $temporary -UseBasicParsing
    Invoke-WebRequest "$base/ossm.exe.sha256" -OutFile $checksumFile -UseBasicParsing
    $expected = ((Get-Content -LiteralPath $checksumFile -Raw).Trim() -split '\s+')[0]
    if ($expected -notmatch '^[0-9a-fA-F]{64}$') { throw 'Invalid SHA256 checksum file' }
    if ($expected -ne (Get-FileHash -LiteralPath $temporary -Algorithm SHA256).Hash) { throw 'SHA256 mismatch' }
    if (Test-Path -LiteralPath $exe) {
        [IO.File]::Replace($temporary, $exe, [NullString]::Value)
    } else {
        [IO.File]::Move($temporary, $exe)
    }
} finally {
    Remove-Item -LiteralPath $temporary, $checksumFile -Force -ErrorAction SilentlyContinue
}
$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
if (($userPath -split ';') -notcontains $dir) {
    [Environment]::SetEnvironmentVariable('Path', "$userPath;$dir", 'User')
}
if (($env:Path -split ';') -notcontains $dir) { $env:Path += ";$dir" }
& $exe --version
if ($LASTEXITCODE -ne 0) { throw 'Installed binary could not run' }
Write-Host 'Installed. Try: ossm init'
