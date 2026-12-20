# Builds the app and the installer (Rustcrosoft-Store-Setup.exe, one folder up).
#
# Signing: Smart App Control and SmartScreen trust apps that are signed with a code signing
# certificate. Once you have one, put the signtool options that pick it into signing.txt
# (kept out of git), on one line, and every build is signed. For example:
#   /sha1 0123456789ABCDEF0123456789ABCDEF01234567          (a certificate in Windows' store)
#   /dlib "C:\...\Azure.CodeSigning.Dlib.dll" /dmdf "C:\...\metadata.json"   (Azure Artifact Signing)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"

cargo build --release
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

$iscc = @(
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw "Inno Setup not found. Install it with: winget install JRSoftware.InnoSetup" }

$isccArgs = @('/Q')
if (Test-Path signing.txt) {
    $pick = (Get-Content signing.txt -Raw).Trim()
    $signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" -ErrorAction SilentlyContinue |
        Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
    if (-not $signtool) { throw "signtool not found. Install it with: winget install Microsoft.WindowsSDK.10.0.26100" }
    $sign = "`"$signtool`" sign /fd sha256 /tr http://timestamp.digicert.com /td sha256 $pick"
    Invoke-Expression "& $sign `"target\release\rustcrosoft-store.exe`""
    if ($LASTEXITCODE -ne 0) { throw "Signing the app failed" }
    $isccArgs += "/DSign", "/Srcsign=$sign `$f"
    Write-Host "Signed."
} else {
    Write-Host "Not signed: there is no signing.txt."
}

& $iscc @isccArgs installer.iss
if ($LASTEXITCODE -ne 0) { throw "Inno Setup failed" }
Write-Host "Done: $(Resolve-Path ..\Rustcrosoft-Store-Setup.exe)"
