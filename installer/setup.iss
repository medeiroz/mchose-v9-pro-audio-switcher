; Windows installer - Inno Setup 6. Build it with installer/build.ps1, which
; compiles the app first.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#define AppName "MCHOSE V9 PRO Audio Switcher"
#define ExeName "mchose-v9-pro-audio-switcher.exe"

[Setup]
AppId={{B7D3F0A2-5C4E-4B8B-9E1A-2F6C8D1A7E54}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=mchose-v9-pro-audio-switcher contributors
AppPublisherURL=https://github.com/medeiroz/mchose-v9-pro-audio-switcher
VersionInfoVersion={#AppVersion}
; Per user, no administrator: {autopf} is %LOCALAPPDATA%\Programs here.
PrivilegesRequired=lowest
DefaultDirName={autopf}\{#AppName}
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\target\installer
OutputBaseFilename=MchoseAudioSwitcher-Setup-{#AppVersion}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\assets\app.ico
UninstallDisplayIcon={app}\{#ExeName}
; Like the app, follow the Windows display language without asking, also on an
; upgrade over an installation made in another language.
ShowLanguageDialog=no
UsePreviousLanguage=no

; The first one is used when Windows is in none of these languages.
[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Files]
Source: "..\target\release\{#ExeName}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#ExeName}"

[Run]
Filename: "{app}\{#ExeName}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
; An update started by the app itself passes /RELAUNCH=1: it closed the app to
; replace it, so it opens it again, in the tray, even though the install is silent.
Filename: "{app}\{#ExeName}"; Parameters: "--tray"; Flags: nowait; Check: Relaunching

[Code]
const
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  { Shared with src/win/autostart.rs, like the key below, where Task Manager
    marks an entry as switched off. }
  RunValue = 'MchoseAudioSwitcher';
  ApprovedKey = 'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run';
  UninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{B7D3F0A2-5C4E-4B8B-9E1A-2F6C8D1A7E54}_is1';

var
  Upgrading: Boolean;

{ True when the app's own updater runs this setup (/RELAUNCH=1). }
function Relaunching: Boolean;
begin
  Result := ExpandConstant('{param:RELAUNCH|0}') = '1';
end;

{ The app lives in the tray and holds its .exe open: stop it, then give
  Windows a moment to release the file. }
procedure StopApp;
var
  Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM {#ExeName}', '', SW_HIDE,
    ewWaitUntilTerminated, Code);
  Sleep(500);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Upgrading := RegKeyExists(HKCU, UninstallKey);
  StopApp;
  Result := '';
end;

{ A new installation starts with Windows, even if an earlier one was switched
  off. An upgrade keeps the user's choice, pointing it at this copy. }
procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep <> ssPostInstall then
    exit;
  if not Upgrading then
    RegDeleteValue(HKCU, ApprovedKey, RunValue);
  if not Upgrading or RegValueExists(HKCU, RunKey, RunValue) then
    RegWriteStringValue(HKCU, RunKey, RunValue,
      '"' + ExpandConstant('{app}\{#ExeName}') + '" --tray');
end;

{ Settings in %APPDATA% are kept. }
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    StopApp;
    RegDeleteValue(HKCU, RunKey, RunValue);
    RegDeleteValue(HKCU, ApprovedKey, RunValue);
  end;
end;
