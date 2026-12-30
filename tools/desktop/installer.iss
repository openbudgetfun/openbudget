; The Windows installer, which archive.sh builds with Inno Setup:
;   ISCC /DVersion=1.2.3 /DPackage=<folder> /O<output folder> /F<file name> installer.iss
;
; It installs for the person who runs it and never asks for an administrator.

[Setup]
; Names the installed app for updates and for Windows. Never change it.
AppId=com.openbudget.app
AppName=OpenBudget
AppVersion={#Version}
AppVerName=OpenBudget
AppPublisher=OpenBudget
AppPublisherURL=https://openbudget.fun
VersionInfoVersion={#Version}
PrivilegesRequired=lowest
DefaultDirName={autopf}\OpenBudget
DisableDirPage=yes
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
SetupIconFile={#Package}\AppIcon.ico
UninstallDisplayIcon={app}\AppIcon.ico
; Tells open programs when the uninstaller takes the folder out of Path.
ChangesEnvironment=yes
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
#ifdef Uninstaller
; The folder of the uninstaller that sign-windows.sh has signed. Setup also
; starts from a copy of it, so that copy is signed as well.
SignedUninstaller=yes
SignedUninstallerDir={#Uninstaller}
#endif

[InstallDelete]
; An update must not leave the last version's assets behind.
Type: filesandordirs; Name: "{app}\assets"

[Files]
Source: "{#Package}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{autoprograms}\OpenBudget"; Filename: "{app}\OpenBudgetApp.exe"; IconFilename: "{app}\AppIcon.ico"

[Run]
Filename: "{app}\OpenBudgetApp.exe"; Description: "{cm:LaunchProgram,OpenBudget}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; What the app keeps on this computer: how it looks and a consent answer.
Type: filesandordirs; Name: "{localappdata}\com.openbudget.app"
Type: filesandordirs; Name: "{localappdata}\leptoskit-secure-store-locks\com.openbudget.app"
Type: dirifempty; Name: "{localappdata}\leptoskit-secure-store-locks"

[UninstallRun]
; The app's sign-in, by the name the secure store gives it in Windows
; Credential Manager. There is none when nobody is signed in.
Filename: "{sys}\cmdkey.exe"; Parameters: "/delete:entries.leptoskit.secure-store-v2:com.openbudget.app"; Flags: runhidden; RunOnceId: "SignIn"

[Code]
{ The app claims openbudget: links each time it starts. Another copy of the
  app may have claimed them since, so only this one's claim is removed. }
procedure ReleaseLinks;
var
  Command: String;
begin
  if RegQueryStringValue(HKCU, 'Software\Classes\openbudget\shell\open\command', '', Command)
    and (Pos(Lowercase(ExpandConstant('"{app}\')), Lowercase(Command)) = 1) then
    RegDeleteKeyIncludingSubkeys(HKCU, 'Software\Classes\openbudget');
end;

{ The line the app shows for using the command in a terminal adds this folder
  to the person's own Path. Every other entry is kept as it is. }
procedure LeavePath;
var
  Rest, Entry, Kept: String;
  Stop: Integer;
  Found: Boolean;
begin
  if not RegQueryStringValue(HKCU, 'Environment', 'Path', Rest) then
    Exit;
  Kept := '';
  Found := False;
  while Rest <> '' do
  begin
    Stop := Pos(';', Rest);
    if Stop = 0 then
      Stop := Length(Rest) + 1;
    Entry := Copy(Rest, 1, Stop - 1);
    Delete(Rest, 1, Stop);
    if CompareText(Entry, ExpandConstant('{app}')) = 0 then
      Found := True
    else if Kept = '' then
      Kept := Entry
    else
      Kept := Kept + ';' + Entry;
  end;
  if Found then
    RegWriteExpandStringValue(HKCU, 'Environment', 'Path', Kept);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    ReleaseLinks;
    LeavePath;
  end;
end;
