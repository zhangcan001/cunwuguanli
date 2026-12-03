param([Parameter(Mandatory)][string]$NodeName)

if ($env:USERNAME -ne 'WDAGUtilityAccount' -or !(Test-Path -LiteralPath 'C:\VillageEvidence')) {
    throw 'This script runs only in the isolated Windows Sandbox'
}
$ErrorActionPreference = 'Stop'
try {
    $fixed = Join-Path $env:LOCALAPPDATA 'VillageWebViewRuntime'
    robocopy.exe 'C:\VillageRuntime' $fixed /E /R:1 /W:1 /NFL /NDL /NJH /NJS | Out-Null
    if ($LASTEXITCODE -ge 8) { throw 'WebView2 copy failed' }
    icacls.exe $fixed /grant '*S-1-15-2-1:(OI)(CI)(RX)' '*S-1-15-2-2:(OI)(CI)(RX)' | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Sandbox WebView2 runtime permissions could not be applied' }
    $env:WEBVIEW2_BROWSER_EXECUTABLE_FOLDER = $fixed
    $testRoot = Join-Path $env:TEMP 'VillageReleaseTest'
    New-Item -ItemType Directory -Force -Path $testRoot | Out-Null
    $release = Join-Path $testRoot 'release'
    New-Item -ItemType Directory -Path $release | Out-Null
    $receipt = Get-Content -LiteralPath 'C:\VillageRelease\build-receipt.json' -Raw | ConvertFrom-Json
    $setup = Join-Path 'C:\VillageRelease' "VillageManagement-$($receipt.version)-x64-Setup.exe"
    Copy-Item -LiteralPath 'C:\VillageRelease\VillageManagement.exe','C:\VillageRelease\build-receipt.json',$setup -Destination $release
    $legacy = Join-Path $testRoot 'legacy-Setup.exe'
    Copy-Item -LiteralPath 'C:\VillageBoot\legacy-Setup.exe' -Destination $legacy
    foreach ($phase in @('BEFORE','AFTER')) {
        $fixture = Join-Path 'C:\VillageBoot' "test-stop-$phase.exe"
        if (Test-Path -LiteralPath $fixture -PathType Leaf) {
            Copy-Item -LiteralPath $fixture -Destination $testRoot
        }
    }
    $script = Join-Path $testRoot 'verify-release.mjs'
    Copy-Item -LiteralPath 'C:\VillageBoot\verify-release.mjs' -Destination $script
    $arguments = @(('"' + $script + '"'), ('"' + $release + '"'), ('"' + $legacy + '"'), 'C:\VillageEvidence')
    $test = Start-Process -FilePath (Join-Path 'C:\VillageNode' $NodeName) -ArgumentList $arguments -WindowStyle Hidden -Wait -PassThru -RedirectStandardOutput 'C:\VillageEvidence\native.log' -RedirectStandardError 'C:\VillageEvidence\native-error.log'
    if ($test.ExitCode -ne 0) { throw "Sandbox acceptance test exited with $($test.ExitCode)" }
} catch {
    $_ | Out-String | Set-Content -LiteralPath 'C:\VillageEvidence\bootstrap-failure.txt' -Encoding utf8
} finally {
    'finished' | Set-Content -LiteralPath 'C:\VillageEvidence\finished.txt' -Encoding ascii
    shutdown.exe /s /t 3
}
