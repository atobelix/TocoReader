; TocoReader Windows Standard Installer (Inno Setup 6)
; Automatically registers OpenWith (.pdf/.epub/.md/.txt/.cbz) cleanly without admin elevation.

#define MyAppName "TocoReader"
#ifndef MyAppVersion
  #define MyAppVersion "0.1.3"
#endif
#define MyAppPublisher "atolix (TocoReader)"
#define MyAppURL "https://github.com/atobelix/TocoReader"
#define MyAppExeName "TocoReader.exe"

[Setup]
AppId={{8D6B5F2E-3B61-4F92-A3B7-19C4A0E58F11}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}/releases
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
LicenseFile=..\LICENSE
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=..\dist
OutputBaseFilename=TocoReader-v{#MyAppVersion}-windows-x64-setup
SetupIconFile=..\assets\toco.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
ChangesAssociations=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "registerpdf"; Description: "Register TocoReader in Windows Open With (.pdf, .epub, .md, .txt, .cbz)"; GroupDescription: "System Integration"

[Files]
Source: "..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\toco.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\card-studio\pack.bin"; DestDir: "{app}\assets\card-studio"; Flags: ignoreversion
Source: "..\assets\card-studio\LICENSE-Huiwen.txt"; DestDir: "{app}\assets\card-studio"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\toco.ico"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\toco.ico"; Tasks: desktopicon

[Registry]
; Clean HKCU OpenWith & ProgID registration (no admin required)
Root: HKCU; Subkey: "Software\Classes\TocoReader.Document"; ValueType: string; ValueName: ""; ValueData: "TocoReader Document"; Flags: uninsdeletekey; Tasks: registerpdf
Root: HKCU; Subkey: "Software\Classes\TocoReader.Document\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\toco.ico"",0"; Tasks: registerpdf
Root: HKCU; Subkey: "Software\Classes\TocoReader.Document\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Tasks: registerpdf
Root: HKCU; Subkey: "Software\Classes\.pdf\OpenWithProgids"; ValueType: string; ValueName: "TocoReader.Document"; ValueData: ""; Flags: uninsdeletevalue; Tasks: registerpdf
Root: HKCU; Subkey: "Software\Classes\.epub\OpenWithProgids"; ValueType: string; ValueName: "TocoReader.Document"; ValueData: ""; Flags: uninsdeletevalue; Tasks: registerpdf
Root: HKCU; Subkey: "Software\Classes\.md\OpenWithProgids"; ValueType: string; ValueName: "TocoReader.Document"; ValueData: ""; Flags: uninsdeletevalue; Tasks: registerpdf
Root: HKCU; Subkey: "Software\Classes\.txt\OpenWithProgids"; ValueType: string; ValueName: "TocoReader.Document"; ValueData: ""; Flags: uninsdeletevalue; Tasks: registerpdf
Root: HKCU; Subkey: "Software\Classes\.cbz\OpenWithProgids"; ValueType: string; ValueName: "TocoReader.Document"; ValueData: ""; Flags: uninsdeletevalue; Tasks: registerpdf
Root: HKCU; Subkey: "Software\Classes\Applications\{#MyAppExeName}"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "TocoReader"; Flags: uninsdeletekey; Tasks: registerpdf
Root: HKCU; Subkey: "Software\Classes\Applications\{#MyAppExeName}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Tasks: registerpdf
; Register `tocoreader://` custom URL protocol for clickable Markdown backlinks (no admin required)
Root: HKCU; Subkey: "Software\Classes\tocoreader"; ValueType: string; ValueName: ""; ValueData: "URL:TocoReader Protocol"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\tocoreader"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\tocoreader\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\toco.ico"",0"
Root: HKCU; Subkey: "Software\Classes\tocoreader\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent
