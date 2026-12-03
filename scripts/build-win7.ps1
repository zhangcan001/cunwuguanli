param([switch]$Fixture, [switch]$Release)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$target = 'x86_64-win7-windows-msvc'
$targetRustFlags = 'CARGO_TARGET_X86_64_WIN7_WINDOWS_MSVC_RUSTFLAGS'
$vars = @('RUSTC_BOOTSTRAP', 'CARGO_BUILD_JOBS', 'CARGO_PROFILE_DEV_DEBUG', 'CL', $targetRustFlags)
$original = @{}
foreach ($name in $vars) {
    $original[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
}

Push-Location -LiteralPath $root
try {
    $env:RUSTC_BOOTSTRAP = '1'
    $env:CARGO_BUILD_JOBS = '2'
    $env:CARGO_PROFILE_DEV_DEBUG = '0'
    $env:CL = "$env:CL /D_WIN32_WINNT=0x0601 /DWINVER=0x0601".Trim()
    $features = 'tauri/custom-protocol'
    if ($Fixture) { $features += ',p0-fixture' }
    $profile = 'debug'
    $buildArgs = @('build', '--manifest-path', 'src-tauri/Cargo.toml', '--locked', '-Z', 'build-std', '--target', $target, '--features', $features)
    if ($Release) {
        $profile = 'release'
        $buildArgs += '--release'
        [Environment]::SetEnvironmentVariable($targetRustFlags, '-C target-feature=+crt-static', 'Process')
    }

    npm run build
    if ($LASTEXITCODE -ne 0) { throw 'Frontend build failed' }
    cargo @buildArgs
    if ($LASTEXITCODE -ne 0) { throw 'Windows 7 compatibility build failed' }

    $targetDir = $env:CARGO_TARGET_DIR
    if (!$targetDir) { $targetDir = Join-Path $root 'src-tauri/target' }
    $binary = Join-Path $targetDir "$target/$profile/village-management.exe"
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
    $dumpbin = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -find 'VC\Tools\MSVC\**\bin\Hostx64\x64\dumpbin.exe' | Select-Object -First 1
    if (!$dumpbin) { throw 'Install Visual Studio C++ Build Tools to inspect PE imports' }
    $imports = & $dumpbin /imports $binary
    if ($LASTEXITCODE -ne 0) { throw 'PE import inspection failed' }
    $blocked = $imports | Select-String '\b(combase\.dll|WaitOnAddress|WakeByAddressAll|WakeByAddressSingle|GetSystemTimePreciseAsFileTime|ProcessPrng|CreateFile2|GetTempPath2W|GetDpiForWindow|SetThreadDescription|RoGetActivationFactory|GetPackagesByPackageFamily)\b'
    if ($blocked) { $blocked | ForEach-Object Line; throw 'Known post-Windows 7 static import detected' }
    Write-Output "Windows 7 x64 candidate: $binary"
} finally {
    Pop-Location
    foreach ($name in $vars) {
        [Environment]::SetEnvironmentVariable($name, $original[$name], 'Process')
    }
}
