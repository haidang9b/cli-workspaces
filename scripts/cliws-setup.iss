; Windows installer for CLI Workspaces, built with Inno Setup 6 by GitHub Actions only
; (.github/workflows/release.yml installs Inno Setup on the runner; dev PCs don't need it).
; There, scripts\dist.ps1 -Installer compiles it after the release build:
;   ISCC /DAppVersion=0.2.0 /DSourceDir=<repo> /DOutputDir=<repo>\dist scripts\cliws-setup.iss
;
; One install per user, no admin rights: %LOCALAPPDATA%\Programs\cli-workspaces (the folder the
; zip steps in docs\install.md use), a Start menu entry for the window, the folder on the user PATH so
; terminals can run `cliws`, and an uninstaller in Settings > Apps that takes the PATH entry out
; again. A newer version installs over an older one. Config and data (%APPDATA%\cli-workspaces,
; %LOCALAPPDATA%\cli-workspaces) are never touched, not even by the uninstaller.

#ifndef AppVersion
  #error Pass the version: ISCC /DAppVersion=X.Y.Z
#endif
#ifndef FileVersion
  #define FileVersion AppVersion
#endif
#ifndef SourceDir
  #define SourceDir ".."
#endif
#ifndef OutputDir
  #define OutputDir SourceDir + "\dist"
#endif

[Setup]
; Never change AppId: Windows tells installs of this app apart from others by it.
AppId={{3D89A228-F3B3-49B1-A4E3-AF125857DE53}
AppName=CLI Workspaces
AppVersion={#AppVersion}
AppVerName=CLI Workspaces {#AppVersion}
AppPublisher=haidang9b
AppPublisherURL=https://github.com/haidang9b/cli-workspaces
AppSupportURL=https://github.com/haidang9b/cli-workspaces/issues
AppUpdatesURL=https://github.com/haidang9b/cli-workspaces/releases
VersionInfoVersion={#FileVersion}
VersionInfoProductName=CLI Workspaces
VersionInfoDescription=CLI Workspaces Setup
; Per user, no UAC prompt: {autopf} is %LOCALAPPDATA%\Programs.
PrivilegesRequired=lowest
DefaultDirName={autopf}\cli-workspaces
DisableProgramGroupPage=yes
; ConPTY needs Windows 10 1809.
MinVersion=10.0.17763
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Tell Explorer the PATH changed, so new terminals see `cliws`.
ChangesEnvironment=yes
; Offer to close a running cliws-app before replacing it.
CloseApplications=yes
RestartApplications=no
OutputDir={#OutputDir}
OutputBaseFilename=cliws-{#AppVersion}-windows-x64-setup
SetupIconFile={#SourceDir}\desktop\icons\icon.ico
UninstallDisplayIcon={app}\cliws-app.exe
UninstallDisplayName=CLI Workspaces
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes

[Tasks]
Name: addtopath; Description: "Add &cliws to my PATH, so any terminal can run it"
Name: desktopicon; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\target\release\cliws.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\target\release\cliws-app.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\CHANGELOG.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
; README.md links to the guides in docs\.
Source: "{#SourceDir}\docs\*"; DestDir: "{app}\docs"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{autoprograms}\CLI Workspaces"; Filename: "{app}\cliws-app.exe"; Comment: "Workspaces and terminals for AI coding CLIs"
Name: "{autodesktop}\CLI Workspaces"; Filename: "{app}\cliws-app.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\cliws-app.exe"; Description: "{cm:LaunchProgram,CLI Workspaces}"; Flags: nowait postinstall skipifsilent; Check: HasWebView2

[Code]
const
  EnvKey = 'Environment';
  WebView2Key = 'Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';

{ The window runs on the Microsoft Edge WebView2 Runtime. Windows 11 has it, and so do most
  Windows 10 PCs; this is Microsoft's documented check (per machine, then per user). }
function HasWebView2(): Boolean;
var
  Version: String;
begin
  Result := False;
  if RegQueryStringValue(HKLM32, 'SOFTWARE\' + WebView2Key, 'pv', Version) then
    Result := (Version <> '') and (Version <> '0.0.0.0');
  if not Result then
    if RegQueryStringValue(HKEY_CURRENT_USER, 'Software\' + WebView2Key, 'pv', Version) then
      Result := (Version <> '') and (Version <> '0.0.0.0');
end;

{ The user PATH as stored, unexpanded, so entries such as %USERPROFILE%\bin stay as they are. }
function GetUserPath(): String;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, EnvKey, 'Path', Result) then
    Result := '';
end;

{ Where ;Dir; is in ;Paths; (ignoring case), or 0. }
function PathIndex(Paths, Dir: String): Integer;
begin
  Result := Pos(';' + Uppercase(Dir) + ';', ';' + Uppercase(Paths) + ';');
end;

{ RegWriteStringValue keeps the value's type: REG_EXPAND_SZ stays REG_EXPAND_SZ, REG_SZ stays
  REG_SZ (a new value is REG_SZ, which is fine: our folder has no %VARS%). }
procedure AddToUserPath(Dir: String);
var
  Paths: String;
begin
  Paths := GetUserPath();
  if PathIndex(Paths, Dir) > 0 then
    Exit;
  if (Paths <> '') and (Copy(Paths, Length(Paths), 1) <> ';') then
    Paths := Paths + ';';
  RegWriteStringValue(HKEY_CURRENT_USER, EnvKey, 'Path', Paths + Dir);
end;

{ Takes out only our entry and leaves the rest of the PATH exactly as it was. }
procedure RemoveFromUserPath(Dir: String);
var
  Paths: String;
  Index: Integer;
begin
  Paths := GetUserPath();
  Index := PathIndex(Paths, Dir);
  if Index = 0 then
    Exit;
  Paths := ';' + Paths + ';';
  Delete(Paths, Index, Length(Dir) + 1);
  Paths := Copy(Paths, 2, Length(Paths) - 2);
  if Paths = '' then
    RegDeleteValue(HKEY_CURRENT_USER, EnvKey, 'Path')
  else
    RegWriteStringValue(HKEY_CURRENT_USER, EnvKey, 'Path', Paths);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep <> ssPostInstall then
    Exit;
  if WizardIsTaskSelected('addtopath') then
    AddToUserPath(ExpandConstant('{app}'));
  if not WizardSilent() and not HasWebView2() then
    MsgBox('CLI Workspaces is installed, but its window needs the Microsoft Edge WebView2 ' +
      'Runtime, which this PC doesn''t have yet.' + #13#10#13#10 +
      'Install it with "winget install Microsoft.EdgeWebView2Runtime", or get it from ' +
      'Microsoft''s WebView2 download page. Until then, "cliws tui" works in any terminal.',
      mbInformation, MB_OK);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    RemoveFromUserPath(ExpandConstant('{app}'));
end;
