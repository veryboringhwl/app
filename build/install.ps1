param(
	[switch]$NoRecommended,
	[switch]$Yes
)

$ErrorActionPreference = 'Stop'

$ProcessorArch = (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment').PROCESSOR_ARCHITECTURE
if ($ProcessorArch -ne 'AMD64' -and $ProcessorArch -ne 'ARM64') {
	Write-Error "Spicetify is only available for x64 and ARM64 Windows"
	exit 1
}
$Arch = if ($ProcessorArch -eq 'ARM64') { 'arm64' } else { 'x64' }

$BinDir = "$env:LOCALAPPDATA\Spicetify\bin"

if (-not (Test-Path $BinDir)) {
	New-Item -ItemType Directory -Path $BinDir -Force | Out-Null
}

try {
	$releases = Invoke-RestMethod -Uri "https://api.github.com/repos/veryboringhwl/app/releases/latest"
	$Version = $releases.tag_name -replace '^v', ''
} catch {
	Write-Error "Could not determine latest version"
	exit 1
}

Write-Output "Downloading Spicetify ${Version}..."

$Archive = "spicetify-${Version}-windows-${Arch}.zip"
$Uri = "https://github.com/veryboringhwl/app/releases/download/v${Version}/${Archive}"
$ZipPath = "${BinDir}\spicetify.zip"

curl.exe --ssl-revoke-best-effort -L --progress-bar -o $ZipPath $Uri
if ($LASTEXITCODE -ne 0) {
	try {
		Invoke-WebRequest -Uri $Uri -OutFile $ZipPath
	} catch {
		Write-Error "Failed to download ${Uri}"
		exit 1
	}
}

$ChecksumPath = "${ZipPath}.sha256"
$ChecksumUri = "${Uri}.sha256"
try {
	curl.exe --ssl-revoke-best-effort -L --fail --silent --show-error -o $ChecksumPath $ChecksumUri
	if ($LASTEXITCODE -ne 0) {
		throw "curl failed"
	}
} catch {
	try {
		Invoke-WebRequest -Uri $ChecksumUri -OutFile $ChecksumPath
	} catch {
		Write-Error "Failed to download checksum ${ChecksumUri}"
		exit 1
	}
}
$ExpectedHash = (Get-Content $ChecksumPath -Raw).Split()[0]
$ActualHash = (Get-FileHash -Path $ZipPath -Algorithm SHA256).Hash
if (-not $ExpectedHash.Equals($ActualHash, [System.StringComparison]::OrdinalIgnoreCase)) {
	Write-Error "Checksum mismatch for ${Archive}: expected ${ExpectedHash}, got ${ActualHash}"
	exit 1
}
Remove-Item $ChecksumPath

$prev = $ProgressPreference
$ProgressPreference = 'SilentlyContinue'
Expand-Archive -Path $ZipPath -DestinationPath $BinDir -Force
$ProgressPreference = $prev
Remove-Item $ZipPath

$User = [System.EnvironmentVariableTarget]::User
$Path = [System.Environment]::GetEnvironmentVariable('Path', $User)
if (-not (";${Path};".ToLower() -like "*;${BinDir};*".ToLower())) {
	[System.Environment]::SetEnvironmentVariable('Path', "${Path};${BinDir}", $User)
}
$env:Path = "${BinDir};" + $env:Path

Write-Output "Spicetify ${Version} installed to ${BinDir}"

$Spicetify = "${BinDir}\spicetify.exe"

Write-Output ""
Write-Output "Initializing Spicetify..."
& $Spicetify init --yes
if ($LASTEXITCODE -ne 0) {
	Write-Error "spicetify init failed"
	exit $LASTEXITCODE
}

Write-Output "Downloading hooks..."
& $Spicetify sync
if ($LASTEXITCODE -ne 0) {
	Write-Error "spicetify sync failed"
	exit $LASTEXITCODE
}

$installRecommended = -not $NoRecommended
if ($installRecommended -and -not $Yes) {
	try {
		$answer = Read-Host "Install Marketplace and Standard Library? [Y/n]"
		if ($answer -match '^(n|no)$') {
			$installRecommended = $false
		}
	} catch {
		# A non-interactive host keeps the default (yes).
	}
}

if ($installRecommended) {
	Write-Output "Installing recommended modules..."
	& $Spicetify install-recommended
	if ($LASTEXITCODE -ne 0) {
		Write-Error "spicetify install-recommended failed"
		exit $LASTEXITCODE
	}
}

& $Spicetify apply
if ($LASTEXITCODE -ne 0) {
	Write-Error "spicetify apply failed"
	exit $LASTEXITCODE
}

Write-Output ""
Write-Output "Creating Start Menu shortcut..."

$Programs = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs"
if (-not (Test-Path $Programs)) {
	New-Item -ItemType Directory -Path $Programs -Force | Out-Null
}
$WScriptShell = New-Object -ComObject WScript.Shell
$Shortcut = $WScriptShell.CreateShortcut("$Programs\Spicetify.lnk")
$Shortcut.TargetPath = "$BinDir\spicetify.exe"
$Shortcut.WorkingDirectory = "$BinDir"
$Shortcut.IconLocation = "$BinDir\spicetify.exe"
$Shortcut.Save()

Write-Output ""
Write-Output "Done. Run 'spicetify' to get started"
