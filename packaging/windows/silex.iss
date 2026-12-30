; Per-user installation. CI supplies the source and version at compile time.
[Setup]
AppId={{8B84A4AD-C187-45B4-BB59-9EAC2555F1D7}
AppName=Silex
AppVersion={#Version}
AppPublisher=Silex contributors
DefaultDirName={localappdata}\Programs\Silex
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
DisableProgramGroupPage=yes
AllowNoIcons=yes
UninstallDisplayIcon={app}\silex.exe
UninstallFilesDir={app}\uninstall
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=no
RestartApplications=no
ChangesAssociations=yes

[Tasks]
Name: "autostart"; Description: "Start Silex when you sign in"; Flags: unchecked
Name: "protocol"; Description: "Open silex:// links with Silex"; Flags: unchecked

[Files]
Source: "{#SourceRoot}\target\release\silex.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceRoot}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceRoot}\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Silex"; Filename: "{app}\silex.exe"; WorkingDir: "{app}"; AppUserModelID: "Silex.Launcher"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Silex"; ValueData: """{app}\silex.exe"" --background"; Flags: uninsdeletevalue; Tasks: autostart
Root: HKCU; Subkey: "Software\Classes\silex"; ValueType: string; ValueName: ""; ValueData: "URL:Silex Protocol"; Flags: uninsdeletekey; Tasks: protocol
Root: HKCU; Subkey: "Software\Classes\silex"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""; Tasks: protocol
Root: HKCU; Subkey: "Software\Classes\silex\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\silex.exe,0"; Tasks: protocol
Root: HKCU; Subkey: "Software\Classes\silex\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\silex.exe"" ""%1"""; Tasks: protocol

[Run]
Filename: "{app}\silex.exe"; Description: "Launch Silex"; Flags: postinstall nowait skipifsilent unchecked
