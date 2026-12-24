[Setup]
AppId=RainyStudio.BackHere.Rust
AppName=BackHere
AppVersion=0.8.0
DefaultDirName={localappdata}\Programs\BackHere-Rust
PrivilegesRequired=lowest
OutputDir=dist
OutputBaseFilename=BackHere-Setup-0.8.0-{#Arch}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
UninstallDisplayIcon={app}\BackHere.exe
#if Arch == "x64"
ArchitecturesAllowed=x64compatible
#endif

[Files]
Source: "dist\BackHere.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\BackHere Rust"; Filename: "{app}\BackHere.exe"

[Run]
Filename: "{app}\BackHere.exe"; Description: "BackHere"; Flags: nowait postinstall skipifsilent
