$ErrorActionPreference = 'Stop'
$root = Join-Path ([IO.Path]::GetTempPath()) ('ossm-installer-test-' + [Guid]::NewGuid())
New-Item -ItemType Directory -Path $root | Out-Null
$oldLocal = $env:LOCALAPPDATA
$oldVersion = $env:OSSM_VERSION
$oldRepo = $env:OSSM_REPO
$env:LOCALAPPDATA = $root
$env:OSSM_VERSION = 'v0.2.0'
$env:OSSM_REPO = 'example/test'
$script:mode = 'valid'
$fixture = Join-Path $root 'fixture'
[IO.File]::WriteAllText($fixture, 'new binary')
function Invoke-WebRequest {
    param($Uri, $OutFile, [switch]$UseBasicParsing)
    if ($Uri -notlike '*/releases/download/v0.2.0/*') { throw 'Release is not pinned' }
    if ($script:mode -eq 'network') { throw 'simulated network failure' }
    if ($Uri.EndsWith('.sha256')) {
        $hash = if ($script:mode -eq 'corrupt') { '0' * 64 } else { (Get-FileHash $fixture -Algorithm SHA256).Hash }
        [IO.File]::WriteAllText($OutFile, "$hash  ossm.exe")
    } else { Copy-Item -LiteralPath $fixture -Destination $OutFile }
}
try {
    $source = [IO.File]::ReadAllText((Join-Path $PSScriptRoot '../install.ps1'))
    # Test the real download/verify/replace code without changing the user's PATH or executing a fixture.
    $block = [scriptblock]::Create($source.Substring(0, $source.IndexOf('$userPath =')))
    $binDir = Join-Path $root 'ossm/bin'
    New-Item -ItemType Directory -Force $binDir | Out-Null
    $installed = Join-Path $binDir 'ossm.exe'
    foreach ($case in @('corrupt', 'network', 'valid')) {
        [IO.File]::WriteAllText($installed, 'old binary')
        $script:mode = $case
        $failed = $false
        try { & $block } catch { $failed = $true; if ($case -eq 'valid') { throw } }
        $expected = if ($case -eq 'valid') { 'new binary' } else { 'old binary' }
        if ([IO.File]::ReadAllText($installed) -ne $expected) { throw "Existing binary preservation failed: $case" }
        if ($failed -ne ($case -ne 'valid')) { throw "Unexpected result: $case" }
        if (@(Get-ChildItem $binDir -Filter '*.download').Count -ne 0) { throw 'Download temporary file leaked' }
        Write-Output "PASS: $case"
    }
} finally {
    $env:LOCALAPPDATA = $oldLocal
    $env:OSSM_VERSION = $oldVersion
    $env:OSSM_REPO = $oldRepo
    $resolved = [IO.Path]::GetFullPath($root)
    $tempRoot = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
    if (-not $resolved.StartsWith($tempRoot, [StringComparison]::OrdinalIgnoreCase)) { throw 'Unexpected test directory' }
    Remove-Item -LiteralPath $resolved -Recurse -Force
}
