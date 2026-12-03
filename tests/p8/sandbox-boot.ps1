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
    $env:VILLAGE_PLAYWRIGHT_PACKAGE = 'C:\VillageModules\playwright'
    $env:NO_PROXY = '127.0.0.1,localhost'
    $arguments = @('C:\VillageBoot\verify-release.mjs','C:\VillageRelease','C:\VillageBoot\legacy-0.1.0-Setup.exe','C:\VillageEvidence')
    & (Join-Path 'C:\VillageNode' $NodeName) @arguments *> 'C:\VillageEvidence\native.log'
    if ($LASTEXITCODE -ne 0) { throw 'Sandbox acceptance test failed' }
} catch {
    $_ | Out-String | Set-Content -LiteralPath 'C:\VillageEvidence\bootstrap-failure.txt' -Encoding utf8
} finally {
    'finished' | Set-Content -LiteralPath 'C:\VillageEvidence\finished.txt' -Encoding ascii
    shutdown.exe /s /t 3
}
