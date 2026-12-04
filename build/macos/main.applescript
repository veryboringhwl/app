on ensureLineInFileIfExists(filePath, lineToAdd)
	set ok to false
	try
		set fileAlias to POSIX file filePath as alias
		local fileDescriptor
		set fileDescriptor to open for access fileAlias with write permission
		try
			set lns to paragraphs of (read fileDescriptor)
			repeat with ln in lns
				if ln is lineToAdd then
					set ok to true
					exit repeat
				end if
			end repeat
			if ok is false then
				write return & lineToAdd & return to fileDescriptor starting at eof
				set ok to true
			end if
		end try
		close access fileDescriptor
	end try
	return ok
end ensureLineInFileIfExists

on addLineToShellConfigs(lineToAdd)
	set homeFolder to POSIX path of (path to home folder)
	set configFiles to {homeFolder & ".bash_profile", homeFolder & ".zshrc"}

	repeat with configFile in configFiles
		ensureLineInFileIfExists(configFile, lineToAdd)
	end repeat

	-- fish shell config
	set fishConfig to homeFolder & ".config/fish/config.fish"
	try
		if not ensureLineInFileIfExists(fishConfig, lineToAdd) then
			set fishExtra to "set -gx PATH " & quote & lineToAdd & quote
			ensureLineInFileIfExists(fishConfig, fishExtra)
		end if
	end try
end addLineToShellConfigs

on fileExists(filePath)
	try
		set fileAlias to POSIX file filePath as alias
		return true
	on error
		return false
	end try
end fileExists

on setupEnvironment(binFolder, binPath)
	set homeFolder to POSIX path of (path to home folder)

	-- Add bin folder to PATH
	set exportLine to "export PATH=" & quote & binFolder & ":$PATH" & quote & " # Added by Spicetify"
	addLineToShellConfigs(exportLine)

	-- The presence of the config file means Spicetify has already been initialized.
	-- Restore keeps the config, so relaunching the app after a restore does not re-init.
	set configPath to homeFolder & "Library/Application Support/spicetify/config.toml"
	if fileExists(configPath) then return

	do shell script quoted form of binPath & " init"
	do shell script quoted form of binPath & " sync"

	set installRecommended to button returned of (display dialog "Install Marketplace and Standard Library? (Recommended)" buttons {"Skip", "Install"} default button "Install" with icon note)
	if installRecommended is "Install" then
		do shell script quoted form of binPath & " install-recommended"
	end if

	-- apply installs the daemon auto-start only after the client has been patched.
	do shell script quoted form of binPath & " apply"
end setupEnvironment

on open location input
	set dirname to POSIX path of (path to me)
	set binFolder to dirname & "Contents/MacOS/"
	set binPath to binFolder & "spicetify"

	do shell script quoted form of binPath & " link " & quoted form of input
end open location

on run
	set dirname to POSIX path of (path to me)
	set binFolder to dirname & "Contents/MacOS/"
	set binPath to binFolder & "spicetify"

	setupEnvironment(binFolder, binPath)

	tell application "Terminal"
		activate
		do script quoted form of binPath
	end tell
end run
