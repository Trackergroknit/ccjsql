; Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
; Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

#ifndef MyAppVersion
  #define MyAppVersion "6.1.0"
#endif

[Setup]
AppId={{B4A19C72-8E4D-4F55-9C22-7A6E1C0D4F88}
AppName=Candel
AppVersion={#MyAppVersion}
AppVerName=Candel {#MyAppVersion}
AppPublisher=MahanYTT
AppPublisherURL=https://candel.app
AppSupportURL=https://github.com/MahanYTT/candel/issues
AppUpdatesURL=https://github.com/MahanYTT/candel/releases
DefaultDirName={autopf}\Candel
DefaultGroupName=Candel
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
LicenseFile=..\..\LICENSE
OutputDir=..\..\dist-installer
OutputBaseFilename=Candel-Setup-windows-x86_64
SetupIconFile=..\..\apps\candel-desktop\assets\icon.ico
UninstallDisplayIcon={app}\candel-desktop.exe
Compression=lzma2/fast
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes
RestartApplications=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\..\target\x86_64-pc-windows-msvc\release\candel-desktop.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\x86_64-pc-windows-msvc\release\candel.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\NOTICE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Candel"; Filename: "{app}\candel-desktop.exe"
Name: "{autodesktop}\Candel"; Filename: "{app}\candel-desktop.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\candel-desktop.exe"; Description: "Launch Candel"; Flags: nowait postinstall skipifsilent
