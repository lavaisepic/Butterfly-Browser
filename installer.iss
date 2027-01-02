; Build with build.bat first, then open this file in Inno Setup and press Compile.
[Setup]
AppName=Butterfly Browser
AppVersion=1.0.6
DefaultDirName={autopf}\Butterfly Browser
DefaultGroupName=Butterfly
PrivilegesRequired=lowest
SetupIconFile=assets\butterfly.ico
UninstallDisplayIcon={app}\butterfly.exe
OutputDir=dist
OutputBaseFilename=ButterflySetup
[Files]
Source: "target\release\butterfly.exe"; DestDir: "{app}"
Source: "target\release\WebView2Loader.dll"; DestDir: "{app}"; Flags: skipifsourcedoesntexist
[Icons]
Name: "{group}\Butterfly"; Filename: "{app}\butterfly.exe"
