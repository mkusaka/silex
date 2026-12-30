; Per-user installation. CI supplies the source and version at compile time.
[Setup]
AppId={{8B84A4AD-C187-45B4-BB59-9EAC2555F1D7}
AppName=Silex
AppVersion={#Version}
AppPublisher=Silex contributors
AppPublisherURL=https://github.com/mkusaka/silex
AppSupportURL=https://github.com/mkusaka/silex/issues
VersionInfoVersion={#Version}.0
VersionInfoProductVersion={#Version}.0
VersionInfoDescription=Silex Setup
VersionInfoProductName=Silex
UninstallDisplayName=Silex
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
ChangesEnvironment=yes

[Tasks]
Name: "addtopath"; Description: "Add Silex to your user PATH for the command line"; Flags: unchecked
Name: "autostart"; Description: "Start Silex when you sign in"; Flags: unchecked
Name: "protocol"; Description: "Open silex:// links with Silex"; Flags: unchecked

[Files]
Source: "{#SourceRoot}\target\release\silex.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceRoot}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceRoot}\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Silex"; Filename: "{app}\silex.exe"; WorkingDir: "{app}"; AppUserModelID: "Silex.Launcher"; Check: not WizardNoIcons

[Run]
Filename: "{app}\silex.exe"; Description: "Launch Silex"; Flags: postinstall nowait skipifsilent unchecked

[Code]
const
  OwnerKey = 'Software\mkusaka\Silex\Setup';
  StartupKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  SchemeKey = 'Software\Classes\silex';
  CommandKey = 'Software\Classes\silex\shell\open\command';

function QueryRawType(Root: Cardinal; Subkey: String; Name: String; Flags: Cardinal;
  var Kind: Cardinal; Data: Cardinal; var Size: Cardinal): Longint;
  external 'RegGetValueW@advapi32.dll stdcall';

function ReadPath(var Value: String; var Kind: Cardinal): Boolean;
var
  Size: Cardinal;
begin
  Value := '';
  Kind := 0;
  Size := 0;
  Result := True;
  if not RegValueExists(HKCU, 'Environment', 'Path') then exit;
  { RRF_NOEXPAND with RRF_RT_REG_SZ and RRF_RT_REG_EXPAND_SZ. }
  Result := (QueryRawType(HKCU, 'Environment', 'Path', $10000006, Kind, 0, Size) = 0)
    and RegQueryStringValue(HKCU, 'Environment', 'Path', Value);
end;

function WritePath(const Value: String; Kind: Cardinal): Boolean;
begin
  if Kind = 1 then
    Result := RegWriteStringValue(HKCU, 'Environment', 'Path', Value)
  else
    Result := RegWriteExpandStringValue(HKCU, 'Environment', 'Path', Value);
end;

function AlreadyPresent(Value, Folder: String): Boolean;
var
  At: Integer;
  Part: String;
begin
  Result := True;
  Value := Value + ';';
  while Value <> '' do begin
    At := Pos(';', Value);
    Part := RemoveQuotes(Trim(Copy(Value, 1, At - 1)));
    if CompareText(RemoveBackslashUnlessRoot(Part), Folder) = 0 then exit;
    Delete(Value, 1, At);
  end;
  Result := False;
end;

function Owned(const Name, Expected: String): Boolean;
var
  Previous: String;
begin
  Result := RegQueryStringValue(HKCU, OwnerKey, Name, Previous) and (Previous = Expected);
end;

procedure ForgetPath();
begin
  RegDeleteValue(HKCU, OwnerKey, 'PathFolder');
  RegDeleteValue(HKCU, OwnerKey, 'PathOffset');
  RegDeleteValue(HKCU, OwnerKey, 'PathKind');
end;

procedure AddPath(const Folder: String);
var
  Value, Inserted: String;
  Kind: Cardinal;
begin
  if RegValueExists(HKCU, OwnerKey, 'PathFolder') then exit;
  if (Pos(';', Folder) > 0) or (Pos('%', Folder) > 0) then exit;
  if not ReadPath(Value, Kind) then exit;
  if AlreadyPresent(Value, Folder) then exit;
  Inserted := Folder;
  if (Value <> '') and (Copy(Value, Length(Value), 1) <> ';') then
    Inserted := ';' + Folder;
  if Length(Value + Inserted) >= 32767 then exit;
  { Only remember the insertion offset and type, never a copy of the user's PATH. }
  if not RegWriteDWordValue(HKCU, OwnerKey, 'PathKind', Kind) or
     not RegWriteDWordValue(HKCU, OwnerKey, 'PathOffset', Length(Value)) or
     not RegWriteStringValue(HKCU, OwnerKey, 'PathFolder', Inserted) or
     not WritePath(Value + Inserted, Kind) then
    ForgetPath();
end;

procedure RemovePath(const Folder: String);
var
  Value, Inserted: String;
  Offset, OriginalKind, Kind: Cardinal;
  Start, After: Integer;
begin
  if not RegQueryStringValue(HKCU, OwnerKey, 'PathFolder', Inserted) then exit;
  if (Inserted <> Folder) and (Inserted <> ';' + Folder) then exit;
  if ReadPath(Value, Kind) and
     RegQueryDWordValue(HKCU, OwnerKey, 'PathKind', OriginalKind) and
     RegQueryDWordValue(HKCU, OwnerKey, 'PathOffset', Offset) and
     (Offset <= 32767) then begin
    Start := Offset + 1;
    After := Start + Length(Inserted);
    if ((Inserted <> Folder) or (Offset = 0) or (Copy(Value, Start - 1, 1) = ';')) and
       (Copy(Value, Start, Length(Inserted)) = Inserted) and
       ((After = Length(Value) + 1) or (Copy(Value, After, 1) = ';')) then begin
      if (Inserted = Folder) and (After <= Length(Value)) then Inserted := Inserted + ';';
      Delete(Value, Start, Length(Inserted));
      if (OriginalKind = 0) and (Value = '') then
        RegDeleteValue(HKCU, 'Environment', 'Path')
      else
        WritePath(Value, Kind);
    end;
  end;
  ForgetPath();
end;

procedure ClearValue(const Subkey, Name, Expected: String);
var
  Value: String;
begin
  if RegQueryStringValue(HKCU, Subkey, Name, Value) and (Value = Expected) then
    RegDeleteValue(HKCU, Subkey, Name);
end;

procedure ConfigureStartup(const Exe: String; Enable: Boolean);
var
  Command: String;
begin
  Command := '"' + Exe + '" --background';
  if Enable then begin
    if not RegValueExists(HKCU, StartupKey, 'Silex') and
       RegWriteStringValue(HKCU, OwnerKey, 'Startup', Exe) then begin
      if not RegWriteStringValue(HKCU, StartupKey, 'Silex', Command) then
        RegDeleteValue(HKCU, OwnerKey, 'Startup');
    end;
  end else if Owned('Startup', Exe) then begin
    ClearValue(StartupKey, 'Silex', Command);
    RegDeleteValue(HKCU, OwnerKey, 'Startup');
  end;
end;

procedure ConfigureScheme(const Exe: String; Enable: Boolean);
var
  Command, Current: String;
begin
  Command := '"' + Exe + '" "%1"';
  if Enable then begin
    if RegKeyExists(HKCU, SchemeKey) then exit;
    if not RegWriteStringValue(HKCU, OwnerKey, 'Scheme', Exe) then exit;
    RegWriteStringValue(HKCU, SchemeKey, '', 'URL:Silex Protocol');
    RegWriteStringValue(HKCU, SchemeKey, 'URL Protocol', '');
    RegWriteStringValue(HKCU, SchemeKey + '\DefaultIcon', '', Exe + ',0');
    RegWriteStringValue(HKCU, CommandKey, '', Command);
  end else if Owned('Scheme', Exe) then begin
    if RegQueryStringValue(HKCU, CommandKey, '', Current) and (Current = Command) then begin
      ClearValue(CommandKey, '', Command);
      ClearValue(SchemeKey + '\DefaultIcon', '', Exe + ',0');
      ClearValue(SchemeKey, 'URL Protocol', '');
      ClearValue(SchemeKey, '', 'URL:Silex Protocol');
      RegDeleteKeyIfEmpty(HKCU, CommandKey);
      RegDeleteKeyIfEmpty(HKCU, SchemeKey + '\shell\open');
      RegDeleteKeyIfEmpty(HKCU, SchemeKey + '\shell');
      RegDeleteKeyIfEmpty(HKCU, SchemeKey + '\DefaultIcon');
      RegDeleteKeyIfEmpty(HKCU, SchemeKey);
    end;
    RegDeleteValue(HKCU, OwnerKey, 'Scheme');
  end;
end;

{ Refuse the shared ZIP destination before Inno copies or registers anything.
  Ownership comes from the fixed marker location, never from its contents. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Folder, Receipt, Journal: String;
begin
  Result := '';
  Folder := RemoveBackslashUnlessRoot(ExpandConstant('{app}'));
  Receipt := AddBackslash(Folder) + '.silex-receipt.json';
  Journal := AddBackslash(ExtractFileDir(Folder)) + '.silex-upgrade';
  if (CompareText(ExtractFileName(Folder), 'Silex') = 0) and
     (DirExists(Journal) or FileExists(Journal)) then
    Result := 'An archive upgrade is pending. Use install.py recover from the verified ZIP before running Setup.'
  else if FileExists(Receipt) or DirExists(Receipt) then
    Result := 'This directory belongs to the ZIP installer. Use install.py upgrade or uninstall from the verified archive, or select another directory.';
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Folder, Exe: String;
begin
  if CurStep <> ssPostInstall then exit;
  Folder := ExpandConstant('{app}');
  Exe := Folder + '\silex.exe';
  if WizardIsTaskSelected('addtopath') then AddPath(Folder) else RemovePath(Folder);
  ConfigureStartup(Exe, WizardIsTaskSelected('autostart'));
  ConfigureScheme(Exe, WizardIsTaskSelected('protocol'));
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Folder, Exe: String;
begin
  if CurUninstallStep <> usUninstall then exit;
  Folder := ExpandConstant('{app}');
  Exe := Folder + '\silex.exe';
  RemovePath(Folder);
  ConfigureStartup(Exe, False);
  ConfigureScheme(Exe, False);
  RegDeleteKeyIfEmpty(HKCU, OwnerKey);
end;
