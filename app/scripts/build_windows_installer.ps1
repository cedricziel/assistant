# Builds the Windows app and its installer into build/windows/installer.
# Needs Visual Studio with the C++ desktop workload and ATL, a JDK, Rust and
# Inno Setup 6.
param([Parameter(Mandatory)][string]$Version)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

Push-Location (Split-Path $PSScriptRoot)
try {
  flutter build windows --release --build-name $Version
  & "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" /Qp "/DAppVersion=$Version" windows\installer\assistant.iss
} finally {
  Pop-Location
}
