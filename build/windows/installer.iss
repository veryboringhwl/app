#ifndef AppVersion
  #error AppVersion not defined
#endif

#ifndef Arch
  #error Arch not defined
#endif

#ifndef OutputArch
  #error OutputArch not defined
#endif

#define AppName "Spicetify"
#define OutputDir "dist"

#if Arch == "x64"
  #define AppId "{{5e60b260-206a-4571-8413-8b8b9bddbf65}"
#elif Arch == "arm64"
  #define AppId "{{d95e1271-27ad-4231-a852-409cdec998e3}"
#else
  #error Unsupported architecture: Arch
#endif

[Setup]
AppId={#AppId}
AppName={#AppName}
AppVerName={#AppName}
AppVersion={#AppVersion}
VersionInfoVersion={#AppVersion}
AppPublisher=Spicetify
AppPublisherURL=https://spicetify.app
AppSupportURL=https://spicetify.app
AppUpdatesURL=https://spicetify.app
DefaultDirName={localappdata}\Spicetify
DisableProgramGroupPage=yes
; Keep the destination page visible on upgrades so the install location can be changed.
DisableDirPage=no
PrivilegesRequired=lowest
OutputDir={#OutputDir}
OutputBaseFilename=installer-{#AppVersion}-windows-{#OutputArch}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern dynamic windows11
ChangesEnvironment=yes
UsedUserAreasWarning=no
CloseApplications=force
RestartApplications=no
SetupMutex=Spicetify-Installer-Setup

WizardImageFile=installer\spicetify.png
WizardImageFileDynamicDark=installer\spicetify.png
WizardSmallImageFile=installer\spicetify.png
WizardSmallImageFileDynamicDark=installer\spicetify.png

SetupIconFile=installer\spicetify.ico
UninstallDisplayIcon={app}\spicetify.ico

#if Arch == "x64"
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
#elif Arch == "arm64"
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#endif

[Messages]
ReadyLabel1=Setup is now ready to begin installing Spicetify on your computer.
ReadyLabel2a=Click Install to continue with the installation, or click Back if you want to review or change any settings.
ReadyMemoDir=Destination location:

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "addtopath"; Description: "Add to PATH (requires shell restart)"; GroupDescription: "Additional tasks:"; Flags: checkedonce
Name: "recommended"; Description: "Install Marketplace and Standard Library (recommended)"; GroupDescription: "Modules:"; Flags: checkedonce

[Files]
Source: "bin\spicetify.exe"; DestDir: "{app}\bin"; Flags: ignoreversion
Source: "bin\spicetify-daemon.exe"; DestDir: "{app}\bin"; Flags: ignoreversion
Source: "installer\spicetify.ico"; DestDir: "{app}"; Flags: ignoreversion

[Dirs]
Name: "{app}\bin"

[Registry]
Root: HKCU; Subkey: "Software\{#AppName}"; ValueType: string; ValueName: "InstallDir"; ValueData: "{app}"; Flags: uninsdeletekey

[Icons]
Name: "{autoprograms}\Spicetify"; Filename: "{app}\bin\spicetify.exe"; WorkingDir: "{app}"; IconFilename: "{app}\spicetify.ico"

[Run]
Filename: "{app}\bin\spicetify.exe"; Parameters: "init --yes"; WorkingDir: "{app}"; Flags: runhidden; StatusMsg: "Initializing Spicetify..."; Check: IsFreshInstall and not IsUpdating
Filename: "{app}\bin\spicetify.exe"; Parameters: "sync"; WorkingDir: "{app}"; Flags: runhidden; StatusMsg: "Downloading hooks..."; Check: IsFreshInstall and not IsUpdating
Filename: "{app}\bin\spicetify.exe"; Parameters: "install-recommended"; WorkingDir: "{app}"; Flags: runhidden; StatusMsg: "Installing recommended modules..."; Check: IsFreshInstall and not IsUpdating and WizardIsTaskSelected('recommended')
Filename: "{app}\bin\spicetify.exe"; Parameters: "apply"; WorkingDir: "{app}"; Flags: runhidden; StatusMsg: "Applying Spicetify..."; Check: IsFreshInstall and not IsUpdating
Filename: "{app}\bin\spicetify.exe"; Description: "Launch Spicetify"; Flags: nowait postinstall shellexec; WorkingDir: "{app}"; Check: not IsUpdating

[UninstallRun]
Filename: "{app}\bin\spicetify.exe"; Parameters: "uninstall --yes"; WorkingDir: "{app}"; Flags: runhidden; StatusMsg: "Uninstalling Spicetify..."; RunOnceId: "UninstallSpicetify"

[UninstallDelete]
Type: dirifempty; Name: "{app}\bin"
Type: dirifempty; Name: "{app}"

[Code]
var
  IsFresh: Boolean;
  PreviousInstallDir: string;

function InitializeSetup: Boolean;
begin
  IsFresh := not RegKeyExists(HKCU, 'Software\{#AppName}');
  RegQueryStringValue(HKCU, 'Software\{#AppName}', 'InstallDir', PreviousInstallDir);
  Result := True;
end;

function IsFreshInstall: Boolean;
begin
  Result := IsFresh;
end;

function SwitchHasValue(Name: string; Value: string): Boolean;
begin
  Result := CompareText(ExpandConstant('{param:' + Name + '}'), Value) = 0;
end;

function IsUpdating(): Boolean;
begin
  Result := SwitchHasValue('update', 'true') and WizardSilent();
end;

function GetInstallDir(Param: string): string;
begin
  Result := ExpandConstant('{app}');
end;

function RemovePathEntry(CurrentPath, Entry: string): string;
var
  i: Integer;
  Part, NewPath: string;
begin
  NewPath := '';
  Part := '';
  for i := 1 to Length(CurrentPath) do
  begin
    if CurrentPath[i] = ';' then
    begin
      if (Part <> '') and (CompareText(Part, Entry) <> 0) then
      begin
        if NewPath <> '' then
          NewPath := NewPath + ';';
        NewPath := NewPath + Part;
      end;
      Part := '';
    end
    else
      Part := Part + CurrentPath[i];
  end;
  if (Part <> '') and (CompareText(Part, Entry) <> 0) then
  begin
    if NewPath <> '' then
      NewPath := NewPath + ';';
    NewPath := NewPath + Part;
  end;
  Result := NewPath;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  CurrentPath, Entry: string;
begin
  if CurStep = ssPostInstall then
  begin
    if IsUpdating() then
    begin
      SaveStringToFile(ExpandConstant('{app}\updates\versions.txt'), '{#AppVersion}' + #13#10, True);
    end;

    if WizardIsTaskSelected('addtopath') then
    begin
      Entry := ExpandConstant('{app}\bin');

      if RegQueryStringValue(HKCU, 'Environment', 'Path', CurrentPath) then
      begin
        { Drop the PATH entry of the previous install when the location changed. }
        if (PreviousInstallDir <> '') and
           (CompareText(PreviousInstallDir, ExpandConstant('{app}')) <> 0) then
          CurrentPath := RemovePathEntry(CurrentPath, PreviousInstallDir + '\bin');

        if Pos(';' + UpperCase(Entry) + ';', ';' + UpperCase(CurrentPath) + ';') = 0 then
        begin
          if CurrentPath <> '' then
            CurrentPath := CurrentPath + ';';
          CurrentPath := CurrentPath + Entry;
        end;

        RegWriteExpandStringValue(HKCU, 'Environment', 'Path', CurrentPath);
      end
      else
        RegWriteExpandStringValue(HKCU, 'Environment', 'Path', Entry);
    end;

    RegWriteStringValue(HKCU, 'Software\{#AppName}', 'Installed', '1');
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  CurrentPath, Entry: string;
begin
  if CurUninstallStep = usPostUninstall then
  begin
    Entry := ExpandConstant('{app}\bin');

    if RegQueryStringValue(HKCU, 'Environment', 'Path', CurrentPath) then
      RegWriteExpandStringValue(HKCU, 'Environment', 'Path', RemovePathEntry(CurrentPath, Entry));
  end;
end;
