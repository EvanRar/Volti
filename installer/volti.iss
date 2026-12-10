#ifndef MyAppVersion
  #define MyAppVersion "0.2.8"
#endif

[Setup]
AppId={{7E8E1E59-B3B7-4F8B-A10F-7C64C983E2B1}
AppName=Volti
AppVersion={#MyAppVersion}
AppVerName=Volti v{#MyAppVersion}
AppPublisher=EvanRar
AppPublisherURL=https://github.com/EvanRar/Volti
AppSupportURL=https://github.com/EvanRar/Volti/issues
AppUpdatesURL=https://github.com/EvanRar/Volti/releases
DefaultDirName={localappdata}\Programs\Volti
DefaultGroupName=Volti
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=Volti-Setup-v{#MyAppVersion}-x64
SetupIconFile=..\assets\volti.ico
UninstallDisplayIcon={app}\volti.exe
UninstallDisplayName=Volti
AppMutex=Local\VoltiBatteryMonitorSingleInstance
CloseApplications=yes
RestartApplications=yes
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
LicenseFile=..\LICENSE
LanguageDetectionMethod=locale
UsePreviousLanguage=no
ShowLanguageDialog=yes

[Languages]
Name: "chinesesimplified"; MessagesFile: "compiler:Default.isl,ChineseSimplified.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
chinesesimplified.AutoStartTask=开机静默自启动 Volti
english.AutoStartTask=Launch Volti silently when Windows starts

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "autostart"; Description: "{cm:AutoStartTask}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\target\release\volti.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Volti"; Filename: "{app}\volti.exe"; Parameters: "--show"
Name: "{autodesktop}\Volti"; Filename: "{app}\volti.exe"; Parameters: "--show"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Volti"; ValueData: """{app}\volti.exe"" --silent"; Tasks: autostart; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "Volti"; Flags: dontcreatekey uninsdeletevalue

[Run]
Filename: "{app}\volti.exe"; Description: "{cm:LaunchProgram,Volti}"; Parameters: "--show"; Flags: nowait postinstall skipifsilent

[Code]
function FindWindowW(lpClassName, lpWindowName: string): HWND;
  external 'FindWindowW@user32.dll stdcall';
function PostMessageW(hWnd: HWND; Msg: Cardinal; wParam, lParam: Longint): BOOL;
  external 'PostMessageW@user32.dll stdcall';

const
  WM_VOLT_MENU_CMD = $8028;
  MCMD_EXIT = 8;

procedure CloseRunningVolti();
var
  Hwnd: HWND;
  Retries: Integer;
begin
  Hwnd := FindWindowW('VoltiHostWindow', '');
  if Hwnd <> 0 then
    PostMessageW(Hwnd, WM_VOLT_MENU_CMD, MCMD_EXIT, 0);
  Hwnd := FindWindowW('VoltHostWindow', '');
  if Hwnd <> 0 then
    PostMessageW(Hwnd, WM_VOLT_MENU_CMD, MCMD_EXIT, 0);
  Retries := 0;
  while ((FindWindowW('VoltiHostWindow', '') <> 0) or (FindWindowW('VoltHostWindow', '') <> 0)) and (Retries < 20) do
  begin
    Sleep(100);
    Retries := Retries + 1;
  end;
  RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Volt');
end;

function InitializeSetup(): Boolean;
begin
  CloseRunningVolti();
  Result := True;
end;

function InitializeUninstall(): Boolean;
begin
  CloseRunningVolti();
  Result := True;
end;
