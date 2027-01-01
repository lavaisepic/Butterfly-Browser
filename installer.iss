; Build with build.bat first, then open this file in Inno Setup and press Compile.
[Setup]
AppName=Rusty Browser
AppVersion=1.0.0
DefaultDirName={autopf}\Rusty Browser
DefaultGroupName=Rusty Browser
PrivilegesRequired=lowest
OutputDir=dist
OutputBaseFilename=RustySetup
[Files]
Source: "target\release\rusty-browser.exe"; DestDir: "{app}"
Source: "target\release\WebView2Loader.dll"; DestDir: "{app}"; Flags: skipifsourcedoesntexist
[Icons]
Name: "{group}\Rusty Browser"; Filename: "{app}\rusty-browser.exe"
