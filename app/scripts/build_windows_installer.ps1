# Builds the Windows app and packs it into build/windows/installer: the
# installer, and a ZIP that runs without installing.
# Needs Visual Studio with the C++ desktop workload and ATL, a JDK, Rust and
# Inno Setup 6.
param([Parameter(Mandatory)][string]$Version)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

Push-Location (Split-Path $PSScriptRoot)
try {
  flutter build windows --release --build-name $Version
  New-Item -ItemType Directory -Force build\windows\installer | Out-Null
  Compress-Archive -Force -Path build\windows\x64\runner\Release\* -DestinationPath "build\windows\installer\assistant-app-v$Version-windows-x64.zip"
  & "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" /Qp "/DAppVersion=$Version" windows\installer\assistant.iss
} finally {
  Pop-Location
}
