param(
    [string]$Makensis = (Join-Path $env:LOCALAPPDATA 'tauri/NSIS/makensis.exe')
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$target = 'x86_64-win7-windows-msvc'
Push-Location -LiteralPath $root
try {
    $changed = @(git status --porcelain=v1)
    if ($LASTEXITCODE -ne 0 -or $changed.Count -ne 0) { throw 'Package from a clean Git checkout' }
    $sourceHead = (git rev-parse HEAD).Trim()
    if ($LASTEXITCODE -ne 0) { throw 'Cannot determine installer source revision' }
    $compiler = (Resolve-Path -LiteralPath $Makensis).Path
    $nsisVersion = (& $compiler /VERSION | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $nsisVersion -ne 'v3.11') { throw 'NSIS 3.11 is required' }
    $version = (Get-Content 'src-tauri/tauri.conf.json' -Raw | ConvertFrom-Json).version
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Expected a numeric release version' }
    $packageVersion = (Get-Content 'package.json' -Raw | ConvertFrom-Json).version
    $cargoVersion = (Select-String '^version = "(\d+\.\d+\.\d+)"$' 'src-tauri/Cargo.toml' | Select-Object -First 1).Matches[0].Groups[1].Value
    if ($packageVersion -ne $version -or $cargoVersion -ne $version) { throw 'Application versions differ' }

    & (Join-Path $PSScriptRoot 'build-win7.ps1') -Release
    $targetDir = $env:CARGO_TARGET_DIR
    if (!$targetDir) { $targetDir = Join-Path $root 'src-tauri/target' }
    $binary = (Resolve-Path -LiteralPath (Join-Path $targetDir "$target/release/village-management.exe")).Path

    $outParent = Join-Path $root '.p0'
    New-Item -ItemType Directory -Force -Path $outParent | Out-Null
    $candidate = Join-Path $outParent ('p8-rc-' + (Get-Date -Format 'yyyyMMdd-HHmmss'))
    New-Item -ItemType Directory -Path $candidate | Out-Null
    $app = Join-Path $candidate 'VillageManagement.exe'
    $setup = Join-Path $candidate "VillageManagement-$version-x64-Setup.exe"
    Copy-Item -LiteralPath $binary -Destination $app
    foreach ($file in @('user-guide.txt', 'backup-guide.txt', 'release-notes.txt')) {
        Copy-Item -LiteralPath (Join-Path $root "docs/release/$file") -Destination $candidate
    }
    $notices = Join-Path $candidate 'third-party-notices.txt'
    $sources = Join-Path $candidate 'third-party-source.zip'
    node 'scripts/release/notices.mjs' $notices $sources
    if ($LASTEXITCODE -ne 0) { throw 'Could not collect third-party notices' }

    $nsisArgs = @(
        '/INPUTCHARSET', 'UTF8',
        "/DPRODUCT_VERSION=$version",
        "/DAPP_BINARY=$app",
        "/DOUTPUT_EXE=$setup",
        ('/DUSER_GUIDE=' + (Join-Path $candidate 'user-guide.txt')),
        ('/DBACKUP_GUIDE=' + (Join-Path $candidate 'backup-guide.txt')),
        "/DNOTICES=$notices",
        "/DSOURCES=$sources",
        (Join-Path $PSScriptRoot 'release/village.nsi')
    )
    & $compiler @nsisArgs
    if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $setup -PathType Leaf)) { throw 'Installer packaging failed' }

    $ownedNames = @((Split-Path -Leaf $app), (Split-Path -Leaf $setup), 'user-guide.txt', 'backup-guide.txt', 'release-notes.txt', 'third-party-notices.txt', 'third-party-source.zip')
    $hashLines = foreach ($name in $ownedNames) {
        $hash = (Get-FileHash -LiteralPath (Join-Path $candidate $name)).Hash
        "$hash  $name"
    }
    $hashLines | Set-Content -LiteralPath (Join-Path $candidate 'SHA256SUMS.txt') -Encoding ascii
    [ordered]@{
        INSTALLER_SOURCE_HEAD = $sourceHead
        version = $version
        target = $target
        installerSignature = (Get-AuthenticodeSignature -LiteralPath $setup).Status.ToString()
        standaloneSignature = (Get-AuthenticodeSignature -LiteralPath $app).Status.ToString()
        nsisVersion = $nsisVersion
        nsisCompilerSHA256 = (Get-FileHash -LiteralPath $compiler).Hash
    } | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $candidate 'build-receipt.json') -Encoding utf8
    Write-Output "P8 local release candidate: $candidate"
} finally {
    Pop-Location
}
