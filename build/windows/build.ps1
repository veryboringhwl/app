[CmdletBinding()]
param (
  [Parameter(
    Mandatory = $true
  )]
  [string]$version,

  [Parameter(
    Mandatory = $true
  )]
  [ValidateSet('x86_64', 'aarch64')]
  [string]$platform
)

$ErrorActionPreference = 'Stop'

$target = switch ($platform)
{
  'x86_64'
  {
    'x86_64-pc-windows-msvc'
  }
  'aarch64'
  {
    'aarch64-pc-windows-msvc'
  }
}

mkdir dist -Force

cargo build --release --target $target --manifest-path ..\..\Cargo.toml

New-Item -ItemType Directory -Path "bin" -Force

$exe = "..\..\target\$target\release\spicetify.exe"
$daemonExe = "..\..\target\$target\release\spicetify-daemon.exe"
Copy-Item $exe "bin\spicetify.exe"
Copy-Item $daemonExe "bin\spicetify-daemon.exe"

New-Item -ItemType Directory -Path "dist\portable" -Force
Copy-Item $exe "dist\portable\spicetify.exe"
Copy-Item $daemonExe "dist\portable\spicetify-daemon.exe"
$outputArch = switch ($platform)
{
  'x86_64'
  { 'x64'
  }
  'aarch64'
  { 'arm64'
  }
}
Compress-Archive -Path "dist\portable\*" -DestinationPath "dist\spicetify-$version-windows-$outputArch.zip" -Force
Remove-Item -LiteralPath "dist\portable" -Recurse -Force

$arch = $outputArch

# GitHub-hosted Windows runners ship Inno Setup 6, so the workflow installs 7.
# winget always places it in the 64-bit Program Files directory.
$innoSetupPath = 'C:\Program Files\Inno Setup 7\ISCC.exe'
if (-not (Test-Path -LiteralPath $innoSetupPath -PathType Leaf))
{
  throw "ISCC.exe not found at $innoSetupPath. Install Inno Setup 7 with: winget install --id JRSoftware.InnoSetup.7 --exact --source winget --scope machine"
}

& $innoSetupPath /DAppVersion=$version /DArch=$arch /DOutputArch=$outputArch .\installer.iss
if ($LASTEXITCODE -ne 0)
{
  throw "Inno Setup failed with exit code $LASTEXITCODE"
}
