; Inno Setup script for the Windows app. Build it with
; scripts/build_windows_installer.ps1, which passes AppVersion.
#ifndef AppVersion
  #error Pass /DAppVersion=x.y.z
#endif

#define AppName "Assistant"
#define AppExe "assistant_app.exe"

[Setup]
; Identifies the installation across versions; never change it.
AppId={{8AD1E80F-C225-4438-A89F-3963A196E5C9}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=Cedric Ziel
AppPublisherURL=https://github.com/cedricziel/assistant
VersionInfoVersion={#AppVersion}
; Installing for the current user needs no administrator, so the app can also
; update itself without a UAC prompt.
PrivilegesRequired=lowest
DefaultDirName={autopf}\{#AppName}
DisableDirPage=yes
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
; Closing the window only hides the app to the tray, so it has to be ended.
CloseApplications=force
RestartApplications=no
SetupIconFile=..\runner\resources\app_icon.ico
UninstallDisplayIcon={app}\{#AppExe}
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
OutputDir=..\..\build\windows\installer
OutputBaseFilename=assistant-app-v{#AppVersion}-windows-x64-setup

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[InstallDelete]
; Assets that the new version no longer ships.
Type: filesandordirs; Name: "{app}\data"

[Files]
Source: "..\..\build\windows\x64\runner\Release\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
; The app updates itself with a silent install and expects to come back.
Filename: "{app}\{#AppExe}"; Flags: nowait skipifnotsilent

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/IM {#AppExe} /F"; Flags: runhidden; RunOnceId: "StopApp"
