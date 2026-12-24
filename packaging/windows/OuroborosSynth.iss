; The Windows installer (Inno Setup): the app, and the CLAP and VST3 plugins.
;   iscc /DVersion=0.2.0 packaging\windows\OuroborosSynth.iss
; expects dist\windows (Ouroboros Synth.exe, Ouroboros Synth.clap, Ouroboros Synth.vst3, OuroborosSynth.ico)

[Setup]
AppId={{3C9A6F18-51D7-4B2E-A64F-0E8B7D25C913}
AppName=Ouroboros Synth
AppVersion={#Version}
AppVerName=Ouroboros Synth {#Version}
AppPublisher=William Maitland
AppPublisherURL=https://williammaitland.net/apps.html
AppSupportURL=https://github.com/anotherwildo/ouroboros-synth/issues
SourceDir=..\..
OutputDir=dist
OutputBaseFilename=OuroborosSynth-{#Version}-Windows-Setup
DefaultDirName={autopf}\Ouroboros Synth
DefaultGroupName=Ouroboros Synth
DisableProgramGroupPage=yes
UninstallDisplayIcon={app}\Ouroboros Synth.exe
SetupIconFile=dist\windows\OuroborosSynth.ico
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=admin
MinVersion=10.0.17763
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Types]
Name: "full"; Description: "The app and the plugins"
Name: "custom"; Description: "Choose what to install"; Flags: iscustom

[Components]
Name: "app"; Description: "Ouroboros Synth app"; Types: full custom
Name: "clap"; Description: "CLAP plugin (for DAWs that use CLAP)"; Types: full custom
Name: "vst3"; Description: "VST3 plugin (most DAWs)"; Types: full custom

[Tasks]
Name: "desktopicon"; Description: "Add a desktop shortcut"; Components: app; Flags: unchecked

[Files]
Source: "dist\windows\Ouroboros Synth.exe"; DestDir: "{app}"; Components: app; Flags: ignoreversion
Source: "LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "dist\windows\Ouroboros Synth.clap"; DestDir: "{commoncf64}\CLAP"; Components: clap; Flags: ignoreversion
Source: "dist\windows\Ouroboros Synth.vst3\*"; DestDir: "{commoncf64}\VST3\Ouroboros Synth.vst3"; Components: vst3; Flags: recursesubdirs ignoreversion

[Icons]
Name: "{autoprograms}\Ouroboros Synth"; Filename: "{app}\Ouroboros Synth.exe"; Components: app
Name: "{autodesktop}\Ouroboros Synth"; Filename: "{app}\Ouroboros Synth.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\Ouroboros Synth.exe"; Description: "Open Ouroboros Synth"; Components: app; Flags: nowait postinstall skipifsilent
