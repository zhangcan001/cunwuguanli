param(
    [Parameter(Mandatory)][string]$Candidate,
    [Parameter(Mandatory)][string]$LegacyExe,
    [Parameter(Mandatory)][string]$LegacySha256,
    [Parameter(Mandatory)][string]$WebView2Root,
    [Parameter(Mandatory)][string]$PlaywrightPackage,
    [string]$NodeExe = (Get-Command node.exe).Source,
    [string]$Makensis = (Join-Path $env:LOCALAPPDATA 'tauri/NSIS/makensis.exe')
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$resolve = { param($Path) (Resolve-Path -LiteralPath $Path).Path }
$release = & $resolve $Candidate
$old = & $resolve $LegacyExe
$runtime = & $resolve $WebView2Root
$modules = Split-Path -Parent (& $resolve $PlaywrightPackage)
$node = & $resolve $NodeExe
$maker = & $resolve $Makensis
if ((Get-FileHash -LiteralPath $old).Hash -ne $LegacySha256) { throw 'Legacy fixture hash mismatch' }
$runtimeSignature = Get-AuthenticodeSignature -LiteralPath (Join-Path $runtime 'msedgewebview2.exe')
if ($runtimeSignature.Status -ne 'Valid' -or $runtimeSignature.SignerCertificate.Subject -notmatch 'Microsoft Corporation') {
    throw 'The Sandbox test requires a locally verified Microsoft WebView2 runtime'
}
if ((Get-Service -Name 'CmService').Status -ne 'Running') { throw 'Windows Sandbox is unavailable' }
if (Get-Process WindowsSandbox,WindowsSandboxClient -ErrorAction SilentlyContinue) { throw 'An existing Sandbox session is open' }

$work = Join-Path $root ('.p0/p8-sandbox-' + (Get-Date -Format 'yyyyMMdd-HHmmss'))
$guestFiles = Join-Path $work 'boot'
$evidence = Join-Path $work 'evidence'
$legacy = Join-Path $guestFiles 'legacy-0.1.0-Setup.exe'
New-Item -ItemType Directory -Path $guestFiles,$evidence | Out-Null
$legacyArgs = @(
    '/INPUTCHARSET','UTF8','/DPRODUCT_VERSION=0.1.0',"/DAPP_BINARY=$old","/DOUTPUT_EXE=$legacy",
    ('/DUSER_GUIDE=' + (Join-Path $release 'user-guide.txt')),
    ('/DBACKUP_GUIDE=' + (Join-Path $release 'backup-guide.txt')),
    ('/DNOTICES=' + (Join-Path $release 'third-party-notices.txt')),
    ('/DSOURCES=' + (Join-Path $release 'third-party-source.zip')),
    (Join-Path $PSScriptRoot 'release/village.nsi')
)
& $maker @legacyArgs | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'Could not package the isolated legacy upgrade fixture' }
Copy-Item -LiteralPath (Join-Path $root 'tests/p8/verify-release.mjs'),(Join-Path $root 'tests/p8/sandbox-boot.ps1') -Destination $guestFiles

$maps = [ordered]@{
    'VillageRelease' = $release
    'VillageRuntime' = $runtime
    'VillageModules' = $modules
    'VillageNode' = Split-Path -Parent $node
    'VillageBoot' = $guestFiles
    'VillageEvidence' = $evidence
}
$xmlMaps = foreach ($name in $maps.Keys) {
    $hostPath = [Security.SecurityElement]::Escape($maps[$name])
    $readOnly = ($name -ne 'VillageEvidence').ToString().ToLowerInvariant()
    "<MappedFolder><HostFolder>$hostPath</HostFolder><SandboxFolder>C:\$name</SandboxFolder><ReadOnly>$readOnly</ReadOnly></MappedFolder>"
}
$nodeName = [Security.SecurityElement]::Escape((Split-Path -Leaf $node))
$config = Join-Path $work 'offline-acceptance.wsb'
$xml = @(
    '<Configuration><VGpu>Disable</VGpu><Networking>Disable</Networking><ClipboardRedirection>Disable</ClipboardRedirection><MemoryInMB>4096</MemoryInMB>',
    '<MappedFolders>',
    $xmlMaps,
    '</MappedFolders>',
    "<LogonCommand><Command>powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\VillageBoot\sandbox-boot.ps1 $nodeName</Command></LogonCommand>",
    '</Configuration>'
)
$xml | Set-Content -LiteralPath $config -Encoding utf8

Write-Output "P8 isolated Windows Sandbox evidence: $work"
Start-Process -FilePath 'WindowsSandbox.exe' -ArgumentList ('"' + $config + '"') -WindowStyle Hidden
$deadline = (Get-Date).AddMinutes(4)
while (!(Test-Path -LiteralPath (Join-Path $evidence 'finished.txt')) -and (Get-Date) -lt $deadline) {
    Start-Sleep -Seconds 2
}
$result = Join-Path $evidence 'native-results.json'
if (!(Test-Path -LiteralPath $result -PathType Leaf)) {
    foreach ($name in @('native-failure.txt','bootstrap-failure.txt','native.log')) {
        $file = Join-Path $evidence $name
        if (Test-Path -LiteralPath $file) { Get-Content -LiteralPath $file -Tail 25 }
    }
    throw "No passing Sandbox acceptance result in $evidence"
}
Get-Content -LiteralPath $result
