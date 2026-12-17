; Inno Setup script for Rustcrosoft Store.
; Build: run build-setup.ps1 (or ISCC.exe installer.iss after cargo build --release)

#define AppName "Rustcrosoft Store"
#define AppVersion "0.4.1"
#define AppExe "rustcrosoft-store.exe"

[Setup]
AppId={{6C1F3B2E-8A47-4D2B-9E51-3F2A7C9D1B40}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=Rustcrosoft
DefaultDirName={localappdata}\Programs\Rustcrosoft Store
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
; Installs just for the current user, so no admin prompt is needed.
PrivilegesRequired=lowest
OutputDir=..
OutputBaseFilename=Rustcrosoft-Store-Setup
Compression=lzma2/ultra
SolidCompression=yes
WizardStyle=modern
UninstallDisplayIcon={app}\{#AppExe}
SetupIconFile=assets\app.ico
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"; GroupDescription: "Shortcuts:"

[Files]
Source: "target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExe}"; Description: "Open {#AppName}"; Flags: nowait postinstall skipifsilent
; After an update from inside the app (a silent install), open it again.
Filename: "{app}\{#AppExe}"; Flags: nowait; Check: WizardSilent
